use axum::{
    Extension,
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use mokkabarista_core::{
    events::JobEvent,
    protocol::{TUS_EXTENSIONS, TUS_PROTOCOL_VERSION, headers},
};

use mokkabarista_core::model::UserRole;

use crate::{
    AppState,
    auth::AuthContext,
    storage::{is_trash_path, normalize_path},
    webdav::map_storage_error,
};

pub async fn tus_options(State(state): State<AppState>) -> Response {
    let mut res = StatusCode::NO_CONTENT.into_response();
    let h = res.headers_mut();
    h.insert(
        headers::TUS_RESUMABLE,
        HeaderValue::from_static(TUS_PROTOCOL_VERSION),
    );
    h.insert(
        headers::TUS_VERSION,
        HeaderValue::from_static(TUS_PROTOCOL_VERSION),
    );
    h.insert(
        headers::TUS_EXTENSION,
        HeaderValue::from_static(TUS_EXTENSIONS),
    );
    if let Ok(max) = HeaderValue::from_str(&state.config.tus_max_size.to_string()) {
        h.insert(headers::TUS_MAX_SIZE, max);
    }
    res
}

pub async fn tus_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    req_headers: HeaderMap,
) -> Response {
    if !valid_tus_version(&req_headers) {
        return unsupported_version();
    }

    let length = req_headers
        .get(headers::UPLOAD_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok());

    if let Some(len) = length {
        if len > state.config.tus_max_size {
            return (StatusCode::PAYLOAD_TOO_LARGE, "Upload exceeds Tus-Max-Size").into_response();
        }
    }

    let meta = req_headers
        .get(headers::UPLOAD_METADATA)
        .and_then(|v| v.to_str().ok())
        .map(parse_upload_metadata)
        .unwrap_or_default();

    let target_path = meta
        .iter()
        .find(|(k, _)| k == "path")
        .map(|(_, v)| v.clone())
        .or_else(|| {
            meta.iter()
                .find(|(k, _)| k == "filename")
                .map(|(_, v)| format!("/{v}"))
        })
        .unwrap_or_else(|| "/upload.bin".to_string());

    let content_type = meta
        .iter()
        .find(|(k, _)| k == "filetype")
        .map(|(_, v)| v.clone());

    // Same rules as a WebDAV PUT: overwrite needs write access to the file,
    // a new file write access to its folder (the root is open to everyone).
    let Ok(target_path) = normalize_path(&target_path) else {
        return (StatusCode::BAD_REQUEST, "Invalid path").into_response();
    };
    if is_trash_path(&target_path) {
        return (StatusCode::BAD_REQUEST, "Invalid path").into_response();
    }
    let check = match state.storage.get_node(&target_path) {
        Ok(existing) => Some(existing.id),
        Err(_) => {
            let parent = match target_path.rfind('/') {
                Some(0) | None => "/".to_string(),
                Some(i) => target_path[..i].to_string(),
            };
            if parent == "/" {
                None
            } else {
                state.storage.get_node(&parent).ok().map(|n| n.id)
            }
        }
    };
    if let Some(node_id) = check {
        if let Ok(false) = state
            .storage
            .check_node_access(&node_id, &auth.user_id, auth.role, true)
        {
            return (StatusCode::FORBIDDEN, "Write access denied").into_response();
        }
    }

    match state
        .storage
        .create_tus_upload(&target_path, length, content_type, &auth.user_id)
    {
        Ok(session) => {
            let mut res = StatusCode::CREATED.into_response();
            let h = res.headers_mut();
            h.insert(
                headers::TUS_RESUMABLE,
                HeaderValue::from_static(TUS_PROTOCOL_VERSION),
            );
            if let Ok(loc) = HeaderValue::from_str(&format!("/tus/{}", session.id)) {
                h.insert(header::LOCATION, loc);
            }
            res
        }
        Err(e) => map_storage_error(e),
    }
}

/// Upload sessions belong to the user who created them.
fn session_denied(state: &AppState, auth: &AuthContext, id: &str) -> Option<Response> {
    match state.storage.tus_upload_owner(id) {
        Ok(owner) if owner == auth.user_id || auth.role == UserRole::Admin => None,
        Ok(_) => Some((StatusCode::NOT_FOUND, "Unknown upload").into_response()),
        Err(e) => Some(map_storage_error(e)),
    }
}

