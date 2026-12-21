pub mod cache;
pub mod config;
pub mod signer;
pub mod stats;

use std::time::{Duration, Instant};

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use mokkabarista_core::{events::JobEvent, health::ThumbnailHealth};
use reqwest::Client;
use serde::Deserialize;

use crate::{cache::ThumbnailCache, config::Config, signer::build_imagor_url, stats::StatsStore};

#[derive(Clone)]
pub struct AppState {
    pub config: Config,
    pub cache: ThumbnailCache,
    pub stats: StatsStore,
    pub client: Client,
    pub started_at: Instant,
}

#[derive(Debug, Deserialize)]
pub struct ThumbnailQuery {
    pub path: String,
    #[serde(default = "default_dim")]
    pub w: u32,
    #[serde(default = "default_dim")]
    pub h: u32,
    #[serde(default = "default_format")]
    pub format: String,
    #[serde(default = "default_etag")]
    pub etag: String,
}

#[derive(Debug, Deserialize)]
pub struct SourceQuery {
    pub path: String,
}

fn default_dim() -> u32 {
    256
}
fn default_format() -> String {
    "webp".to_string()
}
fn default_etag() -> String {
    "latest".to_string()
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/status", get(status))
        .route("/events", post(handle_event))
        .route("/thumbnails/{node_id}", get(get_thumbnail))
        .route("/internal/source", get(proxy_source))
        .with_state(state)
}

async fn healthz() -> impl IntoResponse {
    (StatusCode::OK, "ok")
}

async fn status(State(state): State<AppState>) -> Response {
    let (cache_files, cache_bytes) = state.cache.disk_usage();
    let snap = state.stats.snapshot();
    let imagor_ping = format!("{}/", state.config.imagor_url.trim_end_matches('/'));
    let imagor_reachable = state
        .client
        .get(&imagor_ping)
        .timeout(Duration::from_secs(2))
        .send()
        .await
        .is_ok();
    Json(ThumbnailHealth {
        cache_files,
        cache_bytes,
        hits: snap.hits,
        misses: snap.misses,
        imagor_errors: snap.imagor_errors,
        last_error_at: snap.last_error_at,
        last_error: snap.last_error,
        imagor_reachable,
        version: Some(env!("CARGO_PKG_VERSION").to_string()),
        uptime_secs: Some(state.started_at.elapsed().as_secs()),
    })
    .into_response()
}

async fn handle_event(
    State(state): State<AppState>,
    Json(event): Json<JobEvent>,
) -> impl IntoResponse {
    match event {
        JobEvent::FileUpserted { node_id, .. } | JobEvent::FileDeleted { node_id, .. } => {
            state.cache.invalidate_node(&node_id);
        }
        JobEvent::NodeMoved { .. } => {}
    }
    StatusCode::NO_CONTENT
}

async fn get_thumbnail(
    State(state): State<AppState>,
    Path(node_id): Path<String>,
    Query(q): Query<ThumbnailQuery>,
) -> Response {
    if !is_supported_image_path(&q.path) {
        return (
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "Unsupported media type for thumbnailing",
        )
            .into_response();
    }

    let w = q.w.clamp(16, 2048);
    let h = q.h.clamp(16, 2048);
    let format = match q.format.to_lowercase().as_str() {
        "png" => "png",
        "jpeg" | "jpg" => "jpeg",
        _ => "webp",
    };

    if let Some(cached) = state.cache.get(&node_id, w, h, format, &q.etag) {
        state.stats.record_hit();
        return image_response(cached, format, "HIT");
    }

    let encoded_path = urlencoding::encode(&q.path);
    let source_url = format!(
        "{}/internal/source?path={encoded_path}",
        state.config.self_url.trim_end_matches('/')
    );
    let imagor_url = build_imagor_url(
        &state.config.imagor_url,
        &state.config.imagor_secret,
        w,
        h,
        format,
        &source_url,
    );

    let resp = match state.client.get(&imagor_url).send().await {
        Ok(r) => r,
        Err(e) => {
            let msg = format!("imagor request failed: {e}");
            state.stats.record_imagor_error(&msg);
            return (StatusCode::BAD_GATEWAY, msg).into_response();
        }
    };

    if !resp.status().is_success() {
        let status = StatusCode::from_u16(resp.status().as_u16())
            .unwrap_or(StatusCode::BAD_GATEWAY);
        state
            .stats
            .record_imagor_error(&format!("imagor returned HTTP {}", status.as_u16()));
        return (status, "imagor returned error").into_response();
    }

    let bytes = match resp.bytes().await {
        Ok(b) => b.to_vec(),
        Err(e) => {
            let msg = format!("failed reading imagor body: {e}");
            state.stats.record_imagor_error(&msg);
            return (StatusCode::BAD_GATEWAY, msg).into_response();
        }
    };

    state.stats.record_miss();
    let _ = state.cache.put(&node_id, w, h, format, &q.etag, &bytes);
    image_response(bytes, format, "MISS")
}

async fn proxy_source(
    State(state): State<AppState>,
    Query(q): Query<SourceQuery>,
) -> Response {
    let rel = if q.path.starts_with('/') {
        q.path.clone()
    } else {
        format!("/{}", q.path)
    };
    let url = format!(
        "{}/dav{rel}",
        state.config.boiler_url.trim_end_matches('/')
    );
    let resp = match state
        .client
        .get(&url)
        .bearer_auth(&state.config.boiler_auth_token)
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                format!("boiler source request failed: {e}"),
            )
                .into_response();
        }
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
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            format!("failed reading boiler body: {e}"),
        )
            .into_response(),
    }
}

fn image_response(bytes: Vec<u8>, format: &str, cache_status: &'static str) -> Response {
    let mut res = (StatusCode::OK, bytes).into_response();
    let ctype = match format {
        "png" => "image/png",
        "jpeg" => "image/jpeg",
        _ => "image/webp",
    };
    res.headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(ctype));
    res.headers_mut()
        .insert("x-cache", HeaderValue::from_static(cache_status));
    res
}

fn is_supported_image_path(path: &str) -> bool {
    let lower = path.to_lowercase();
    [
        ".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp", ".tiff", ".tif", ".avif", ".svg", ".pdf",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext))
}
