use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use mokkabarista_core::model::UserRole;
use serde::Deserialize;

use crate::{AppState, auth::AuthContext, webdav::map_storage_error};

#[derive(Debug, Deserialize)]
pub struct CreateUserRequest {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub email: String,
    #[serde(default = "default_role")]
    pub role: String,
    #[serde(default = "default_lang")]
    pub lang: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateUserRequest {
    pub role: Option<String>,
    pub active: Option<bool>,
    pub lang: Option<String>,
    pub display_name: Option<String>,
    pub email: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RenameGroupRequest {
    pub name: String,
}

/// Error bodies the web UI maps to messages (409 Conflict).
pub const ERR_SELF_LOCKOUT: &str = "cannot_lock_out_self";
pub const ERR_LAST_ADMIN: &str = "last_admin";

#[derive(Debug, Deserialize)]
pub struct ResetPasswordRequest {
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateGroupRequest {
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct GroupMemberRequest {
    pub user_id: String,
}

#[derive(Debug, Deserialize)]
pub struct ExternalAppRequest {
    pub name: String,
    pub url: String,
    #[serde(default = "default_app_icon")]
    pub icon: String,
    #[serde(default = "default_sort_order")]
    pub sort_order: i32,
}

#[derive(Debug, Deserialize)]
pub struct GroupAppToggleRequest {
    pub enabled: bool,
}

fn default_app_icon() -> String {
    "globe".to_string()
}

fn default_sort_order() -> i32 {
    100
}

fn default_role() -> String {
    "user".to_string()
}

fn default_lang() -> String {
    "en".to_string()
}

fn require_admin(auth: &AuthContext) -> Result<(), Response> {
    if auth.role != UserRole::Admin {
        return Err((StatusCode::FORBIDDEN, "Admin role required").into_response());
    }
    Ok(())
}

pub async fn list_users(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Response {
    if let Err(r) = require_admin(&auth) {
        return r;
    }
    match state.storage.list_users() {
        Ok(users) => Json(users).into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn create_user(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(req): Json<CreateUserRequest>,
) -> Response {
    if let Err(r) = require_admin(&auth) {
        return r;
    }
    let Some(role) = UserRole::parse(&req.role) else {
        return (StatusCode::BAD_REQUEST, "Invalid role").into_response();
    };
    let display = if req.display_name.trim().is_empty() {
        req.username.clone()
    } else {
        req.display_name
    };
    let email = if req.email.trim().is_empty() {
        format!("{}@mokkabarista.local", req.username)
    } else {
        req.email
    };
    match state
        .storage
        .create_user(&req.username, &req.password, &display, &email, role, &req.lang)
    {
        Ok(user) => (StatusCode::CREATED, Json(user)).into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn update_user(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
    Json(req): Json<UpdateUserRequest>,
) -> Response {
    if let Err(r) = require_admin(&auth) {
        return r;
    }
    let role = match req.role {
        Some(ref r) => match UserRole::parse(r) {
            Some(parsed) => Some(parsed),
            None => return (StatusCode::BAD_REQUEST, "Invalid role").into_response(),
        },
        None => None,
    };
    let target = match state.storage.get_user(&id) {
        Ok(Some(u)) => u,
        Ok(None) => return StatusCode::NOT_FOUND.into_response(),
        Err(e) => return map_storage_error(e),
    };
    let loses_admin = (role.is_some() && role != Some(UserRole::Admin)) || req.active == Some(false);
    if loses_admin && target.role == UserRole::Admin && target.active {
        // Admins can't demote or disable themselves, and one admin must stay.
        if id == auth.user_id {
            return (StatusCode::CONFLICT, ERR_SELF_LOCKOUT).into_response();
        }
        match state.storage.count_other_active_admins(&id) {
            Ok(0) => return (StatusCode::CONFLICT, ERR_LAST_ADMIN).into_response(),
            Ok(_) => {}
            Err(e) => return map_storage_error(e),
        }
    }
    if let Err(e) = state.storage.update_user_profile_fields(
        &id,
        req.display_name.as_deref(),
        req.email.as_deref(),
    ) {
        return map_storage_error(e);
    }
    match state
        .storage
        .update_user(&id, role, req.active, req.lang.as_deref())
    {
        Ok(user) => Json(user).into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn reset_password(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
    Json(req): Json<ResetPasswordRequest>,
) -> Response {
    if let Err(r) = require_admin(&auth) {
        return r;
    }
    match state.storage.reset_user_password(&id, &req.password) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn list_groups(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Response {
    if let Err(r) = require_admin(&auth) {
        return r;
    }
    match state.storage.list_groups() {
        Ok(groups) => Json(groups).into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn create_group(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(req): Json<CreateGroupRequest>,
) -> Response {
    if let Err(r) = require_admin(&auth) {
        return r;
    }
    match state.storage.create_group(&req.name) {
        Ok(group) => (StatusCode::CREATED, Json(group)).into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn add_group_member(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(group_id): Path<String>,
    Json(req): Json<GroupMemberRequest>,
) -> Response {
    if let Err(r) = require_admin(&auth) {
        return r;
    }
    match state.storage.add_group_member(&group_id, &req.user_id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn remove_group_member(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path((group_id, user_id)): Path<(String, String)>,
) -> Response {
    if let Err(r) = require_admin(&auth) {
        return r;
    }
    match state.storage.remove_group_member(&group_id, &user_id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn list_apps(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Response {
    if let Err(r) = require_admin(&auth) {
        return r;
    }
    match state.storage.list_all_apps() {
        Ok(apps) => Json(apps).into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn create_app(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(req): Json<ExternalAppRequest>,
) -> Response {
    if let Err(r) = require_admin(&auth) {
        return r;
    }
    match state
        .storage
        .create_external_app(&req.name, &req.url, &req.icon, req.sort_order)
    {
        Ok(app) => (StatusCode::CREATED, Json(app)).into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn update_app(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(app_id): Path<String>,
    Json(req): Json<ExternalAppRequest>,
) -> Response {
    if let Err(r) = require_admin(&auth) {
        return r;
    }
    match state
        .storage
        .update_external_app(&app_id, &req.name, &req.url, &req.icon, req.sort_order)
    {
        Ok(app) => Json(app).into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn delete_app(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(app_id): Path<String>,
) -> Response {
    if let Err(r) = require_admin(&auth) {
        return r;
    }
    match state.storage.delete_external_app(&app_id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn set_group_app(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path((group_id, app_id)): Path<(String, String)>,
    Json(req): Json<GroupAppToggleRequest>,
) -> Response {
    if let Err(r) = require_admin(&auth) {
        return r;
    }
    match state
        .storage
        .set_group_app_enabled(&group_id, &app_id, req.enabled)
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn delete_user(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
) -> Response {
    if let Err(r) = require_admin(&auth) {
        return r;
    }
    if id == auth.user_id {
        return (StatusCode::CONFLICT, ERR_SELF_LOCKOUT).into_response();
    }
    let target = match state.storage.get_user(&id) {
        Ok(Some(u)) => u,
        Ok(None) => return StatusCode::NOT_FOUND.into_response(),
        Err(e) => return map_storage_error(e),
    };
    if target.role == UserRole::Admin && target.active {
        match state.storage.count_other_active_admins(&id) {
            Ok(0) => return (StatusCode::CONFLICT, ERR_LAST_ADMIN).into_response(),
            Ok(_) => {}
            Err(e) => return map_storage_error(e),
        }
    }
    // Files and spaces go to the admin who deletes the account.
    match state.storage.delete_user(&id, &auth.user_id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn rename_group(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(group_id): Path<String>,
    Json(req): Json<RenameGroupRequest>,
) -> Response {
    if let Err(r) = require_admin(&auth) {
        return r;
    }
    match state.storage.rename_group(&group_id, &req.name) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn delete_group(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(group_id): Path<String>,
) -> Response {
    if let Err(r) = require_admin(&auth) {
        return r;
    }
    match state.storage.delete_group(&group_id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => map_storage_error(e),
    }
}

pub async fn overview(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Response {
    if let Err(r) = require_admin(&auth) {
        return r;
    }
    match state.storage.admin_overview() {
        Ok(o) => Json(o).into_response(),
        Err(e) => map_storage_error(e),
    }
}
