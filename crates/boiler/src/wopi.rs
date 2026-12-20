use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    Json,
    body::Bytes,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::{Hmac, Mac};
use mokkabarista_core::{
    events::JobEvent,
    wopi::{CheckFileInfoResponse, WopiOverride, WopiSessionResponse, headers as wopi_headers, is_supported_office_file},
};
use quick_xml::Reader;
use quick_xml::events::Event;
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use crate::{AppState, webdav::map_storage_error};

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Deserialize)]
pub struct WopiTokenQuery {
    pub access_token: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct WopiClaims {
    pub sub: String,
    pub file_id: String,
    pub exp: i64,
}

pub fn mint_wopi_token(secret: &str, user_id: &str, file_id: &str, ttl_secs: i64) -> (String, i64) {
    let now = now_unix();
    let exp = now + ttl_secs;
    let claims = WopiClaims {
        sub: user_id.to_string(),
        file_id: file_id.to_string(),
        exp,
    };
    let payload_b64 = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&claims).unwrap());
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).expect("HMAC accepts any key");
    mac.update(payload_b64.as_bytes());
    let sig_b64 = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
    (format!("{payload_b64}.{sig_b64}"), exp * 1000)
}

pub fn verify_wopi_token(
    secret: &str,
    token: &str,
    expected_file_id: &str,
) -> Result<WopiClaims, StatusCode> {
    let Some((payload_b64, sig_b64)) = token.split_once('.') else {
        return Err(StatusCode::UNAUTHORIZED);
    };
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).expect("HMAC accepts any key");
    mac.update(payload_b64.as_bytes());
    let provided_sig = URL_SAFE_NO_PAD
        .decode(sig_b64)
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    mac.verify_slice(&provided_sig)
        .map_err(|_| StatusCode::UNAUTHORIZED)?;

    let payload_bytes = URL_SAFE_NO_PAD
        .decode(payload_b64)
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    let claims: WopiClaims =
        serde_json::from_slice(&payload_bytes).map_err(|_| StatusCode::UNAUTHORIZED)?;

    if claims.file_id != expected_file_id || claims.exp <= now_unix() {
        return Err(StatusCode::UNAUTHORIZED);
    }
    Ok(claims)
}

/// Appends `WOPISrc=<encoded url>` to a discovery `urlsrc` (which usually
/// ends in `?` or carries placeholder parameters like `<ui=UI_LLCC&>`).
pub fn append_wopi_src(action_url: &str, wopi_src: &str) -> String {
    let encoded = percent_encoding::utf8_percent_encode(wopi_src, percent_encoding::NON_ALPHANUMERIC);
    // Drop discovery placeholders such as `<ui=UI_LLCC&>`.
    let mut base = String::new();
    let mut depth = 0;
    for ch in action_url.chars() {
        match ch {
            '<' => depth += 1,
            '>' if depth > 0 => depth -= 1,
            _ if depth == 0 => base.push(ch),
            _ => {}
        }
    }
    let sep = if base.ends_with('?') || base.ends_with('&') {
        ""
    } else if base.contains('?') {
        "&"
    } else {
        "?"
    };
    format!("{base}{sep}WOPISrc={encoded}")
}

