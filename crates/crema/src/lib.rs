pub mod config;
pub mod dav_client;
pub mod i18n;
pub mod ui;

use axum::{
    Form, Json, Router,
    extract::{DefaultBodyLimit, Multipart, Path, Query, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use mokkabarista_core::{
    dav_path,
    model::{GroupInfo, NodeKind, NodeMetadata, ShareEntry, SpaceInfo, UserAccount},
    wopi::WopiSessionResponse,
};
use reqwest::Client;
use serde::{Deserialize, Serialize};

use crate::{
    config::Config,
    dav_client::{DavEntry, normalize_rel, parse_propfind_xml},
    ui::html_escape,
};

const AUTH_COOKIE: &str = "mokka_auth";

#[derive(Clone)]
pub struct AppState {
    pub config: Config,
    pub client: Client,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MeInfo {
    pub user_id: String,
    pub username: String,
    #[serde(default)]
    pub display_name: String,
    pub role: String,
    #[serde(default = "default_lang")]
    pub lang: String,
    #[serde(default)]
    pub has_avatar: bool,
}

#[derive(Debug, Deserialize)]
pub struct ProfileNameForm {
    pub display_name: String,
}

#[derive(Debug, Deserialize)]
pub struct ProfilePasswordForm {
    pub current_password: String,
    pub new_password: String,
    #[serde(default)]
    pub confirm_password: Option<String>,
}

/// Mindestlänge für neue Passwörter, die über die Web-UI gesetzt werden.
pub const MIN_PASSWORD_LEN: usize = 8;

/// Rückmeldung nach einer Aktion, als `?status=<key>` an die Zielseite übergeben.
#[derive(Debug, Default, Deserialize)]
pub struct StatusQuery {
    pub status: Option<String>,
}

fn redirect_with_status(path: &str, status: &str) -> Response {
    Redirect::to(&format!("{path}?status={status}")).into_response()
}

#[derive(Debug, Deserialize)]
pub struct CreateSpaceForm {
    pub name: String,
    #[serde(default = "default_space_color")]
    pub color: String,
}

#[derive(Debug, Deserialize)]
pub struct FavoriteForm {
    pub node_id: String,
    pub action: String,
    pub back: String,
}

#[derive(Debug, Deserialize)]
pub struct RenameForm {
    pub src_path: String,
    pub new_name: String,
    pub back: String,
}

#[derive(Debug, Deserialize)]
pub struct BulkForm {
    pub action: String,
    pub paths: String,
    #[serde(default)]
    pub ids: String,
    #[serde(default)]
    pub dst_dir: String,
    pub back: String,
}

#[derive(Debug, Deserialize)]
pub struct SharedItem {
    pub share: ShareEntry,
    pub node: NodeMetadata,
}

fn default_space_color() -> String {
    "#3EE6B0".to_string()
}

fn default_lang() -> String {
    "en".to_string()
}

#[derive(Debug, Deserialize)]
pub struct LoginQuery {
    #[serde(default)]
    pub lang: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct LangForm {
    pub lang: String,
}

#[derive(Debug, Deserialize)]
pub struct BrowseQuery {
    #[serde(default)]
    pub q: String,
}

#[derive(Debug, Deserialize)]
pub struct PathQuery {
    pub path: String,
    #[serde(default)]
    pub saved: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SaveTextForm {
    pub node_id: String,
    pub path: String,
    pub content: String,
}

#[derive(Debug, Deserialize)]
pub struct ThumbnailQuery {
    pub path: String,
    #[serde(default = "default_etag")]
    pub etag: String,
}

#[derive(Debug, Deserialize)]
pub struct LoginForm {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct MkdirForm {
    pub parent: String,
    pub name: String,
    #[serde(default)]
    pub ext: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DeleteForm {
    pub path: String,
    pub back: String,
}

#[derive(Debug, Deserialize)]
pub struct TransferForm {
    pub src: String,
    pub dst: String,
    pub back: String,
    pub mode: String,
}

#[derive(Debug, Deserialize)]
pub struct ShareForm {
    pub node_id: String,
    pub path: String,
    pub target_kind: String,
    pub target_id: String,
    pub permission: String,
}

#[derive(Debug, Deserialize)]
pub struct UnshareForm {
    pub node_id: String,
    pub share_id: String,
    pub path: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateUserForm {
    pub username: String,
    pub password: String,
    pub role: String,
    #[serde(default = "default_lang")]
    pub lang: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateUserForm {
    pub role: String,
    pub active: String,
    #[serde(default)]
    pub lang: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ResetPasswordForm {
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateGroupForm {
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct GroupMemberForm {
    pub user_id: String,
}

#[derive(Debug, Deserialize)]
pub struct ShareTargets {
    pub users: Vec<UserAccount>,
    pub groups: Vec<GroupInfo>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct SearchResponse {
    pub query: String,
    pub total: usize,
    pub hits: Vec<SearchHit>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct SearchHit {
    pub node_id: String,
    pub path: String,
    pub name: String,
    pub content_type: String,
    pub size: u64,
    pub score: f32,
}

fn default_etag() -> String {
    "latest".to_string()
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/favicon.svg", get(favicon_svg))
        .route("/favicon.ico", get(favicon_ico))
        .route("/logo.svg", get(logo_svg))
        .route("/apple-touch-icon.png", get(apple_touch_icon))
        .route("/icon-192.png", get(icon_192))
        .route("/icon-512.png", get(icon_512))
        .route("/manifest.webmanifest", get(web_manifest))
        .route("/assets/fonts/geist-latin.woff2", get(font_geist))
        .route("/assets/fonts/geist-mono-latin.woff2", get(font_geist_mono))
        .route("/login", get(login_page).post(login_submit))
        .route("/logout", post(logout))
        .route("/", get(browse_root))
        .route("/browse", get(browse_root))
        .route("/browse/{*path}", get(browse_subpath))
        .route("/shares/{node_id}", get(shares_page))
        .route("/favorites", get(favorites_page))
        .route("/shared", get(shared_page))
        .route("/actions/favorite", post(action_favorite))
        .route("/actions/rename", post(action_rename))
        .route("/actions/bulk", post(action_bulk))
        .route("/actions/lang", post(action_set_lang))
        .route("/actions/share", post(action_share))
        .route("/actions/unshare", post(action_unshare))
        .route("/edit/{node_id}", get(collabora_edit_page))
        .route("/text-edit/{node_id}", get(text_edit_page))
        .route("/actions/save-text", post(action_save_text))
        .route("/preview/{node_id}", get(preview_page))
        .route("/profile", get(profile_page))
        .route("/profile/name", post(profile_update_name))
        .route("/profile/password", post(profile_change_password))
        .route("/profile/avatar", post(profile_upload_avatar))
        .route("/profile/avatar/delete", post(profile_remove_avatar))
        .route("/settings", get(settings_page))
        .route("/api/avatar/{user_id}", get(api_avatar))
        .route("/admin", get(admin_page))
        .route("/admin/users", post(admin_create_user))
        .route("/admin/users/{id}/update", post(admin_update_user))
        .route("/admin/users/{id}/password", post(admin_reset_password))
        .route("/admin/groups", post(admin_create_group))
        .route("/admin/groups/{id}/members", post(admin_add_group_member))
        .route(
            "/admin/groups/{id}/members/remove",
            post(admin_remove_group_member),
        )
        .route("/actions/mkdir", post(action_mkdir))
        .route("/actions/mkfile", post(action_mkfile))
        .route("/actions/upload", post(action_upload))
        .route("/actions/delete", post(action_delete))
        .route("/actions/transfer", post(action_transfer))
        .route("/actions/spaces", post(action_create_space))
        .route("/api/download", get(api_download))
        .route("/api/thumbnails/{node_id}", get(api_thumbnail))
        .route("/api/search", get(api_search))
        .layer(DefaultBodyLimit::max(100 * 1024 * 1024))
        .with_state(state)
}

async fn healthz() -> impl IntoResponse {
    (StatusCode::OK, "ok")
}

const GEIST_WOFF2: &[u8] = include_bytes!("../assets/fonts/geist-latin.woff2");
const GEIST_MONO_WOFF2: &[u8] = include_bytes!("../assets/fonts/geist-mono-latin.woff2");

const FAVICON_ICO: &[u8] = include_bytes!("../assets/brand/favicon.ico");
const APPLE_TOUCH_ICON_PNG: &[u8] = include_bytes!("../assets/brand/apple-touch-icon.png");
const ICON_192_PNG: &[u8] = include_bytes!("../assets/brand/icon-192.png");
const ICON_512_PNG: &[u8] = include_bytes!("../assets/brand/icon-512.png");

const MANIFEST_JSON: &str = r##"{
  "name": "Mokka Barista",
  "short_name": "Mokka",
  "start_url": "/",
  "display": "standalone",
  "background_color": "#F5F7FA",
  "theme_color": "#0B2545",
  "icons": [
    { "src": "/icon-192.png", "sizes": "192x192", "type": "image/png", "purpose": "any maskable" },
    { "src": "/icon-512.png", "sizes": "512x512", "type": "image/png", "purpose": "any maskable" },
    { "src": "/favicon.svg", "sizes": "any", "type": "image/svg+xml" }
  ]
}"##;

/// Im Binary eingebettete statische Datei mit Content-Type und Cache-Header.
fn static_response(
    body: impl IntoResponse,
    content_type: &'static str,
    cache_control: &'static str,
) -> Response {
    let mut res = body.into_response();
    res.headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static(cache_control));
    res
}

const CACHE_IMMUTABLE: &str = "public, max-age=31536000, immutable";
const CACHE_DAY: &str = "public, max-age=86400";

async fn font_geist() -> Response {
    static_response(GEIST_WOFF2, "font/woff2", CACHE_IMMUTABLE)
}

async fn font_geist_mono() -> Response {
    static_response(GEIST_MONO_WOFF2, "font/woff2", CACHE_IMMUTABLE)
}

async fn favicon_svg() -> Response {
    static_response(ui::FAVICON_SVG, "image/svg+xml; charset=utf-8", CACHE_DAY)
}

async fn logo_svg() -> Response {
    static_response(ui::LOGO_SVG, "image/svg+xml; charset=utf-8", CACHE_DAY)
}

async fn favicon_ico() -> Response {
    static_response(FAVICON_ICO, "image/x-icon", CACHE_DAY)
}

async fn apple_touch_icon() -> Response {
    static_response(APPLE_TOUCH_ICON_PNG, "image/png", CACHE_DAY)
}

async fn icon_192() -> Response {
    static_response(ICON_192_PNG, "image/png", CACHE_DAY)
}

async fn icon_512() -> Response {
    static_response(ICON_512_PNG, "image/png", CACHE_DAY)
}

async fn web_manifest() -> Response {
    static_response(MANIFEST_JSON, "application/manifest+json", CACHE_DAY)
}

async fn login_page(
    headers_map: HeaderMap,
    Query(q): Query<LoginQuery>,
) -> impl IntoResponse {
    let lang = detect_login_lang(q.lang.as_deref(), &headers_map);
    Html(ui::render_login_html(lang, false))
}

async fn login_submit(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Form(form): Form<LoginForm>,
) -> Response {
    let creds = STANDARD.encode(format!("{}:{}", form.username.trim(), form.password));
    let auth_header = format!("Basic {creds}");
    match fetch_me(&state, &auth_header).await {
        Some(_) => {
            let mut res = Redirect::to("/").into_response();
            let cookie = format!("{AUTH_COOKIE}={creds}; Path=/; HttpOnly; SameSite=Lax");
            if let Ok(hv) = HeaderValue::from_str(&cookie) {
                res.headers_mut().insert(header::SET_COOKIE, hv);
            }
            res
        }
        None => {
            let lang = detect_login_lang(None, &headers_map);
            (
                StatusCode::UNAUTHORIZED,
                Html(ui::render_login_html(lang, true)),
            )
                .into_response()
        }
    }
}

fn detect_login_lang(query_lang: Option<&str>, headers_map: &HeaderMap) -> i18n::Lang {
    if let Some(q) = query_lang {
        return i18n::Lang::from_code(q);
    }
    if let Some(al) = headers_map
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|v| v.to_str().ok())
    {
        if al.to_ascii_lowercase().starts_with("de") {
            return i18n::Lang::De;
        }
    }
    i18n::Lang::En
}

async fn action_set_lang(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Form(form): Form<LangForm>,
) -> Response {
    let Some((auth_hdr, _)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let url = format!("{}/api/me/lang", state.config.boiler_url.trim_end_matches('/'));
    let _ = state
        .client
        .patch(&url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .json(&serde_json::json!({ "lang": form.lang }))
        .send()
        .await;
    let back = headers_map
        .get(header::REFERER)
        .and_then(|v| v.to_str().ok())
        .and_then(|r| r.split('/').skip(3).collect::<Vec<_>>().join("/").into())
        .map(|p| if p.is_empty() { "/".to_string() } else { format!("/{p}") })
        .unwrap_or_else(|| "/".to_string());
    Redirect::to(&back).into_response()
}

async fn profile_page(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Query(q): Query<StatusQuery>,
) -> Response {
    let Some((auth_hdr, me)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let spaces = fetch_spaces(&state, &auth_hdr).await;
    Html(ui::render_profile_html(&me, &spaces, q.status.as_deref())).into_response()
}

async fn profile_update_name(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Form(form): Form<ProfileNameForm>,
) -> Response {
    let Some((auth_hdr, _)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let name = form.display_name.trim();
    if name.is_empty() {
        return redirect_with_status("/profile", "name_err");
    }
    let url = format!("{}/api/me/profile", state.config.boiler_url.trim_end_matches('/'));
    let resp = state
        .client
        .patch(&url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .json(&serde_json::json!({ "display_name": name }))
        .send()
        .await;
    match resp {
        Ok(r) if r.status().is_success() => redirect_with_status("/profile", "name_ok"),
        _ => redirect_with_status("/profile", "name_err"),
    }
}

async fn profile_change_password(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Form(form): Form<ProfilePasswordForm>,
) -> Response {
    let Some((auth_hdr, me)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    if form.new_password.chars().count() < MIN_PASSWORD_LEN {
        return redirect_with_status("/profile", "pw_short");
    }
    if form
        .confirm_password
        .as_deref()
        .is_some_and(|c| c != form.new_password)
    {
        return redirect_with_status("/profile", "pw_mismatch");
    }
    let url = format!("{}/api/me/password", state.config.boiler_url.trim_end_matches('/'));
    let resp = state
        .client
        .post(&url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .json(&serde_json::json!({
            "current_password": form.current_password,
            "new_password": form.new_password
        }))
        .send()
        .await;
    match resp {
        Ok(r) if r.status().is_success() => {
            let mut res = redirect_with_status("/profile", "pw_ok");
            let new_creds = STANDARD.encode(format!("{}:{}", me.username, form.new_password));
            let cookie = format!("{AUTH_COOKIE}={new_creds}; Path=/; HttpOnly; SameSite=Lax");
            if let Ok(hv) = HeaderValue::from_str(&cookie) {
                res.headers_mut().insert(header::SET_COOKIE, hv);
            }
            res
        }
        // boiler meldet ein falsches aktuelles Passwort als 412 Precondition Failed
        Ok(r) if r.status() == StatusCode::PRECONDITION_FAILED
            || r.status() == StatusCode::FORBIDDEN
            || r.status() == StatusCode::UNAUTHORIZED =>
        {
            redirect_with_status("/profile", "pw_wrong")
        }
        _ => redirect_with_status("/profile", "pw_err"),
    }
}

async fn profile_upload_avatar(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    mut multipart: Multipart,
) -> Response {
    let Some((auth_hdr, _)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let mut status = "avatar_err";
    while let Ok(Some(field)) = multipart.next_field().await {
        if field.name() != Some("avatar") {
            continue;
        }
        let ctype = field.content_type().unwrap_or("image/png").to_string();
        let Ok(bytes) = field.bytes().await else { break };
        if bytes.is_empty() || !ctype.starts_with("image/") {
            break;
        }
        let url = format!("{}/api/me/avatar", state.config.boiler_url.trim_end_matches('/'));
        let resp = state
            .client
            .post(&url)
            .header(header::AUTHORIZATION, &auth_hdr)
            .header(header::CONTENT_TYPE, ctype)
            .body(bytes.to_vec())
            .send()
            .await;
        if matches!(resp, Ok(ref r) if r.status().is_success()) {
            status = "avatar_ok";
        }
        break;
    }
    redirect_with_status("/profile", status)
}

async fn profile_remove_avatar(State(state): State<AppState>, headers_map: HeaderMap) -> Response {
    let Some((auth_hdr, _)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let url = format!("{}/api/me/avatar", state.config.boiler_url.trim_end_matches('/'));
    let resp = state
        .client
        .delete(&url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await;
    match resp {
        Ok(r) if r.status().is_success() => redirect_with_status("/profile", "avatar_removed"),
        _ => redirect_with_status("/profile", "avatar_err"),
    }
}

async fn api_avatar(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(user_id): Path<String>,
) -> Response {
    let auth_hdr = extract_cookie_auth(&headers_map)
        .unwrap_or_else(|| format!("Bearer {}", state.config.boiler_auth_token));
    let url = format!(
        "{}/api/me/avatar/{}",
        state.config.boiler_url.trim_end_matches('/'),
        urlencoding::encode(&user_id)
    );
    let Ok(resp) = state
        .client
        .get(&url)
        .header(header::AUTHORIZATION, auth_hdr)
        .send()
        .await
    else {
        return (StatusCode::BAD_GATEWAY, "boiler unreachable").into_response();
    };
    let status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::NOT_FOUND);
    let ctype = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("image/png")
        .to_string();
    match resp.bytes().await {
        Ok(b) => {
            let mut res = (status, b.to_vec()).into_response();
            if let Ok(hv) = HeaderValue::from_str(&ctype) {
                res.headers_mut().insert(header::CONTENT_TYPE, hv);
            }
            res
        }
        Err(_) => (StatusCode::BAD_GATEWAY, "read error").into_response(),
    }
}

async fn settings_page(State(state): State<AppState>, headers_map: HeaderMap) -> Response {
    let Some((auth_hdr, me)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let spaces = fetch_spaces(&state, &auth_hdr).await;
    Html(ui::render_settings_html(&me, &spaces, &state.config.public_boiler_url)).into_response()
}

async fn action_create_space(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Form(form): Form<CreateSpaceForm>,
) -> Response {
    let Some((auth_hdr, _)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let url = format!("{}/api/spaces", state.config.boiler_url.trim_end_matches('/'));
    if let Ok(resp) = state
        .client
        .post(&url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .json(&serde_json::json!({ "name": form.name, "color": form.color }))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(sp) = resp.json::<SpaceInfo>().await {
                return Redirect::to(&browse_href(&sp.root_path)).into_response();
            }
        }
    }
    Redirect::to("/").into_response()
}

async fn fetch_spaces(state: &AppState, auth_hdr: &str) -> Vec<SpaceInfo> {
    let url = format!("{}/api/spaces", state.config.boiler_url.trim_end_matches('/'));
    let Ok(resp) = state
        .client
        .get(&url)
        .header(header::AUTHORIZATION, auth_hdr)
        .send()
        .await
    else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    resp.json::<Vec<SpaceInfo>>().await.unwrap_or_default()
}

async fn fetch_favorites(state: &AppState, auth_hdr: &str) -> Vec<NodeMetadata> {
    let url = format!("{}/api/favorites", state.config.boiler_url.trim_end_matches('/'));
    let Ok(resp) = state
        .client
        .get(&url)
        .header(header::AUTHORIZATION, auth_hdr)
        .send()
        .await
    else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    resp.json::<Vec<NodeMetadata>>().await.unwrap_or_default()
}

async fn fetch_favorite_ids(state: &AppState, auth_hdr: &str) -> std::collections::HashSet<String> {
    fetch_favorites(state, auth_hdr)
        .await
        .into_iter()
        .map(|n| n.id)
        .collect()
}

async fn favorites_page(State(state): State<AppState>, headers_map: HeaderMap) -> Response {
    let Some((auth_hdr, me)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let spaces = fetch_spaces(&state, &auth_hdr).await;
    let fav_nodes = fetch_favorites(&state, &auth_hdr).await;
    let fav_ids: std::collections::HashSet<String> =
        fav_nodes.iter().map(|n| n.id.clone()).collect();
    let entries: Vec<DavEntry> = fav_nodes
        .into_iter()
        .map(|n| DavEntry {
            id: n.id,
            path: n.path,
            name: n.name,
            is_dir: n.kind == NodeKind::Directory,
            size: n.size,
            content_type: n.content_type,
            etag: n.etag,
            mtime: n.updated_at,
        })
        .collect();
    Html(ui::render_favorites_html(&me, &spaces, &entries, &fav_ids)).into_response()
}

async fn action_favorite(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Form(form): Form<FavoriteForm>,
) -> Response {
    let Some((auth_hdr, _)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let url = format!(
        "{}/api/favorites/{}",
        state.config.boiler_url.trim_end_matches('/'),
        urlencoding::encode(&form.node_id)
    );
    let req = if form.action == "remove" {
        state.client.delete(&url)
    } else {
        state.client.post(&url)
    };
    let _ = req.header(header::AUTHORIZATION, &auth_hdr).send().await;
    let back = if form.back == "/favorites" {
        "/favorites".to_string()
    } else {
        browse_href(&form.back)
    };
    Redirect::to(&back).into_response()
}

async fn action_rename(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Form(form): Form<RenameForm>,
) -> Response {
    let Some((auth_hdr, _)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let src = normalize_rel(&form.src_path);
    let clean_name = form.new_name.trim().trim_matches('/');
    let back = normalize_rel(&form.back);
    if src != "/" && !clean_name.is_empty() && !clean_name.contains('/') {
        let parent = match src.rfind('/') {
            Some(0) | None => "",
            Some(idx) => &src[..idx],
        };
        let dst = format!("{parent}/{clean_name}");
        if dst != src {
            let base = state.config.boiler_url.trim_end_matches('/');
            let url = format!("{base}/dav{}", dav_path::encode_path(&src));
            let dest_url = format!("{base}/dav{}", dav_path::encode_path(&dst));
            let method = Method::from_bytes(b"MOVE").unwrap();
            let _ = state
                .client
                .request(method, &url)
                .header(header::AUTHORIZATION, &auth_hdr)
                .header("destination", dest_url)
                .header("overwrite", "T")
                .send()
                .await;
        }
    }
    Redirect::to(&browse_href(&back)).into_response()
}

async fn action_bulk(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Form(form): Form<BulkForm>,
) -> Response {
    let Some((auth_hdr, _)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let base = state.config.boiler_url.trim_end_matches('/');
    let paths: Vec<String> = form
        .paths
        .lines()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(normalize_rel)
        .filter(|p| p != "/")
        .collect();
    let ids: Vec<&str> = form
        .ids
        .lines()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();

    match form.action.as_str() {
        "delete" => {
            for p in paths {
                let url = format!("{base}/dav{}", dav_path::encode_path(&p));
                let _ = state
                    .client
                    .delete(&url)
                    .header(header::AUTHORIZATION, &auth_hdr)
                    .send()
                    .await;
            }
        }
        "favorite" => {
            for id in ids {
                let url = format!("{base}/api/favorites/{}", urlencoding::encode(id));
                let _ = state
                    .client
                    .post(&url)
                    .header(header::AUTHORIZATION, &auth_hdr)
                    .send()
                    .await;
            }
        }
        "move" | "copy" => {
            let dst_dir = normalize_rel(&form.dst_dir);
            let method_bytes: &[u8] = if form.action == "copy" { b"COPY" } else { b"MOVE" };
            let method = Method::from_bytes(method_bytes).unwrap();
            for src in paths {
                let fname = src.rsplit('/').next().unwrap_or("");
                if fname.is_empty() {
                    continue;
                }
                let dst = if dst_dir == "/" {
                    format!("/{fname}")
                } else {
                    format!("{dst_dir}/{fname}")
                };
                if dst != src {
                    let url = format!("{base}/dav{}", dav_path::encode_path(&src));
                    let dest_url = format!("{base}/dav{}", dav_path::encode_path(&dst));
                    let _ = state
                        .client
                        .request(method.clone(), &url)
                        .header(header::AUTHORIZATION, &auth_hdr)
                        .header("destination", dest_url)
                        .header("overwrite", "T")
                        .send()
                        .await;
                }
            }
        }
        _ => {}
    }

    let back = if form.back == "/favorites" {
        "/favorites".to_string()
    } else {
        browse_href(&form.back)
    };
    Redirect::to(&back).into_response()
}

async fn shared_page(State(state): State<AppState>, headers_map: HeaderMap) -> Response {
    let Some((auth_hdr, me)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let spaces = fetch_spaces(&state, &auth_hdr).await;
    let url = format!("{}/api/shares", state.config.boiler_url.trim_end_matches('/'));
    let items: Vec<SharedItem> = match state
        .client
        .get(&url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r.json().await.unwrap_or_default(),
        _ => Vec::new(),
    };
    let targets_url = format!("{}/api/share-targets", state.config.boiler_url.trim_end_matches('/'));
    let targets: ShareTargets = match state
        .client
        .get(&targets_url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r.json().await.unwrap_or(ShareTargets {
            users: Vec::new(),
            groups: Vec::new(),
        }),
        _ => ShareTargets {
            users: Vec::new(),
            groups: Vec::new(),
        },
    };
    Html(ui::render_shared_list_html(&me, &spaces, &items, &targets)).into_response()
}

async fn logout() -> Response {
    let mut res = Redirect::to("/login").into_response();
    res.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_static("mokka_auth=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax"),
    );
    res
}

async fn browse_root(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Query(q): Query<BrowseQuery>,
) -> Response {
    let Some((auth_hdr, me)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    render_browse(&state, &auth_hdr, &me, "/", &q.q).await
}

async fn browse_subpath(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(path): Path<String>,
    Query(q): Query<BrowseQuery>,
) -> Response {
    let Some((auth_hdr, me)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let rel = normalize_rel(&path);
    render_browse(&state, &auth_hdr, &me, &rel, &q.q).await
}

async fn render_browse(
    state: &AppState,
    auth_hdr: &str,
    me: &MeInfo,
    current_path: &str,
    search_q: &str,
) -> Response {
    let spaces = fetch_spaces(state, auth_hdr).await;
    let trimmed_q = search_q.trim();
    if !trimmed_q.is_empty() {
        let mut hits = fetch_search(state, trimmed_q)
            .await
            .unwrap_or_else(|_| SearchResponse {
                query: trimmed_q.to_string(),
                total: 0,
                hits: Vec::new(),
            });
        filter_search_hits(state, auth_hdr, &mut hits).await;
        return Html(ui::render_search_html(me, &spaces, trimmed_q, &hits)).into_response();
    }

    let entries = match fetch_propfind(state, auth_hdr, current_path).await {
        Ok(list) => list,
        Err(msg) => {
            return (
                StatusCode::BAD_GATEWAY,
                Html(format!("<h1>Boiler Error</h1><p>{}</p>", html_escape(&msg))),
            )
                .into_response();
        }
    };

    Html(ui::render_directory_html(
        me,
        &spaces,
        current_path,
        &entries,
        &fetch_favorite_ids(state, auth_hdr).await,
    ))
    .into_response()
}

async fn shares_page(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(node_id): Path<String>,
    Query(q): Query<PathQuery>,
) -> Response {
    let Some((auth_hdr, me)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let shares_url = format!(
        "{}/api/shares/{}",
        state.config.boiler_url.trim_end_matches('/'),
        urlencoding::encode(&node_id)
    );
    let targets_url = format!(
        "{}/api/share-targets",
        state.config.boiler_url.trim_end_matches('/')
    );
    let shares: Vec<ShareEntry> = match state
        .client
        .get(&shares_url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r.json().await.unwrap_or_default(),
        _ => Vec::new(),
    };
    let targets: ShareTargets = match state
        .client
        .get(&targets_url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r.json().await.unwrap_or(ShareTargets {
            users: Vec::new(),
            groups: Vec::new(),
        }),
        _ => ShareTargets {
            users: Vec::new(),
            groups: Vec::new(),
        },
    };
    let spaces = fetch_spaces(&state, &auth_hdr).await;
    Html(ui::render_shares_html(&me, &spaces, &node_id, &q.path, &shares, &targets)).into_response()
}

async fn action_share(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Form(form): Form<ShareForm>,
) -> Response {
    let Some((auth_hdr, _)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let url = format!(
        "{}/api/shares/{}",
        state.config.boiler_url.trim_end_matches('/'),
        urlencoding::encode(&form.node_id)
    );
    let _ = state
        .client
        .post(&url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .json(&serde_json::json!({
            "target_kind": form.target_kind,
            "target_id": form.target_id,
            "permission": form.permission
        }))
        .send()
        .await;
    Redirect::to(&format!(
        "/shares/{}?path={}",
        urlencoding::encode(&form.node_id),
        urlencoding::encode(&form.path)
    ))
    .into_response()
}

async fn action_unshare(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Form(form): Form<UnshareForm>,
) -> Response {
    let Some((auth_hdr, _)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let url = format!(
        "{}/api/shares/{}/{}",
        state.config.boiler_url.trim_end_matches('/'),
        urlencoding::encode(&form.node_id),
        urlencoding::encode(&form.share_id)
    );
    let _ = state
        .client
        .delete(&url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await;
    Redirect::to(&format!(
        "/shares/{}?path={}",
        urlencoding::encode(&form.node_id),
        urlencoding::encode(&form.path)
    ))
    .into_response()
}

async fn collabora_edit_page(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(node_id): Path<String>,
    Query(q): Query<PathQuery>,
) -> Response {
    let Some((auth_hdr, me)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let url = format!(
        "{}/api/wopi/session/{}?origin={}",
        state.config.boiler_url.trim_end_matches('/'),
        urlencoding::encode(&node_id),
        urlencoding::encode(&request_origin(&headers_map))
    );
    let resp = match state
        .client
        .post(&url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            return (
                StatusCode::from_u16(r.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY),
                "WOPI session failed",
            )
                .into_response();
        }
        Err(_) => return (StatusCode::BAD_GATEWAY, "boiler unreachable").into_response(),
    };
    let Ok(sess) = resp.json::<WopiSessionResponse>().await else {
        return (StatusCode::BAD_GATEWAY, "invalid wopi session").into_response();
    };
    Html(ui::render_collabora_html(&me, &q.path, &sess)).into_response()
}

/// Origin (`scheme://host`) of this page as the browser sees it. Collabora
/// only sends postMessage events (e.g. its close button) to this origin.
fn request_origin(headers_map: &HeaderMap) -> String {
    let host = headers_map
        .get("x-forwarded-host")
        .or_else(|| headers_map.get(header::HOST))
        .and_then(|v| v.to_str().ok())
        .map(|h| h.split(',').next().unwrap_or("").trim().to_string())
        .unwrap_or_default();
    let proto = headers_map
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .map(|p| p.split(',').next().unwrap_or("").trim().to_ascii_lowercase())
        .filter(|p| p == "https" || p == "http")
        .unwrap_or_else(|| "http".to_string());
    format!("{proto}://{host}")
}

async fn preview_page(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(node_id): Path<String>,
    Query(q): Query<PathQuery>,
) -> Response {
    let Some((auth_hdr, me)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let rel = normalize_rel(&q.path);
    let url = format!("{}/dav{}", state.config.boiler_url.trim_end_matches('/'), dav_path::encode_path(&rel));
    let propfind = Method::from_bytes(b"PROPFIND").unwrap();
    let entry = match state
        .client
        .request(propfind, &url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .header("depth", "0")
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => {
            let xml = r.text().await.unwrap_or_default();
            parse_propfind_xml(&xml, "")
                .into_iter()
                .next()
                .unwrap_or(DavEntry {
                    id: node_id.clone(),
                    path: rel.clone(),
                    name: rel.rsplit('/').next().unwrap_or(&rel).to_string(),
                    is_dir: false,
                    size: 0,
                    content_type: "application/octet-stream".to_string(),
                    etag: String::new(),
                    mtime: 0,
                })
        }
        _ => DavEntry {
            id: node_id.clone(),
            path: rel.clone(),
            name: rel.rsplit('/').next().unwrap_or(&rel).to_string(),
            is_dir: false,
            size: 0,
            content_type: "application/octet-stream".to_string(),
            etag: String::new(),
            mtime: 0,
        },
    };
    let spaces = fetch_spaces(&state, &auth_hdr).await;
    Html(ui::render_preview_html(&me, &spaces, &entry)).into_response()
}

async fn text_edit_page(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(node_id): Path<String>,
    Query(q): Query<PathQuery>,
) -> Response {
    let Some((auth_hdr, me)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let rel = normalize_rel(&q.path);
    let url = format!("{}/dav{}", state.config.boiler_url.trim_end_matches('/'), dav_path::encode_path(&rel));
    let propfind = Method::from_bytes(b"PROPFIND").unwrap();
    let entry = match state
        .client
        .request(propfind, &url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .header("depth", "0")
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => {
            let xml = r.text().await.unwrap_or_default();
            parse_propfind_xml(&xml, "")
                .into_iter()
                .next()
                .unwrap_or(DavEntry {
                    id: node_id.clone(),
                    path: rel.clone(),
                    name: rel.rsplit('/').next().unwrap_or(&rel).to_string(),
                    is_dir: false,
                    size: 0,
                    content_type: "text/plain".to_string(),
                    etag: String::new(),
                    mtime: 0,
                })
        }
        _ => DavEntry {
            id: node_id.clone(),
            path: rel.clone(),
            name: rel.rsplit('/').next().unwrap_or(&rel).to_string(),
            is_dir: false,
            size: 0,
            content_type: "text/plain".to_string(),
            etag: String::new(),
            mtime: 0,
        },
    };
    let content = match state
        .client
        .get(&url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r.text().await.unwrap_or_default(),
        _ => String::new(),
    };
    let spaces = fetch_spaces(&state, &auth_hdr).await;
    let is_md = ui::is_markdown_name(&entry.name);
    Html(ui::render_text_editor_html(
        &me,
        &spaces,
        &entry,
        &content,
        is_md,
        q.saved.is_some(),
    ))
    .into_response()
}

async fn action_save_text(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Form(form): Form<SaveTextForm>,
) -> Response {
    let Some((auth_hdr, _)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let rel = normalize_rel(&form.path);
    let url = format!("{}/dav{}", state.config.boiler_url.trim_end_matches('/'), dav_path::encode_path(&rel));
    let ctype = if ui::is_markdown_name(&rel) {
        "text/markdown; charset=utf-8"
    } else {
        "text/plain; charset=utf-8"
    };
    let _ = state
        .client
        .put(&url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .header(header::CONTENT_TYPE, ctype)
        .body(form.content.into_bytes())
        .send()
        .await;
    Redirect::to(&format!(
        "/text-edit/{}?path={}&saved=1",
        urlencoding::encode(&form.node_id),
        urlencoding::encode(&rel)
    ))
    .into_response()
}

async fn admin_page(State(state): State<AppState>, headers_map: HeaderMap) -> Response {
    let Some((auth_hdr, me)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    if me.role != "admin" {
        return (StatusCode::FORBIDDEN, "Admin role required").into_response();
    }
    let users_url = format!("{}/api/admin/users", state.config.boiler_url.trim_end_matches('/'));
    let groups_url = format!("{}/api/admin/groups", state.config.boiler_url.trim_end_matches('/'));

    let users: Vec<UserAccount> = match state
        .client
        .get(&users_url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r.json().await.unwrap_or_default(),
        _ => Vec::new(),
    };
    let groups: Vec<GroupInfo> = match state
        .client
        .get(&groups_url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r.json().await.unwrap_or_default(),
        _ => Vec::new(),
    };
    let spaces = fetch_spaces(&state, &auth_hdr).await;
    Html(ui::render_admin_html(&me, &spaces, &users, &groups)).into_response()
}

async fn admin_create_user(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Form(form): Form<CreateUserForm>,
) -> Response {
    let Some((auth_hdr, me)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    if me.role != "admin" {
        return (StatusCode::FORBIDDEN, "Admin role required").into_response();
    }
    let url = format!("{}/api/admin/users", state.config.boiler_url.trim_end_matches('/'));
    let _ = state
        .client
        .post(&url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .json(&serde_json::json!({
            "username": form.username,
            "password": form.password,
            "role": form.role,
            "lang": form.lang
        }))
        .send()
        .await;
    Redirect::to("/admin").into_response()
}

async fn admin_update_user(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(id): Path<String>,
    Form(form): Form<UpdateUserForm>,
) -> Response {
    let Some((auth_hdr, me)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    if me.role != "admin" {
        return (StatusCode::FORBIDDEN, "Admin role required").into_response();
    }
    let active = form.active == "true";
    let url = format!(
        "{}/api/admin/users/{}",
        state.config.boiler_url.trim_end_matches('/'),
        urlencoding::encode(&id)
    );
    let _ = state
        .client
        .patch(&url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .json(&serde_json::json!({ "role": form.role, "active": active, "lang": form.lang }))
        .send()
        .await;
    Redirect::to("/admin").into_response()
}

async fn admin_reset_password(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(id): Path<String>,
    Form(form): Form<ResetPasswordForm>,
) -> Response {
    let Some((auth_hdr, me)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    if me.role != "admin" {
        return (StatusCode::FORBIDDEN, "Admin role required").into_response();
    }
    let url = format!(
        "{}/api/admin/users/{}/password",
        state.config.boiler_url.trim_end_matches('/'),
        urlencoding::encode(&id)
    );
    let _ = state
        .client
        .post(&url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .json(&serde_json::json!({ "password": form.password }))
        .send()
        .await;
    Redirect::to("/admin").into_response()
}

async fn admin_create_group(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Form(form): Form<CreateGroupForm>,
) -> Response {
    let Some((auth_hdr, me)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    if me.role != "admin" {
        return (StatusCode::FORBIDDEN, "Admin role required").into_response();
    }
    let url = format!("{}/api/admin/groups", state.config.boiler_url.trim_end_matches('/'));
    let _ = state
        .client
        .post(&url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .json(&serde_json::json!({ "name": form.name }))
        .send()
        .await;
    Redirect::to("/admin").into_response()
}

async fn admin_add_group_member(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(group_id): Path<String>,
    Form(form): Form<GroupMemberForm>,
) -> Response {
    let Some((auth_hdr, me)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    if me.role != "admin" {
        return (StatusCode::FORBIDDEN, "Admin role required").into_response();
    }
    let url = format!(
        "{}/api/admin/groups/{}/members",
        state.config.boiler_url.trim_end_matches('/'),
        urlencoding::encode(&group_id)
    );
    let _ = state
        .client
        .post(&url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .json(&serde_json::json!({ "user_id": form.user_id }))
        .send()
        .await;
    Redirect::to("/admin").into_response()
}

async fn admin_remove_group_member(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(group_id): Path<String>,
    Form(form): Form<GroupMemberForm>,
) -> Response {
    let Some((auth_hdr, me)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    if me.role != "admin" {
        return (StatusCode::FORBIDDEN, "Admin role required").into_response();
    }
    let url = format!(
        "{}/api/admin/groups/{}/members/{}",
        state.config.boiler_url.trim_end_matches('/'),
        urlencoding::encode(&group_id),
        urlencoding::encode(&form.user_id)
    );
    let _ = state
        .client
        .delete(&url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await;
    Redirect::to("/admin").into_response()
}

async fn action_mkdir(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Form(form): Form<MkdirForm>,
) -> Response {
    let Some((auth_hdr, _)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let parent = normalize_rel(&form.parent);
    let clean_name = form.name.trim().trim_matches('/');
    if !clean_name.is_empty() && !clean_name.contains('/') {
        let target = if parent == "/" {
            format!("/{clean_name}")
        } else {
            format!("{parent}/{clean_name}")
        };
        let url = format!("{}/dav{}", state.config.boiler_url.trim_end_matches('/'), dav_path::encode_path(&target));
        let mkcol = Method::from_bytes(b"MKCOL").unwrap();
        let _ = state
            .client
            .request(mkcol, &url)
            .header(header::AUTHORIZATION, &auth_hdr)
            .send()
            .await;
    }
    Redirect::to(&browse_href(&parent)).into_response()
}

async fn action_mkfile(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Form(form): Form<MkdirForm>,
) -> Response {
    let Some((auth_hdr, _)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let parent = normalize_rel(&form.parent);
    let mut clean_name = form.name.trim().trim_matches('/').to_string();
    if let Some(ref ext) = form.ext {
        let e = ext.trim().trim_start_matches('.');
        if !e.is_empty() && !clean_name.is_empty() && !clean_name.to_lowercase().ends_with(&format!(".{e}")) {
            clean_name = format!("{clean_name}.{e}");
        }
    }
    if !clean_name.is_empty() && !clean_name.contains('/') {
        let target = if parent == "/" {
            format!("/{clean_name}")
        } else {
            format!("{parent}/{clean_name}")
        };
        let ext_part = clean_name.rsplit('.').next().unwrap_or("");
        let ctype = if ui::is_markdown_name(&clean_name) {
            "text/markdown; charset=utf-8"
        } else {
            mokkabarista_core::wopi::office_mime_type(ext_part).unwrap_or("text/plain")
        };
        let url = format!("{}/dav{}", state.config.boiler_url.trim_end_matches('/'), dav_path::encode_path(&target));
        let res = state
            .client
            .put(&url)
            .header(header::AUTHORIZATION, &auth_hdr)
            .header(header::CONTENT_TYPE, ctype)
            .body(Vec::new())
            .send()
            .await;
        // New office documents open straight in Collabora, which turns the
        // empty file into a blank document of the extension's type.
        if mokkabarista_core::wopi::is_supported_office_file(&clean_name) {
            let file_id = res.ok().filter(|r| r.status().is_success()).and_then(|r| {
                r.headers()
                    .get("oc-fileid")
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_string)
            });
            if let Some(id) = file_id {
                return Redirect::to(&format!(
                    "/edit/{}?path={}",
                    urlencoding::encode(&id),
                    urlencoding::encode(&target)
                ))
                .into_response();
            }
        }
    }
    Redirect::to(&browse_href(&parent)).into_response()
}

async fn action_upload(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    mut multipart: Multipart,
) -> Response {
    let Some((auth_hdr, _)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let mut target_dir = "/".to_string();
    let mut files: Vec<(String, String, Vec<u8>)> = Vec::new();

    while let Ok(Some(field)) = multipart.next_field().await {
        let name = field.name().unwrap_or("").to_string();
        if name == "parent" {
            if let Ok(txt) = field.text().await {
                target_dir = normalize_rel(&txt);
            }
        } else if name == "file" || name == "files" {
            let fname = field.file_name().map(|s| s.to_string()).unwrap_or_default();
            let ctype = field
                .content_type()
                .unwrap_or("application/octet-stream")
                .to_string();
            if let Ok(bytes) = field.bytes().await {
                if !fname.trim().is_empty() {
                    files.push((fname, ctype, bytes.to_vec()));
                }
            }
        }
    }

    for (fname, content_type, file_bytes) in files {
        let clean = fname.trim().trim_matches('/');
        if !clean.is_empty() {
            let target = if target_dir == "/" {
                format!("/{clean}")
            } else {
                format!("{target_dir}/{clean}")
            };
            let url = format!("{}/dav{}", state.config.boiler_url.trim_end_matches('/'), dav_path::encode_path(&target));
            let _ = state
                .client
                .put(&url)
                .header(header::AUTHORIZATION, &auth_hdr)
                .header(header::CONTENT_TYPE, content_type)
                .body(file_bytes)
                .send()
                .await;
        }
    }

    Redirect::to(&browse_href(&target_dir)).into_response()
}

async fn action_delete(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Form(form): Form<DeleteForm>,
) -> Response {
    let Some((auth_hdr, _)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let target = normalize_rel(&form.path);
    let back = normalize_rel(&form.back);
    if target != "/" {
        let url = format!("{}/dav{}", state.config.boiler_url.trim_end_matches('/'), dav_path::encode_path(&target));
        let _ = state
            .client
            .delete(&url)
            .header(header::AUTHORIZATION, &auth_hdr)
            .send()
            .await;
    }
    Redirect::to(&browse_href(&back)).into_response()
}

async fn action_transfer(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Form(form): Form<TransferForm>,
) -> Response {
    let Some((auth_hdr, _)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let src = normalize_rel(&form.src);
    let dst = normalize_rel(&form.dst);
    let back = normalize_rel(&form.back);
    if src != "/" && dst != "/" && src != dst {
        let base = state.config.boiler_url.trim_end_matches('/');
        let url = format!("{base}/dav{}", dav_path::encode_path(&src));
        let dest_url = format!("{base}/dav{}", dav_path::encode_path(&dst));
        let method_bytes: &[u8] = if form.mode == "copy" { b"COPY" } else { b"MOVE" };
        let method = Method::from_bytes(method_bytes).unwrap();
        let _ = state
            .client
            .request(method, &url)
            .header(header::AUTHORIZATION, &auth_hdr)
            .header("destination", dest_url)
            .header("overwrite", "T")
            .send()
            .await;
    }
    Redirect::to(&browse_href(&back)).into_response()
}

async fn api_download(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Query(q): Query<PathQuery>,
) -> Response {
    let auth_hdr = extract_cookie_auth(&headers_map)
        .unwrap_or_else(|| format!("Bearer {}", state.config.boiler_auth_token));
    let rel = normalize_rel(&q.path);
    let url = format!("{}/dav{}", state.config.boiler_url.trim_end_matches('/'), dav_path::encode_path(&rel));
    let Ok(resp) = state
        .client
        .get(&url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await
    else {
        return (StatusCode::BAD_GATEWAY, "boiler unreachable").into_response();
    };
    let status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    let ctype = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream")
        .to_string();
    match resp.bytes().await {
        Ok(b) => {
            let mut res = (status, b.to_vec()).into_response();
            if let Ok(hv) = HeaderValue::from_str(&ctype) {
                res.headers_mut().insert(header::CONTENT_TYPE, hv);
            }
            res
        }
        Err(_) => (StatusCode::BAD_GATEWAY, "read error").into_response(),
    }
}

async fn api_thumbnail(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(node_id): Path<String>,
    Query(q): Query<ThumbnailQuery>,
) -> Response {
    if let Some(auth_hdr) = extract_cookie_auth(&headers_map) {
        let check_url = format!(
            "{}/api/access/{}",
            state.config.boiler_url.trim_end_matches('/'),
            urlencoding::encode(&node_id)
        );
        if let Ok(resp) = state
            .client
            .get(&check_url)
            .header(header::AUTHORIZATION, auth_hdr)
            .send()
            .await
        {
            if resp.status() == StatusCode::FORBIDDEN || resp.status() == StatusCode::UNAUTHORIZED {
                return (resp.status(), "Access denied").into_response();
            }
        }
    }
    let url = format!(
        "{}/thumbnails/{}?path={}&etag={}",
        state.config.ristretto_url.trim_end_matches('/'),
        urlencoding::encode(&node_id),
        urlencoding::encode(&q.path),
        urlencoding::encode(&q.etag),
    );
    let Ok(resp) = state.client.get(&url).send().await else {
        return (StatusCode::BAD_GATEWAY, "ristretto unreachable").into_response();
    };
    let status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    let ctype = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("image/webp")
        .to_string();
    match resp.bytes().await {
        Ok(b) => {
            let mut res = (status, b.to_vec()).into_response();
            if let Ok(hv) = HeaderValue::from_str(&ctype) {
                res.headers_mut().insert(header::CONTENT_TYPE, hv);
            }
            res
        }
        Err(_) => (StatusCode::BAD_GATEWAY, "read error").into_response(),
    }
}

async fn api_search(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Query(q): Query<BrowseQuery>,
) -> Response {
    match fetch_search(&state, &q.q).await {
        Ok(mut res) => {
            if let Some(auth_hdr) = extract_cookie_auth(&headers_map) {
                filter_search_hits(&state, &auth_hdr, &mut res).await;
            }
            Json(res).into_response()
        }
        Err(msg) => (StatusCode::BAD_GATEWAY, msg).into_response(),
    }
}

async fn filter_search_hits(state: &AppState, auth_hdr: &str, res: &mut SearchResponse) {
    if res.hits.is_empty() {
        return;
    }
    let ids: Vec<String> = res.hits.iter().map(|h| h.node_id.clone()).collect();
    let url = format!(
        "{}/api/access/filter",
        state.config.boiler_url.trim_end_matches('/')
    );
    if let Ok(resp) = state
        .client
        .post(&url)
        .header(header::AUTHORIZATION, auth_hdr)
        .json(&serde_json::json!({ "node_ids": ids }))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(val) = resp.json::<serde_json::Value>().await {
                if let Some(arr) = val.get("allowed").and_then(|v| v.as_array()) {
                    let allowed: std::collections::HashSet<String> = arr
                        .iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect();
                    res.hits.retain(|h| allowed.contains(&h.node_id));
                    res.total = res.hits.len();
                }
            }
        }
    }
}

async fn require_session(state: &AppState, headers_map: &HeaderMap) -> Option<(String, MeInfo)> {
    let auth_hdr = extract_cookie_auth(headers_map)?;
    let me = fetch_me(state, &auth_hdr).await?;
    Some((auth_hdr, me))
}

fn extract_cookie_auth(headers_map: &HeaderMap) -> Option<String> {
    let cookie_str = headers_map.get(header::COOKIE)?.to_str().ok()?;
    for part in cookie_str.split(';') {
        let trimmed = part.trim();
        if let Some(val) = trimmed.strip_prefix(&format!("{AUTH_COOKIE}=")) {
            if !val.is_empty() {
                return Some(format!("Basic {val}"));
            }
        }
    }
    None
}

async fn fetch_me(state: &AppState, auth_hdr: &str) -> Option<MeInfo> {
    let url = format!("{}/api/me", state.config.boiler_url.trim_end_matches('/'));
    let resp = state
        .client
        .get(&url)
        .header(header::AUTHORIZATION, auth_hdr)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.json::<MeInfo>().await.ok()
}

async fn fetch_propfind(
    state: &AppState,
    auth_hdr: &str,
    path: &str,
) -> Result<Vec<DavEntry>, String> {
    let rel = normalize_rel(path);
    let url = format!("{}/dav{}", state.config.boiler_url.trim_end_matches('/'), dav_path::encode_path(&rel));
    let propfind = Method::from_bytes(b"PROPFIND").unwrap();
    let resp = state
        .client
        .request(propfind, &url)
        .header(header::AUTHORIZATION, auth_hdr)
        .header("depth", "1")
        .send()
        .await
        .map_err(|e| format!("request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("boiler returned {}", resp.status()));
    }
    let xml = resp.text().await.map_err(|e| format!("read failed: {e}"))?;
    Ok(parse_propfind_xml(&xml, &rel))
}

async fn fetch_search(state: &AppState, query: &str) -> Result<SearchResponse, String> {
    let url = format!(
        "{}/search?q={}",
        state.config.cupping_url.trim_end_matches('/'),
        urlencoding::encode(query)
    );
    let resp = state
        .client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("cupping request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("cupping returned {}", resp.status()));
    }
    resp.json::<SearchResponse>()
        .await
        .map_err(|e| format!("invalid search json: {e}"))
}

fn browse_href(path: &str) -> String {
    let norm = normalize_rel(path);
    if norm == "/" {
        "/".to_string()
    } else {
        format!("/browse{norm}")
    }
}
