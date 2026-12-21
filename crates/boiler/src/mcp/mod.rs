pub mod drive;
pub mod notes;
pub mod registry;
pub mod tasks;

use std::time::Instant;

use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use mokkabarista_core::model::{TokensListResponse, UserRole};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    AppState,
    auth::AuthContext,
    mcp::registry::{McpContext, McpRegistry},
    storage::StorageError,
};

const MCP_PROTOCOL_VERSION: &str = "2025-03-26";

#[derive(Debug, Deserialize)]
pub struct JsonRpcRequest {
    jsonrpc: String,
    #[serde(default)]
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Debug, Deserialize)]
pub struct CreateTokenRequest {
    pub name: String,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub expires_in_days: Option<u64>,
}

#[derive(Debug, Deserialize, Default)]
pub struct UserAuditQuery {
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, Default)]
pub struct AdminAuditQuery {
    #[serde(default)]
    pub limit: Option<usize>,
    #[serde(default)]
    pub user_id: Option<String>,
    #[serde(default)]
    pub tool: Option<String>,
}

fn jsonrpc_ok(id: Value, result: Value) -> Response {
    Json(json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    }))
    .into_response()
}

fn jsonrpc_err(id: Value, code: i64, message: impl Into<String>) -> Response {
    Json(json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message.into(),
        }
    }))
    .into_response()
}

fn extract_host_from_origin(origin: &str) -> Option<&str> {
    let rest = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))?;
    let host_port = rest.split('/').next()?;
    Some(host_port.split(':').next().unwrap_or(host_port))
}

fn check_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else {
        return true;
    };
    let Some(origin_host) = extract_host_from_origin(origin) else {
        return false;
    };
    let Some(host_hdr) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) else {
        return matches!(origin_host, "localhost" | "127.0.0.1");
    };
    let req_host = host_hdr.split(':').next().unwrap_or(host_hdr);
    origin_host.eq_ignore_ascii_case(req_host)
}

pub async fn mcp_get() -> Response {
    (StatusCode::METHOD_NOT_ALLOWED, "GET /mcp not supported").into_response()
}

pub async fn mcp_delete() -> Response {
    StatusCode::NO_CONTENT.into_response()
}

pub async fn mcp_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<JsonRpcRequest>,
) -> Response {
    if !check_origin(&headers) {
        return (StatusCode::FORBIDDEN, "Origin not allowed").into_response();
    }

    let Some(auth_hdr) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    else {
        return (StatusCode::UNAUTHORIZED, "Missing Authorization header").into_response();
    };
    let Some(secret) = auth_hdr.strip_prefix("Bearer ").map(str::trim) else {
        return (StatusCode::UNAUTHORIZED, "Expected Bearer PAT").into_response();
    };
    let (user, token) = match state.storage.authenticate_pat(secret) {
        Ok(Some(pair)) => pair,
        Ok(None) => return (StatusCode::UNAUTHORIZED, "Invalid or expired PAT").into_response(),
        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, "Auth error").into_response(),
    };
    match state.storage.user_has_mcp(&user.id, user.role) {
        Ok(true) => {}
        Ok(false) => {
            return (StatusCode::FORBIDDEN, "MCP access is disabled for your account").into_response();
        }
        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, "MCP check failed").into_response(),
    }

    if req.jsonrpc != "2.0" {
        return jsonrpc_err(req.id.unwrap_or(Value::Null), -32600, "Invalid JSON-RPC version");
    }

    // Notifications (no id)
    if req.id.is_none() || req.method.starts_with("notifications/") {
        return StatusCode::ACCEPTED.into_response();
    }
    let id = req.id.unwrap_or(Value::Null);

    let session_id = headers
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    let registry = McpRegistry::default_registry();
    let ctx = McpContext {
        state: state.clone(),
        user: user.clone(),
        token: token.clone(),
        client: reqwest::Client::new(),
    };

    let mut resp = match req.method.as_str() {
        "initialize" => jsonrpc_ok(
            id,
            json!({
                "protocolVersion": MCP_PROTOCOL_VERSION,
                "capabilities": {
                    "tools": { "listChanged": false }
                },
                "serverInfo": {
                    "name": "mokka-barista",
                    "version": env!("CARGO_PKG_VERSION"),
                }
            }),
        ),
        "ping" => jsonrpc_ok(id, json!({})),
        "tools/list" => {
            let tools = registry.list_tools(&ctx);
            jsonrpc_ok(id, json!({ "tools": tools }))
        }
        "tools/call" => {
            let Some(tool_name) = req.params.get("name").and_then(|v| v.as_str()) else {
                return jsonrpc_err(id, -32602, "Missing tool 'name'");
            };
            let arguments = req
                .params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let started = Instant::now();
            match registry.call_tool(&ctx, tool_name, arguments).await {
                Ok(res) => {
                    let dur = started.elapsed().as_millis() as u64;
                    let err_summary = if res.is_error {
                        res.content.first().and_then(|c| match c {
                            registry::McpContent::Text { text } => Some(text.as_str()),
                            _ => None,
                        })
                    } else {
                        None
                    };
                    state.storage.record_mcp_audit(
                        &user.id,
                        &token.id,
                        &token.name,
                        tool_name,
                        &res.target,
                        !res.is_error,
                        err_summary,
                        dur,
                    );
                    jsonrpc_ok(
                        id,
                        json!({
                            "content": res.content,
                            "isError": res.is_error,
                        }),
                    )
                }
                Err(err) => {
                    let dur = started.elapsed().as_millis() as u64;
                    state.storage.record_mcp_audit(
                        &user.id,
                        &token.id,
                        &token.name,
                        tool_name,
                        &err.target,
                        false,
                        Some(&err.message),
                        dur,
                    );
                    jsonrpc_ok(
                        id,
                        json!({
                            "content": [{ "type": "text", "text": err.message }],
                            "isError": true,
                        }),
                    )
                }
            }
        }
        other => jsonrpc_err(id, -32601, format!("Method not found: {other}")),
    };

    if let Ok(hv) = HeaderValue::from_str(&session_id) {
        resp.headers_mut().insert("mcp-session-id", hv);
    }
    resp.headers_mut().insert(
        "mcp-protocol-version",
        HeaderValue::from_static(MCP_PROTOCOL_VERSION),
    );
    resp
}