pub fn parse_discovery_urlsrc(xml: &str, ext: &str) -> Option<String> {
    let target_ext = ext.trim_start_matches('.').to_ascii_lowercase();
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    loop {
        match reader.read_event() {
            Ok(Event::Empty(e)) | Ok(Event::Start(e)) => {
                if e.name().as_ref() == b"action" {
                    let mut action_ext = None;
                    let mut urlsrc = None;
                    for attr in e.attributes().flatten() {
                        match attr.key.as_ref() {
                            b"ext" => {
                                action_ext = attr.unescape_value().ok().map(|v| v.to_ascii_lowercase());
                            }
                            b"urlsrc" => {
                                urlsrc = attr.unescape_value().ok().map(|v| v.into_owned());
                            }
                            _ => {}
                        }
                    }
                    if action_ext.as_deref() == Some(target_ext.as_str()) {
                        return urlsrc;
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
    }
    None
}

pub async fn create_wopi_session(
    State(state): State<AppState>,
    Path(file_id): Path<String>,
) -> Response {
    let node = match state.storage.get_node_by_id(&file_id) {
        Ok(n) => n,
        Err(e) => return map_storage_error(e),
    };
    if !is_supported_office_file(&node.path) {
        return (
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "File type is not supported by Collabora WOPI",
        )
            .into_response();
    }

    let ext = node.path.rsplit('.').next().unwrap_or("");
    let collabora_base = state
        .config
        .collabora_url
        .clone()
        .unwrap_or_else(|| "http://collabora:9980".to_string());

    let mut action_url = format!(
        "{}/browser/dist/cool.html",
        collabora_base.trim_end_matches('/')
    );
    let discovery_url = format!("{}/hosting/discovery", collabora_base.trim_end_matches('/'));
    if let Ok(resp) = reqwest::get(&discovery_url).await {
        if resp.status().is_success() {
            if let Ok(xml) = resp.text().await {
                if let Some(found) = parse_discovery_urlsrc(&xml, ext) {
                    action_url = found;
                }
            }
        }
    }

    // Collabora needs to know where to fetch the file (WOPISrc); the URL must
    // be reachable from the Collabora container, not from the browser.
    let wopi_src = format!(
        "{}/wopi/files/{}",
        state.config.wopi_src_url.trim_end_matches('/'),
        file_id
    );
    action_url = append_wopi_src(&action_url, &wopi_src);

    let (access_token, access_token_ttl) = mint_wopi_token(
        &state.config.wopi_secret,
        &state.config.auth_user,
        &file_id,
        3600,
    );

    Json(WopiSessionResponse {
        action_url,
        access_token,
        access_token_ttl,
    })
    .into_response()
}

pub async fn check_file_info(
    State(state): State<AppState>,
    Path(file_id): Path<String>,
    Query(q): Query<WopiTokenQuery>,
    req_headers: HeaderMap,
) -> Response {
    let claims = match authenticate_wopi(&state, &file_id, &q, &req_headers) {
        Ok(c) => c,
        Err(code) => return (code, "Invalid WOPI access_token").into_response(),
    };

    let node = match state.storage.get_node_by_id(&file_id) {
        Ok(n) => n,
        Err(e) => return map_storage_error(e),
    };

    Json(CheckFileInfoResponse {
        BaseFileName: node.name,
        OwnerId: state.config.auth_user.clone(),
        Size: node.size,
        UserId: claims.sub.clone(),
        UserFriendlyName: claims.sub,
        Version: node.etag,
        UserCanWrite: true,
        SupportsLocks: true,
        SupportsGetLock: true,
        SupportsUpdate: true,
    })
    .into_response()
}

pub async fn get_file(
    State(state): State<AppState>,
    Path(file_id): Path<String>,
    Query(q): Query<WopiTokenQuery>,
    req_headers: HeaderMap,
) -> Response {
    if let Err(code) = authenticate_wopi(&state, &file_id, &q, &req_headers) {
        return (code, "Invalid WOPI access_token").into_response();
    }

    let (node, bytes) = match state.storage.read_file_by_id(&file_id) {
        Ok(r) => r,
        Err(e) => return map_storage_error(e),
    };

    let mut res = (StatusCode::OK, bytes).into_response();
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    if let Ok(ver) = HeaderValue::from_str(&node.etag) {
        res.headers_mut()
            .insert(wopi_headers::X_WOPI_ITEM_VERSION, ver);
    }
    res
}

pub async fn put_file(
    State(state): State<AppState>,
    Path(file_id): Path<String>,
    Query(q): Query<WopiTokenQuery>,
    req_headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(code) = authenticate_wopi(&state, &file_id, &q, &req_headers) {
        return (code, "Invalid WOPI access_token").into_response();
    }

    let current_lock = match state.storage.get_wopi_lock(&file_id) {
        Ok(l) => l,
        Err(e) => return map_storage_error(e),
    };
    if let Some(expected_lock) = current_lock {
        let provided_lock = req_headers
            .get(wopi_headers::X_WOPI_LOCK)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if provided_lock != expected_lock {
            return lock_conflict(&expected_lock);
        }
    }

    match state.storage.put_file_by_id(&file_id, &body) {
        Ok(node) => {
            state.events.emit(JobEvent::FileUpserted {
                node_id: node.id.clone(),
                path: node.path.clone(),
                content_type: node.content_type.clone(),
                size: node.size,
                etag: node.etag.clone(),
            });
            let mut res = StatusCode::OK.into_response();
            if let Ok(ver) = HeaderValue::from_str(&node.etag) {
                res.headers_mut()
                    .insert(wopi_headers::X_WOPI_ITEM_VERSION, ver);
            }
            res
        }
        Err(e) => map_storage_error(e),
    }
}

pub async fn file_lock_op(
    State(state): State<AppState>,
    Path(file_id): Path<String>,
    Query(q): Query<WopiTokenQuery>,
    req_headers: HeaderMap,
) -> Response {
    if let Err(code) = authenticate_wopi(&state, &file_id, &q, &req_headers) {
        return (code, "Invalid WOPI access_token").into_response();
    }
    if let Err(e) = state.storage.get_node_by_id(&file_id) {
        return map_storage_error(e);
    }

    let Some(override_hdr) = req_headers
        .get(wopi_headers::X_WOPI_OVERRIDE)
        .and_then(|v| v.to_str().ok())
        .and_then(WopiOverride::parse)
    else {
        return (StatusCode::NOT_IMPLEMENTED, "Unsupported X-WOPI-Override").into_response();
    };

    let lock_id = req_headers
        .get(wopi_headers::X_WOPI_LOCK)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    match override_hdr {
        WopiOverride::GetLock => match state.storage.get_wopi_lock(&file_id) {
            Ok(cur) => {
                let mut res = StatusCode::OK.into_response();
                if let Ok(hv) = HeaderValue::from_str(&cur.unwrap_or_default()) {
                    res.headers_mut().insert(wopi_headers::X_WOPI_LOCK, hv);
                }
                res
            }
            Err(e) => map_storage_error(e),
        },
        WopiOverride::Lock => {
            if lock_id.is_empty() {
                return (StatusCode::BAD_REQUEST, "Missing X-WOPI-Lock").into_response();
            }
            match state.storage.acquire_wopi_lock(&file_id, lock_id) {
                Ok(()) => StatusCode::OK.into_response(),
                Err(cur) => lock_conflict(&cur),
            }
        }
        WopiOverride::RefreshLock => {
            if lock_id.is_empty() {
                return (StatusCode::BAD_REQUEST, "Missing X-WOPI-Lock").into_response();
            }
            match state.storage.refresh_wopi_lock(&file_id, lock_id) {
                Ok(()) => StatusCode::OK.into_response(),
                Err(cur) => lock_conflict(&cur),
            }
        }
        WopiOverride::Unlock => {
            if lock_id.is_empty() {
                return (StatusCode::BAD_REQUEST, "Missing X-WOPI-Lock").into_response();
            }
            match state.storage.unlock_wopi_lock(&file_id, lock_id) {
                Ok(()) => StatusCode::OK.into_response(),
                Err(cur) => lock_conflict(&cur),
            }
        }
        WopiOverride::UnlockAndRelock => {
            let old_lock = req_headers
                .get(wopi_headers::X_WOPI_OLD_LOCK)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            if lock_id.is_empty() || old_lock.is_empty() {
                return (StatusCode::BAD_REQUEST, "Missing lock headers").into_response();
            }
            match state
                .storage
                .unlock_and_relock_wopi_lock(&file_id, old_lock, lock_id)
            {
                Ok(()) => StatusCode::OK.into_response(),
                Err(cur) => lock_conflict(&cur),
            }
        }
    }
}

fn authenticate_wopi(
    state: &AppState,
    file_id: &str,
    q: &WopiTokenQuery,
    req_headers: &HeaderMap,
) -> Result<WopiClaims, StatusCode> {
    let token = q
        .access_token
        .as_deref()
        .or_else(|| {
            req_headers
                .get(header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.strip_prefix("Bearer "))
        })
        .ok_or(StatusCode::UNAUTHORIZED)?;
    verify_wopi_token(&state.config.wopi_secret, token, file_id)
}

fn lock_conflict(current_lock: &str) -> Response {
    let mut res = (StatusCode::CONFLICT, "WOPI lock mismatch").into_response();
    if let Ok(hv) = HeaderValue::from_str(current_lock) {
        res.headers_mut().insert(wopi_headers::X_WOPI_LOCK, hv);
    }
    res
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wopi_src_is_appended_and_placeholders_removed() {
        assert_eq!(
            append_wopi_src("http://localhost:9980/browser/abc/cool.html?", "http://boiler:8080/wopi/files/f1"),
            "http://localhost:9980/browser/abc/cool.html?WOPISrc=http%3A%2F%2Fboiler%3A8080%2Fwopi%2Ffiles%2Ff1"
        );
        assert_eq!(
            append_wopi_src("http://c/cool.html?<ui=UI_LLCC&>", "http://b/wopi/files/x"),
            "http://c/cool.html?WOPISrc=http%3A%2F%2Fb%2Fwopi%2Ffiles%2Fx"
        );
        assert_eq!(
            append_wopi_src("http://c/browser/dist/cool.html", "http://b/wopi/files/x"),
            "http://c/browser/dist/cool.html?WOPISrc=http%3A%2F%2Fb%2Fwopi%2Ffiles%2Fx"
        );
    }

    #[test]
    fn discovery_xml_extracts_urlsrc_for_extension() {
        let xml = r#"<wopi-discovery><net-zone name="external-http"><app name="writer"><action ext="odt" urlsrc="http://collabora:9980/browser/dist/cool.html?"/></app></net-zone></wopi-discovery>"#;
        assert_eq!(
            parse_discovery_urlsrc(xml, "odt").as_deref(),
            Some("http://collabora:9980/browser/dist/cool.html?")
        );
        assert_eq!(parse_discovery_urlsrc(xml, "xyz"), None);
    }

    #[test]
    fn wopi_token_binds_to_file_id() {
        let (tok, _) = mint_wopi_token("secret", "admin", "file-1", 60);
        assert!(verify_wopi_token("secret", &tok, "file-1").is_ok());
        assert_eq!(
            verify_wopi_token("secret", &tok, "file-2").unwrap_err(),
            StatusCode::UNAUTHORIZED
        );
    }
}
