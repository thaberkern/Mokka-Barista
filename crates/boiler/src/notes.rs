use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

use axum::{
    Extension, Json,
    body::Bytes,
    extract::{Path, Query, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use mokkabarista_core::{
    events::JobEvent,
    model::ShareTargetKind,
    notes::{
        NoteAssetInfo, NoteDetail, NoteFolder, NoteFoldersOverview, NoteShare, NoteSharePerm,
        NoteSmartCounts, NoteSummary, NoteTagCount,
    },
};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use uuid::Uuid;

use crate::{
    AppState,
    auth::{AuthContext, require_app},
    storage::{Storage, StorageError},
};

pub const MAX_NOTE_ASSET_BYTES: usize = 10 * 1024 * 1024;
pub const NOTE_TRASH_RETENTION_SECS: i64 = 30 * 86_400;

#[derive(Debug, Deserialize)]
pub struct CreateFolderRequest {
    pub name: String,
    #[serde(default)]
    pub sort_order: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateFolderRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub sort_order: Option<i32>,
}

#[derive(Debug, Deserialize, Default)]
pub struct ListNotesQuery {
    #[serde(default)]
    pub view: Option<String>,
    #[serde(default)]
    pub folder_id: Option<String>,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub q: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateNoteRequest {
    #[serde(default)]
    pub folder_id: Option<String>,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateNoteRequest {
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub folder_id: Option<Option<String>>,
    #[serde(default)]
    pub pinned: Option<bool>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub expected_version: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct CreateNoteShareRequest {
    pub target_kind: ShareTargetKind,
    pub target_id: String,
    pub perm: NoteSharePerm,
}

#[derive(Debug, Deserialize)]
pub struct ExportDriveRequest {
    pub path: String,
}

fn deserialize_double_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Deserialize::deserialize(deserializer).map(Some)
}

fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn is_valid_uuid(id: &str) -> bool {
    Uuid::parse_str(id).is_ok()
}

fn note_file_path(storage: &Storage, note_id: &str) -> Result<PathBuf, StorageError> {
    if !is_valid_uuid(note_id) {
        return Err(StorageError::InvalidPath("invalid note id".to_string()));
    }
    Ok(storage.notes_dir.join(format!("{note_id}.md")))
}

fn write_note_atomic(storage: &Storage, note_id: &str, content: &str) -> Result<(), StorageError> {
    let target = note_file_path(storage, note_id)?;
    let tmp = storage.notes_dir.join(format!(".tmp-{}", Uuid::new_v4()));
    fs::write(&tmp, content.as_bytes())?;
    fs::rename(&tmp, &target)?;
    Ok(())
}

fn read_note_file(storage: &Storage, note_id: &str) -> Result<String, StorageError> {
    let path = note_file_path(storage, note_id)?;
    match fs::read_to_string(path) {
        Ok(s) => Ok(s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e.into()),
    }
}

pub fn detect_image_magic(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        return Some(("image/png", "png"));
    }
    if bytes.len() >= 3 && bytes[0..3] == [0xFF, 0xD8, 0xFF] {
        return Some(("image/jpeg", "jpg"));
    }
    if bytes.len() >= 6 && (&bytes[0..6] == b"GIF87a" || &bytes[0..6] == b"GIF89a") {
        return Some(("image/gif", "gif"));
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(("image/webp", "webp"));
    }
    None
}

/// Derives `(title, excerpt, inline_tags)` from Markdown content.
/// Ignores `#` inside fenced code blocks (```) and inline code (`...`).
pub fn derive_note_meta(content: &str) -> (String, String, Vec<String>) {
    let mut title = String::new();
    let mut excerpt_parts = Vec::new();
    let mut in_fence = false;
    let mut inline_tags = Vec::new();
    let mut seen_tags = HashSet::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if title.is_empty() && !trimmed.is_empty() {
            let t = trimmed.trim_start_matches('#').trim();
            title = if t.is_empty() {
                "Untitled Note".to_string()
            } else {
                t.chars().take(120).collect()
            };
        } else if !title.is_empty() && !trimmed.is_empty() && excerpt_parts.len() < 4 {
            let clean = trimmed
                .trim_start_matches('#')
                .trim_start_matches("- [ ]")
                .trim_start_matches("- [x]")
                .trim_start_matches("- [X]")
                .trim_start_matches('-')
                .trim_start_matches('*')
                .replace(['*', '_', '`'], "")
                .trim()
                .to_string();
            if !clean.is_empty() {
                excerpt_parts.push(clean);
            }
        }

        if !in_fence {
            // Strip inline `...` segments before extracting #tags
            let mut outside_code = String::new();
            let mut in_code = false;
            for ch in line.chars() {
                if ch == '`' {
                    in_code = !in_code;
                } else if !in_code {
                    outside_code.push(ch);
                }
            }
            for token in outside_code.split_whitespace() {
                if let Some(rest) = token.strip_prefix('#') {
                    let tag: String = rest
                        .chars()
                        .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
                        .take(40)
                        .collect();
                    if !tag.is_empty() && !tag.chars().all(|c| c.is_ascii_digit()) {
                        let key = tag.to_lowercase();
                        if seen_tags.insert(key) {
                            inline_tags.push(tag);
                        }
                    }
                }
            }
        }
    }

    if title.is_empty() {
        title = "Untitled Note".to_string();
    }
    let excerpt: String = excerpt_parts.join(" ").chars().take(160).collect();
    (title, excerpt, inline_tags)
}

fn build_fts_query(raw: &str) -> Option<String> {
    let terms: Vec<String> = raw
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("\"{}\"*", s.replace('"', "")))
        .collect();
    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" AND "))
    }
}