pub async fn list_tokens(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Response {
    match state.storage.user_has_mcp(&auth.user_id, auth.role) {
        Ok(true) => {}
        Ok(false) => return (StatusCode::FORBIDDEN, "MCP disabled").into_response(),
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
    let user = match state.storage.get_user(&auth.user_id) {
        Ok(Some(u)) => u,
        _ => return StatusCode::UNAUTHORIZED.into_response(),
    };
    let registry = McpRegistry::default_registry();
    let available_scopes = registry.available_scopes_for_user(&state, &user);
    match state.storage.list_api_tokens(&auth.user_id) {
        Ok(tokens) => Json(TokensListResponse {
            tokens,
            available_scopes,
        })
        .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("{e:?}")).into_response(),
    }
}

pub async fn create_token(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(req): Json<CreateTokenRequest>,
) -> Response {
    match state.storage.user_has_mcp(&auth.user_id, auth.role) {
        Ok(true) => {}
        Ok(false) => return (StatusCode::FORBIDDEN, "MCP disabled").into_response(),
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
    let user = match state.storage.get_user(&auth.user_id) {
        Ok(Some(u)) => u,
        _ => return StatusCode::UNAUTHORIZED.into_response(),
    };
    let registry = McpRegistry::default_registry();
    let allowed = registry.available_scopes_for_user(&state, &user);
    let mut clean_scopes = Vec::new();
    for s in &req.scopes {
        let trimmed = s.trim();
        if allowed.iter().any(|a| a == trimmed) && !clean_scopes.iter().any(|x| x == trimmed) {
            clean_scopes.push(trimmed.to_string());
        }
    }
    if clean_scopes.is_empty() {
        return (StatusCode::BAD_REQUEST, "At least one valid scope is required").into_response();
    }
    match state
        .storage
        .create_api_token(&auth.user_id, &req.name, &clean_scopes, req.expires_in_days)
    {
        Ok(created) => (StatusCode::CREATED, Json(created)).into_response(),
        Err(StorageError::InvalidPath(m)) => (StatusCode::BAD_REQUEST, m).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("{e:?}")).into_response(),
    }
}

pub async fn delete_token(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(token_id): Path<String>,
) -> Response {
    match state.storage.delete_api_token(&auth.user_id, &token_id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(StorageError::NotFound(_)) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("{e:?}")).into_response(),
    }
}

pub async fn list_my_audit(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<UserAuditQuery>,
) -> Response {
    let limit = q.limit.unwrap_or(50);
    match state
        .storage
        .list_mcp_audit(Some(&auth.user_id), None, limit)
    {
        Ok(rows) => Json(rows).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("{e:?}")).into_response(),
    }
}

pub async fn list_admin_audit(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<AdminAuditQuery>,
) -> Response {
    if auth.role != UserRole::Admin {
        return (StatusCode::FORBIDDEN, "Admin role required").into_response();
    }
    let limit = q.limit.unwrap_or(100);
    let user_filter = q.user_id.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let tool_filter = q.tool.as_deref().map(str::trim).filter(|s| !s.is_empty());
    match state.storage.list_mcp_audit(user_filter, tool_filter, limit) {
        Ok(rows) => Json(rows).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("{e:?}")).into_response(),
    }
}
