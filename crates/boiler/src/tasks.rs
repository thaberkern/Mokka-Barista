use std::collections::{HashMap, HashSet};

use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use mokkabarista_core::{
    model::{NodeKind, ShareTargetKind, UserRole},
    tasks::{
        TaskAssigneeOption, TaskAttachment, TaskItem, TaskList, TaskListShare,
        TaskListSharesResponse, TaskListsOverview, TaskPriority, TaskSharePerm, TaskSmartCounts,
    },
};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use uuid::Uuid;

use crate::{
    AppState,
    auth::{AuthContext, require_app},
    storage::{Storage, StorageError, TRASH_ROOT},
};

#[derive(Debug, Deserialize)]
pub struct CreateListRequest {
    pub name: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub sort_order: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateListRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub sort_order: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct CreateShareRequest {
    pub target_kind: ShareTargetKind,
    pub target_id: String,
    pub perm: TaskSharePerm,
}

#[derive(Debug, Deserialize, Default)]
pub struct ListTasksQuery {
    #[serde(default)]
    pub view: Option<String>,
    #[serde(default)]
    pub list_id: Option<String>,
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub priority: Option<String>,
    #[serde(default)]
    pub assignee: Option<String>,
    #[serde(default)]
    pub completed: Option<String>,
    #[serde(default)]
    pub sort: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateTaskRequest {
    pub list_id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub priority: TaskPriority,
    #[serde(default)]
    pub due_date: Option<String>,
    #[serde(default)]
    pub assignee_id: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub attachments: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateTaskRequest {
    #[serde(default)]
    pub list_id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub priority: Option<TaskPriority>,
    /// `Some(None)` clears due_date; `Some(Some("YYYY-MM-DD"))` sets it; `None` leaves unchanged.
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub due_date: Option<Option<String>>,
    #[serde(default)]
    pub completed: Option<bool>,
    /// `Some(None)` clears assignee; `Some(Some(id))` sets it; `None` leaves unchanged.
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub assignee_id: Option<Option<String>>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub attachments: Option<Vec<String>>,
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

/// Converts Unix timestamp (days since 1970-01-01) to UTC `(year, month, day)`.
/// Civil-from-days algorithm by Howard Hinnant.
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

fn today_ymd_offset(offset_days: i64) -> String {
    let days = now_unix().div_euclid(86_400) + offset_days;
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

fn is_leap_year(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0)
}

pub fn validate_due_date(raw: &str) -> Result<String, &'static str> {
    let s = raw.trim();
    if s.len() != 10 {
        return Err("invalid due_date");
    }
    let bytes = s.as_bytes();
    if bytes[4] != b'-' || bytes[7] != b'-' {
        return Err("invalid due_date");
    }
    let y: i32 = s[0..4].parse().map_err(|_| "invalid due_date")?;
    let m: u32 = s[5..7].parse().map_err(|_| "invalid due_date")?;
    let d: u32 = s[8..10].parse().map_err(|_| "invalid due_date")?;
    if !(1900..=9999).contains(&y) || !(1..=12).contains(&m) || d == 0 {
        return Err("invalid due_date");
    }
    let max_d = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => if is_leap_year(y) { 29 } else { 28 },
        _ => return Err("invalid due_date"),
    };
    if d > max_d {
        return Err("invalid due_date");
    }
    Ok(s.to_string())
}

fn sanitize_color(raw: Option<&str>) -> String {
    let Some(c) = raw.map(str::trim) else {
        return "#3EE6B0".to_string();
    };
    let hex = c.strip_prefix('#').unwrap_or("");
    if (hex.len() == 6 || hex.len() == 3) && hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
        c.to_string()
    } else {
        "#3EE6B0".to_string()
    }
}

pub fn normalize_tags(raw: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for t in raw {
        let clean = t.trim();
        if clean.is_empty() {
            continue;
        }
        let truncated: String = clean.chars().take(40).collect();
        let key = truncated.to_lowercase();
        if seen.insert(key) {
            out.push(truncated);
            if out.len() >= 20 {
                break;
            }
        }
    }
    out
}

fn map_err(e: StorageError) -> Response {
    match e {
        StorageError::NotFound(m) => (StatusCode::NOT_FOUND, m).into_response(),
        StorageError::InvalidPath(m) => (StatusCode::BAD_REQUEST, m).into_response(),
        StorageError::AlreadyExists(m) => (StatusCode::CONFLICT, m).into_response(),
        other => (StatusCode::INTERNAL_SERVER_ERROR, format!("{other:?}")).into_response(),
    }
}

fn list_access_conn(
    conn: &rusqlite::Connection,
    user_id: &str,
    list_id: &str,
) -> Result<Option<&'static str>, StorageError> {
    let owner: Option<String> = conn
        .query_row(
            "SELECT owner_id FROM task_lists WHERE id = ?1",
            params![list_id],
            |r| r.get(0),
        )
        .optional()?;
    let Some(owner_id) = owner else {
        return Ok(None);
    };
    if owner_id == user_id {
        return Ok(Some("owner"));
    }
    let mut stmt = conn.prepare(
        "SELECT perm FROM task_list_shares
         WHERE list_id = ?1
           AND ((target_kind = 'user' AND target_id = ?2)
             OR (target_kind = 'group' AND target_id IN (SELECT group_id FROM group_members WHERE user_id = ?2)))",
    )?;
    let perms: Vec<String> = stmt
        .query_map(params![list_id, user_id], |r| r.get(0))?
        .collect::<Result<Vec<_>, _>>()?;
    if perms.iter().any(|p| p == "write") {
        Ok(Some("write"))
    } else if !perms.is_empty() {
        Ok(Some("read"))
    } else {
        Ok(None)
    }
}

