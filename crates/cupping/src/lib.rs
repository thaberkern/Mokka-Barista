pub mod config;
pub mod extract;
pub mod index;
pub mod jobs;
pub mod worker;

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use mokkabarista_core::{events::JobEvent, model::ExtractedContent};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;

use crate::{config::Config, index::SearchIndex, jobs::JobStore};

#[derive(Clone)]
pub struct AppState {
    pub config: Config,
    pub index: SearchIndex,
    pub jobs: JobStore,
    pub client: Client,
    pub wake: Arc<Notify>,
}

impl AppState {
    pub fn open(config: Config) -> Result<Self, String> {
        let jobs = JobStore::open(&config.index_dir).map_err(|e| format!("jobs db error: {e}"))?;
        let (index, needs_rebuild) =
            SearchIndex::open(&config.index_dir).map_err(|e| format!("index open error: {e}"))?;
        let state = Self {
            config,
            index,
            jobs,
            client: Client::new(),
            wake: Arc::new(Notify::new()),
        };
        if needs_rebuild {
            worker::rebuild_index_from_cache(&state);
        }
        Ok(state)
    }
}

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    #[serde(default)]
    pub q: String,
    #[serde(default = "default_limit")]
    pub limit: usize,
    #[serde(default)]
    pub scope: Option<String>,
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

#[derive(Debug, Serialize)]
pub struct StatusResponse {
    pub indexed: u64,
    pub queued: u64,
    pub failed: u64,
    pub extractors: ExtractorsStatus,
}

#[derive(Debug, Serialize)]
pub struct ExtractorsStatus {
    pub text: bool,
    pub ocr: bool,
    pub pdf: bool,
    pub office: bool,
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
        .route("/status", get(status))
        .route("/events", post(handle_event))
        .route("/search", get(search))
        .route("/extracted/{node_id}", get(get_extracted))
        .route("/index", post(manual_index))
        .with_state(state)
}

async fn healthz() -> impl IntoResponse {
    (StatusCode::OK, "ok")
}

async fn status(State(state): State<AppState>) -> Response {
    match state.jobs.counts() {
        Ok(counts) => Json(StatusResponse {
            indexed: counts.indexed,
            queued: counts.queued,
            failed: counts.failed,
            extractors: ExtractorsStatus {
                text: true,
                ocr: state.config.extract_ocr && extract::image::tesseract_available(),
                pdf: state.config.extract_pdf && extract::pdf::is_available(),
                office: state.config.extract_office,
            },
        })
        .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("status error: {e}")).into_response(),
    }
}

async fn get_extracted(
    State(state): State<AppState>,
    Path(node_id): Path<String>,
) -> Response {
    match state.jobs.get_extracted(&node_id) {
        Ok(Some(row)) => Json(ExtractedContent {
            node_id: row.node_id,
            etag: row.etag,
            body: row.body,
            ocr_text: row.ocr_text,
            photo_text: row.photo_text,
            error: row.error,
        })
        .into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, "not extracted").into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")).into_response(),
    }
}

async fn handle_event(
    State(state): State<AppState>,
    Json(event): Json<JobEvent>,
) -> Response {
    let res = match event {
        JobEvent::FileUpserted {
            node_id,
            path,
            content_type,
            size,
            etag,
        } => state
            .jobs
            .enqueue_upsert(&node_id, &path, &content_type, size, &etag),
        JobEvent::FileDeleted { node_id, path } => state.jobs.enqueue_delete(&node_id, &path),
        JobEvent::NodeMoved {
            node_id, new_path, ..
        } => state.jobs.enqueue_move(&node_id, &new_path),
    };
    if let Err(e) = res {
        return (StatusCode::INTERNAL_SERVER_ERROR, format!("queue error: {e}")).into_response();
    }
    state.wake.notify_one();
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
    let scope = index::SearchScope::parse(q.scope.as_deref());
    match state.index.search_scoped(&q.q, limit, scope) {
        Ok(res) => Json(res).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, format!("invalid query: {e}")).into_response(),
    }
}