fn perm_rank(p: &str) -> u8 {
    match p {
        "owner" => 3,
        "write" => 2,
        "read" => 1,
        _ => 0,
    }
}

fn folder_access_conn(
    conn: &rusqlite::Connection,
    user_id: &str,
    folder_id: &str,
) -> Result<Option<&'static str>, StorageError> {
    let owner: Option<String> = conn
        .query_row("SELECT owner_id FROM note_folders WHERE id = ?1", params![folder_id], |r| r.get(0))
        .optional()?;
    let Some(owner_id) = owner else {
        return Ok(None);
    };
    if owner_id == user_id {
        return Ok(Some("owner"));
    }
    let mut stmt = conn.prepare(
        "SELECT perm FROM note_shares
         WHERE resource_kind = 'folder' AND resource_id = ?1
           AND ((target_kind = 'user' AND target_id = ?2)
             OR (target_kind = 'group' AND target_id IN (SELECT group_id FROM group_members WHERE user_id = ?2)))",
    )?;
    let perms: Vec<String> = stmt
        .query_map(params![folder_id, user_id], |r| r.get(0))?
        .collect::<Result<Vec<_>, _>>()?;
    if perms.iter().any(|p| p == "write") {
        Ok(Some("write"))
    } else if !perms.is_empty() {
        Ok(Some("read"))
    } else {
        Ok(None)
    }
}

