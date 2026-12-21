pub mod config;
pub mod dav_client;
pub mod i18n;
pub mod ui;

use axum::{
    Form, Json, Router,
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, Multipart, Path, Query, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{any, get, post},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use mokkabarista_core::{
    dav_path,
    model::{
        AdminOverview, AppInfo, CreatedApiToken, GroupInfo, McpAuditEntry, NodeKind, NodeMetadata,
        ShareEntry, SpaceInfo, TokensListResponse, TrashEntry, UserAccount,
    },
    notes::{NoteDetail, NoteFoldersOverview, NoteSummary},
    tasks::{TaskItem, TaskListsOverview},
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
    #[serde(default)]
    pub apps: Vec<AppInfo>,
    #[serde(default)]
    pub mcp_enabled: bool,
    #[serde(skip)]
    pub docs_url: Option<String>,
}

impl MeInfo {
    pub fn has_app(&self, app_id: &str) -> bool {
        self.role == "admin" || app_id == "drive" || self.apps.iter().any(|a| a.id == app_id)
    }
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
    #[serde(default)]
    pub next: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct LangForm {
    pub lang: String,
}

#[derive(Debug, Deserialize)]
pub struct BrowseQuery {
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub similar: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PathQuery {
    pub path: String,
    #[serde(default)]
    pub saved: Option<String>,
    /// `1`: send as attachment (download) instead of inline.
    #[serde(default)]
    pub dl: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PathsJson {
    #[serde(default)]
    pub paths: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct IdsJson {
    #[serde(default)]
    pub ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct TransferJson {
    pub paths: Vec<String>,
    pub dst_dir: String,
    #[serde(default)]
    pub mode: String,
}

#[derive(Debug, Deserialize)]
pub struct ZipForm {
    pub paths: String,
}

#[derive(Debug, Deserialize)]
pub struct TrashItemForm {
    #[serde(default)]
    pub id: String,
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
    #[serde(default)]
    pub next: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AdminAppForm {
    pub name: String,
    pub url: String,
    #[serde(default = "default_app_icon")]
    pub icon: String,
    #[serde(default = "default_sort_order")]
    pub sort_order: i32,
}

#[derive(Debug, Deserialize)]
pub struct GroupAppToggleForm {
    pub enabled: String,
}

fn default_app_icon() -> String {
    "globe".to_string()
}

fn default_sort_order() -> i32 {
    100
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
    #[serde(default)]
    pub confirm_password: Option<String>,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub email: String,
    #[serde(default = "default_user_role")]
    pub role: String,
    #[serde(default = "default_lang")]
    pub lang: String,
}

fn default_user_role() -> String {
    "user".to_string()
}

/// Every field is optional: locked fields are not sent by the edit dialog.
#[derive(Debug, Deserialize)]
pub struct UpdateUserForm {
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub active: Option<String>,
    #[serde(default)]
    pub lang: Option<String>,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UserActiveForm {
    pub active: String,
}

#[derive(Debug, Deserialize)]
pub struct ResetPasswordForm {
    pub password: String,
    #[serde(default)]
    pub confirm_password: Option<String>,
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
    #[serde(default)]
    pub matched_in: Vec<String>,
    #[serde(default)]
    pub snippet: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SearchIndexStatus {
    pub indexed: u64,
    pub queued: u64,
    pub failed: u64,
    #[serde(default)]
    pub extractors: SearchExtractorsStatus,
    #[serde(default)]
    pub visual_indexed: u64,
    #[serde(default)]
    pub visual_model: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SearchExtractorsStatus {
    pub text: bool,
    pub ocr: bool,
    pub pdf: bool,
    pub office: bool,
    #[serde(default)]
    pub visual: bool,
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
        .route("/apps/{app_id}/manifest.webmanifest", get(app_manifest))
        .route("/apps/{app_id}/apple-touch-icon.png", get(app_apple_touch_icon))
        .route("/apps/{app_id}/icon-192.png", get(app_icon_192))
        .route("/apps/{app_id}/icon-512.png", get(app_icon_512))
        .route("/apps/{app_id}/favicon.svg", get(app_favicon_svg))
        .route("/apps/{app_id}/favicon.ico", get(app_favicon_ico))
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
        .route("/settings/tokens", post(settings_create_token))
        .route("/settings/tokens/{token_id}/delete", post(settings_delete_token))
        .route("/api/avatar/{user_id}", get(api_avatar))
        .route("/admin", get(admin_page))
        .route("/admin/users", post(admin_create_user))
        .route("/admin/users/{id}/update", post(admin_update_user))
        .route("/admin/users/{id}/password", post(admin_reset_password))
        .route("/admin/users/{id}/active", post(admin_set_user_active))
        .route("/admin/users/{id}/delete", post(admin_delete_user))
        .route("/admin/groups", post(admin_create_group))
        .route("/admin/groups/{id}/rename", post(admin_rename_group))
        .route("/admin/groups/{id}/delete", post(admin_delete_group))
        .route("/admin/groups/{id}/members", post(admin_add_group_member))
        .route(
            "/admin/groups/{id}/members/remove",
            post(admin_remove_group_member),
        )
        .route(
            "/admin/groups/{group_id}/apps/{app_id}",
            post(admin_toggle_group_app),
        )
        .route("/admin/apps", post(admin_create_app))
        .route("/admin/apps/{app_id}/edit", post(admin_edit_app))
        .route("/admin/apps/{app_id}/delete", post(admin_delete_app))
        .route("/admin/health/retry-index", post(admin_health_retry_index))
        .route(
            "/admin/health/cleanup-uploads",
            post(admin_health_cleanup_uploads),
        )
        .route("/admin/health/rebuild-index", post(admin_health_rebuild_index))
        .route(
            "/admin/health/rebuild-visual",
            post(admin_health_rebuild_visual),
        )
        .route("/search", get(search_page))
        .route("/actions/mkdir", post(action_mkdir))
        .route("/actions/mkfile", post(action_mkfile))
        .route("/actions/upload", post(action_upload))
        .route("/actions/delete", post(action_delete))
        .route("/actions/transfer", post(action_transfer))
        .route("/actions/spaces", post(action_create_space))
        .route("/trash", get(trash_page))
        .route("/actions/trash/restore", post(action_trash_restore))
        .route("/actions/trash/purge", post(action_trash_purge))
        .route("/actions/trash/empty", post(action_trash_empty))
        .route("/tus", any(tus_root))
        .route("/tus/{id}", any(tus_item))
        .route("/api/fs/trash", post(api_fs_trash))
        .route("/api/fs/restore", post(api_fs_restore))
        .route("/api/fs/transfer", post(api_fs_transfer))
        .route("/api/fs/mkdirs", post(api_fs_mkdirs))
        .route("/api/children", get(api_children))
        .route("/api/share-targets", get(api_share_targets))
        .route("/tasks", get(tasks_page))
        .route("/tasks/list/{list_id}", get(tasks_list_page))
        .route("/api/tasks", any(api_tasks_root))
        .route("/api/tasks/{*rest}", any(api_tasks_proxy))
        .route("/notes", get(notes_page))
        .route("/notes/folder/{folder_id}", get(notes_folder_page))
        .route("/notes/{note_id}", get(notes_detail_page))
        .route("/api/notes", any(api_notes_root))
        .route("/api/notes/{*rest}", any(api_notes_proxy))
        .route("/api/zip", post(api_zip))
        .route("/api/usage", get(api_usage))
        .route("/api/image-meta", get(api_image_meta))
        .route("/api/photos", get(api_photos))
        .route("/api/photos/timeline", get(api_photos_timeline))
        .route("/api/download", get(api_download))
        .route("/api/thumbnails/{node_id}", get(api_thumbnail))
        .route("/api/search", get(api_search))
        .layer(DefaultBodyLimit::max(100 * 1024 * 1024))
        .layer(axum::middleware::from_fn(security_headers))
        .with_state(state)
}

async fn security_headers(
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.entry(header::X_CONTENT_TYPE_OPTIONS)
        .or_insert_with(|| HeaderValue::from_static("nosniff"));
    h.entry(header::REFERRER_POLICY)
        .or_insert_with(|| HeaderValue::from_static("same-origin"));
    h.entry(header::X_FRAME_OPTIONS)
        .or_insert_with(|| HeaderValue::from_static("SAMEORIGIN"));
    res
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
    let next = sanitize_next(q.next.as_deref());
    Html(ui::render_login_html(lang, false, &next))
}

fn is_https_request(state: &AppState, headers: &HeaderMap) -> bool {
    let forwarded_https = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').next().map(str::trim).unwrap_or("").eq_ignore_ascii_case("https"));
    forwarded_https || state.config.public_boiler_url.starts_with("https://")
}

fn build_auth_cookie(val: &str, max_age: u64, secure: bool) -> String {
    let sec = if secure { "; Secure" } else { "" };
    format!("{AUTH_COOKIE}={val}; Path=/; Max-Age={max_age}; HttpOnly; SameSite=Lax{sec}")
}

#[derive(Debug, Deserialize)]
struct BoilerLoginResponse {
    token: String,
}

type Peer = Option<axum::Extension<axum::extract::ConnectInfo<std::net::SocketAddr>>>;

/// The browser's address for boiler's login rate limit. Headers set by the
/// client are only believed with `TRUST_PROXY_HEADERS` (crema behind a
/// reverse proxy): then the right-most `X-Forwarded-For` entry, the one the
/// proxy appended, counts.
fn client_ip(state: &AppState, headers: &HeaderMap, peer: &Peer) -> Option<String> {
    if state.config.trust_proxy_headers {
        let forwarded = headers
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit(',').map(str::trim).find_map(|s| s.parse::<std::net::IpAddr>().ok()))
            .or_else(|| {
                headers
                    .get("x-real-ip")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.trim().parse().ok())
            });
        if let Some(ip) = forwarded {
            return Some(ip.to_string());
        }
    }
    peer.as_ref().map(|p| p.0.0.ip().to_string())
}

async fn create_boiler_session(
    state: &AppState,
    client_ip: Option<String>,
    username: &str,
    password: &str,
) -> Result<String, StatusCode> {
    let url = format!("{}/api/auth/login", state.config.boiler_url.trim_end_matches('/'));
    let mut req = state.client.post(&url).json(&serde_json::json!({
        "username": username.trim(),
        "password": password,
    }));
    // boiler only believes the address together with the service token.
    if let Some(ip) = client_ip {
        req = req
            .header("x-mokka-client-ip", ip)
            .header("x-mokka-proxy-token", &state.config.boiler_auth_token);
    }
    match req.send().await {
        Ok(r) if r.status().is_success() => {
            if let Ok(body) = r.json::<BoilerLoginResponse>().await {
                return Ok(body.token);
            }
            Err(StatusCode::UNAUTHORIZED)
        }
        Ok(r) if r.status() == StatusCode::TOO_MANY_REQUESTS => Err(StatusCode::TOO_MANY_REQUESTS),
        Ok(r) if matches!(r.status(), StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED) => {
            let creds = STANDARD.encode(format!("{}:{}", username.trim(), password));
            let auth_header = format!("Basic {creds}");
            if fetch_me(state, &auth_header).await.is_some() {
                Ok(creds)
            } else {
                Err(StatusCode::UNAUTHORIZED)
            }
        }
        _ => Err(StatusCode::UNAUTHORIZED),
    }
}

async fn login_submit(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    peer: Peer,
    Form(form): Form<LoginForm>,
) -> Response {
    let next = sanitize_next(form.next.as_deref());
    let ip = client_ip(&state, &headers_map, &peer);
    match create_boiler_session(&state, ip, &form.username, &form.password).await {
        Ok(token) => {
            let mut res = Redirect::to(&next).into_response();
            let secure = is_https_request(&state, &headers_map);
            let cookie = build_auth_cookie(&token, 30 * 86_400, secure);
            if let Ok(hv) = HeaderValue::from_str(&cookie) {
                res.headers_mut().insert(header::SET_COOKIE, hv);
            }
            res
        }
        Err(status) => {
            let lang = detect_login_lang(None, &headers_map);
            (status, Html(ui::render_login_html(lang, true, &next))).into_response()
        }
    }
}

fn sanitize_next(raw: Option<&str>) -> String {
    let Some(s) = raw.map(str::trim) else {
        return "/".to_string();
    };
    if s.starts_with('/') && !s.starts_with("//") && !s.chars().any(|c| c.is_control()) {
        s.to_string()
    } else {
        "/".to_string()
    }
}

const TASKS_FAVICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" rx="14" fill="#0B2545"/><path d="M18 33l10 10 18-20" fill="none" stroke="#3EE6B0" stroke-width="6" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const NOTES_FAVICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" rx="14" fill="#0B2545"/><rect x="17" y="14" width="30" height="36" rx="4" fill="none" stroke="#3EE6B0" stroke-width="4"/><line x1="23" y1="24" x2="41" y2="24" stroke="#3EE6B0" stroke-width="3.5" stroke-linecap="round"/><line x1="23" y1="33" x2="41" y2="33" stroke="#3EE6B0" stroke-width="3.5" stroke-linecap="round"/><line x1="23" y1="42" x2="34" y2="42" stroke="#3EE6B0" stroke-width="3.5" stroke-linecap="round"/></svg>"##;

async fn app_manifest(
    Path(app_id): Path<String>,
    headers_map: HeaderMap,
) -> Response {
    let lang = detect_login_lang(None, &headers_map);
    let (app_name, start_url) = match app_id.as_str() {
        "drive" => (
            match lang {
                i18n::Lang::De => "Dateien",
                i18n::Lang::En => "Files",
            },
            "/",
        ),
        "tasks" => (
            match lang {
                i18n::Lang::De => "Aufgaben",
                i18n::Lang::En => "Tasks",
            },
            "/tasks",
        ),
        "notes" => (
            match lang {
                i18n::Lang::De => "Notizen",
                i18n::Lang::En => "Notes",
            },
            "/notes",
        ),
        _ => return (StatusCode::NOT_FOUND, "Unknown app").into_response(),
    };
    let manifest = serde_json::json!({
        "id": format!("/apps/{app_id}"),
        "name": app_name,
        "short_name": app_name,
        "start_url": start_url,
        "scope": "/",
        "display": "standalone",
        "background_color": "#F5F7FA",
        "theme_color": "#0B2545",
        "icons": [
            { "src": format!("/apps/{app_id}/icon-192.png"), "sizes": "192x192", "type": "image/png", "purpose": "any maskable" },
            { "src": format!("/apps/{app_id}/icon-512.png"), "sizes": "512x512", "type": "image/png", "purpose": "any maskable" },
            { "src": format!("/apps/{app_id}/favicon.svg"), "sizes": "any", "type": "image/svg+xml" }
        ]
    });
    let mut res = (StatusCode::OK, manifest.to_string()).into_response();
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/manifest+json; charset=utf-8"),
    );
    res.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=86400"),
    );
    res
}

async fn app_apple_touch_icon(Path(app_id): Path<String>) -> Response {
    if !matches!(app_id.as_str(), "drive" | "tasks" | "notes") {
        return (StatusCode::NOT_FOUND, "Unknown app").into_response();
    }
    apple_touch_icon().await.into_response()
}

async fn app_icon_192(Path(app_id): Path<String>) -> Response {
    if !matches!(app_id.as_str(), "drive" | "tasks" | "notes") {
        return (StatusCode::NOT_FOUND, "Unknown app").into_response();
    }
    icon_192().await.into_response()
}

async fn app_icon_512(Path(app_id): Path<String>) -> Response {
    if !matches!(app_id.as_str(), "drive" | "tasks" | "notes") {
        return (StatusCode::NOT_FOUND, "Unknown app").into_response();
    }
    icon_512().await.into_response()
}

async fn app_favicon_svg(Path(app_id): Path<String>) -> Response {
    match app_id.as_str() {
        "drive" => favicon_svg().await.into_response(),
        "tasks" => {
            let mut res = (StatusCode::OK, TASKS_FAVICON_SVG).into_response();
            res.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("image/svg+xml; charset=utf-8"),
            );
            res
        }
        "notes" => {
            let mut res = (StatusCode::OK, NOTES_FAVICON_SVG).into_response();
            res.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("image/svg+xml; charset=utf-8"),
            );
            res
        }
        _ => (StatusCode::NOT_FOUND, "Unknown app").into_response(),
    }
}

async fn app_favicon_ico(Path(app_id): Path<String>) -> Response {
    if !matches!(app_id.as_str(), "drive" | "tasks" | "notes") {
        return (StatusCode::NOT_FOUND, "Unknown app").into_response();
    }
    favicon_ico().await.into_response()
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
    peer: Peer,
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
            let new_val = match create_boiler_session(&state, client_ip(&state, &headers_map, &peer), &me.username, &form.new_password).await {
                Ok(tok) => tok,
                Err(_) => STANDARD.encode(format!("{}:{}", me.username, form.new_password)),
            };
            let secure = is_https_request(&state, &headers_map);
            let cookie = build_auth_cookie(&new_val, 30 * 86_400, secure);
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
    render_settings_view(&state, &auth_hdr, &me, None).await
}

async fn render_settings_view(
    state: &AppState,
    auth_hdr: &str,
    me: &MeInfo,
    created_token: Option<&CreatedApiToken>,
) -> Response {
    let spaces = fetch_spaces(state, auth_hdr).await;
    let base = boiler_base(state);
    let (tokens_resp, audit) = if me.mcp_enabled {
        let tr: TokensListResponse = match state
            .client
            .get(format!("{base}/api/tokens"))
            .header(header::AUTHORIZATION, auth_hdr)
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => r.json().await.unwrap_or_default(),
            _ => TokensListResponse::default(),
        };
        let au: Vec<McpAuditEntry> = match state
            .client
            .get(format!("{base}/api/mcp/audit?limit=30"))
            .header(header::AUTHORIZATION, auth_hdr)
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => r.json().await.unwrap_or_default(),
            _ => Vec::new(),
        };
        (tr, au)
    } else {
        (TokensListResponse::default(), Vec::new())
    };
    Html(ui::render_settings_html(
        me,
        &spaces,
        &state.config.public_boiler_url,
        &tokens_resp,
        created_token,
        &audit,
    ))
    .into_response()
}

async fn settings_create_token(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    body: String,
) -> Response {
    let Some((auth_hdr, me)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    if !me.mcp_enabled {
        return (StatusCode::FORBIDDEN, "MCP disabled").into_response();
    }
    let mut name = String::new();
    let mut expires_in_days: Option<u64> = None;
    let mut scopes: Vec<String> = Vec::new();
    for pair in body.split('&') {
        if let Some((rk, rv)) = pair.split_once('=') {
            let rk_s = rk.replace('+', " ");
            let rv_s = rv.replace('+', " ");
            let k = urlencoding::decode(&rk_s).unwrap_or_default().into_owned();
            let v = urlencoding::decode(&rv_s).unwrap_or_default().into_owned();
            match k.as_str() {
                "name" => name = v,
                "expires_in_days" => {
                    if let Ok(d) = v.parse::<u64>() {
                        if d > 0 {
                            expires_in_days = Some(d);
                        }
                    }
                }
                "scope" => scopes.push(v),
                _ => {}
            }
        }
    }
    let base = boiler_base(&state);
    let resp = state
        .client
        .post(format!("{base}/api/tokens"))
        .header(header::AUTHORIZATION, &auth_hdr)
        .json(&serde_json::json!({
            "name": name,
            "scopes": scopes,
            "expires_in_days": expires_in_days,
        }))
        .send()
        .await;
    let created = match resp {
        Ok(r) if r.status().is_success() => r.json::<CreatedApiToken>().await.ok(),
        _ => None,
    };
    render_settings_view(&state, &auth_hdr, &me, created.as_ref()).await
}

async fn settings_delete_token(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(token_id): Path<String>,
) -> Response {
    let Some((auth_hdr, _)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let base = boiler_base(&state);
    let _ = state
        .client
        .delete(format!("{base}/api/tokens/{}", urlencoding::encode(&token_id)))
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await;
    Redirect::to("/settings#tokens").into_response()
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
                .header("overwrite", "F")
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
            let _ = boiler_trash(&state, &auth_hdr, &paths).await;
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
                        .header("overwrite", "F")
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

async fn logout(State(state): State<AppState>, headers_map: HeaderMap) -> Response {
    if let Some(auth_hdr) = extract_cookie_auth(&headers_map) {
        if auth_hdr.starts_with("Bearer ") {
            let url = format!("{}/api/auth/logout", state.config.boiler_url.trim_end_matches('/'));
            let _ = state
                .client
                .post(&url)
                .header(header::AUTHORIZATION, &auth_hdr)
                .send()
                .await;
        }
    }
    let mut res = Redirect::to("/login").into_response();
    let secure = is_https_request(&state, &headers_map);
    let cookie = build_auth_cookie("", 0, secure);
    if let Ok(hv) = HeaderValue::from_str(&cookie) {
        res.headers_mut().insert(header::SET_COOKIE, hv);
    }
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
    render_browse(&state, &auth_hdr, &me, "/", &q.q, q.scope.as_deref()).await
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
    if let Some(sim_id) = q.similar.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        return render_similar_page(&state, &auth_hdr, &me, sim_id).await;
    }
    render_browse(&state, &auth_hdr, &me, &rel, &q.q, q.scope.as_deref()).await
}

async fn search_page(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Query(q): Query<BrowseQuery>,
) -> Response {
    let Some((auth_hdr, me)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    if let Some(sim_id) = q.similar.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        return render_similar_page(&state, &auth_hdr, &me, sim_id).await;
    }
    render_browse(&state, &auth_hdr, &me, "/", &q.q, q.scope.as_deref()).await
}

async fn render_similar_page(
    state: &AppState,
    auth_hdr: &str,
    me: &MeInfo,
    node_id: &str,
) -> Response {
    let spaces = fetch_spaces(state, auth_hdr).await;
    let mut hits = fetch_similar(state, node_id)
        .await
        .unwrap_or_else(|_| SearchResponse {
            query: node_id.to_string(),
            total: 0,
            hits: Vec::new(),
        });
    filter_search_hits(state, auth_hdr, &mut hits).await;
    let visual_enabled = fetch_search_status(state)
        .await
        .is_some_and(|s| s.extractors.visual);
    let label = if me.lang == "de" {
        "Ähnliche Fotos"
    } else {
        "Similar photos"
    };
    Html(ui::render_search_html(
        me,
        &spaces,
        label,
        "visual",
        &hits,
        visual_enabled,
        true,
    ))
    .into_response()
}

async fn render_browse(
    state: &AppState,
    auth_hdr: &str,
    me: &MeInfo,
    current_path: &str,
    search_q: &str,
    search_scope: Option<&str>,
) -> Response {
    let spaces = fetch_spaces(state, auth_hdr).await;
    let trimmed_q = search_q.trim();
    if !trimmed_q.is_empty() {
        let scope = search_scope.unwrap_or("all");
        let mut hits = fetch_search(state, trimmed_q, scope)
            .await
            .unwrap_or_else(|_| SearchResponse {
                query: trimmed_q.to_string(),
                total: 0,
                hits: Vec::new(),
            });
        filter_search_hits(state, auth_hdr, &mut hits).await;
        let visual_enabled = fetch_search_status(state)
            .await
            .is_some_and(|s| s.extractors.visual);
        return Html(ui::render_search_html(
            me,
            &spaces,
            trimmed_q,
            scope,
            &hits,
            visual_enabled,
            false,
        ))
        .into_response();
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

    let visual_enabled = fetch_search_status(state)
        .await
        .is_some_and(|s| s.extractors.visual);
    Html(ui::render_directory_html(
        me,
        &spaces,
        current_path,
        &entries,
        &fetch_favorite_ids(state, auth_hdr).await,
        visual_enabled,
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

#[derive(Debug, Deserialize, Default)]
pub struct AdminQuery {
    #[serde(default)]
    pub tab: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
}

/// Session check for admin actions: returns boiler's Authorization header.
async fn require_admin_session(state: &AppState, headers_map: &HeaderMap) -> Result<String, Response> {
    let Some((auth_hdr, me)) = require_session(state, headers_map).await else {
        return Err(Redirect::to("/login").into_response());
    };
    if me.role != "admin" {
        return Err((StatusCode::FORBIDDEN, "Admin role required").into_response());
    }
    Ok(auth_hdr)
}

/// Calls a boiler admin endpoint; returns status code and body text.
async fn boiler_admin_call(
    state: &AppState,
    auth_hdr: &str,
    method: reqwest::Method,
    path: &str,
    body: Option<serde_json::Value>,
) -> Option<(u16, String)> {
    let url = format!("{}{path}", state.config.boiler_url.trim_end_matches('/'));
    let mut req = state.client.request(method, &url).header(header::AUTHORIZATION, auth_hdr);
    if let Some(b) = body {
        req = req.json(&b);
    }
    let resp = req.send().await.ok()?;
    let code = resp.status().as_u16();
    Some((code, resp.text().await.unwrap_or_default()))
}

fn admin_redirect(tab: &str, status: &str) -> Response {
    Redirect::to(&format!("/admin?tab={tab}&status={status}")).into_response()
}

/// Maps a boiler answer to a `?status=` key on the admin page.
fn admin_outcome(res: Option<(u16, String)>, tab: &str, ok: &str, conflict: &str) -> Response {
    let status = match &res {
        Some((c, _)) if (200..300).contains(c) => ok,
        Some((409, body)) if body == "cannot_lock_out_self" => "self_lockout",
        Some((409, body)) if body == "last_admin" => "last_admin",
        Some((409, _)) => conflict,
        Some((400, _)) => "invalid",
        _ => "admin_err",
    };
    admin_redirect(tab, status)
}

fn enc(id: &str) -> String {
    urlencoding::encode(id).into_owned()
}

async fn admin_page(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Query(q): Query<AdminQuery>,
) -> Response {
    let Some((auth_hdr, me)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    if me.role != "admin" {
        return (StatusCode::FORBIDDEN, "Admin role required").into_response();
    }
    let url = format!("{}/api/admin/overview", state.config.boiler_url.trim_end_matches('/'));
    let overview: AdminOverview = match state
        .client
        .get(&url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r.json().await.unwrap_or_default(),
        _ => AdminOverview::default(),
    };
    let spaces = fetch_spaces(&state, &auth_hdr).await;
    let search_status = fetch_search_status(&state).await;
    let tab = match q.tab.as_deref() {
        Some("groups") => "groups",
        Some("spaces") => "spaces",
        Some("apps") => "apps",
        Some("mcp") => "mcp",
        Some("health") => "health",
        _ => "users",
    };
    let mcp_audit: Vec<McpAuditEntry> = if tab == "mcp" {
        let aurl = format!("{}/api/admin/mcp/audit?limit=100", state.config.boiler_url.trim_end_matches('/'));
        match state
            .client
            .get(&aurl)
            .header(header::AUTHORIZATION, &auth_hdr)
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => r.json().await.unwrap_or_default(),
            _ => Vec::new(),
        }
    } else {
        Vec::new()
    };
    let health_report: Option<mokkabarista_core::health::SystemHealthReport> = if tab == "health" {
        let hurl = format!("{}/api/admin/health", state.config.boiler_url.trim_end_matches('/'));
        match state
            .client
            .get(&hurl)
            .header(header::AUTHORIZATION, &auth_hdr)
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => r.json().await.ok(),
            _ => None,
        }
    } else {
        None
    };
    Html(ui::render_admin_html(
        &me,
        &spaces,
        &overview,
        search_status.as_ref(),
        &mcp_audit,
        health_report.as_ref(),
        tab,
        q.status.as_deref(),
    ))
    .into_response()
}

async fn admin_health_action(
    state: &AppState,
    headers_map: &HeaderMap,
    endpoint: &str,
    ok_status: &str,
) -> Response {
    let Some((auth_hdr, me)) = require_session(state, headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    if me.role != "admin" {
        return (StatusCode::FORBIDDEN, "Admin role required").into_response();
    }
    let url = format!("{}{}", state.config.boiler_url.trim_end_matches('/'), endpoint);
    let ok = match state
        .client
        .post(&url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await
    {
        Ok(r) => r.status().is_success(),
        Err(_) => false,
    };
    admin_redirect("health", if ok { ok_status } else { "health_err" })
}

async fn admin_health_retry_index(
    State(state): State<AppState>,
    headers_map: HeaderMap,
) -> Response {
    admin_health_action(
        &state,
        &headers_map,
        "/api/admin/health/retry-index",
        "health_retried",
    )
    .await
}

async fn admin_health_cleanup_uploads(
    State(state): State<AppState>,
    headers_map: HeaderMap,
) -> Response {
    admin_health_action(
        &state,
        &headers_map,
        "/api/admin/health/cleanup-uploads",
        "health_cleaned",
    )
    .await
}

async fn admin_health_rebuild_index(
    State(state): State<AppState>,
    headers_map: HeaderMap,
) -> Response {
    admin_health_action(
        &state,
        &headers_map,
        "/api/admin/health/rebuild-index",
        "health_rebuilding",
    )
    .await
}

async fn admin_health_rebuild_visual(
    State(state): State<AppState>,
    headers_map: HeaderMap,
) -> Response {
    admin_health_action(
        &state,
        &headers_map,
        "/api/admin/health/rebuild-visual",
        "health_visual_rebuilding",
    )
    .await
}

async fn fetch_search_status(state: &AppState) -> Option<SearchIndexStatus> {
    let url = format!("{}/status", state.config.cupping_url.trim_end_matches('/'));
    let resp = state
        .client
        .get(&url)
        .timeout(std::time::Duration::from_secs(2))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.json::<SearchIndexStatus>().await.ok()
}

async fn admin_create_app(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Form(form): Form<AdminAppForm>,
) -> Response {
    let auth_hdr = match require_admin_session(&state, &headers_map).await {
        Ok(a) => a,
        Err(r) => return r,
    };
    let url = format!("{}/api/admin/apps", state.config.boiler_url.trim_end_matches('/'));
    let resp = state
        .client
        .post(&url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .json(&serde_json::json!({
            "name": form.name,
            "url": form.url,
            "icon": form.icon,
            "sort_order": form.sort_order,
        }))
        .send()
        .await;
    let status = match resp {
        Ok(r) if r.status().is_success() => "app_created",
        Ok(r) if r.status() == StatusCode::BAD_REQUEST => "app_invalid_url",
        _ => "failed",
    };
    Redirect::to(&format!("/admin?tab=apps&status={status}")).into_response()
}

async fn admin_edit_app(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(app_id): Path<String>,
    Form(form): Form<AdminAppForm>,
) -> Response {
    let auth_hdr = match require_admin_session(&state, &headers_map).await {
        Ok(a) => a,
        Err(r) => return r,
    };
    let url = format!(
        "{}/api/admin/apps/{}",
        state.config.boiler_url.trim_end_matches('/'),
        urlencoding::encode(&app_id)
    );
    let resp = state
        .client
        .patch(&url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .json(&serde_json::json!({
            "name": form.name,
            "url": form.url,
            "icon": form.icon,
            "sort_order": form.sort_order,
        }))
        .send()
        .await;
    let status = match resp {
        Ok(r) if r.status().is_success() => "app_updated",
        Ok(r) if r.status() == StatusCode::BAD_REQUEST => "app_invalid_url",
        _ => "failed",
    };
    Redirect::to(&format!("/admin?tab=apps&status={status}")).into_response()
}

async fn admin_delete_app(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(app_id): Path<String>,
) -> Response {
    let auth_hdr = match require_admin_session(&state, &headers_map).await {
        Ok(a) => a,
        Err(r) => return r,
    };
    let url = format!(
        "{}/api/admin/apps/{}",
        state.config.boiler_url.trim_end_matches('/'),
        urlencoding::encode(&app_id)
    );
    let resp = state
        .client
        .delete(&url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await;
    let status = match resp {
        Ok(r) if r.status().is_success() => "app_deleted",
        _ => "failed",
    };
    Redirect::to(&format!("/admin?tab=apps&status={status}")).into_response()
}

async fn admin_toggle_group_app(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path((group_id, app_id)): Path<(String, String)>,
    Form(form): Form<GroupAppToggleForm>,
) -> Response {
    let auth_hdr = match require_admin_session(&state, &headers_map).await {
        Ok(a) => a,
        Err(r) => return r,
    };
    let enabled = matches!(form.enabled.trim().to_ascii_lowercase().as_str(), "true" | "1" | "on");
    let url = format!(
        "{}/api/admin/groups/{}/apps/{}",
        state.config.boiler_url.trim_end_matches('/'),
        urlencoding::encode(&group_id),
        urlencoding::encode(&app_id)
    );
    let resp = state
        .client
        .put(&url)
        .header(header::AUTHORIZATION, &auth_hdr)
        .json(&serde_json::json!({ "enabled": enabled }))
        .send()
        .await;
    let status = match resp {
        Ok(r) if r.status().is_success() => "group_app_updated",
        _ => "failed",
    };
    Redirect::to(&format!("/admin?tab=groups&status={status}")).into_response()
}

async fn admin_create_user(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Form(form): Form<CreateUserForm>,
) -> Response {
    let auth_hdr = match require_admin_session(&state, &headers_map).await {
        Ok(a) => a,
        Err(r) => return r,
    };
    let username = form.username.trim();
    if username.is_empty() {
        return admin_redirect("users", "invalid");
    }
    if form.password.chars().count() < MIN_PASSWORD_LEN {
        return admin_redirect("users", "pw_short");
    }
    if form.confirm_password.as_deref().is_some_and(|c| c != form.password) {
        return admin_redirect("users", "pw_mismatch");
    }
    let res = boiler_admin_call(
        &state,
        &auth_hdr,
        reqwest::Method::POST,
        "/api/admin/users",
        Some(serde_json::json!({
            "username": username,
            "password": form.password,
            "display_name": form.display_name.trim(),
            "email": form.email.trim(),
            "role": form.role,
            "lang": form.lang
        })),
    )
    .await;
    admin_outcome(res, "users", "user_created", "user_exists")
}

async fn admin_update_user(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(id): Path<String>,
    Form(form): Form<UpdateUserForm>,
) -> Response {
    let auth_hdr = match require_admin_session(&state, &headers_map).await {
        Ok(a) => a,
        Err(r) => return r,
    };
    let mut body = serde_json::Map::new();
    if let Some(role) = form.role {
        body.insert("role".into(), role.into());
    }
    if let Some(active) = form.active {
        body.insert("active".into(), (active == "true").into());
    }
    if let Some(lang) = form.lang {
        body.insert("lang".into(), lang.into());
    }
    if let Some(name) = form.display_name {
        body.insert("display_name".into(), name.trim().into());
    }
    if let Some(email) = form.email {
        body.insert("email".into(), email.trim().into());
    }
    let res = boiler_admin_call(
        &state,
        &auth_hdr,
        reqwest::Method::PATCH,
        &format!("/api/admin/users/{}", enc(&id)),
        Some(serde_json::Value::Object(body)),
    )
    .await;
    admin_outcome(res, "users", "user_updated", "invalid")
}

async fn admin_set_user_active(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(id): Path<String>,
    Form(form): Form<UserActiveForm>,
) -> Response {
    let auth_hdr = match require_admin_session(&state, &headers_map).await {
        Ok(a) => a,
        Err(r) => return r,
    };
    let active = form.active == "true";
    let res = boiler_admin_call(
        &state,
        &auth_hdr,
        reqwest::Method::PATCH,
        &format!("/api/admin/users/{}", enc(&id)),
        Some(serde_json::json!({ "active": active })),
    )
    .await;
    let ok = if active { "user_enabled" } else { "user_disabled" };
    admin_outcome(res, "users", ok, "invalid")
}

async fn admin_reset_password(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(id): Path<String>,
    Form(form): Form<ResetPasswordForm>,
) -> Response {
    let auth_hdr = match require_admin_session(&state, &headers_map).await {
        Ok(a) => a,
        Err(r) => return r,
    };
    if form.password.chars().count() < MIN_PASSWORD_LEN {
        return admin_redirect("users", "pw_short");
    }
    if form.confirm_password.as_deref().is_some_and(|c| c != form.password) {
        return admin_redirect("users", "pw_mismatch");
    }
    let res = boiler_admin_call(
        &state,
        &auth_hdr,
        reqwest::Method::POST,
        &format!("/api/admin/users/{}/password", enc(&id)),
        Some(serde_json::json!({ "password": form.password })),
    )
    .await;
    admin_outcome(res, "users", "pw_reset", "invalid")
}

async fn admin_delete_user(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let auth_hdr = match require_admin_session(&state, &headers_map).await {
        Ok(a) => a,
        Err(r) => return r,
    };
    let res = boiler_admin_call(
        &state,
        &auth_hdr,
        reqwest::Method::DELETE,
        &format!("/api/admin/users/{}", enc(&id)),
        None,
    )
    .await;
    admin_outcome(res, "users", "user_deleted", "invalid")
}

async fn admin_create_group(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Form(form): Form<CreateGroupForm>,
) -> Response {
    let auth_hdr = match require_admin_session(&state, &headers_map).await {
        Ok(a) => a,
        Err(r) => return r,
    };
    if form.name.trim().is_empty() {
        return admin_redirect("groups", "invalid");
    }
    let res = boiler_admin_call(
        &state,
        &auth_hdr,
        reqwest::Method::POST,
        "/api/admin/groups",
        Some(serde_json::json!({ "name": form.name.trim() })),
    )
    .await;
    admin_outcome(res, "groups", "group_created", "group_exists")
}

async fn admin_rename_group(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(group_id): Path<String>,
    Form(form): Form<CreateGroupForm>,
) -> Response {
    let auth_hdr = match require_admin_session(&state, &headers_map).await {
        Ok(a) => a,
        Err(r) => return r,
    };
    if form.name.trim().is_empty() {
        return admin_redirect("groups", "invalid");
    }
    let res = boiler_admin_call(
        &state,
        &auth_hdr,
        reqwest::Method::PATCH,
        &format!("/api/admin/groups/{}", enc(&group_id)),
        Some(serde_json::json!({ "name": form.name.trim() })),
    )
    .await;
    admin_outcome(res, "groups", "group_renamed", "group_exists")
}

async fn admin_delete_group(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(group_id): Path<String>,
) -> Response {
    let auth_hdr = match require_admin_session(&state, &headers_map).await {
        Ok(a) => a,
        Err(r) => return r,
    };
    let res = boiler_admin_call(
        &state,
        &auth_hdr,
        reqwest::Method::DELETE,
        &format!("/api/admin/groups/{}", enc(&group_id)),
        None,
    )
    .await;
    admin_outcome(res, "groups", "group_deleted", "invalid")
}

async fn admin_add_group_member(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(group_id): Path<String>,
    Form(form): Form<GroupMemberForm>,
) -> Response {
    let auth_hdr = match require_admin_session(&state, &headers_map).await {
        Ok(a) => a,
        Err(r) => return r,
    };
    let res = boiler_admin_call(
        &state,
        &auth_hdr,
        reqwest::Method::POST,
        &format!("/api/admin/groups/{}/members", enc(&group_id)),
        Some(serde_json::json!({ "user_id": form.user_id })),
    )
    .await;
    admin_outcome(res, "groups", "member_added", "invalid")
}

async fn admin_remove_group_member(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(group_id): Path<String>,
    Form(form): Form<GroupMemberForm>,
) -> Response {
    let auth_hdr = match require_admin_session(&state, &headers_map).await {
        Ok(a) => a,
        Err(r) => return r,
    };
    let res = boiler_admin_call(
        &state,
        &auth_hdr,
        reqwest::Method::DELETE,
        &format!("/api/admin/groups/{}/members/{}", enc(&group_id), enc(&form.user_id)),
        None,
    )
    .await;
    admin_outcome(res, "groups", "member_removed", "invalid")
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
        let _ = boiler_trash(&state, &auth_hdr, &[target]).await;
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
    // Only with the user's own login: a fallback to the service token
    // would hand out every file to anyone without a session.
    let Some(auth_hdr) = extract_cookie_auth(&headers_map) else {
        return (StatusCode::UNAUTHORIZED, "login required").into_response();
    };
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
    let attachment = q.dl.as_deref() == Some("1");
    let name = rel.rsplit('/').next().unwrap_or("download").to_string();
    stream_response(resp, attachment.then_some(name.as_str()))
}

/// Passes a boiler response through without buffering it.
fn stream_response(resp: reqwest::Response, attachment: Option<&str>) -> Response {
    let status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    let mut out = Response::builder().status(status);
    for h in [header::CONTENT_TYPE, header::CONTENT_LENGTH, header::ETAG, header::LAST_MODIFIED, header::CONTENT_DISPOSITION] {
        if let Some(v) = resp.headers().get(&h) {
            out = out.header(h, v.clone());
        }
    }
    if let Some(name) = attachment.filter(|_| status.is_success()) {
        let ascii: String = name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || ".-_ ()".contains(c) { c } else { '_' })
            .collect();
        out = out.header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{ascii}\"; filename*=UTF-8''{}", urlencoding::encode(name)),
        );
    }
    out = out.header("x-content-type-options", "nosniff");
    // Files are served from crema's origin: an uploaded HTML or SVG file
    // opened directly must not run scripts here. The PDF viewer would be
    // blocked by the sandbox, so PDFs are left out.
    let is_pdf = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("application/pdf"));
    if !is_pdf {
        out = out.header("content-security-policy", "sandbox");
    }
    out.body(Body::from_stream(resp.bytes_stream()))
        .unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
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
    let scope = q.scope.as_deref().unwrap_or("all");
    match fetch_search(&state, &q.q, scope).await {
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
    let mut me = fetch_me(state, &auth_hdr).await?;
    me.docs_url = state.config.docs_url.clone();
    Some((auth_hdr, me))
}

fn extract_cookie_auth(headers_map: &HeaderMap) -> Option<String> {
    let cookie_str = headers_map.get(header::COOKIE)?.to_str().ok()?;
    for part in cookie_str.split(';') {
        let trimmed = part.trim();
        if let Some(val) = trimmed.strip_prefix(&format!("{AUTH_COOKIE}=")) {
            if !val.is_empty() {
                if val.starts_with("mb_ses_") {
                    return Some(format!("Bearer {val}"));
                }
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

async fn fetch_search(
    state: &AppState,
    query: &str,
    scope: &str,
) -> Result<SearchResponse, String> {
    let url = format!(
        "{}/search?q={}&scope={}",
        state.config.cupping_url.trim_end_matches('/'),
        urlencoding::encode(query),
        urlencoding::encode(scope)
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

async fn fetch_similar(state: &AppState, node_id: &str) -> Result<SearchResponse, String> {
    let url = format!(
        "{}/similar/{}",
        state.config.cupping_url.trim_end_matches('/'),
        urlencoding::encode(node_id)
    );
    let resp = state
        .client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("cupping similar request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("cupping returned {}", resp.status()));
    }
    resp.json::<SearchResponse>()
        .await
        .map_err(|e| format!("invalid similar json: {e}"))
}

fn browse_href(path: &str) -> String {
    let norm = normalize_rel(path);
    if norm == "/" {
        "/".to_string()
    } else {
        format!("/browse{norm}")
    }
}

// ---------- Papierkorb, Uploads, Ordnerbaum ----------

fn boiler_base(state: &AppState) -> &str {
    state.config.boiler_url.trim_end_matches('/')
}

/// Moves paths to boiler's trash; returns the created entries.
async fn boiler_trash(state: &AppState, auth_hdr: &str, paths: &[String]) -> Option<(u16, serde_json::Value)> {
    let resp = state
        .client
        .post(format!("{}/api/trash", boiler_base(state)))
        .header(header::AUTHORIZATION, auth_hdr)
        .json(&serde_json::json!({ "paths": paths }))
        .send()
        .await
        .ok()?;
    let status = resp.status().as_u16();
    Some((status, resp.json().await.unwrap_or(serde_json::Value::Null)))
}

fn json_status(status: StatusCode, value: serde_json::Value) -> Response {
    (status, Json(value)).into_response()
}

fn unauthorized() -> Response {
    json_status(StatusCode::UNAUTHORIZED, serde_json::json!({ "error": "login required" }))
}

async fn trash_page(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Query(q): Query<StatusQuery>,
) -> Response {
    let Some((auth_hdr, me)) = require_session(&state, &headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let spaces = fetch_spaces(&state, &auth_hdr).await;
    let entries: Vec<TrashEntry> = match state
        .client
        .get(format!("{}/api/trash", boiler_base(&state)))
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r.json().await.unwrap_or_default(),
        _ => Vec::new(),
    };
    Html(ui::render_trash_html(&me, &spaces, &entries, q.status.as_deref())).into_response()
}

async fn trash_action(state: &AppState, headers_map: &HeaderMap, method: Method, suffix: &str, ok: &str) -> Response {
    let Some((auth_hdr, _)) = require_session(state, headers_map).await else {
        return Redirect::to("/login").into_response();
    };
    let res = state
        .client
        .request(method, format!("{}/api/trash{suffix}", boiler_base(state)))
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await;
    let status = match res {
        Ok(r) if r.status().is_success() => ok,
        _ => "trash_error",
    };
    redirect_with_status("/trash", status)
}

async fn action_trash_restore(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Form(form): Form<TrashItemForm>,
) -> Response {
    let suffix = format!("/{}/restore", urlencoding::encode(&form.id));
    trash_action(&state, &headers_map, Method::POST, &suffix, "trash_restored").await
}

async fn action_trash_purge(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Form(form): Form<TrashItemForm>,
) -> Response {
    let suffix = format!("/{}", urlencoding::encode(&form.id));
    trash_action(&state, &headers_map, Method::DELETE, &suffix, "trash_purged").await
}

async fn action_trash_empty(State(state): State<AppState>, headers_map: HeaderMap) -> Response {
    trash_action(&state, &headers_map, Method::DELETE, "", "trash_emptied").await
}

/// `POST /api/fs/trash` `{paths}` → boiler's answer (`items`, `failed`).
async fn api_fs_trash(State(state): State<AppState>, headers_map: HeaderMap, Json(req): Json<PathsJson>) -> Response {
    let Some(auth_hdr) = extract_cookie_auth(&headers_map) else {
        return unauthorized();
    };
    let paths: Vec<String> = req.paths.iter().map(|p| normalize_rel(p)).filter(|p| p != "/").collect();
    match boiler_trash(&state, &auth_hdr, &paths).await {
        Some((code, body)) => json_status(StatusCode::from_u16(code).unwrap_or(StatusCode::BAD_GATEWAY), body),
        None => json_status(StatusCode::BAD_GATEWAY, serde_json::json!({ "error": "boiler unreachable" })),
    }
}

/// `POST /api/fs/restore` `{ids}`: undo for a delete.
async fn api_fs_restore(State(state): State<AppState>, headers_map: HeaderMap, Json(req): Json<IdsJson>) -> Response {
    let Some(auth_hdr) = extract_cookie_auth(&headers_map) else {
        return unauthorized();
    };
    let mut restored = 0;
    for id in &req.ids {
        let url = format!("{}/api/trash/{}/restore", boiler_base(&state), urlencoding::encode(id));
        if let Ok(r) = state.client.post(url).header(header::AUTHORIZATION, &auth_hdr).send().await {
            if r.status().is_success() {
                restored += 1;
            }
        }
    }
    json_status(StatusCode::OK, serde_json::json!({ "restored": restored }))
}

fn join_path(dir: &str, name: &str) -> String {
    if dir == "/" { format!("/{name}") } else { format!("{dir}/{name}") }
}

/// `POST /api/fs/transfer` `{paths, dst_dir, mode}`: move or copy without
/// overwriting anything; reports what failed.
async fn api_fs_transfer(State(state): State<AppState>, headers_map: HeaderMap, Json(req): Json<TransferJson>) -> Response {
    let Some(auth_hdr) = extract_cookie_auth(&headers_map) else {
        return unauthorized();
    };
    let dst_dir = normalize_rel(&req.dst_dir);
    let method = Method::from_bytes(if req.mode == "copy" { b"COPY" } else { b"MOVE" }).unwrap();
    let base = boiler_base(&state);
    let mut done = 0;
    let mut failed = Vec::new();
    for raw in &req.paths {
        let src = normalize_rel(raw);
        let name = src.rsplit('/').next().unwrap_or("").to_string();
        let dst = join_path(&dst_dir, &name);
        if src == "/" || name.is_empty() || dst == src || dst_dir.starts_with(&format!("{src}/")) || dst_dir == src {
            failed.push(name);
            continue;
        }
        let res = state
            .client
            .request(method.clone(), format!("{base}/dav{}", dav_path::encode_path(&src)))
            .header(header::AUTHORIZATION, &auth_hdr)
            .header("destination", format!("{base}/dav{}", dav_path::encode_path(&dst)))
            .header("overwrite", "F")
            .send()
            .await;
        match res {
            Ok(r) if r.status().is_success() => done += 1,
            _ => failed.push(name),
        }
    }
    json_status(StatusCode::OK, serde_json::json!({ "done": done, "failed": failed }))
}

/// `POST /api/fs/mkdirs` `{paths}`: creates folders (and their parents)
/// before a folder upload; existing ones are fine.
async fn api_fs_mkdirs(State(state): State<AppState>, headers_map: HeaderMap, Json(req): Json<PathsJson>) -> Response {
    let Some(auth_hdr) = extract_cookie_auth(&headers_map) else {
        return unauthorized();
    };
    let mut all = std::collections::BTreeSet::new();
    for raw in &req.paths {
        let p = normalize_rel(raw);
        let mut cur = String::new();
        for seg in p.split('/').filter(|s| !s.is_empty()) {
            cur.push('/');
            cur.push_str(seg);
            all.insert(cur.clone());
        }
    }
    let mut dirs: Vec<String> = all.into_iter().collect();
    dirs.sort_by_key(|d| d.matches('/').count());
    let mkcol = Method::from_bytes(b"MKCOL").unwrap();
    let mut failed = Vec::new();
    for d in dirs {
        let res = state
            .client
            .request(mkcol.clone(), format!("{}/dav{}", boiler_base(&state), dav_path::encode_path(&d)))
            .header(header::AUTHORIZATION, &auth_hdr)
            .send()
            .await;
        // 405: already exists.
        match res {
            Ok(r) if r.status().is_success() || r.status().as_u16() == 405 => {}
            _ => failed.push(d),
        }
    }
    let status = if failed.is_empty() { StatusCode::OK } else { StatusCode::CONFLICT };
    json_status(status, serde_json::json!({ "failed": failed }))
}

/// `GET /api/children?path=`: entries of a folder (folder tree, conflicts).
async fn api_children(State(state): State<AppState>, headers_map: HeaderMap, Query(q): Query<PathQuery>) -> Response {
    let Some(auth_hdr) = extract_cookie_auth(&headers_map) else {
        return unauthorized();
    };
    let rel = normalize_rel(&q.path);
    match fetch_propfind(&state, &auth_hdr, &rel).await {
        Ok(entries) => {
            let mut list: Vec<serde_json::Value> = entries
                .into_iter()
                .filter(|e| !(rel == "/" && e.path == "/spaces"))
                .map(|e| serde_json::json!({ "id": e.id, "name": e.name, "path": e.path, "is_dir": e.is_dir }))
                .collect();
            list.sort_by(|a, b| {
                b["is_dir"].as_bool().cmp(&a["is_dir"].as_bool()).then_with(|| {
                    a["name"].as_str().unwrap_or("").to_lowercase().cmp(&b["name"].as_str().unwrap_or("").to_lowercase())
                })
            });
            json_status(StatusCode::OK, serde_json::Value::Array(list))
        }
        Err(_) => json_status(StatusCode::NOT_FOUND, serde_json::json!([])),
    }
}

/// `POST /api/zip` (form field `paths`, one per line): streamed ZIP.
async fn api_zip(State(state): State<AppState>, headers_map: HeaderMap, Form(form): Form<ZipForm>) -> Response {
    let Some(auth_hdr) = extract_cookie_auth(&headers_map) else {
        return Redirect::to("/login").into_response();
    };
    let paths: Vec<String> = form
        .paths
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(normalize_rel)
        .filter(|p| p != "/")
        .collect();
    match state
        .client
        .post(format!("{}/api/zip", boiler_base(&state)))
        .header(header::AUTHORIZATION, &auth_hdr)
        .json(&serde_json::json!({ "paths": paths }))
        .send()
        .await
    {
        Ok(resp) => stream_response(resp, None),
        Err(_) => (StatusCode::BAD_GATEWAY, "boiler unreachable").into_response(),
    }
}

/// `GET /api/usage`: storage used by the signed-in user.
async fn api_usage(State(state): State<AppState>, headers_map: HeaderMap) -> Response {
    let Some(auth_hdr) = extract_cookie_auth(&headers_map) else {
        return unauthorized();
    };
    match state
        .client
        .get(format!("{}/api/me/usage", boiler_base(&state)))
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => {
            json_status(StatusCode::OK, r.json().await.unwrap_or(serde_json::Value::Null))
        }
        _ => json_status(StatusCode::BAD_GATEWAY, serde_json::Value::Null),
    }
}

/// Image dimensions, EXIF and GPS data of a file, for the details panel.
async fn api_image_meta(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Query(q): Query<PathQuery>,
) -> Response {
    let Some(auth_hdr) = extract_cookie_auth(&headers_map) else {
        return unauthorized();
    };
    match state
        .client
        .get(format!("{}/api/image-meta", boiler_base(&state)))
        .query(&[("path", normalize_rel(&q.path))])
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => {
            json_status(StatusCode::OK, r.json().await.unwrap_or(serde_json::Value::Null))
        }
        Ok(r) if r.status() == reqwest::StatusCode::FORBIDDEN || r.status() == reqwest::StatusCode::NOT_FOUND => {
            json_status(StatusCode::NOT_FOUND, serde_json::Value::Null)
        }
        _ => json_status(StatusCode::BAD_GATEWAY, serde_json::Value::Null),
    }
}

const TUS_REQUEST_HEADERS: &[&str] = &[
    "tus-resumable",
    "upload-length",
    "upload-metadata",
    "upload-offset",
    "upload-defer-length",
    "content-type",
];
const TUS_RESPONSE_HEADERS: &[&str] = &[
    "tus-resumable",
    "tus-version",
    "tus-extension",
    "tus-max-size",
    "upload-offset",
    "upload-length",
    "cache-control",
];

/// Forwards a TUS request to boiler with the user's credentials, so the
/// browser uploads in resumable chunks with boiler's permission checks.
async fn tus_forward(state: &AppState, headers_map: &HeaderMap, method: Method, id: Option<&str>, body: Bytes) -> Response {
    let Some(auth_hdr) = extract_cookie_auth(headers_map) else {
        return unauthorized();
    };
    let url = match id {
        Some(id) => format!("{}/tus/{}", boiler_base(state), urlencoding::encode(id)),
        None => format!("{}/tus", boiler_base(state)),
    };
    let mut req = state.client.request(method, url).header(header::AUTHORIZATION, &auth_hdr);
    for name in TUS_REQUEST_HEADERS {
        if let Some(v) = headers_map.get(*name) {
            req = req.header(*name, v.clone());
        }
    }
    let Ok(resp) = req.body(body).send().await else {
        return (StatusCode::BAD_GATEWAY, "boiler unreachable").into_response();
    };
    let status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    let mut out = Response::builder().status(status);
    for name in TUS_RESPONSE_HEADERS {
        if let Some(v) = resp.headers().get(*name) {
            out = out.header(*name, v.clone());
        }
    }
    if let Some(loc) = resp.headers().get(header::LOCATION).and_then(|v| v.to_str().ok()) {
        let upload_id = loc.trim_end_matches('/').rsplit('/').next().unwrap_or("");
        out = out.header(header::LOCATION, format!("/tus/{upload_id}"));
    }
    let bytes = resp.bytes().await.unwrap_or_default();
    out.body(Body::from(bytes)).unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
}

async fn tus_root(State(state): State<AppState>, method: Method, headers_map: HeaderMap, body: Bytes) -> Response {
    tus_forward(&state, &headers_map, method, None, body).await
}

async fn tus_item(
    State(state): State<AppState>,
    method: Method,
    headers_map: HeaderMap,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    tus_forward(&state, &headers_map, method, Some(&id), body).await
}

#[derive(Debug, Default, Deserialize)]
struct TasksPageQuery {
    #[serde(default)]
    view: Option<String>,
    #[serde(default)]
    q: String,
    #[serde(default)]
    tag: String,
    #[serde(default)]
    priority: String,
    #[serde(default)]
    sort: String,
    #[serde(default)]
    completed: Option<String>,
}

async fn tasks_page(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Query(q): Query<TasksPageQuery>,
) -> Response {
    render_tasks_view(&state, &headers_map, q, None).await
}

async fn tasks_list_page(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(list_id): Path<String>,
    Query(q): Query<TasksPageQuery>,
) -> Response {
    render_tasks_view(&state, &headers_map, q, Some(list_id)).await
}

async fn render_tasks_view(
    state: &AppState,
    headers_map: &HeaderMap,
    q: TasksPageQuery,
    list_id: Option<String>,
) -> Response {
    let Some((auth_hdr, me)) = require_session(state, headers_map).await else {
        let next = match &list_id {
            Some(lid) => format!("/tasks/list/{}", urlencoding::encode(lid)),
            None => "/tasks".to_string(),
        };
        return Redirect::to(&format!("/login?next={}", urlencoding::encode(&next))).into_response();
    };
    if !me.has_app("tasks") {
        return (StatusCode::FORBIDDEN, "Tasks app is disabled for your account").into_response();
    }
    let base = boiler_base(state);
    let overview: TaskListsOverview = match state
        .client
        .get(format!("{base}/api/tasks/lists"))
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r.json().await.unwrap_or_default(),
        _ => TaskListsOverview::default(),
    };
    let all_tags: Vec<String> = match state
        .client
        .get(format!("{base}/api/tasks/tags"))
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r.json().await.unwrap_or_default(),
        _ => Vec::new(),
    };

    let active_view = if list_id.is_none() {
        Some(q.view.as_deref().unwrap_or("all"))
    } else {
        None
    };
    let sort = if q.sort.is_empty() { "due" } else { q.sort.as_str() };
    let show_completed = q.completed.as_deref() == Some("all")
        || q.completed.as_deref() == Some("true")
        || active_view == Some("completed");

    let mut params: Vec<(&str, String)> = Vec::new();
    if let Some(ref lid) = list_id {
        params.push(("list_id", lid.clone()));
    } else if let Some(v) = active_view {
        params.push(("view", v.to_string()));
    }
    if !q.q.trim().is_empty() {
        params.push(("q", q.q.trim().to_string()));
    }
    if !q.tag.trim().is_empty() {
        params.push(("tag", q.tag.trim().to_string()));
    }
    if !q.priority.trim().is_empty() {
        params.push(("priority", q.priority.trim().to_string()));
    }
    params.push(("sort", sort.to_string()));
    if let Some(ref c) = q.completed {
        params.push(("completed", c.clone()));
    }

    let tasks_list: Vec<TaskItem> = match state
        .client
        .get(format!("{base}/api/tasks"))
        .query(&params)
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r.json().await.unwrap_or_default(),
        _ => Vec::new(),
    };

    Html(ui::render_tasks_html(
        &me,
        &overview,
        &tasks_list,
        &all_tags,
        active_view,
        list_id.as_deref(),
        &q.q,
        &q.tag,
        &q.priority,
        sort,
        show_completed,
    ))
    .into_response()
}

async fn api_tasks_root(
    State(state): State<AppState>,
    method: Method,
    headers_map: HeaderMap,
    uri: axum::http::Uri,
    body: Bytes,
) -> Response {
    forward_tasks_api(&state, &headers_map, method, "/api/tasks", uri.query(), body).await
}

async fn api_tasks_proxy(
    State(state): State<AppState>,
    method: Method,
    headers_map: HeaderMap,
    Path(rest): Path<String>,
    uri: axum::http::Uri,
    body: Bytes,
) -> Response {
    let path = format!("/api/tasks/{rest}");
    forward_tasks_api(&state, &headers_map, method, &path, uri.query(), body).await
}

async fn forward_tasks_api(
    state: &AppState,
    headers_map: &HeaderMap,
    method: Method,
    path: &str,
    query: Option<&str>,
    body: Bytes,
) -> Response {
    let Some(auth_hdr) = extract_cookie_auth(headers_map) else {
        return unauthorized();
    };
    let mut url = format!("{}{}", boiler_base(state), path);
    if let Some(q) = query {
        if !q.is_empty() {
            url.push('?');
            url.push_str(q);
        }
    }
    let mut req = state
        .client
        .request(method, &url)
        .header(header::AUTHORIZATION, &auth_hdr);
    if let Some(ct) = headers_map.get(header::CONTENT_TYPE) {
        req = req.header(header::CONTENT_TYPE, ct.clone());
    }
    let Ok(resp) = req.body(body).send().await else {
        return (StatusCode::BAD_GATEWAY, "boiler unreachable").into_response();
    };
    let status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    let ct = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .cloned()
        .unwrap_or_else(|| HeaderValue::from_static("application/json"));
    let bytes = resp.bytes().await.unwrap_or_default();
    let mut out = (status, bytes).into_response();
    out.headers_mut().insert(header::CONTENT_TYPE, ct);
    out
}

async fn api_share_targets(State(state): State<AppState>, headers_map: HeaderMap) -> Response {
    let Some(auth_hdr) = extract_cookie_auth(&headers_map) else {
        return unauthorized();
    };
    match state
        .client
        .get(format!("{}/api/share-targets", boiler_base(&state)))
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => {
            json_status(StatusCode::OK, r.json().await.unwrap_or(serde_json::Value::Null))
        }
        _ => json_status(StatusCode::BAD_GATEWAY, serde_json::Value::Null),
    }
}

#[derive(Debug, Default, Deserialize)]
struct NotesPageQuery {
    #[serde(default)]
    view: Option<String>,
    #[serde(default)]
    tag: String,
    #[serde(default)]
    q: String,
}

async fn notes_page(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Query(q): Query<NotesPageQuery>,
) -> Response {
    render_notes_view(&state, &headers_map, q, None, None).await
}

async fn notes_folder_page(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(folder_id): Path<String>,
    Query(q): Query<NotesPageQuery>,
) -> Response {
    render_notes_view(&state, &headers_map, q, Some(folder_id), None).await
}

async fn notes_detail_page(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    Path(note_id): Path<String>,
    Query(q): Query<NotesPageQuery>,
) -> Response {
    render_notes_view(&state, &headers_map, q, None, Some(note_id)).await
}

async fn render_notes_view(
    state: &AppState,
    headers_map: &HeaderMap,
    q: NotesPageQuery,
    folder_id: Option<String>,
    note_id: Option<String>,
) -> Response {
    let Some((auth_hdr, me)) = require_session(state, headers_map).await else {
        let next = match (&folder_id, &note_id) {
            (Some(fid), _) => format!("/notes/folder/{}", urlencoding::encode(fid)),
            (_, Some(nid)) => format!("/notes/{}", urlencoding::encode(nid)),
            _ => "/notes".to_string(),
        };
        return Redirect::to(&format!("/login?next={}", urlencoding::encode(&next))).into_response();
    };
    if !me.has_app("notes") {
        return (StatusCode::FORBIDDEN, "Notes app is disabled for your account").into_response();
    }
    let base = boiler_base(state);
    let overview: NoteFoldersOverview = match state
        .client
        .get(format!("{base}/api/notes/folders"))
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r.json().await.unwrap_or_default(),
        _ => NoteFoldersOverview::default(),
    };
    let active_view = if folder_id.is_none() {
        Some(q.view.as_deref().unwrap_or("all"))
    } else {
        None
    };
    let mut params: Vec<(&str, String)> = Vec::new();
    if let Some(ref fid) = folder_id {
        params.push(("folder_id", fid.clone()));
    } else if let Some(v) = active_view {
        params.push(("view", v.to_string()));
    }
    if !q.tag.trim().is_empty() {
        params.push(("tag", q.tag.trim().to_string()));
    }
    if !q.q.trim().is_empty() {
        params.push(("q", q.q.trim().to_string()));
    }
    let notes_list: Vec<NoteSummary> = match state
        .client
        .get(format!("{base}/api/notes"))
        .query(&params)
        .header(header::AUTHORIZATION, &auth_hdr)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r.json().await.unwrap_or_default(),
        _ => Vec::new(),
    };
    let active_note: Option<NoteDetail> = if let Some(ref nid) = note_id {
        match state
            .client
            .get(format!("{base}/api/notes/{}", urlencoding::encode(nid)))
            .header(header::AUTHORIZATION, &auth_hdr)
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => r.json().await.ok(),
            _ => None,
        }
    } else {
        None
    };
    Html(ui::render_notes_html(
        &me,
        &overview,
        &notes_list,
        active_note.as_ref(),
        active_view,
        folder_id.as_deref(),
        &q.tag,
    ))
    .into_response()
}

async fn api_notes_root(
    State(state): State<AppState>,
    method: Method,
    headers_map: HeaderMap,
    uri: axum::http::Uri,
    body: Bytes,
) -> Response {
    forward_tasks_api(&state, &headers_map, method, "/api/notes", uri.query(), body).await
}

async fn api_notes_proxy(
    State(state): State<AppState>,
    method: Method,
    headers_map: HeaderMap,
    Path(rest): Path<String>,
    uri: axum::http::Uri,
    body: Bytes,
) -> Response {
    let path = format!("/api/notes/{rest}");
    forward_tasks_api(&state, &headers_map, method, &path, uri.query(), body).await
}

async fn api_photos(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    uri: axum::http::Uri,
) -> Response {
    forward_tasks_api(&state, &headers_map, Method::GET, "/api/photos", uri.query(), Bytes::new()).await
}

async fn api_photos_timeline(
    State(state): State<AppState>,
    headers_map: HeaderMap,
    uri: axum::http::Uri,
) -> Response {
    forward_tasks_api(&state, &headers_map, Method::GET, "/api/photos/timeline", uri.query(), Bytes::new()).await
}