pub async fn tus_head(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
    req_headers: HeaderMap,
) -> Response {
    if !valid_tus_version(&req_headers) {
        return unsupported_version();
    }
    if let Some(r) = session_denied(&state, &auth, &id) {
        return r;
    }

    match state.storage.get_tus_upload(&id) {
        Ok(session) => {
            let mut res = StatusCode::OK.into_response();
            let h = res.headers_mut();
            h.insert(
                headers::TUS_RESUMABLE,
                HeaderValue::from_static(TUS_PROTOCOL_VERSION),
            );
            h.insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static("no-store"),
            );
            if let Ok(off) = HeaderValue::from_str(&session.offset.to_string()) {
                h.insert(headers::UPLOAD_OFFSET, off);
            }
            if let Some(len) = session.length {
                if let Ok(l) = HeaderValue::from_str(&len.to_string()) {
                    h.insert(headers::UPLOAD_LENGTH, l);
                }
            }
            res
        }
        Err(e) => map_storage_error(e),
    }
}

pub async fn tus_patch(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
    req_headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !valid_tus_version(&req_headers) {
        return unsupported_version();
    }
    if let Some(r) = session_denied(&state, &auth, &id) {
        return r;
    }

    let ctype = req_headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if ctype != "application/offset+octet-stream" {
        return (
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "Expected application/offset+octet-stream",
        )
            .into_response();
    }

    let Some(offset) = req_headers
        .get(headers::UPLOAD_OFFSET)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
    else {
        return (StatusCode::BAD_REQUEST, "Missing or invalid Upload-Offset").into_response();
    };

    match state.storage.append_tus_chunk(&id, offset, &body) {
        Ok((session, finalized_node)) => {
            let mut res = StatusCode::NO_CONTENT.into_response();
            let h = res.headers_mut();
            h.insert(
                headers::TUS_RESUMABLE,
                HeaderValue::from_static(TUS_PROTOCOL_VERSION),
            );
            if let Ok(off) = HeaderValue::from_str(&session.offset.to_string()) {
                h.insert(headers::UPLOAD_OFFSET, off);
            }
            if let Some(node) = finalized_node {
                if let Ok(fid) = HeaderValue::from_str(&node.id) {
                    h.insert(headers::OC_FILEID, fid);
                }
                if let Ok(etag) = HeaderValue::from_str(&node.etag) {
                    h.insert(headers::OC_ETAG, etag);
                }
                state.events.emit(JobEvent::FileUpserted {
                    node_id: node.id,
                    path: node.path,
                    content_type: node.content_type,
                    size: node.size,
                    etag: node.etag,
                });
            }
            res
        }
        Err(e) => map_storage_error(e),
    }
}

pub async fn tus_delete(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
    req_headers: HeaderMap,
) -> Response {
    if !valid_tus_version(&req_headers) {
        return unsupported_version();
    }
    if let Some(r) = session_denied(&state, &auth, &id) {
        return r;
    }

    match state.storage.delete_tus_upload(&id) {
        Ok(()) => {
            let mut res = StatusCode::NO_CONTENT.into_response();
            res.headers_mut().insert(
                headers::TUS_RESUMABLE,
                HeaderValue::from_static(TUS_PROTOCOL_VERSION),
            );
            res
        }
        Err(e) => map_storage_error(e),
    }
}

fn valid_tus_version(req_headers: &HeaderMap) -> bool {
    req_headers
        .get(headers::TUS_RESUMABLE)
        .and_then(|v| v.to_str().ok())
        == Some(TUS_PROTOCOL_VERSION)
}

fn unsupported_version() -> Response {
    let mut res = (StatusCode::PRECONDITION_FAILED, "Unsupported Tus-Resumable version").into_response();
    res.headers_mut().insert(
        headers::TUS_VERSION,
        HeaderValue::from_static(TUS_PROTOCOL_VERSION),
    );
    res
}

fn parse_upload_metadata(raw: &str) -> Vec<(String, String)> {
    raw.split(',')
        .filter_map(|pair| {
            let mut parts = pair.trim().splitn(2, ' ');
            let key = parts.next()?.trim().to_string();
            let val = match parts.next() {
                Some(b64) => STANDARD
                    .decode(b64.trim())
                    .ok()
                    .and_then(|bytes| String::from_utf8(bytes).ok())
                    .unwrap_or_default(),
                None => String::new(),
            };
            Some((key, val))
        })
        .collect()
}