fn note_access_conn(
    conn: &rusqlite::Connection,
    user_id: &str,
    note_id: &str,
) -> Result<Option<&'static str>, StorageError> {
    let row: Option<(String, Option<String>, Option<i64>)> = conn
        .query_row(
            "SELECT owner_id, folder_id, deleted_at FROM notes WHERE id = ?1",
            params![note_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((owner_id, folder_id, deleted_at)) = row else {
        return Ok(None);
    };
    if owner_id == user_id {
        return Ok(Some("owner"));
    }
    if deleted_at.is_some() {
        return Ok(None);
    }
    let mut best = 0u8;
    let mut stmt = conn.prepare(
        "SELECT perm FROM note_shares
         WHERE resource_kind = 'note' AND resource_id = ?1
           AND ((target_kind = 'user' AND target_id = ?2)
             OR (target_kind = 'group' AND target_id IN (SELECT group_id FROM group_members WHERE user_id = ?2)))",
    )?;
    for p in stmt
        .query_map(params![note_id, user_id], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?
    {
        best = best.max(perm_rank(&p));
    }
    if let Some(fid) = folder_id {
        if let Some(fp) = folder_access_conn(conn, user_id, &fid)? {
            best = best.max(perm_rank(fp));
        }
    }
    Ok(match best {
        3 => Some("owner"),
        2 => Some("write"),
        1 => Some("read"),
        _ => None,
    })
}

fn map_err(e: StorageError) -> Response {
    match e {
        StorageError::NotFound(m) => (StatusCode::NOT_FOUND, m).into_response(),
        StorageError::InvalidPath(m) => (StatusCode::BAD_REQUEST, m).into_response(),
        other => (StatusCode::INTERNAL_SERVER_ERROR, format!("{other:?}")).into_response(),
    }
}

fn load_note_tags(conn: &rusqlite::Connection, note_id: &str) -> Result<Vec<String>, StorageError> {
    let mut stmt = conn.prepare("SELECT tag FROM note_tags WHERE note_id = ?1 ORDER BY LOWER(tag) ASC")?;
    let rows = stmt
        .query_map(params![note_id], |r| r.get(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

fn sync_note_tags_and_fts(
    tx: &rusqlite::Transaction<'_>,
    note_id: &str,
    title: &str,
    content: &str,
    inline_tags: &[String],
    manual_tags: Option<&[String]>,
) -> Result<Vec<String>, StorageError> {
    let existing_manual: Vec<String> = if let Some(mt) = manual_tags {
        mt.iter()
            .map(|s| s.trim().chars().take(40).collect::<String>())
            .filter(|s| !s.is_empty())
            .collect()
    } else {
        let mut stmt = tx.prepare("SELECT tag FROM note_tags WHERE note_id = ?1 AND source = 'manual'")?;
        let rows = stmt
            .query_map(params![note_id], |r| r.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        rows
    };

    tx.execute("DELETE FROM note_tags WHERE note_id = ?1", params![note_id])?;
    let mut seen = HashSet::new();
    let mut final_tags = Vec::new();
    for t in inline_tags {
        if seen.insert(t.to_lowercase()) {
            tx.execute(
                "INSERT OR IGNORE INTO note_tags (note_id, tag, source) VALUES (?1, ?2, 'inline')",
                params![note_id, t],
            )?;
            final_tags.push(t.clone());
        }
    }
    for t in &existing_manual {
        if seen.insert(t.to_lowercase()) {
            tx.execute(
                "INSERT OR IGNORE INTO note_tags (note_id, tag, source) VALUES (?1, ?2, 'manual')",
                params![note_id, t],
            )?;
            final_tags.push(t.clone());
        }
    }
    final_tags.sort_by_key(|a| a.to_lowercase());

    tx.execute("DELETE FROM notes_fts WHERE note_id = ?1", params![note_id])?;
    tx.execute(
        "INSERT INTO notes_fts (note_id, title, body, tags) VALUES (?1, ?2, ?3, ?4)",
        params![note_id, title, content, final_tags.join(" ")],
    )?;
    Ok(final_tags)
}

fn purge_note_with_files(storage: &Storage, note_id: &str) -> Result<(), StorageError> {
    let assets: Vec<(String, String)> = {
        let mut conn = storage.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, ext FROM note_assets WHERE note_id = ?1")?;
        let rows = stmt
            .query_map(params![note_id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM note_tags WHERE note_id = ?1", params![note_id])?;
        tx.execute("DELETE FROM note_assets WHERE note_id = ?1", params![note_id])?;
        tx.execute(
            "DELETE FROM note_shares WHERE resource_kind = 'note' AND resource_id = ?1",
            params![note_id],
        )?;
        tx.execute("DELETE FROM notes_fts WHERE note_id = ?1", params![note_id])?;
        tx.execute("DELETE FROM notes WHERE id = ?1", params![note_id])?;
        tx.commit()?;
        rows
    };
    if let Ok(md_path) = note_file_path(storage, note_id) {
        let _ = fs::remove_file(md_path);
    }
    for (aid, ext) in assets {
        let _ = fs::remove_file(storage.note_assets_dir.join(format!("{aid}.{ext}")));
    }
    Ok(())
}

pub fn purge_expired_notes(storage: &Storage, cutoff: i64) -> usize {
    let expired: Vec<String> = {
        let conn = storage.conn.lock().unwrap();
        let mut stmt = match conn.prepare("SELECT id FROM notes WHERE deleted_at IS NOT NULL AND deleted_at < ?1") {
            Ok(s) => s,
            Err(_) => return 0,
        };
        stmt.query_map(params![cutoff], |r| r.get::<_, String>(0))
            .map(|it| it.filter_map(Result::ok).collect())
            .unwrap_or_default()
    };
    let mut n = 0;
    for id in expired {
        if purge_note_with_files(storage, &id).is_ok() {
            n += 1;
        }
    }
    n
}

pub async fn get_folders(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "notes") {
        return r;
    }
    let res: Result<NoteFoldersOverview, StorageError> = (|| {
        let conn = state.storage.conn.lock().unwrap();
        let mut fstmt = conn.prepare(
            "SELECT id, owner_id, name, sort_order, created_at, updated_at
             FROM note_folders ORDER BY sort_order ASC, LOWER(name) ASC",
        )?;
        let frows = fstmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i32>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut folders = Vec::new();
        for (id, owner_id, name, sort_order, created_at, updated_at) in frows {
            if let Some(access) = folder_access_conn(&conn, &auth.user_id, &id)? {
                let count: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM notes WHERE folder_id = ?1 AND deleted_at IS NULL",
                    params![id],
                    |r| r.get(0),
                )?;
                folders.push(NoteFolder {
                    id,
                    owner_id,
                    name,
                    sort_order,
                    access: access.to_string(),
                    note_count: count.max(0) as u64,
                    created_at,
                    updated_at,
                });
            }
        }

        let mut counts = NoteSmartCounts::default();
        let mut tag_counts: HashMap<String, (String, u64)> = HashMap::new();
        let mut nstmt = conn.prepare("SELECT id, owner_id, pinned, deleted_at FROM notes")?;
        let nrows = nstmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)? != 0,
                    r.get::<_, Option<i64>>(3)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        for (nid, owner_id, pinned, deleted_at) in nrows {
            let Some(acc) = note_access_conn(&conn, &auth.user_id, &nid)? else {
                continue;
            };
            if deleted_at.is_some() {
                if owner_id == auth.user_id {
                    counts.trash += 1;
                }
                continue;
            }
            counts.all += 1;
            if pinned {
                counts.pinned += 1;
            }
            if acc != "owner" {
                counts.shared += 1;
            }
            for t in load_note_tags(&conn, &nid)? {
                let k = t.to_lowercase();
                let entry = tag_counts.entry(k).or_insert((t, 0));
                entry.1 += 1;
            }
        }
        let mut tags: Vec<NoteTagCount> = tag_counts
            .into_values()
            .map(|(tag, count)| NoteTagCount { tag, count })
            .collect();
        tags.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.tag.to_lowercase().cmp(&b.tag.to_lowercase())));

        Ok(NoteFoldersOverview { folders, counts, tags })
    })();
    match res {
        Ok(ov) => Json(ov).into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn create_folder(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(req): Json<CreateFolderRequest>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "notes") {
        return r;
    }
    let name = req.name.trim();
    if name.is_empty() || name.chars().count() > 100 {
        return (StatusCode::BAD_REQUEST, "Invalid folder name").into_response();
    }
    let id = Uuid::new_v4().to_string();
    let now = now_unix();
    let sort_order = req.sort_order.unwrap_or(0);
    let res: Result<NoteFolder, StorageError> = (|| {
        let conn = state.storage.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO note_folders (id, owner_id, name, sort_order, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, auth.user_id, name, sort_order, now, now],
        )?;
        Ok(NoteFolder {
            id,
            owner_id: auth.user_id,
            name: name.to_string(),
            sort_order,
            access: "owner".to_string(),
            note_count: 0,
            created_at: now,
            updated_at: now,
        })
    })();
    match res {
        Ok(f) => (StatusCode::CREATED, Json(f)).into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn update_folder(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(folder_id): Path<String>,
    Json(req): Json<UpdateFolderRequest>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "notes") {
        return r;
    }
    let res: Result<Result<NoteFolder, StatusCode>, StorageError> = (|| {
        let conn = state.storage.conn.lock().unwrap();
        let row: Option<(String, String, i32, i64)> = conn
            .query_row(
                "SELECT owner_id, name, sort_order, created_at FROM note_folders WHERE id = ?1",
                params![folder_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let Some((owner_id, mut name, mut sort_order, created_at)) = row else {
            return Ok(Err(StatusCode::NOT_FOUND));
        };
        if owner_id != auth.user_id {
            return Ok(Err(StatusCode::FORBIDDEN));
        }
        if let Some(n) = req.name {
            let clean = n.trim();
            if clean.is_empty() || clean.chars().count() > 100 {
                return Ok(Err(StatusCode::BAD_REQUEST));
            }
            name = clean.to_string();
        }
        if let Some(so) = req.sort_order {
            sort_order = so;
        }
        let now = now_unix();
        conn.execute(
            "UPDATE note_folders SET name = ?1, sort_order = ?2, updated_at = ?3 WHERE id = ?4",
            params![name, sort_order, now, folder_id],
        )?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM notes WHERE folder_id = ?1 AND deleted_at IS NULL",
            params![folder_id],
            |r| r.get(0),
        )?;
        Ok(Ok(NoteFolder {
            id: folder_id,
            owner_id,
            name,
            sort_order,
            access: "owner".to_string(),
            note_count: count.max(0) as u64,
            created_at,
            updated_at: now,
        }))
    })();
    match res {
        Ok(Ok(f)) => Json(f).into_response(),
        Ok(Err(c)) => c.into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn delete_folder(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(folder_id): Path<String>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "notes") {
        return r;
    }
    let res: Result<StatusCode, StorageError> = (|| {
        let mut conn = state.storage.conn.lock().unwrap();
        let owner: Option<String> = conn
            .query_row("SELECT owner_id FROM note_folders WHERE id = ?1", params![folder_id], |r| r.get(0))
            .optional()?;
        let Some(owner_id) = owner else {
            return Ok(StatusCode::NOT_FOUND);
        };
        if owner_id != auth.user_id {
            return Ok(StatusCode::FORBIDDEN);
        }
        let tx = conn.transaction()?;
        tx.execute("UPDATE notes SET folder_id = NULL WHERE folder_id = ?1", params![folder_id])?;
        tx.execute(
            "DELETE FROM note_shares WHERE resource_kind = 'folder' AND resource_id = ?1",
            params![folder_id],
        )?;
        tx.execute("DELETE FROM note_folders WHERE id = ?1", params![folder_id])?;
        tx.commit()?;
        Ok(StatusCode::NO_CONTENT)
    })();
    match res {
        Ok(c) => c.into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn list_notes(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<ListNotesQuery>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "notes") {
        return r;
    }
    let view = q.view.as_deref().unwrap_or("all").trim().to_ascii_lowercase();
    let folder_filter = q.folder_id.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let tag_filter = q.tag.as_deref().map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());
    let fts_query = q.q.as_deref().and_then(build_fts_query);

    let res: Result<Vec<NoteSummary>, StorageError> = (|| {
        let conn = state.storage.conn.lock().unwrap();
        let fts_ids: Option<HashSet<String>> = if let Some(ref fq) = fts_query {
            let mut stmt = conn.prepare("SELECT note_id FROM notes_fts WHERE notes_fts MATCH ?1")?;
            let set = stmt
                .query_map(params![fq], |r| r.get::<_, String>(0))?
                .collect::<Result<HashSet<_>, _>>()?;
            Some(set)
        } else {
            None
        };

        let mut stmt = conn.prepare(
            "SELECT id, owner_id, folder_id, title, excerpt, pinned, version, deleted_at, created_at, updated_at
             FROM notes
             ORDER BY pinned DESC, updated_at DESC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, i64>(5)? != 0,
                    r.get::<_, i64>(6)?,
                    r.get::<_, Option<i64>>(7)?,
                    r.get::<_, i64>(8)?,
                    r.get::<_, i64>(9)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let mut out = Vec::new();
        for (id, owner_id, folder_id, title, excerpt, pinned, version, deleted_at, created_at, updated_at) in rows {
            if let Some(ref set) = fts_ids {
                if !set.contains(&id) {
                    continue;
                }
            }
            let Some(acc) = note_access_conn(&conn, &auth.user_id, &id)? else {
                continue;
            };
            if let Some(ff) = folder_filter {
                if deleted_at.is_some() || folder_id.as_deref() != Some(ff) {
                    continue;
                }
            } else {
                match view.as_str() {
                    "trash" => if deleted_at.is_none() || owner_id != auth.user_id { continue; },
                    "pinned" => if deleted_at.is_some() || !pinned { continue; },
                    "shared" => if deleted_at.is_some() || acc == "owner" { continue; },
                    _ => if deleted_at.is_some() { continue; },
                }
            }
            let tags = load_note_tags(&conn, &id)?;
            if let Some(ref tf) = tag_filter {
                if !tags.iter().any(|t| t.eq_ignore_ascii_case(tf)) {
                    continue;
                }
            }
            out.push(NoteSummary {
                id,
                owner_id,
                folder_id,
                title,
                excerpt,
                pinned,
                tags,
                access: acc.to_string(),
                version,
                deleted_at,
                created_at,
                updated_at,
            });
        }
        Ok(out)
    })();
    match res {
        Ok(list) => Json(list).into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn create_note(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(req): Json<CreateNoteRequest>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "notes") {
        return r;
    }
    let folder_id = req.folder_id.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let (title, excerpt, inline_tags) = derive_note_meta(&req.content);
    let id = Uuid::new_v4().to_string();
    let now = now_unix();

    let res: Result<Result<NoteDetail, StatusCode>, StorageError> = (|| {
        let mut conn = state.storage.conn.lock().unwrap();
        if let Some(ref fid) = folder_id {
            match folder_access_conn(&conn, &auth.user_id, fid)? {
                Some("owner") | Some("write") => {}
                _ => return Ok(Err(StatusCode::FORBIDDEN)),
            }
        }
        write_note_atomic(&state.storage, &id, &req.content)?;
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO notes (id, owner_id, folder_id, title, excerpt, pinned, version, deleted_at, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, NULL, ?7, ?8)",
            params![id, auth.user_id, folder_id, title, excerpt, if req.pinned { 1i64 } else { 0i64 }, now, now],
        )?;
        let tags = sync_note_tags_and_fts(&tx, &id, &title, &req.content, &inline_tags, Some(&req.tags))?;
        tx.commit()?;
        Ok(Ok(NoteDetail {
            summary: NoteSummary {
                id,
                owner_id: auth.user_id,
                folder_id,
                title,
                excerpt,
                pinned: req.pinned,
                tags,
                access: "owner".to_string(),
                version: 1,
                deleted_at: None,
                created_at: now,
                updated_at: now,
            },
            content: req.content,
        }))
    })();
    match res {
        Ok(Ok(detail)) => (StatusCode::CREATED, Json(detail)).into_response(),
        Ok(Err(c)) => c.into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn get_note(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(note_id): Path<String>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "notes") {
        return r;
    }
    let res: Result<Result<NoteDetail, StatusCode>, StorageError> = (|| {
        let conn = state.storage.conn.lock().unwrap();
        let row: Option<(String, Option<String>, String, String, bool, i64, Option<i64>, i64, i64)> = conn
            .query_row(
                "SELECT owner_id, folder_id, title, excerpt, pinned, version, deleted_at, created_at, updated_at
                 FROM notes WHERE id = ?1",
                params![note_id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get::<_, i64>(4)? != 0,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                    ))
                },
            )
            .optional()?;
        let Some((owner_id, folder_id, title, excerpt, pinned, version, deleted_at, created_at, updated_at)) = row else {
            return Ok(Err(StatusCode::NOT_FOUND));
        };
        let Some(acc) = note_access_conn(&conn, &auth.user_id, &note_id)? else {
            return Ok(Err(StatusCode::FORBIDDEN));
        };
        let tags = load_note_tags(&conn, &note_id)?;
        drop(conn);
        let content = read_note_file(&state.storage, &note_id)?;
        Ok(Ok(NoteDetail {
            summary: NoteSummary {
                id: note_id,
                owner_id,
                folder_id,
                title,
                excerpt,
                pinned,
                tags,
                access: acc.to_string(),
                version,
                deleted_at,
                created_at,
                updated_at,
            },
            content,
        }))
    })();
    match res {
        Ok(Ok(detail)) => Json(detail).into_response(),
        Ok(Err(c)) => c.into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn update_note(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(note_id): Path<String>,
    Json(req): Json<UpdateNoteRequest>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "notes") {
        return r;
    }
    let res: Result<Result<NoteDetail, StatusCode>, StorageError> = (|| {
        let mut conn = state.storage.conn.lock().unwrap();
        let row: Option<(String, Option<String>, bool, i64, Option<i64>, i64)> = conn
            .query_row(
                "SELECT owner_id, folder_id, pinned, version, deleted_at, created_at FROM notes WHERE id = ?1",
                params![note_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? != 0, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .optional()?;
        let Some((owner_id, mut folder_id, mut pinned, cur_version, deleted_at, created_at)) = row else {
            return Ok(Err(StatusCode::NOT_FOUND));
        };
        let Some(acc) = note_access_conn(&conn, &auth.user_id, &note_id)? else {
            return Ok(Err(StatusCode::FORBIDDEN));
        };
        if acc != "owner" && acc != "write" {
            return Ok(Err(StatusCode::FORBIDDEN));
        }
        if deleted_at.is_some() {
            return Ok(Err(StatusCode::BAD_REQUEST));
        }
        if let Some(exp) = req.expected_version {
            if exp != cur_version {
                return Ok(Err(StatusCode::CONFLICT));
            }
        }
        if let Some(new_f) = req.folder_id {
            let clean = new_f.and_then(|s| {
                let t = s.trim();
                if t.is_empty() { None } else { Some(t.to_string()) }
            });
            if let Some(ref fid) = clean {
                match folder_access_conn(&conn, &auth.user_id, fid)? {
                    Some("owner") | Some("write") => {}
                    _ => return Ok(Err(StatusCode::FORBIDDEN)),
                }
            }
            folder_id = clean;
        }
        if let Some(p) = req.pinned {
            pinned = p;
        }
        let content = match req.content {
            Some(c) => {
                write_note_atomic(&state.storage, &note_id, &c)?;
                c
            }
            None => read_note_file(&state.storage, &note_id)?,
        };
        let (title, excerpt, inline_tags) = derive_note_meta(&content);
        let new_version = cur_version + 1;
        let now = now_unix();
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE notes SET folder_id = ?1, title = ?2, excerpt = ?3, pinned = ?4, version = ?5, updated_at = ?6 WHERE id = ?7",
            params![folder_id, title, excerpt, if pinned { 1i64 } else { 0i64 }, new_version, now, note_id],
        )?;
        let tags = sync_note_tags_and_fts(&tx, &note_id, &title, &content, &inline_tags, req.tags.as_deref())?;
        tx.commit()?;
        Ok(Ok(NoteDetail {
            summary: NoteSummary {
                id: note_id,
                owner_id,
                folder_id,
                title,
                excerpt,
                pinned,
                tags,
                access: acc.to_string(),
                version: new_version,
                deleted_at: None,
                created_at,
                updated_at: now,
            },
            content,
        }))
    })();
    match res {
        Ok(Ok(detail)) => Json(detail).into_response(),
        Ok(Err(c)) => c.into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn trash_note(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(note_id): Path<String>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "notes") {
        return r;
    }
    let res: Result<StatusCode, StorageError> = (|| {
        let conn = state.storage.conn.lock().unwrap();
        let Some(acc) = note_access_conn(&conn, &auth.user_id, &note_id)? else {
            return Ok(StatusCode::NOT_FOUND);
        };
        if acc != "owner" && acc != "write" {
            return Ok(StatusCode::FORBIDDEN);
        }
        let now = now_unix();
        conn.execute("UPDATE notes SET deleted_at = ?1, pinned = 0 WHERE id = ?2", params![now, note_id])?;
        Ok(StatusCode::NO_CONTENT)
    })();
    match res {
        Ok(c) => c.into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn restore_note(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(note_id): Path<String>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "notes") {
        return r;
    }
    let res: Result<StatusCode, StorageError> = (|| {
        let conn = state.storage.conn.lock().unwrap();
        let owner: Option<String> = conn
            .query_row("SELECT owner_id FROM notes WHERE id = ?1", params![note_id], |r| r.get(0))
            .optional()?;
        let Some(owner_id) = owner else {
            return Ok(StatusCode::NOT_FOUND);
        };
        if owner_id != auth.user_id {
            return Ok(StatusCode::FORBIDDEN);
        }
        conn.execute("UPDATE notes SET deleted_at = NULL WHERE id = ?1", params![note_id])?;
        Ok(StatusCode::NO_CONTENT)
    })();
    match res {
        Ok(c) => c.into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn purge_note(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(note_id): Path<String>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "notes") {
        return r;
    }
    let owner: Option<String> = {
        let conn = state.storage.conn.lock().unwrap();
        conn.query_row("SELECT owner_id FROM notes WHERE id = ?1", params![note_id], |r| r.get(0))
            .optional()
            .unwrap_or(None)
    };
    let Some(owner_id) = owner else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if owner_id != auth.user_id {
        return StatusCode::FORBIDDEN.into_response();
    }
    match purge_note_with_files(&state.storage, &note_id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn empty_notes_trash(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "notes") {
        return r;
    }
    let ids: Vec<String> = {
        let conn = state.storage.conn.lock().unwrap();
        let mut stmt = match conn.prepare("SELECT id FROM notes WHERE owner_id = ?1 AND deleted_at IS NOT NULL") {
            Ok(s) => s,
            Err(e) => return map_err(e.into()),
        };
        stmt.query_map(params![auth.user_id], |r| r.get::<_, String>(0))
            .map(|it| it.filter_map(Result::ok).collect())
            .unwrap_or_default()
    };
    for id in ids {
        let _ = purge_note_with_files(&state.storage, &id);
    }
    StatusCode::NO_CONTENT.into_response()
}

pub async fn export_note_to_drive(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(note_id): Path<String>,
    Json(req): Json<ExportDriveRequest>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "notes") {
        return r;
    }
    if let Err(r) = require_app(&state, &auth, "drive") {
        return r;
    }
    let ok = {
        let conn = state.storage.conn.lock().unwrap();
        note_access_conn(&conn, &auth.user_id, &note_id)
            .ok()
            .flatten()
            .is_some()
    };
    if !ok {
        return StatusCode::FORBIDDEN.into_response();
    }
    let content = match read_note_file(&state.storage, &note_id) {
        Ok(c) => c,
        Err(e) => return map_err(e),
    };
    let mut dst = req.path.trim().to_string();
    if !dst.starts_with('/') {
        dst.insert(0, '/');
    }
    if !dst.ends_with(".md") {
        dst.push_str(".md");
    }
    // The target may already exist (and belong to someone else): check the
    // file itself, otherwise its folder.
    match crate::storage::normalize_path(&dst) {
        Ok(p) if crate::storage::is_trash_path(&p) => {
            return (StatusCode::FORBIDDEN, "Target is in the trash").into_response();
        }
        Ok(_) => {}
        Err(_) => return (StatusCode::BAD_REQUEST, "Invalid target path").into_response(),
    }
    match state.storage.can_write_target(&dst, &auth.user_id, auth.role) {
        Ok(true) => {}
        Ok(false) => {
            return (StatusCode::FORBIDDEN, "No write access to the target in Drive").into_response();
        }
        Err(e) => return map_err(e),
    }
    match state
        .storage
        .put_file_owned(&dst, content.as_bytes(), Some("text/markdown; charset=utf-8"), None, &auth.user_id)
    {
        Ok((node, _)) => {
            state.events.emit(JobEvent::FileUpserted {
                node_id: node.id.clone(),
                path: node.path.clone(),
                content_type: node.content_type.clone(),
                size: node.size,
                etag: node.etag.clone(),
            });
            (StatusCode::CREATED, Json(serde_json::json!({ "node_id": node.id, "path": node.path }))).into_response()
        }
        Err(e) => map_err(e),
    }
}

pub async fn upload_asset(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(note_id): Path<String>,
    body: Bytes,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "notes") {
        return r;
    }
    if body.is_empty() || body.len() > MAX_NOTE_ASSET_BYTES {
        return (StatusCode::BAD_REQUEST, "Image empty or exceeds 10 MB limit").into_response();
    }
    let Some((content_type, ext)) = detect_image_magic(&body) else {
        return (StatusCode::BAD_REQUEST, "Unsupported image format (only PNG, JPEG, WebP, GIF)").into_response();
    };
    let can_write = {
        let conn = state.storage.conn.lock().unwrap();
        matches!(
            note_access_conn(&conn, &auth.user_id, &note_id).ok().flatten(),
            Some("owner") | Some("write")
        )
    };
    if !can_write {
        return StatusCode::FORBIDDEN.into_response();
    }
    let id = Uuid::new_v4().to_string();
    let asset_path = state.storage.note_assets_dir.join(format!("{id}.{ext}"));
    if let Err(e) = fs::write(&asset_path, &body) {
        return (StatusCode::INTERNAL_SERVER_ERROR, format!("io error: {e}")).into_response();
    }
    let now = now_unix();
    let size = body.len() as u64;
    {
        let conn = state.storage.conn.lock().unwrap();
        if let Err(e) = conn.execute(
            "INSERT INTO note_assets (id, note_id, content_type, ext, size, created_by, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![id, note_id, content_type, ext, size as i64, auth.user_id, now],
        ) {
            let _ = fs::remove_file(&asset_path);
            return map_err(e.into());
        }
    }
    (
        StatusCode::CREATED,
        Json(NoteAssetInfo {
            url: format!("/api/notes/assets/{id}"),
            id,
            content_type: content_type.to_string(),
            size,
        }),
    )
        .into_response()
}

pub async fn get_asset(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(asset_id): Path<String>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "notes") {
        return r;
    }
    if !is_valid_uuid(&asset_id) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let row: Option<(String, String, String)> = {
        let conn = state.storage.conn.lock().unwrap();
        let meta: Option<(String, String, String)> = conn
            .query_row(
                "SELECT note_id, content_type, ext FROM note_assets WHERE id = ?1",
                params![asset_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .unwrap_or(None);
        if let Some((ref nid, _, _)) = meta {
            if note_access_conn(&conn, &auth.user_id, nid).ok().flatten().is_none() {
                return StatusCode::FORBIDDEN.into_response();
            }
        }
        meta
    };
    let Some((_, content_type, ext)) = row else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let path = state.storage.note_assets_dir.join(format!("{asset_id}.{ext}"));
    let Ok(bytes) = fs::read(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mut resp = (StatusCode::OK, bytes).into_response();
    if let Ok(hv) = HeaderValue::from_str(&content_type) {
        resp.headers_mut().insert(header::CONTENT_TYPE, hv);
    }
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=86400"),
    );
    resp.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    resp
}

async fn list_resource_shares(
    state: &AppState,
    auth: &AuthContext,
    kind: &'static str,
    resource_id: &str,
) -> Response {
    if let Err(r) = require_app(state, auth, "notes") {
        return r;
    }
    let res: Result<Result<Vec<NoteShare>, StatusCode>, StorageError> = (|| {
        let conn = state.storage.conn.lock().unwrap();
        let owner: Option<String> = if kind == "folder" {
            conn.query_row("SELECT owner_id FROM note_folders WHERE id = ?1", params![resource_id], |r| r.get(0))
                .optional()?
        } else {
            conn.query_row("SELECT owner_id FROM notes WHERE id = ?1", params![resource_id], |r| r.get(0))
                .optional()?
        };
        let Some(owner_id) = owner else {
            return Ok(Err(StatusCode::NOT_FOUND));
        };
        if owner_id != auth.user_id {
            return Ok(Err(StatusCode::FORBIDDEN));
        }
        let mut stmt = conn.prepare(
            "SELECT s.id, s.resource_kind, s.resource_id, s.target_kind, s.target_id, s.perm, s.created_at,
                    CASE
                      WHEN s.target_kind = 'user' THEN COALESCE(NULLIF(u.display_name, ''), u.username, s.target_id)
                      ELSE COALESCE(g.name, s.target_id)
                    END
             FROM note_shares s
             LEFT JOIN users u ON s.target_kind = 'user' AND u.id = s.target_id
             LEFT JOIN groups g ON s.target_kind = 'group' AND g.id = s.target_id
             WHERE s.resource_kind = ?1 AND s.resource_id = ?2
             ORDER BY s.created_at ASC",
        )?;
        let shares = stmt
            .query_map(params![kind, resource_id], |r| {
                let tk = if r.get::<_, String>(3)? == "group" {
                    ShareTargetKind::Group
                } else {
                    ShareTargetKind::User
                };
                let perm = if r.get::<_, String>(5)? == "write" {
                    NoteSharePerm::Write
                } else {
                    NoteSharePerm::Read
                };
                Ok(NoteShare {
                    id: r.get(0)?,
                    resource_kind: r.get(1)?,
                    resource_id: r.get(2)?,
                    target_kind: tk,
                    target_id: r.get(4)?,
                    perm,
                    created_at: r.get(6)?,
                    target_name: r.get(7)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Ok(shares))
    })();
    match res {
        Ok(Ok(list)) => Json(list).into_response(),
        Ok(Err(c)) => c.into_response(),
        Err(e) => map_err(e),
    }
}

async fn create_resource_share(
    state: &AppState,
    auth: &AuthContext,
    kind: &'static str,
    resource_id: &str,
    req: CreateNoteShareRequest,
) -> Response {
    if let Err(r) = require_app(state, auth, "notes") {
        return r;
    }
    let res: Result<Result<NoteShare, StatusCode>, StorageError> = (|| {
        let conn = state.storage.conn.lock().unwrap();
        let owner: Option<String> = if kind == "folder" {
            conn.query_row("SELECT owner_id FROM note_folders WHERE id = ?1", params![resource_id], |r| r.get(0))
                .optional()?
        } else {
            conn.query_row("SELECT owner_id FROM notes WHERE id = ?1", params![resource_id], |r| r.get(0))
                .optional()?
        };
        let Some(owner_id) = owner else {
            return Ok(Err(StatusCode::NOT_FOUND));
        };
        if owner_id != auth.user_id {
            return Ok(Err(StatusCode::FORBIDDEN));
        }
        let target_name: Option<String> = match req.target_kind {
            ShareTargetKind::User => conn
                .query_row(
                    "SELECT CASE WHEN display_name != '' THEN display_name ELSE username END FROM users WHERE id = ?1",
                    params![req.target_id],
                    |r| r.get(0),
                )
                .optional()?,
            ShareTargetKind::Group => conn
                .query_row("SELECT name FROM groups WHERE id = ?1", params![req.target_id], |r| r.get(0))
                .optional()?,
        };
        let Some(target_name) = target_name else {
            return Ok(Err(StatusCode::NOT_FOUND));
        };
        let id = Uuid::new_v4().to_string();
        let now = now_unix();
        conn.execute(
            "INSERT INTO note_shares (id, resource_kind, resource_id, target_kind, target_id, perm, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(resource_kind, resource_id, target_kind, target_id) DO UPDATE SET perm = excluded.perm",
            params![id, kind, resource_id, req.target_kind.as_str(), req.target_id, req.perm.as_str(), now],
        )?;
        let actual_id: String = conn.query_row(
            "SELECT id FROM note_shares WHERE resource_kind = ?1 AND resource_id = ?2 AND target_kind = ?3 AND target_id = ?4",
            params![kind, resource_id, req.target_kind.as_str(), req.target_id],
            |r| r.get(0),
        )?;
        Ok(Ok(NoteShare {
            id: actual_id,
            resource_kind: kind.to_string(),
            resource_id: resource_id.to_string(),
            target_kind: req.target_kind,
            target_id: req.target_id,
            target_name,
            perm: req.perm,
            created_at: now,
        }))
    })();
    match res {
        Ok(Ok(sh)) => (StatusCode::CREATED, Json(sh)).into_response(),
        Ok(Err(c)) => c.into_response(),
        Err(e) => map_err(e),
    }
}

async fn delete_resource_share(
    state: &AppState,
    auth: &AuthContext,
    kind: &'static str,
    resource_id: &str,
    share_id: &str,
) -> Response {
    if let Err(r) = require_app(state, auth, "notes") {
        return r;
    }
    let res: Result<StatusCode, StorageError> = (|| {
        let conn = state.storage.conn.lock().unwrap();
        let owner: Option<String> = if kind == "folder" {
            conn.query_row("SELECT owner_id FROM note_folders WHERE id = ?1", params![resource_id], |r| r.get(0))
                .optional()?
        } else {
            conn.query_row("SELECT owner_id FROM notes WHERE id = ?1", params![resource_id], |r| r.get(0))
                .optional()?
        };
        let Some(owner_id) = owner else {
            return Ok(StatusCode::NOT_FOUND);
        };
        if owner_id != auth.user_id {
            return Ok(StatusCode::FORBIDDEN);
        }
        let changed = conn.execute(
            "DELETE FROM note_shares WHERE id = ?1 AND resource_kind = ?2 AND resource_id = ?3",
            params![share_id, kind, resource_id],
        )?;
        Ok(if changed == 0 { StatusCode::NOT_FOUND } else { StatusCode::NO_CONTENT })
    })();
    match res {
        Ok(c) => c.into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn get_note_shares(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(note_id): Path<String>,
) -> Response {
    list_resource_shares(&state, &auth, "note", &note_id).await
}

pub async fn create_note_share(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(note_id): Path<String>,
    Json(req): Json<CreateNoteShareRequest>,
) -> Response {
    create_resource_share(&state, &auth, "note", &note_id, req).await
}

pub async fn delete_note_share(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path((note_id, share_id)): Path<(String, String)>,
) -> Response {
    delete_resource_share(&state, &auth, "note", &note_id, &share_id).await
}

pub async fn get_folder_shares(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(folder_id): Path<String>,
) -> Response {
    list_resource_shares(&state, &auth, "folder", &folder_id).await
}

pub async fn create_folder_share(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(folder_id): Path<String>,
    Json(req): Json<CreateNoteShareRequest>,
) -> Response {
    create_resource_share(&state, &auth, "folder", &folder_id, req).await
}

pub async fn delete_folder_share(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path((folder_id, share_id)): Path<(String, String)>,
) -> Response {
    delete_resource_share(&state, &auth, "folder", &folder_id, &share_id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derives_title_excerpt_and_inline_tags_ignoring_code_blocks() {
        let md = "# Reiseplanung #urlaub\n\nFlug nach München buchen `#not_a_tag`.\n```\n#also_ignored\n```\nHotels vergleichen #sommer";
        let (title, excerpt, tags) = derive_note_meta(md);
        assert_eq!(title, "Reiseplanung #urlaub");
        assert!(excerpt.contains("Flug nach München"));
        assert_eq!(tags, vec!["urlaub".to_string(), "sommer".to_string()]);
    }

    #[test]
    fn detects_only_safe_image_magic_bytes() {
        assert_eq!(detect_image_magic(b"\x89PNG\r\n\x1a\n1234"), Some(("image/png", "png")));
        assert_eq!(detect_image_magic(b"\xFF\xD8\xFF\xE0"), Some(("image/jpeg", "jpg")));
        assert_eq!(detect_image_magic(b"<svg xmlns='http://www.w3.org/2000/svg'></svg>"), None);
    }
}
