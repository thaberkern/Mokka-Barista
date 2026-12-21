use std::collections::{BTreeMap, HashSet};

use axum::{
    Extension, Json,
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use mokkabarista_core::model::{
    NodeKind, NodeMetadata, PhotoStreamItem, PhotoStreamPage, PhotoTimelineBucket,
};
use rusqlite::params;
use serde::Deserialize;

use crate::{
    AppState,
    auth::{AuthContext, require_app},
    storage::{is_trash_path, parse_iso_datetime_unix},
};

#[derive(Debug, Deserialize, Default)]
pub struct PhotosQuery {
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub recursive: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default)]
    pub jump_month: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct TimelineQuery {
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub recursive: Option<String>,
}

fn is_truthy(v: Option<&str>) -> bool {
    matches!(
        v.map(str::trim).unwrap_or("").to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

fn normalize_dir_path(raw: Option<&str>) -> String {
    let s = raw.unwrap_or("/").trim();
    if s.is_empty() || s == "/" {
        return "/".to_string();
    }
    let with_lead = if s.starts_with('/') {
        s.to_string()
    } else {
        format!("/{s}")
    };
    with_lead.trim_end_matches('/').to_string()
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

fn ts_to_ymd(ts: i64) -> (i32, u32, u32) {
    let (y, m, d) = civil_from_days(ts.div_euclid(86_400));
    (y as i32, m, d)
}

fn jump_month_end_ts(ym: &str) -> Option<i64> {
    let t = ym.trim();
    if t.len() != 7 || t.as_bytes()[4] != b'-' {
        return None;
    }
    let y: i32 = t[0..4].parse().ok()?;
    let m: u32 = t[5..7].parse().ok()?;
    if !(1..=12).contains(&m) {
        return None;
    }
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    let next_month_start = parse_iso_datetime_unix(&format!("{ny:04}-{nm:02}-01 00:00:00"))?;
    Some(next_month_start - 1)
}

fn parse_cursor(raw: &str) -> Option<(i64, String)> {
    let (ts_s, id) = raw.split_once(':')?;
    let ts: i64 = ts_s.parse().ok()?;
    if id.is_empty() {
        return None;
    }
    Some((ts, id.to_string()))
}

struct MediaRow {
    id: String,
    path: String,
    name: String,
    content_type: String,
    size: u64,
    etag: String,
    kind: String,
    width: Option<u32>,
    height: Option<u32>,
    timestamp: i64,
}

fn collect_accessible_media(
    state: &AppState,
    auth: &AuthContext,
    dir_path: &str,
    recursive: bool,
) -> Result<(Vec<MediaRow>, u64, Vec<NodeMetadata>), StatusCode> {
    if is_trash_path(dir_path) {
        return Err(StatusCode::NOT_FOUND);
    }
    let dir_node = state
        .storage
        .get_node(dir_path)
        .map_err(|_| StatusCode::NOT_FOUND)?;
    if dir_node.kind != NodeKind::Directory {
        return Err(StatusCode::BAD_REQUEST);
    }
    if dir_path != "/" {
        let can_read = state
            .storage
            .check_node_access(&dir_node.id, &auth.user_id, auth.role, false)
            .unwrap_or(false);
        if !can_read {
            return Err(StatusCode::FORBIDDEN);
        }
    }

    let raw_rows: Vec<(String, String, String, String, i64, String, String, i64, Option<i64>, Option<i64>, Option<i64>, i64, i64)> = {
        let conn = state.storage.conn.lock().unwrap();
        if recursive {
            if dir_path == "/" {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, path, name, kind, size, content_type, etag, updated_at, taken_at, media_width, media_height, created_at, COALESCE(taken_at, updated_at)
                         FROM nodes
                         WHERE kind = 'file'
                         ORDER BY COALESCE(taken_at, updated_at) DESC, id DESC",
                    )
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
                let rows = stmt
                    .query_map([], |r| {
                        Ok((
                            r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?,
                            r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?, r.get(12)?,
                        ))
                    })
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
                    .filter_map(Result::ok)
                    .collect();
                rows
            } else {
                let prefix = format!("{dir_path}/");
                let mut stmt = conn
                    .prepare(
                        "SELECT id, path, name, kind, size, content_type, etag, updated_at, taken_at, media_width, media_height, created_at, COALESCE(taken_at, updated_at)
                         FROM nodes
                         WHERE kind = 'file' AND substr(path, 1, length(?1)) = ?1
                         ORDER BY COALESCE(taken_at, updated_at) DESC, id DESC",
                    )
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
                let rows = stmt
                    .query_map(params![prefix], |r| {
                        Ok((
                            r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?,
                            r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?, r.get(12)?,
                        ))
                    })
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
                    .filter_map(Result::ok)
                    .collect();
                rows
            }
        } else {
            let mut stmt = conn
                .prepare(
                    "SELECT id, path, name, kind, size, content_type, etag, updated_at, taken_at, media_width, media_height, created_at, COALESCE(taken_at, updated_at)
                     FROM nodes
                     WHERE parent_id = ?1
                     ORDER BY COALESCE(taken_at, updated_at) DESC, id DESC",
                )
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            let rows = stmt
                .query_map(params![dir_node.id], |r| {
                    Ok((
                        r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?,
                        r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?, r.get(12)?,
                    ))
                })
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
                .filter_map(Result::ok)
                .collect();
            rows
        }
    };

    let mut media = Vec::new();
    let mut subfolders = Vec::new();
    let mut other_files_count = 0u64;

    for (id, path, name, kind_str, size, ct, etag, updated_at, _taken_at, mw, mh, created_at, eff_ts) in raw_rows {
        if is_trash_path(&path) || path == "/spaces" {
            continue;
        }
        if !state
            .storage
            .check_node_access(&id, &auth.user_id, auth.role, false)
            .unwrap_or(false)
        {
            continue;
        }
        if kind_str == "directory" {
            subfolders.push(NodeMetadata {
                id,
                parent_id: Some(dir_node.id.clone()),
                owner_id: String::new(),
                path,
                name,
                kind: NodeKind::Directory,
                size: 0,
                content_type: ct,
                etag,
                created_at,
                updated_at,
            });
            continue;
        }
        let ct_l = ct.to_ascii_lowercase();
        let media_kind = if ct_l.starts_with("image/") {
            Some("image")
        } else if ct_l.starts_with("video/") {
            Some("video")
        } else {
            None
        };
        if let Some(mk) = media_kind {
            media.push(MediaRow {
                id,
                path,
                name,
                content_type: ct,
                size: size.max(0) as u64,
                etag,
                kind: mk.to_string(),
                width: mw.filter(|&v| v > 0).map(|v| v as u32),
                height: mh.filter(|&v| v > 0).map(|v| v as u32),
                timestamp: eff_ts,
            });
        } else {
            other_files_count += 1;
        }
    }
    subfolders.sort_by_key(|d| d.name.to_lowercase());
    Ok((media, other_files_count, subfolders))
}

pub async fn get_photos(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<PhotosQuery>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "drive") {
        return r;
    }
    let dir_path = normalize_dir_path(q.path.as_deref());
    let recursive = is_truthy(q.recursive.as_deref());
    let limit = q.limit.unwrap_or(200).clamp(1, 500);
    let cursor = q.cursor.as_deref().and_then(parse_cursor);
    let jump_end = q.jump_month.as_deref().and_then(jump_month_end_ts);

    let (media, other_files_count, subfolders) =
        match collect_accessible_media(&state, &auth, &dir_path, recursive) {
            Ok(v) => v,
            Err(code) => return code.into_response(),
        };
    let total_media = media.len() as u64;

    let fav_ids: HashSet<String> = state
        .storage
        .list_favorites(&auth.user_id)
        .map(|v| v.into_iter().map(|n| n.id).collect())
        .unwrap_or_default();

    let filtered: Vec<&MediaRow> = media
        .iter()
        .filter(|m| {
            if let Some((c_ts, ref c_id)) = cursor {
                (m.timestamp < c_ts) || (m.timestamp == c_ts && m.id.as_str() < c_id.as_str())
            } else if let Some(end_ts) = jump_end {
                m.timestamp <= end_ts
            } else {
                true
            }
        })
        .collect();

    let has_more = filtered.len() > limit;
    let slice = &filtered[..filtered.len().min(limit)];
    let next_cursor = if has_more {
        slice.last().map(|m| format!("{}:{}", m.timestamp, m.id))
    } else {
        None
    };

    let items: Vec<PhotoStreamItem> = slice
        .iter()
        .map(|m| {
            let (y, mo, d) = ts_to_ymd(m.timestamp);
            PhotoStreamItem {
                id: m.id.clone(),
                path: m.path.clone(),
                name: m.name.clone(),
                content_type: m.content_type.clone(),
                size: m.size,
                etag: m.etag.clone(),
                kind: m.kind.clone(),
                width: m.width,
                height: m.height,
                timestamp: m.timestamp,
                day_key: format!("{y:04}-{mo:02}-{d:02}"),
                is_favorite: fav_ids.contains(&m.id),
            }
        })
        .collect();

    Json(PhotoStreamPage {
        items,
        next_cursor,
        total_media,
        other_files_count,
        subfolders: if recursive { Vec::new() } else { subfolders },
    })
    .into_response()
}

pub async fn get_timeline(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<TimelineQuery>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "drive") {
        return r;
    }
    let dir_path = normalize_dir_path(q.path.as_deref());
    let recursive = is_truthy(q.recursive.as_deref());
    let (media, _, _) = match collect_accessible_media(&state, &auth, &dir_path, recursive) {
        Ok(v) => v,
        Err(code) => return code.into_response(),
    };

    let mut counts: BTreeMap<(i32, u32), u64> = BTreeMap::new();
    for m in media {
        let (y, mo, _) = ts_to_ymd(m.timestamp);
        *counts.entry((y, mo)).or_insert(0) += 1;
    }
    let buckets: Vec<PhotoTimelineBucket> = counts
        .into_iter()
        .rev()
        .map(|((year, month), count)| PhotoTimelineBucket { year, month, count })
        .collect();
    Json(buckets).into_response()
}
