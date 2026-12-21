use axum::{
    Extension, Json,
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use mokkabarista_core::model::{
    NodeMetadata, ShareEntry, SharePermission, ShareTargetKind, UserRole,
};
use serde::{Deserialize, Serialize};

use crate::{AppState, auth::AuthContext, webdav::map_storage_error};

#[derive(Debug, Serialize)]
pub struct MeResponse {
    pub user_id: String,
    pub username: String,
    pub display_name: String,
    pub role: String,
    pub lang: String,
    pub has_avatar: bool,
    pub apps: Vec<mokkabarista_core::model::AppInfo>,
    pub mcp_enabled: bool,
}

#[derive(Debug, Deserialize)]
pub struct UpdateLangRequest {
    pub lang: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateProfileRequest {
    pub display_name: String,
}

#[derive(Debug, Deserialize)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateSpaceRequest {
    pub name: String,
    #[serde(default = "default_space_color")]
    pub color: String,
}

fn default_space_color() -> String {
    "#143642".to_string()
}

#[derive(Debug, Deserialize)]
pub struct CreateShareRequest {
    pub target_kind: String,
    pub target_id: String,
    #[serde(default = "default_perm")]
    pub permission: String,
}

#[derive(Debug, Serialize)]
pub struct ShareTargetsResponse {
    pub users: Vec<mokkabarista_core::model::UserAccount>,
    pub groups: Vec<mokkabarista_core::model::GroupInfo>,
}

fn default_perm() -> String {
    "read".to_string()
}

pub async fn get_me(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> impl IntoResponse {
    let (display_name, has_avatar) = state
        .storage
        .get_user_profile_meta(&auth.user_id)
        .unwrap_or_else(|| (auth.username.clone(), false));
    let apps = state
        .storage
        .effective_apps_for_user(&auth.user_id, auth.role)
        .unwrap_or_default();
    let mcp_enabled = state
        .storage
        .user_has_mcp(&auth.user_id, auth.role)
        .unwrap_or(false);
    Json(MeResponse {
        user_id: auth.user_id,
        username: auth.username,
        display_name,
        role: auth.role.as_str().to_string(),
        lang: auth.lang,
        has_avatar,
        apps,
        mcp_enabled,
    })
}

pub async fn list_my_apps(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Response {
    match state
        .storage
        .effective_apps_for_user(&auth.user_id, auth.role)
    {
        Ok(apps) => Json(apps).into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn update_my_profile(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(req): Json<UpdateProfileRequest>,
) -> Response {
    match state
        .storage
        .update_display_name(&auth.user_id, &req.display_name)
    {
        Ok(name) => Json(serde_json::json!({ "display_name": name })).into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn change_my_password(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(req): Json<ChangePasswordRequest>,
) -> Response {
    if req.new_password.trim().is_empty() {
        return (StatusCode::BAD_REQUEST, "Empty password").into_response();
    }
    match state.storage.change_own_password(
        &auth.user_id,
        &req.current_password,
        &req.new_password,
    ) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn upload_my_avatar(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    req_headers: HeaderMap,
    body: Bytes,
) -> Response {
    if body.is_empty() || body.len() > 5 * 1024 * 1024 {
        return (StatusCode::BAD_REQUEST, "Invalid avatar size").into_response();
    }
    let ctype = req_headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("image/png");
    if !ctype.starts_with("image/") {
        return (StatusCode::UNSUPPORTED_MEDIA_TYPE, "Expected image/*").into_response();
    }
    match state.storage.set_user_avatar(&auth.user_id, &body, ctype) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn delete_my_avatar(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Response {
    match state.storage.remove_user_avatar(&auth.user_id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn get_avatar(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
) -> Response {
    match state.storage.get_user_avatar(&user_id) {
        Ok(Some((bytes, mime))) => {
            let mut res = (StatusCode::OK, bytes).into_response();
            if let Ok(hv) = HeaderValue::from_str(&mime) {
                res.headers_mut().insert(header::CONTENT_TYPE, hv);
            }
            res
        }
        Ok(None) => (StatusCode::NOT_FOUND, "No avatar").into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn list_spaces(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Response {
    match state
        .storage
        .list_spaces_for_user(&auth.user_id, auth.role)
    {
        Ok(spaces) => Json(spaces).into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn create_space(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(req): Json<CreateSpaceRequest>,
) -> Response {
    match state
        .storage
        .create_space(&req.name, &req.color, &auth.user_id)
    {
        Ok(space) => (StatusCode::CREATED, Json(space)).into_response(),
        Err(e) => map_storage_error(e),
    }
}

#[derive(Debug, Serialize)]
pub struct SharedItemResponse {
    pub share: ShareEntry,
    pub node: NodeMetadata,
}

pub async fn list_all_shared(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Response {
    match state
        .storage
        .list_shared_by_user(&auth.user_id, auth.role)
    {
        Ok(list) => {
            let items: Vec<SharedItemResponse> = list
                .into_iter()
                .map(|(share, node)| SharedItemResponse { share, node })
                .collect();
            Json(items).into_response()
        }
        Err(e) => map_storage_error(e),
    }
}

pub async fn list_favorites(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Response {
    match state.storage.list_favorites(&auth.user_id) {
        Ok(list) => Json(list).into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn add_favorite(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(node_id): Path<String>,
) -> Response {
    match state.storage.add_favorite(&auth.user_id, &node_id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn remove_favorite(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(node_id): Path<String>,
) -> Response {
    match state.storage.remove_favorite(&auth.user_id, &node_id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn update_my_lang(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(req): Json<UpdateLangRequest>,
) -> Response {
    match state.storage.set_user_lang(&auth.user_id, &req.lang) {
        Ok(lang) => Json(serde_json::json!({ "lang": lang })).into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn list_share_targets(State(state): State<AppState>) -> Response {
    let users = match state.storage.list_users() {
        Ok(u) => u,
        Err(e) => return map_storage_error(e),
    };
    let groups = match state.storage.list_groups() {
        Ok(g) => g,
        Err(e) => return map_storage_error(e),
    };
    Json(ShareTargetsResponse { users, groups }).into_response()
}

pub async fn list_shares(
    State(state): State<AppState>,
    Path(node_id): Path<String>,
) -> Response {
    if let Err(e) = state.storage.get_node_by_id(&node_id) {
        return map_storage_error(e);
    }
    match state.storage.list_shares_for_node(&node_id) {
        Ok(list) => Json(list).into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn create_share(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(node_id): Path<String>,
    Json(req): Json<CreateShareRequest>,
) -> Response {
    let node = match state.storage.get_node_by_id(&node_id) {
        Ok(n) => n,
        Err(e) => return map_storage_error(e),
    };
    if auth.role != UserRole::Admin && node.owner_id != auth.user_id {
        return (StatusCode::FORBIDDEN, "Only owner or admin can share").into_response();
    }
    let Some(target_kind) = ShareTargetKind::parse(&req.target_kind) else {
        return (StatusCode::BAD_REQUEST, "Invalid target_kind").into_response();
    };
    let Some(permission) = SharePermission::parse(&req.permission) else {
        return (StatusCode::BAD_REQUEST, "Invalid permission").into_response();
    };
    match state.storage.create_share(
        &node_id,
        target_kind,
        &req.target_id,
        permission,
        &auth.user_id,
    ) {
        Ok(share) => (StatusCode::CREATED, Json(share)).into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn delete_share(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path((node_id, share_id)): Path<(String, String)>,
) -> Response {
    let node = match state.storage.get_node_by_id(&node_id) {
        Ok(n) => n,
        Err(e) => return map_storage_error(e),
    };
    if auth.role != UserRole::Admin && node.owner_id != auth.user_id {
        return (StatusCode::FORBIDDEN, "Only owner or admin can unshare").into_response();
    }
    match state.storage.delete_share(&share_id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => map_storage_error(e),
    }
}

#[derive(Debug, Deserialize)]
pub struct AccessFilterRequest {
    pub node_ids: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct AccessFilterResponse {
    pub allowed: Vec<String>,
}

pub async fn check_access_single(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(node_id): Path<String>,
) -> Response {
    match state
        .storage
        .check_node_access(&node_id, &auth.user_id, auth.role, false)
    {
        Ok(true) => StatusCode::OK.into_response(),
        Ok(false) => (StatusCode::FORBIDDEN, "Access denied").into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn filter_accessible_nodes(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(req): Json<AccessFilterRequest>,
) -> Response {
    let mut allowed = Vec::new();
    for nid in req.node_ids {
        if let Ok(true) = state
            .storage
            .check_node_access(&nid, &auth.user_id, auth.role, false)
        {
            allowed.push(nid);
        }
    }
    Json(AccessFilterResponse { allowed }).into_response()
}
