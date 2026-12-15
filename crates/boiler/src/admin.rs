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
}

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
