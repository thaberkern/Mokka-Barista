//! Trash, ZIP download and storage usage for the web UI.

use std::collections::HashSet;
use std::io::Write;

use axum::{
    Extension, Json,
    body::Body,
    extract::{Path, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use mokkabarista_core::events::JobEvent;
use mokkabarista_core::model::{NodeMetadata, TrashEntry};
use serde::{Deserialize, Serialize};

use crate::{
    AppState,
    auth::AuthContext,
    storage::{is_trash_path, normalize_path},
    webdav::map_storage_error,
};

#[derive(Debug, Deserialize)]
pub struct PathsRequest {
    pub paths: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct TrashResult {
    pub items: Vec<TrashEntry>,
    /// Paths that could not be moved (missing, protected or no access).
    pub failed: Vec<String>,
}

fn emit_deleted(state: &AppState, files: Vec<NodeMetadata>) {
    for f in files {
        state.events.emit(JobEvent::FileDeleted { node_id: f.id, path: f.path });
    }
}

fn emit_upserted(state: &AppState, files: Vec<NodeMetadata>) {
    for f in files {
        state.events.emit(JobEvent::FileUpserted {
            node_id: f.id,
            path: f.path,
            content_type: f.content_type,
            size: f.size,
            etag: f.etag,
        });
    }
}

/// `GET /api/trash`: the caller's trash, newest first.
pub async fn list_trash(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> Response {
    match state.storage.list_trash(&auth.user_id) {
        Ok(items) => Json(items).into_response(),
        Err(e) => map_storage_error(e),
    }
}

/// `POST /api/trash`: moves paths to the trash (needs write access).
pub async fn trash_paths(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(req): Json<PathsRequest>,
) -> Response {
    let mut items = Vec::new();
    let mut failed = Vec::new();
    for raw in req.paths {
        let allowed = state
            .storage
            .get_node(&raw)
            .ok()
            .filter(|n| !is_trash_path(&n.path))
            .map(|n| {
                state
                    .storage
                    .check_node_access(&n.id, &auth.user_id, auth.role, true)
                    .unwrap_or(false)
            })
            .unwrap_or(false);
        if !allowed {
            failed.push(raw);
            continue;
        }
        match state.storage.trash_node(&raw, &auth.user_id) {
            Ok((entry, files)) => {
                emit_deleted(&state, files);
                items.push(entry);
            }
            Err(_) => failed.push(raw),
        }
    }
    let status = if items.is_empty() && !failed.is_empty() { StatusCode::CONFLICT } else { StatusCode::OK };
    (status, Json(TrashResult { items, failed })).into_response()
}

/// `POST /api/trash/{id}/restore`
pub async fn restore(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
) -> Response {
    match state.storage.restore_trash(&id, &auth.user_id, auth.role) {
        Ok((node, files)) => {
            emit_upserted(&state, files);
            Json(node).into_response()
        }
        Err(e) => map_storage_error(e),
    }
}

/// `DELETE /api/trash/{id}`: delete for good.
pub async fn purge(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
) -> Response {
    match state.storage.purge_trash(&id, &auth.user_id, auth.role) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => map_storage_error(e),
    }
}

/// `DELETE /api/trash`: empty the caller's trash.
pub async fn empty(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> Response {
    match state.storage.empty_trash(&auth.user_id) {
        Ok(n) => Json(serde_json::json!({ "purged": n })).into_response(),
        Err(e) => map_storage_error(e),
    }
}

/// `GET /api/me/usage`: bytes and number of files the caller owns.
pub async fn usage(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> Response {
    match state.storage.usage_for_user(&auth.user_id) {
        Ok((bytes, files)) => Json(serde_json::json!({ "bytes": bytes, "files": files })).into_response(),
        Err(e) => map_storage_error(e),
    }
}

/// Already compressed formats are stored, everything else deflated.
fn is_compressed(name: &str) -> bool {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "avif" | "heic" | "mp4" | "mov" | "mkv" | "webm" | "mp3" | "m4a"
            | "ogg" | "flac" | "zip" | "gz" | "tgz" | "bz2" | "xz" | "7z" | "rar" | "docx" | "xlsx" | "pptx"
            | "odt" | "ods" | "odp" | "odg" | "pdf"
    )
}

/// `POST /api/zip`: streams a ZIP of the given files and folders.
pub async fn zip_download(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(req): Json<PathsRequest>,
) -> Response {
    if req.paths.is_empty() {
        return (StatusCode::BAD_REQUEST, "No paths").into_response();
    }
    let mut entries = Vec::new();
    let mut top_names = Vec::new();
    for raw in &req.paths {
        let Ok(path) = normalize_path(raw) else {
            return (StatusCode::BAD_REQUEST, "Invalid path").into_response();
        };
        let node = match state.storage.get_node(&path) {
            Ok(n) if !is_trash_path(&n.path) && path != "/" => n,
            Ok(_) => return StatusCode::NOT_FOUND.into_response(),
            Err(e) => return map_storage_error(e),
        };
        if !state
            .storage
            .check_node_access(&node.id, &auth.user_id, auth.role, false)
            .unwrap_or(false)
        {
            return (StatusCode::FORBIDDEN, "Read access denied").into_response();
        }
        top_names.push(node.name.clone());
        match state.storage.zip_entries(&path) {
            Ok(e) => entries.extend(e),
            Err(e) => return map_storage_error(e),
        }
    }

    let tmp = state.storage.tmp_dir().join(format!("zip-{}", uuid::Uuid::new_v4()));
    let build_path = tmp.clone();
    let built = tokio::task::spawn_blocking(move || -> std::io::Result<std::fs::File> {
        use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};
        let mut zw = ZipWriter::new(std::fs::File::create(&build_path)?);
        let mut seen = HashSet::new();
        for (name, blob) in entries {
            if !seen.insert(name.clone()) {
                continue;
            }
            let method = if is_compressed(&name) { CompressionMethod::Stored } else { CompressionMethod::Deflated };
            let opts = SimpleFileOptions::default().compression_method(method).large_file(true);
            match blob {
                None => zw.add_directory(name.trim_end_matches('/'), opts).map_err(std::io::Error::other)?,
                Some(p) => {
                    zw.start_file(name, opts).map_err(std::io::Error::other)?;
                    let mut src = std::fs::File::open(p)?;
                    std::io::copy(&mut src, &mut zw)?;
                }
            }
        }
        let mut file = zw.finish().map_err(std::io::Error::other)?;
        file.flush()?;
        let file = std::fs::File::open(&build_path)?;
        // Unlink now; the open handle keeps the data until the stream ends.
        let _ = std::fs::remove_file(&build_path);
        Ok(file)
    })
    .await;
    let file = match built {
        Ok(Ok(f)) => f,
        _ => {
            let _ = std::fs::remove_file(&tmp);
            return (StatusCode::INTERNAL_SERVER_ERROR, "Could not build archive").into_response();
        }
    };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let stream = tokio_util::io::ReaderStream::new(tokio::fs::File::from_std(file));
    let name = if top_names.len() == 1 {
        format!("{}.zip", top_names[0])
    } else {
        "download.zip".to_string()
    };
    let mut res = Response::new(Body::from_stream(stream));
    let h = res.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/zip"));
    if let Ok(v) = HeaderValue::from_str(&len.to_string()) {
        h.insert(header::CONTENT_LENGTH, v);
    }
    let ascii: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || ".-_ ()".contains(c) { c } else { '_' }).collect();
    let disposition = format!(
        "attachment; filename=\"{ascii}\"; filename*=UTF-8''{}",
        percent_encoding::utf8_percent_encode(&name, percent_encoding::NON_ALPHANUMERIC)
    );
    if let Ok(v) = HeaderValue::from_str(&disposition) {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    res
}

#[derive(Debug, Deserialize)]
pub struct PathQuery {
    pub path: String,
}

/// `GET /api/image-meta?path=`: dimensions and EXIF data (camera,
/// exposure, GPS) of an image the caller may read.
pub async fn image_meta(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    axum::extract::Query(q): axum::extract::Query<PathQuery>,
) -> Response {
    let node = match state.storage.get_node(&q.path) {
        Ok(n) if !is_trash_path(&n.path) && matches!(n.kind, mokkabarista_core::model::NodeKind::File) => n,
        Ok(_) => return StatusCode::NOT_FOUND.into_response(),
        Err(e) => return map_storage_error(e),
    };
    if !state
        .storage
        .check_node_access(&node.id, &auth.user_id, auth.role, false)
        .unwrap_or(false)
    {
        return (StatusCode::FORBIDDEN, "Read access denied").into_response();
    }
    let blob = state.storage.blob_path(&node.id);
    match tokio::task::spawn_blocking(move || crate::image_meta::read_image_meta(&blob)).await {
        Ok(meta) => Json(meta).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
