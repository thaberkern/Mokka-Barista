pub mod config;
pub mod index;

use axum::{
    Json, Router,
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use mokkabarista_core::events::JobEvent;
use reqwest::Client;
use serde::Deserialize;

use crate::{config::Config, index::SearchIndex};

#[derive(Clone)]
pub struct AppState {
    pub config: Config,
    pub index: SearchIndex,
    pub client: Client,
}

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    #[serde(default)]
    pub q: String,
    #[serde(default = "default_limit")]
    pub limit: usize,
}

#[derive(Debug, Deserialize)]
pub struct IndexDocRequest {
    pub node_id: String,
    pub path: String,
    #[serde(default = "default_ctype")]
    pub content_type: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub body: String,
}

fn default_limit() -> usize {
    20
}
fn default_ctype() -> String {
    "text/plain".to_string()
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/events", post(handle_event))
        .route("/search", get(search))
        .route("/index", post(manual_index))
        .with_state(state)
}

async fn healthz() -> impl IntoResponse {
    (StatusCode::OK, "ok")
}

async fn handle_event(
    State(state): State<AppState>,
    Json(event): Json<JobEvent>,
) -> Response {
    match event {
        JobEvent::FileUpserted {
            node_id,
            path,
            content_type,
            size,
            ..
        } => {
            let body = if is_text_extractable(&content_type, &path)
                && size <= state.config.max_index_bytes
            {
                fetch_text_from_boiler(&state, &path).await
            } else {
                String::new()
            };
            if let Err(e) = state
                .index
                .upsert(&node_id, &path, &content_type, size, &body)
            {
                return (StatusCode::INTERNAL_SERVER_ERROR, format!("index error: {e}"))
                    .into_response();
            }
        }
        JobEvent::FileDeleted { node_id, .. } => {
            if let Err(e) = state.index.delete(&node_id) {
                return (StatusCode::INTERNAL_SERVER_ERROR, format!("index error: {e}"))
                    .into_response();
            }
        }
        JobEvent::NodeMoved {
            node_id, new_path, ..
        } => {
            let body = fetch_text_from_boiler(&state, &new_path).await;
            if let Err(e) = state.index.upsert(
                &node_id,
                &new_path,
                "application/octet-stream",
                body.len() as u64,
                &body,
            ) {
                return (StatusCode::INTERNAL_SERVER_ERROR, format!("index error: {e}"))
                    .into_response();
            }
        }
    }
    StatusCode::NO_CONTENT.into_response()
}

async fn manual_index(
    State(state): State<AppState>,
    Json(req): Json<IndexDocRequest>,
) -> Response {
    match state.index.upsert(
        &req.node_id,
        &req.path,
        &req.content_type,
        req.size,
        &req.body,
    ) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("index error: {e}")).into_response(),
    }
}

async fn search(State(state): State<AppState>, Query(q): Query<SearchQuery>) -> Response {
    let limit = q.limit.clamp(1, 100);
    match state.index.search(&q.q, limit) {
        Ok(res) => Json(res).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, format!("invalid query: {e}")).into_response(),
    }
}

async fn fetch_text_from_boiler(state: &AppState, path: &str) -> String {
    let rel = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };
    let url = format!("{}/dav{rel}", state.config.boiler_url.trim_end_matches('/'));
    let Ok(resp) = state
        .client
        .get(&url)
        .bearer_auth(&state.config.boiler_auth_token)
        .send()
        .await
    else {
        return String::new();
    };
    if !resp.status().is_success() {
        return String::new();
    }
    match resp.bytes().await {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(_) => String::new(),
    }
}

fn is_text_extractable(content_type: &str, path: &str) -> bool {
    let ct = content_type.to_lowercase();
    if ct.starts_with("text/")
        || ct == "application/json"
        || ct == "application/xml"
        || ct == "application/javascript"
    {
        return true;
    }
    let lower = path.to_lowercase();
    [
        ".txt", ".md", ".markdown", ".json", ".xml", ".yaml", ".yml", ".toml", ".csv", ".rs",
        ".log", ".ini", ".conf",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext))
}
