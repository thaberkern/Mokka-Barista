pub mod config;
pub mod extract;
pub mod index;
pub mod jobs;
pub mod vectors;
pub mod worker;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use mokkabarista_core::{
    events::JobEvent,
    health::{
        ExtractorFlags, IndexingHealth, RebuildIndexResult, RebuildVisualResult, RetryIndexResult,
    },
    model::ExtractedContent,
};
use reqwest::Client;
use serde::Deserialize;
use tokio::sync::Notify;

use crate::{
    config::Config,
    index::{SearchHit, SearchIndex, SearchResponse, SearchScope},
    jobs::JobStore,
    vectors::VectorStore,
};

#[derive(Clone)]
pub struct AppState {
    pub config: Config,
    pub index: SearchIndex,
    pub jobs: JobStore,
    pub vectors: VectorStore,
    pub client: Client,
    pub wake: Arc<Notify>,
    pub started_at: Instant,
}

impl AppState {
    pub fn open(config: Config) -> Result<Self, String> {
        let jobs = JobStore::open(&config.index_dir).map_err(|e| format!("jobs db error: {e}"))?;
        let (index, needs_rebuild) =
            SearchIndex::open(&config.index_dir).map_err(|e| format!("index open error: {e}"))?;
        let vectors = VectorStore::new();
        if let Ok(rows) = jobs.list_all_embeddings() {
            for (node_id, _model_id, blob) in rows {
                let v = vectors::decode_f16_vec(&blob);
                if !v.is_empty() {
                    vectors.upsert(node_id, v);
                }
            }
        }
        let state = Self {
            config,
            index,
            jobs,
            vectors,
            client: Client::new(),
            wake: Arc::new(Notify::new()),
            started_at: Instant::now(),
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
pub struct SimilarQuery {
    #[serde(default = "default_similar_limit")]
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
fn default_similar_limit() -> usize {
    24
}
fn default_ctype() -> String {
    "text/plain".to_string()
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/status", get(status))
        .route("/admin/retry-failed", post(retry_failed))
        .route("/admin/rebuild", post(rebuild_index))
        .route("/admin/rebuild-visual", post(rebuild_visual))
        .route("/events", post(handle_event))
        .route("/search", get(search))
        .route("/similar/{node_id}", get(similar_photos))
        .route("/extracted/{node_id}", get(get_extracted))
        .route("/index", post(manual_index))
        .with_state(state)
}

async fn healthz() -> impl IntoResponse {
    (StatusCode::OK, "ok")
}

async fn status(State(state): State<AppState>) -> Response {
    let counts = match state.jobs.counts() {
        Ok(c) => c,
        Err(e) => {
            return (StatusCode::INTERNAL_SERVER_ERROR, format!("status error: {e}"))
                .into_response();
        }
    };
    let recent_failures = state.jobs.recent_failures(20).unwrap_or_default();
    let ocr_enabled = state.config.extract_ocr && extract::image::tesseract_available();
    let (visual_indexed, visual_pending, visual_failed, visual_model) = state
        .jobs
        .visual_counts()
        .unwrap_or((0, 0, 0, None));
    Json(IndexingHealth {
        indexed: counts.indexed,
        queued: counts.queued,
        queued_due: counts.queued_due,
        queued_backoff: counts.queued_backoff,
        failed: counts.failed,
        workers: state.config.extract_workers as u32,
        extractors: ExtractorFlags {
            text: true,
            ocr: ocr_enabled,
            pdf: state.config.extract_pdf && extract::pdf::is_available(),
            office: state.config.extract_office,
            visual: state.config.extract_visual,
        },
        ocr_languages: if ocr_enabled {
            Some(state.config.ocr_languages.clone())
        } else {
            None
        },
        db_size_bytes: state.jobs.db_size_bytes(),
        recent_failures,
        visual_model,
        visual_indexed,
        visual_pending,
        visual_failed,
        version: Some(env!("CARGO_PKG_VERSION").to_string()),
        uptime_secs: Some(state.started_at.elapsed().as_secs()),
    })
    .into_response()
}

async fn retry_failed(State(state): State<AppState>) -> Response {
    match state.jobs.retry_failed() {
        Ok(requeued) => {
            if requeued > 0 {
                state.wake.notify_one();
            }
            Json(RetryIndexResult { requeued }).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("retry error: {e}")).into_response(),
    }
}

async fn rebuild_index(State(state): State<AppState>) -> Response {
    if let Err(e) = state.index.clear_all() {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("index clear error: {e}"),
        )
            .into_response();
    }
    if let Err(e) = state.jobs.clear_for_rebuild() {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("jobs clear error: {e}"),
        )
            .into_response();
    }
    state.vectors.clear();
    Json(RebuildIndexResult { started: true }).into_response()
}

async fn rebuild_visual(State(state): State<AppState>) -> Response {
    if let Err(e) = state.jobs.clear_embeddings() {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("embeddings clear error: {e}"),
        )
            .into_response();
    }
    state.vectors.clear();
    Json(RebuildVisualResult { started: true }).into_response()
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

#[derive(serde::Serialize)]
struct EmbedTextReq<'a> {
    text: &'a str,
}

#[derive(Deserialize)]
struct EmbedTextResp {
    vector: Vec<f32>,
}

async fn embed_query_text(state: &AppState, query: &str) -> Option<Vec<f32>> {
    if !state.config.extract_visual || state.vectors.is_empty() || query.trim().is_empty() {
        return None;
    }
    let url = format!("{}/embed/text", state.config.vision_url.trim_end_matches('/'));
    let resp = state
        .client
        .post(&url)
        .timeout(Duration::from_secs(state.config.vision_timeout_secs.min(10)))
        .json(&EmbedTextReq { text: query })
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let parsed: EmbedTextResp = resp.json().await.ok()?;
    if parsed.vector.is_empty() {
        None
    } else {
        Some(parsed.vector)
    }
}

fn enrich_visual_hits(state: &AppState, raw: Vec<(String, f32)>) -> Vec<SearchHit> {
    let mut hits = Vec::with_capacity(raw.len());
    for (node_id, score) in raw {
        if let Ok(Some(row)) = state.jobs.get_extracted(&node_id) {
            if row.path.is_empty() {
                continue;
            }
            let name = row.path.rsplit('/').next().unwrap_or(&row.path).to_string();
            hits.push(SearchHit {
                node_id,
                path: row.path,
                name,
                content_type: row.content_type,
                size: row.size,
                score,
                matched_in: vec!["visual".to_string()],
                snippet: None,
            });
        }
    }
    hits
}

fn merge_hybrid_hits(
    text_hits: Vec<SearchHit>,
    visual_hits: Vec<SearchHit>,
    limit: usize,
) -> Vec<SearchHit> {
    const K: f32 = 60.0;
    let mut by_id: HashMap<String, (SearchHit, f32)> = HashMap::new();
    for (rank, hit) in text_hits.into_iter().enumerate() {
        // Give exact text/name matches a slight boost over pure visual rank.
        let rrf = 1.2 / (K + rank as f32 + 1.0);
        by_id.insert(hit.node_id.clone(), (hit, rrf));
    }
    for (rank, hit) in visual_hits.into_iter().enumerate() {
        let rrf = 1.0 / (K + rank as f32 + 1.0);
        if let Some((existing, score)) = by_id.get_mut(&hit.node_id) {
            *score += rrf;
            if !existing.matched_in.iter().any(|m| m == "visual") {
                existing.matched_in.push("visual".to_string());
            }
        } else {
            by_id.insert(hit.node_id.clone(), (hit, rrf));
        }
    }
    let mut merged: Vec<(SearchHit, f32)> = by_id.into_values().collect();
    merged.sort_by(|a, b| b.1.total_cmp(&a.1));
    merged.truncate(limit);
    merged.into_iter().map(|(h, _)| h).collect()
}

async fn search(State(state): State<AppState>, Query(q): Query<SearchQuery>) -> Response {
    let limit = q.limit.clamp(1, 100);
    let scope = SearchScope::parse(q.scope.as_deref());

    if scope == SearchScope::Visual {
        let Some(qvec) = embed_query_text(&state, &q.q).await else {
            return Json(SearchResponse {
                query: q.q.trim().to_string(),
                total: 0,
                hits: Vec::new(),
            })
            .into_response();
        };
        let raw = state
            .vectors
            .search(&qvec, state.config.vision_min_score, limit, None);
        let hits = enrich_visual_hits(&state, raw);
        let total = hits.len();
        return Json(SearchResponse {
            query: q.q.trim().to_string(),
            total,
            hits,
        })
        .into_response();
    }

    let text_res = match state.index.search_scoped(&q.q, limit, scope) {
        Ok(res) => res,
        Err(e) => return (StatusCode::BAD_REQUEST, format!("invalid query: {e}")).into_response(),
    };

    if scope == SearchScope::All && state.config.extract_visual {
        if let Some(qvec) = embed_query_text(&state, &q.q).await {
            let raw = state
                .vectors
                .search(&qvec, state.config.vision_min_score, limit, None);
            let visual_hits = enrich_visual_hits(&state, raw);
            if !visual_hits.is_empty() {
                let hits = merge_hybrid_hits(text_res.hits, visual_hits, limit);
                let total = hits.len();
                return Json(SearchResponse {
                    query: text_res.query,
                    total,
                    hits,
                })
                .into_response();
            }
        }
    }

    Json(text_res).into_response()
}

async fn similar_photos(
    State(state): State<AppState>,
    Path(node_id): Path<String>,
    Query(q): Query<SimilarQuery>,
) -> Response {
    let limit = q.limit.clamp(1, 100);
    let Some(vec) = state.vectors.get(&node_id) else {
        return Json(SearchResponse {
            query: node_id,
            total: 0,
            hits: Vec::new(),
        })
        .into_response();
    };
    let raw = state.vectors.search(
        &vec,
        state.config.vision_similar_min_score,
        limit,
        Some(&node_id),
    );
    let hits = enrich_visual_hits(&state, raw);
    let total = hits.len();
    Json(SearchResponse {
        query: node_id,
        total,
        hits,
    })
    .into_response()
}