fn accessible_list_ids_conn(
    conn: &rusqlite::Connection,
    user_id: &str,
) -> Result<HashMap<String, &'static str>, StorageError> {
    let mut map: HashMap<String, &'static str> = HashMap::new();
    let mut own = conn.prepare("SELECT id FROM task_lists WHERE owner_id = ?1")?;
    for id in own
        .query_map(params![user_id], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?
    {
        map.insert(id, "owner");
    }
    let mut shared = conn.prepare(
        "SELECT list_id, perm FROM task_list_shares
         WHERE (target_kind = 'user' AND target_id = ?1)
            OR (target_kind = 'group' AND target_id IN (SELECT group_id FROM group_members WHERE user_id = ?1))",
    )?;
    let rows: Vec<(String, String)> = shared
        .query_map(params![user_id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    for (lid, perm) in rows {
        let rank = |s: &str| match s {
            "owner" => 3,
            "write" => 2,
            _ => 1,
        };
        let new_perm = if perm == "write" { "write" } else { "read" };
        match map.get(&lid) {
            Some(cur) if rank(cur) >= rank(new_perm) => {}
            _ => {
                map.insert(lid, new_perm);
            }
        }
    }
    Ok(map)
}

fn assignees_for_list_conn(
    conn: &rusqlite::Connection,
    list_id: &str,
) -> Result<Vec<TaskAssigneeOption>, StorageError> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT u.id, u.username, u.display_name
         FROM users u
         WHERE u.active = 1 AND (
             u.id = (SELECT owner_id FROM task_lists WHERE id = ?1)
             OR u.id IN (
                 SELECT target_id FROM task_list_shares
                 WHERE list_id = ?1 AND target_kind = 'user'
             )
             OR u.id IN (
                 SELECT gm.user_id FROM group_members gm
                 JOIN task_list_shares s ON s.target_kind = 'group' AND s.target_id = gm.group_id
                 WHERE s.list_id = ?1
             )
         )
         ORDER BY LOWER(CASE WHEN u.display_name != '' THEN u.display_name ELSE u.username END) ASC",
    )?;
    let rows = stmt
        .query_map(params![list_id], |r| {
            Ok(TaskAssigneeOption {
                user_id: r.get(0)?,
                username: r.get(1)?,
                display_name: r.get(2)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

fn hydrate_attachments(
    storage: &Storage,
    node_ids: &[String],
    viewer_id: &str,
    viewer_role: UserRole,
) -> Result<Vec<TaskAttachment>, StorageError> {
    let mut out = Vec::with_capacity(node_ids.len());
    for nid in node_ids {
        let can_read = storage
            .check_node_access(nid, viewer_id, viewer_role, false)
            .unwrap_or(false);
        if !can_read {
            out.push(TaskAttachment {
                node_id: nid.clone(),
                accessible: false,
                name: None,
                path: None,
                kind: None,
            });
            continue;
        }
        let meta = {
            let conn = storage.conn.lock().unwrap();
            conn.query_row(
                "SELECT name, path, kind FROM nodes WHERE id = ?1",
                params![nid],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
            )
            .optional()?
        };
        match meta {
            Some((name, path, kind_str)) if !path.starts_with(TRASH_ROOT) => {
                let kind = if kind_str == "directory" || kind_str == "dir" {
                    NodeKind::Directory
                } else {
                    NodeKind::File
                };
                out.push(TaskAttachment {
                    node_id: nid.clone(),
                    accessible: true,
                    name: Some(name),
                    path: Some(path),
                    kind: Some(kind),
                });
            }
            _ => {
                out.push(TaskAttachment {
                    node_id: nid.clone(),
                    accessible: false,
                    name: None,
                    path: None,
                    kind: None,
                });
            }
        }
    }
    Ok(out)
}

fn verify_attachment_readable(
    storage: &Storage,
    node_id: &str,
    user_id: &str,
    role: UserRole,
) -> Result<(), Response> {
    let path: Option<String> = {
        let conn = storage.conn.lock().unwrap();
        conn.query_row("SELECT path FROM nodes WHERE id = ?1", params![node_id], |r| r.get(0))
            .optional()
            .map_err(StorageError::from)
            .map_err(map_err)?
    };
    let Some(p) = path else {
        return Err((StatusCode::NOT_FOUND, "Attachment node not found").into_response());
    };
    if p.starts_with(TRASH_ROOT) {
        return Err((StatusCode::NOT_FOUND, "Attachment node is in trash").into_response());
    }
    let ok = storage
        .check_node_access(node_id, user_id, role, false)
        .map_err(map_err)?;
    if !ok {
        return Err((StatusCode::FORBIDDEN, "No read access to attachment").into_response());
    }
    Ok(())
}

fn load_task_item(
    storage: &Storage,
    task_id: &str,
    viewer_id: &str,
    viewer_role: UserRole,
) -> Result<Option<TaskItem>, StorageError> {
    let (row, tags, att_ids) = {
        let conn = storage.conn.lock().unwrap();
        let row = conn
            .query_row(
                "SELECT t.id, t.list_id, t.title, t.description, t.priority, t.due_date,
                        t.completed, t.completed_at, t.assignee_id,
                        CASE WHEN u.display_name IS NOT NULL AND u.display_name != '' THEN u.display_name ELSE u.username END,
                        t.created_by, t.created_at, t.updated_at
                 FROM tasks t
                 LEFT JOIN users u ON u.id = t.assignee_id
                 WHERE t.id = ?1",
                params![task_id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, i64>(4)?,
                        r.get::<_, Option<String>>(5)?,
                        r.get::<_, i64>(6)? != 0,
                        r.get::<_, Option<i64>>(7)?,
                        r.get::<_, Option<String>>(8)?,
                        r.get::<_, Option<String>>(9)?,
                        r.get::<_, String>(10)?,
                        r.get::<_, i64>(11)?,
                        r.get::<_, i64>(12)?,
                    ))
                },
            )
            .optional()?;
        let Some(row) = row else {
            return Ok(None);
        };
        let mut tstmt =
            conn.prepare("SELECT tag FROM task_tags WHERE task_id = ?1 ORDER BY LOWER(tag) ASC")?;
        let tags: Vec<String> = tstmt
            .query_map(params![task_id], |r| r.get(0))?
            .collect::<Result<Vec<_>, _>>()?;
        let mut astmt = conn.prepare(
            "SELECT node_id FROM task_attachments WHERE task_id = ?1 ORDER BY added_at ASC",
        )?;
        let att_ids: Vec<String> = astmt
            .query_map(params![task_id], |r| r.get(0))?
            .collect::<Result<Vec<_>, _>>()?;
        (row, tags, att_ids)
    };
    let attachments = hydrate_attachments(storage, &att_ids, viewer_id, viewer_role)?;
    Ok(Some(TaskItem {
        id: row.0,
        list_id: row.1,
        title: row.2,
        description: row.3,
        priority: TaskPriority::from_i64(row.4),
        due_date: row.5,
        completed: row.6,
        completed_at: row.7,
        assignee_id: row.8,
        assignee_name: row.9,
        tags,
        attachments,
        created_by: row.10,
        created_at: row.11,
        updated_at: row.12,
    }))
}

pub async fn get_lists(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "tasks") {
        return r;
    }
    let today = today_ymd_offset(0);
    let upcoming_end = today_ymd_offset(7);
    let result: Result<TaskListsOverview, StorageError> = (|| {
        let conn = state.storage.conn.lock().unwrap();
        let access_map = accessible_list_ids_conn(&conn, &auth.user_id)?;
        let mut lists = Vec::new();
        if !access_map.is_empty() {
            let mut stmt = conn.prepare(
                "SELECT id, owner_id, name, color, sort_order, created_at, updated_at
                 FROM task_lists
                 ORDER BY sort_order ASC, LOWER(name) ASC",
            )?;
            let rows = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, i32>(4)?,
                        r.get::<_, i64>(5)?,
                        r.get::<_, i64>(6)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            for (id, owner_id, name, color, sort_order, created_at, updated_at) in rows {
                if let Some(&access) = access_map.get(&id) {
                    let open_count: i64 = conn.query_row(
                        "SELECT COUNT(*) FROM tasks WHERE list_id = ?1 AND completed = 0",
                        params![id],
                        |r| r.get(0),
                    )?;
                    lists.push(TaskList {
                        id,
                        owner_id,
                        name,
                        color,
                        sort_order,
                        created_at,
                        updated_at,
                        access: access.to_string(),
                        open_count: open_count.max(0) as u64,
                    });
                }
            }
        }
        let mut counts = TaskSmartCounts::default();
        if !access_map.is_empty() {
            let mut stmt = conn.prepare(
                "SELECT list_id, completed, due_date, assignee_id FROM tasks",
            )?;
            let rows = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, i64>(1)? != 0,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, Option<String>>(3)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            for (lid, completed, due, assignee) in rows {
                if !access_map.contains_key(&lid) {
                    continue;
                }
                if completed {
                    counts.completed += 1;
                } else {
                    counts.all += 1;
                    if assignee.as_deref() == Some(auth.user_id.as_str()) {
                        counts.assigned += 1;
                    }
                    if let Some(d) = due.as_deref() {
                        if d == today.as_str() {
                            counts.today += 1;
                        }
                        if d >= today.as_str() && d <= upcoming_end.as_str() {
                            counts.upcoming += 1;
                        }
                        if d < today.as_str() {
                            counts.overdue += 1;
                        }
                    }
                }
            }
        }
        Ok(TaskListsOverview { lists, counts })
    })();
    match result {
        Ok(ov) => Json(ov).into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn create_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(req): Json<CreateListRequest>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "tasks") {
        return r;
    }
    let name = req.name.trim();
    if name.is_empty() || name.chars().count() > 100 {
        return (StatusCode::BAD_REQUEST, "Invalid list name").into_response();
    }
    let color = sanitize_color(req.color.as_deref());
    let sort_order = req.sort_order.unwrap_or(0);
    let id = Uuid::new_v4().to_string();
    let now = now_unix();
    let res: Result<TaskList, StorageError> = (|| {
        let conn = state.storage.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO task_lists (id, owner_id, name, color, sort_order, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![id, auth.user_id, name, color, sort_order, now, now],
        )?;
        Ok(TaskList {
            id,
            owner_id: auth.user_id,
            name: name.to_string(),
            color,
            sort_order,
            created_at: now,
            updated_at: now,
            access: "owner".to_string(),
            open_count: 0,
        })
    })();
    match res {
        Ok(list) => (StatusCode::CREATED, Json(list)).into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn update_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(list_id): Path<String>,
    Json(req): Json<UpdateListRequest>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "tasks") {
        return r;
    }
    let res: Result<Result<TaskList, StatusCode>, StorageError> = (|| {
        let conn = state.storage.conn.lock().unwrap();
        let existing: Option<(String, String, String, i32, i64)> = conn
            .query_row(
                "SELECT owner_id, name, color, sort_order, created_at FROM task_lists WHERE id = ?1",
                params![list_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?;
        let Some((owner_id, mut name, mut color, mut sort_order, created_at)) = existing else {
            return Ok(Err(StatusCode::NOT_FOUND));
        };
        if owner_id != auth.user_id {
            return Ok(Err(StatusCode::FORBIDDEN));
        }
        if let Some(n) = req.name {
            let trimmed = n.trim();
            if trimmed.is_empty() || trimmed.chars().count() > 100 {
                return Ok(Err(StatusCode::BAD_REQUEST));
            }
            name = trimmed.to_string();
        }
        if let Some(c) = req.color {
            color = sanitize_color(Some(&c));
        }
        if let Some(so) = req.sort_order {
            sort_order = so;
        }
        let now = now_unix();
        conn.execute(
            "UPDATE task_lists SET name = ?1, color = ?2, sort_order = ?3, updated_at = ?4 WHERE id = ?5",
            params![name, color, sort_order, now, list_id],
        )?;
        let open_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM tasks WHERE list_id = ?1 AND completed = 0",
            params![list_id],
            |r| r.get(0),
        )?;
        Ok(Ok(TaskList {
            id: list_id,
            owner_id,
            name,
            color,
            sort_order,
            created_at,
            updated_at: now,
            access: "owner".to_string(),
            open_count: open_count.max(0) as u64,
        }))
    })();
    match res {
        Ok(Ok(list)) => Json(list).into_response(),
        Ok(Err(code)) => code.into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn delete_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(list_id): Path<String>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "tasks") {
        return r;
    }
    let res: Result<StatusCode, StorageError> = (|| {
        let mut conn = state.storage.conn.lock().unwrap();
        let owner_id: Option<String> = conn
            .query_row("SELECT owner_id FROM task_lists WHERE id = ?1", params![list_id], |r| r.get(0))
            .optional()?;
        let Some(owner) = owner_id else {
            return Ok(StatusCode::NOT_FOUND);
        };
        if owner != auth.user_id {
            return Ok(StatusCode::FORBIDDEN);
        }
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM task_tags WHERE task_id IN (SELECT id FROM tasks WHERE list_id = ?1)",
            params![list_id],
        )?;
        tx.execute(
            "DELETE FROM task_attachments WHERE task_id IN (SELECT id FROM tasks WHERE list_id = ?1)",
            params![list_id],
        )?;
        tx.execute("DELETE FROM tasks WHERE list_id = ?1", params![list_id])?;
        tx.execute("DELETE FROM task_list_shares WHERE list_id = ?1", params![list_id])?;
        tx.execute("DELETE FROM task_lists WHERE id = ?1", params![list_id])?;
        tx.commit()?;
        Ok(StatusCode::NO_CONTENT)
    })();
    match res {
        Ok(code) => code.into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn get_list_shares(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(list_id): Path<String>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "tasks") {
        return r;
    }
    let res: Result<Result<TaskListSharesResponse, StatusCode>, StorageError> = (|| {
        let conn = state.storage.conn.lock().unwrap();
        let owner: Option<String> = conn
            .query_row("SELECT owner_id FROM task_lists WHERE id = ?1", params![list_id], |r| r.get(0))
            .optional()?;
        let Some(owner_id) = owner else {
            return Ok(Err(StatusCode::NOT_FOUND));
        };
        if owner_id != auth.user_id {
            return Ok(Err(StatusCode::FORBIDDEN));
        }
        let mut stmt = conn.prepare(
            "SELECT s.id, s.list_id, s.target_kind, s.target_id, s.perm, s.created_at,
                    CASE
                      WHEN s.target_kind = 'user' THEN COALESCE(NULLIF(u.display_name, ''), u.username, s.target_id)
                      ELSE COALESCE(g.name, s.target_id)
                    END
             FROM task_list_shares s
             LEFT JOIN users u ON s.target_kind = 'user' AND u.id = s.target_id
             LEFT JOIN groups g ON s.target_kind = 'group' AND g.id = s.target_id
             WHERE s.list_id = ?1
             ORDER BY s.created_at ASC",
        )?;
        let shares = stmt
            .query_map(params![list_id], |r| {
                let tk = if r.get::<_, String>(2)? == "group" {
                    ShareTargetKind::Group
                } else {
                    ShareTargetKind::User
                };
                let perm = if r.get::<_, String>(4)? == "write" {
                    TaskSharePerm::Write
                } else {
                    TaskSharePerm::Read
                };
                Ok(TaskListShare {
                    id: r.get(0)?,
                    list_id: r.get(1)?,
                    target_kind: tk,
                    target_id: r.get(3)?,
                    perm,
                    created_at: r.get(5)?,
                    target_name: r.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let assignees = assignees_for_list_conn(&conn, &list_id)?;
        Ok(Ok(TaskListSharesResponse { shares, assignees }))
    })();
    match res {
        Ok(Ok(body)) => Json(body).into_response(),
        Ok(Err(code)) => code.into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn get_list_assignees(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(list_id): Path<String>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "tasks") {
        return r;
    }
    let res: Result<Result<Vec<TaskAssigneeOption>, StatusCode>, StorageError> = (|| {
        let conn = state.storage.conn.lock().unwrap();
        let Some(_) = list_access_conn(&conn, &auth.user_id, &list_id)? else {
            return Ok(Err(StatusCode::FORBIDDEN));
        };
        Ok(Ok(assignees_for_list_conn(&conn, &list_id)?))
    })();
    match res {
        Ok(Ok(list)) => Json(list).into_response(),
        Ok(Err(code)) => code.into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn create_list_share(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(list_id): Path<String>,
    Json(req): Json<CreateShareRequest>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "tasks") {
        return r;
    }
    let res: Result<Result<TaskListShare, StatusCode>, StorageError> = (|| {
        let conn = state.storage.conn.lock().unwrap();
        let owner: Option<String> = conn
            .query_row("SELECT owner_id FROM task_lists WHERE id = ?1", params![list_id], |r| r.get(0))
            .optional()?;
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
        if req.target_kind == ShareTargetKind::User && req.target_id == owner_id {
            return Ok(Err(StatusCode::BAD_REQUEST));
        }
        let id = Uuid::new_v4().to_string();
        let now = now_unix();
        conn.execute(
            "INSERT INTO task_list_shares (id, list_id, target_kind, target_id, perm, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(list_id, target_kind, target_id) DO UPDATE SET perm = excluded.perm",
            params![
                id,
                list_id,
                req.target_kind.as_str(),
                req.target_id,
                req.perm.as_str(),
                now
            ],
        )?;
        let actual_id: String = conn.query_row(
            "SELECT id FROM task_list_shares WHERE list_id = ?1 AND target_kind = ?2 AND target_id = ?3",
            params![list_id, req.target_kind.as_str(), req.target_id],
            |r| r.get(0),
        )?;
        Ok(Ok(TaskListShare {
            id: actual_id,
            list_id,
            target_kind: req.target_kind,
            target_id: req.target_id,
            target_name,
            perm: req.perm,
            created_at: now,
        }))
    })();
    match res {
        Ok(Ok(share)) => (StatusCode::CREATED, Json(share)).into_response(),
        Ok(Err(code)) => code.into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn delete_list_share(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path((list_id, share_id)): Path<(String, String)>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "tasks") {
        return r;
    }
    let res: Result<StatusCode, StorageError> = (|| {
        let conn = state.storage.conn.lock().unwrap();
        let owner: Option<String> = conn
            .query_row("SELECT owner_id FROM task_lists WHERE id = ?1", params![list_id], |r| r.get(0))
            .optional()?;
        let Some(owner_id) = owner else {
            return Ok(StatusCode::NOT_FOUND);
        };
        if owner_id != auth.user_id {
            return Ok(StatusCode::FORBIDDEN);
        }
        let changed = conn.execute(
            "DELETE FROM task_list_shares WHERE id = ?1 AND list_id = ?2",
            params![share_id, list_id],
        )?;
        if changed == 0 {
            return Ok(StatusCode::NOT_FOUND);
        }
        Ok(StatusCode::NO_CONTENT)
    })();
    match res {
        Ok(code) => code.into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn list_tasks(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<ListTasksQuery>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "tasks") {
        return r;
    }
    let today = today_ymd_offset(0);
    let upcoming_end = today_ymd_offset(7);
    let view = q.view.as_deref().unwrap_or("").trim().to_ascii_lowercase();
    let list_filter = q.list_id.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let search_q = q.q.as_deref().map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());
    let tag_filter = q.tag.as_deref().map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());
    let prio_filter = q.priority.as_deref().and_then(TaskPriority::from_str_opt);
    let assignee_filter = q.assignee.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let completed_mode = q.completed.as_deref().unwrap_or(if view == "completed" { "true" } else { "false" });
    let sort_mode = q.sort.as_deref().unwrap_or("due");

    let task_ids_res: Result<Result<Vec<String>, StatusCode>, StorageError> = (|| {
        let conn = state.storage.conn.lock().unwrap();
        let access_map = accessible_list_ids_conn(&conn, &auth.user_id)?;
        if let Some(lid) = list_filter {
            if !access_map.contains_key(lid) {
                let exists: Option<String> = conn
                    .query_row("SELECT id FROM task_lists WHERE id = ?1", params![lid], |r| r.get(0))
                    .optional()?;
                return Ok(Err(if exists.is_some() { StatusCode::FORBIDDEN } else { StatusCode::NOT_FOUND }));
            }
        }
        if access_map.is_empty() {
            return Ok(Ok(Vec::new()));
        }
        let mut stmt = conn.prepare(
            "SELECT id, list_id, title, description, priority, due_date, completed, assignee_id, created_at
             FROM tasks",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, i64>(6)? != 0,
                    r.get::<_, Option<String>>(7)?,
                    r.get::<_, i64>(8)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let mut tags_by_task: HashMap<String, Vec<String>> = HashMap::new();
        if tag_filter.is_some() {
            let mut tstmt = conn.prepare("SELECT task_id, LOWER(tag) FROM task_tags")?;
            for (tid, tag) in tstmt
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
                .collect::<Result<Vec<_>, _>>()?
            {
                tags_by_task.entry(tid).or_default().push(tag);
            }
        }

        let mut filtered = Vec::new();
        for row in rows {
            let (id, lid, title, desc, prio, due, completed, assignee, created_at) = row;
            if !access_map.contains_key(&lid) {
                continue;
            }
            if let Some(lf) = list_filter {
                if lid != lf {
                    continue;
                }
            }
            match completed_mode {
                "true" => if !completed { continue; },
                "false" => if completed { continue; },
                _ => {}
            }
            if list_filter.is_none() {
                match view.as_str() {
                    "today" => {
                        if completed || due.as_deref() != Some(today.as_str()) {
                            continue;
                        }
                    }
                    "upcoming" => {
                        let ok = !completed
                            && due
                                .as_deref()
                                .map(|d| d >= today.as_str() && d <= upcoming_end.as_str())
                                .unwrap_or(false);
                        if !ok {
                            continue;
                        }
                    }
                    "overdue" => {
                        let ok = !completed
                            && due.as_deref().map(|d| d < today.as_str()).unwrap_or(false);
                        if !ok {
                            continue;
                        }
                    }
                    "assigned" => {
                        if completed || assignee.as_deref() != Some(auth.user_id.as_str()) {
                            continue;
                        }
                    }
                    "completed" => {
                        if !completed {
                            continue;
                        }
                    }
                    _ => {}
                }
            }
            if let Some(ref sq) = search_q {
                if !title.to_lowercase().contains(sq) && !desc.to_lowercase().contains(sq) {
                    continue;
                }
            }
            if let Some(ref tf) = tag_filter {
                let has = tags_by_task
                    .get(&id)
                    .map(|v| v.iter().any(|t| t == tf))
                    .unwrap_or(false);
                if !has {
                    continue;
                }
            }
            if let Some(pf) = prio_filter {
                if TaskPriority::from_i64(prio) != pf {
                    continue;
                }
            }
            if let Some(af) = assignee_filter {
                if assignee.as_deref() != Some(af) {
                    continue;
                }
            }
            filtered.push((id, title, prio, due, created_at));
        }

        filtered.sort_by(|a, b| match sort_mode {
            "priority" => b
                .2
                .cmp(&a.2)
                .then_with(|| match (&a.3, &b.3) {
                    (Some(da), Some(db)) => da.cmp(db),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => std::cmp::Ordering::Equal,
                })
                .then_with(|| b.4.cmp(&a.4)),
            "created" => b.4.cmp(&a.4),
            "title" => a.1.to_lowercase().cmp(&b.1.to_lowercase()),
            _ => match (&a.3, &b.3) {
                (Some(da), Some(db)) => da.cmp(db),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            }
            .then_with(|| b.2.cmp(&a.2))
            .then_with(|| b.4.cmp(&a.4)),
        });

        Ok(Ok(filtered.into_iter().map(|r| r.0).collect()))
    })();

    let task_ids = match task_ids_res {
        Ok(Ok(ids)) => ids,
        Ok(Err(code)) => return code.into_response(),
        Err(e) => return map_err(e),
    };

    let mut items = Vec::with_capacity(task_ids.len());
    for tid in task_ids {
        match load_task_item(&state.storage, &tid, &auth.user_id, auth.role) {
            Ok(Some(item)) => items.push(item),
            Ok(None) => {}
            Err(e) => return map_err(e),
        }
    }
    Json(items).into_response()
}

pub async fn create_task(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(req): Json<CreateTaskRequest>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "tasks") {
        return r;
    }
    let title = req.title.trim();
    if title.is_empty() || title.chars().count() > 240 {
        return (StatusCode::BAD_REQUEST, "Invalid task title").into_response();
    }
    let due_date = match req.due_date.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => match validate_due_date(raw) {
            Ok(d) => Some(d),
            Err(m) => return (StatusCode::BAD_REQUEST, m).into_response(),
        },
        None => None,
    };
    let assignee_id = req
        .assignee_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let tags = normalize_tags(&req.tags);

    let mut unique_atts = Vec::new();
    let mut seen_atts = HashSet::new();
    for nid in &req.attachments {
        let clean = nid.trim();
        if !clean.is_empty() && seen_atts.insert(clean.to_string()) {
            if let Err(resp) =
                verify_attachment_readable(&state.storage, clean, &auth.user_id, auth.role)
            {
                return resp;
            }
            unique_atts.push(clean.to_string());
        }
    }

    let id = Uuid::new_v4().to_string();
    let now = now_unix();
    let insert_res: Result<Result<(), (StatusCode, &'static str)>, StorageError> = (|| {
        let mut conn = state.storage.conn.lock().unwrap();
        let access = list_access_conn(&conn, &auth.user_id, &req.list_id)?;
        match access {
            Some("owner") | Some("write") => {}
            Some("read") => return Ok(Err((StatusCode::FORBIDDEN, "Read-only list"))),
            _ => {
                let exists: Option<String> = conn
                    .query_row("SELECT id FROM task_lists WHERE id = ?1", params![req.list_id], |r| r.get(0))
                    .optional()?;
                return Ok(Err(if exists.is_some() {
                    (StatusCode::FORBIDDEN, "No access to list")
                } else {
                    (StatusCode::NOT_FOUND, "List not found")
                }));
            }
        }
        if let Some(ref aid) = assignee_id {
            let valid_assignees = assignees_for_list_conn(&conn, &req.list_id)?;
            if !valid_assignees.iter().any(|u| &u.user_id == aid) {
                return Ok(Err((StatusCode::BAD_REQUEST, "Invalid assignee for list")));
            }
        }
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO tasks (id, list_id, title, description, priority, due_date, completed, completed_at, assignee_id, created_by, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, NULL, ?7, ?8, ?9, ?10)",
            params![
                id,
                req.list_id,
                title,
                req.description,
                req.priority.as_i64(),
                due_date,
                assignee_id,
                auth.user_id,
                now,
                now
            ],
        )?;
        for t in &tags {
            tx.execute("INSERT OR IGNORE INTO task_tags (task_id, tag) VALUES (?1, ?2)", params![id, t])?;
        }
        for nid in &unique_atts {
            tx.execute(
                "INSERT OR IGNORE INTO task_attachments (task_id, node_id, added_by, added_at) VALUES (?1, ?2, ?3, ?4)",
                params![id, nid, auth.user_id, now],
            )?;
        }
        tx.commit()?;
        Ok(Ok(()))
    })();

    match insert_res {
        Ok(Ok(())) => match load_task_item(&state.storage, &id, &auth.user_id, auth.role) {
            Ok(Some(item)) => (StatusCode::CREATED, Json(item)).into_response(),
            Ok(None) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
            Err(e) => map_err(e),
        },
        Ok(Err((code, msg))) => (code, msg).into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn update_task(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(task_id): Path<String>,
    Json(req): Json<UpdateTaskRequest>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "tasks") {
        return r;
    }

    // Validate new due_date if provided
    let parsed_due: Option<Option<String>> = match req.due_date {
        None => None,
        Some(None) => Some(None),
        Some(Some(ref raw)) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                Some(None)
            } else {
                match validate_due_date(trimmed) {
                    Ok(d) => Some(Some(d)),
                    Err(m) => return (StatusCode::BAD_REQUEST, m).into_response(),
                }
            }
        }
    };

    // If attachments are being updated, verify read access for newly added node_ids
    let existing_atts: HashSet<String> = {
        let conn = state.storage.conn.lock().unwrap();
        let mut stmt = match conn.prepare("SELECT node_id FROM task_attachments WHERE task_id = ?1") {
            Ok(s) => s,
            Err(e) => return map_err(e.into()),
        };
        stmt.query_map(params![task_id], |r| r.get::<_, String>(0))
            .map(|it| it.filter_map(Result::ok).collect())
            .unwrap_or_default()
    };

    let new_atts: Option<Vec<String>> = if let Some(ref atts) = req.attachments {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for nid in atts {
            let clean = nid.trim();
            if !clean.is_empty() && seen.insert(clean.to_string()) {
                if !existing_atts.contains(clean) {
                    if let Err(resp) = verify_attachment_readable(
                        &state.storage,
                        clean,
                        &auth.user_id,
                        auth.role,
                    ) {
                        return resp;
                    }
                }
                out.push(clean.to_string());
            }
        }
        Some(out)
    } else {
        None
    };

    let now = now_unix();
    let update_res: Result<Result<(), (StatusCode, &'static str)>, StorageError> = (|| {
        let mut conn = state.storage.conn.lock().unwrap();
        let cur: Option<(String, String, String, i64, Option<String>, bool, Option<i64>, Option<String>)> = conn
            .query_row(
                "SELECT list_id, title, description, priority, due_date, completed, completed_at, assignee_id
                 FROM tasks WHERE id = ?1",
                params![task_id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get::<_, i64>(5)? != 0,
                        r.get(6)?,
                        r.get(7)?,
                    ))
                },
            )
            .optional()?;
        let Some((cur_list, mut title, mut desc, mut prio, mut due, mut completed, mut completed_at, mut assignee)) = cur else {
            return Ok(Err((StatusCode::NOT_FOUND, "Task not found")));
        };
        match list_access_conn(&conn, &auth.user_id, &cur_list)? {
            Some("owner") | Some("write") => {}
            _ => return Ok(Err((StatusCode::FORBIDDEN, "No write access to task"))),
        }
        let target_list = if let Some(ref nl) = req.list_id {
            if nl != &cur_list {
                match list_access_conn(&conn, &auth.user_id, nl)? {
                    Some("owner") | Some("write") => nl.clone(),
                    _ => return Ok(Err((StatusCode::FORBIDDEN, "No write access to target list"))),
                }
            } else {
                cur_list.clone()
            }
        } else {
            cur_list.clone()
        };

        if let Some(t) = req.title {
            let clean = t.trim();
            if clean.is_empty() || clean.chars().count() > 240 {
                return Ok(Err((StatusCode::BAD_REQUEST, "Invalid task title")));
            }
            title = clean.to_string();
        }
        if let Some(d) = req.description {
            desc = d;
        }
        if let Some(p) = req.priority {
            prio = p.as_i64();
        }
        if let Some(d) = parsed_due {
            due = d;
        }
        if let Some(c) = req.completed {
            if c != completed {
                completed = c;
                completed_at = if c { Some(now) } else { None };
            }
        }
        if let Some(a) = req.assignee_id {
            assignee = a.and_then(|s| {
                let t = s.trim();
                if t.is_empty() { None } else { Some(t.to_string()) }
            });
        }
        if let Some(ref aid) = assignee {
            let valid_assignees = assignees_for_list_conn(&conn, &target_list)?;
            if !valid_assignees.iter().any(|u| &u.user_id == aid) {
                return Ok(Err((StatusCode::BAD_REQUEST, "Invalid assignee for list")));
            }
        }

        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE tasks
             SET list_id = ?1, title = ?2, description = ?3, priority = ?4, due_date = ?5,
                 completed = ?6, completed_at = ?7, assignee_id = ?8, updated_at = ?9
             WHERE id = ?10",
            params![
                target_list,
                title,
                desc,
                prio,
                due,
                if completed { 1i64 } else { 0i64 },
                completed_at,
                assignee,
                now,
                task_id
            ],
        )?;
        if let Some(ref raw_tags) = req.tags {
            let tags = normalize_tags(raw_tags);
            tx.execute("DELETE FROM task_tags WHERE task_id = ?1", params![task_id])?;
            for t in &tags {
                tx.execute(
                    "INSERT OR IGNORE INTO task_tags (task_id, tag) VALUES (?1, ?2)",
                    params![task_id, t],
                )?;
            }
        }
        if let Some(ref atts) = new_atts {
            tx.execute("DELETE FROM task_attachments WHERE task_id = ?1", params![task_id])?;
            for nid in atts {
                tx.execute(
                    "INSERT OR IGNORE INTO task_attachments (task_id, node_id, added_by, added_at) VALUES (?1, ?2, ?3, ?4)",
                    params![task_id, nid, auth.user_id, now],
                )?;
            }
        }
        tx.commit()?;
        Ok(Ok(()))
    })();

    match update_res {
        Ok(Ok(())) => match load_task_item(&state.storage, &task_id, &auth.user_id, auth.role) {
            Ok(Some(item)) => Json(item).into_response(),
            Ok(None) => StatusCode::NOT_FOUND.into_response(),
            Err(e) => map_err(e),
        },
        Ok(Err((code, msg))) => (code, msg).into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn delete_task(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(task_id): Path<String>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "tasks") {
        return r;
    }
    let res: Result<StatusCode, StorageError> = (|| {
        let mut conn = state.storage.conn.lock().unwrap();
        let list_id: Option<String> = conn
            .query_row("SELECT list_id FROM tasks WHERE id = ?1", params![task_id], |r| r.get(0))
            .optional()?;
        let Some(lid) = list_id else {
            return Ok(StatusCode::NOT_FOUND);
        };
        match list_access_conn(&conn, &auth.user_id, &lid)? {
            Some("owner") | Some("write") => {}
            _ => return Ok(StatusCode::FORBIDDEN),
        }
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM task_tags WHERE task_id = ?1", params![task_id])?;
        tx.execute("DELETE FROM task_attachments WHERE task_id = ?1", params![task_id])?;
        tx.execute("DELETE FROM tasks WHERE id = ?1", params![task_id])?;
        tx.commit()?;
        Ok(StatusCode::NO_CONTENT)
    })();
    match res {
        Ok(code) => code.into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn list_tags(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Response {
    if let Err(r) = require_app(&state, &auth, "tasks") {
        return r;
    }
    let res: Result<Vec<String>, StorageError> = (|| {
        let conn = state.storage.conn.lock().unwrap();
        let access_map = accessible_list_ids_conn(&conn, &auth.user_id)?;
        if access_map.is_empty() {
            return Ok(Vec::new());
        }
        let mut stmt = conn.prepare(
            "SELECT DISTINCT t.list_id, tt.tag FROM task_tags tt JOIN tasks t ON t.id = tt.task_id",
        )?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for (lid, tag) in rows {
            if access_map.contains_key(&lid) && seen.insert(tag.to_lowercase()) {
                out.push(tag);
            }
        }
        out.sort_by_key(|a| a.to_lowercase());
        Ok(out)
    })();
    match res {
        Ok(tags) => Json(tags).into_response(),
        Err(e) => map_err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_calendar_dates() {
        assert_eq!(validate_due_date("2026-12-21"), Ok("2026-12-21".to_string()));
        assert_eq!(validate_due_date("2024-02-29"), Ok("2024-02-29".to_string()));
        assert!(validate_due_date("2025-02-29").is_err());
        assert!(validate_due_date("2026-13-01").is_err());
        assert!(validate_due_date("2026-1-1").is_err());
        assert!(validate_due_date("not-a-date").is_err());
    }

    #[test]
    fn normalizes_tags_with_dedup_and_limits() {
        let tags = normalize_tags(&[
            "  Home ".to_string(),
            "".to_string(),
            "home".to_string(),
            "Work".to_string(),
        ]);
        assert_eq!(tags, vec!["Home".to_string(), "Work".to_string()]);
    }
}
