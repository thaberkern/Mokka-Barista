use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use argon2::{
    Argon2, PasswordHash, PasswordHasher, PasswordVerifier,
    password_hash::SaltString,
};
use mokkabarista_core::model::{
    TrashEntry, AdminOverview, AdminSpaceSummary, AdminUserSummary, ApiTokenInfo, AppInfo, AppKind,
    CreatedApiToken, McpAuditEntry, SpaceMember, GroupInfo, NodeKind, NodeMetadata, ShareEntry,
    SharePermission, ShareTargetKind, SpaceInfo, TusUploadSession, UserAccount, UserRole,
    normalize_lang,
};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use uuid::Uuid;

#[derive(Debug)]
pub enum StorageError {
    InvalidPath(String),
    NotFound(String),
    AlreadyExists(String),
    Conflict(String),
    PreconditionFailed(String),
    Io(std::io::Error),
    Db(rusqlite::Error),
}

impl From<std::io::Error> for StorageError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<rusqlite::Error> for StorageError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Db(e)
    }
}

#[derive(Clone)]
pub struct Storage {
    pub(crate) conn: Arc<Mutex<Connection>>,
    data_dir: PathBuf,
    db_path: PathBuf,
    blobs_dir: PathBuf,
    tus_dir: PathBuf,
    oc_uploads_dir: PathBuf,
    avatars_dir: PathBuf,
    tmp_dir: PathBuf,
    pub(crate) notes_dir: PathBuf,
    pub(crate) note_assets_dir: PathBuf,
}

/// Trashed nodes live below this hidden folder; it never shows up in
/// listings, WebDAV, search or sync.
pub const TRASH_ROOT: &str = "/.trash";
/// Items stay in the trash this long before they are purged.
pub const TRASH_RETENTION_SECS: i64 = 30 * 86_400;

pub fn is_trash_path(path: &str) -> bool {
    path == TRASH_ROOT || path.starts_with("/.trash/")
}

/// `/spaces` itself and `/spaces/{id}` (a space root) can't be trashed.
fn is_protected_path(path: &str) -> bool {
    path == "/" || path == "/spaces" || is_trash_path(path) || {
        let rest = path.strip_prefix("/spaces/").unwrap_or("");
        !rest.is_empty() && !rest.contains('/')
    }
}

/// SQL condition "path is below ?N" without LIKE (where `_` and `%` in
/// names would act as wildcards).
fn below(param: usize) -> String {
    format!("substr(path, 1, length(?{param})) = ?{param}")
}

impl Storage {
    pub fn open(data_dir: &Path) -> Result<Self, StorageError> {
        let blobs_dir = data_dir.join("blobs");
        let tus_dir = data_dir.join("tus");
        let oc_uploads_dir = data_dir.join("oc_uploads");
        let avatars_dir = data_dir.join("avatars");
        let tmp_dir = data_dir.join("tmp");
        let notes_dir = data_dir.join("notes");
        let note_assets_dir = notes_dir.join("assets");
        fs::create_dir_all(&tmp_dir)?;
        fs::create_dir_all(&blobs_dir)?;
        fs::create_dir_all(&tus_dir)?;
        fs::create_dir_all(&oc_uploads_dir)?;
        fs::create_dir_all(&avatars_dir)?;
        fs::create_dir_all(&note_assets_dir)?;

        let db_path = data_dir.join("metadata.db");
        let conn = Connection::open(&db_path)?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA busy_timeout = 5000;
            CREATE TABLE IF NOT EXISTS nodes (
                id TEXT PRIMARY KEY,
                parent_id TEXT,
                owner_id TEXT NOT NULL DEFAULT 'admin',
                path TEXT UNIQUE NOT NULL,
                name TEXT NOT NULL,
                kind TEXT NOT NULL,
                size INTEGER NOT NULL,
                content_type TEXT NOT NULL,
                etag TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_nodes_parent ON nodes(parent_id);
            CREATE TABLE IF NOT EXISTS tus_uploads (
                id TEXT PRIMARY KEY,
                target_path TEXT NOT NULL,
                offset INTEGER NOT NULL,
                length INTEGER,
                content_type TEXT,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS wopi_locks (
                file_id TEXT PRIMARY KEY,
                lock_id TEXT NOT NULL,
                expires_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS service_event_stats (
                target TEXT PRIMARY KEY,
                failures INTEGER NOT NULL DEFAULT 0,
                last_error_at INTEGER,
                last_error TEXT
            );
            CREATE TABLE IF NOT EXISTS sessions (
                token_hash TEXT PRIMARY KEY,
                user_id TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                expires_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_sessions_user ON sessions(user_id);
            CREATE INDEX IF NOT EXISTS idx_sessions_exp ON sessions(expires_at);
            CREATE TABLE IF NOT EXISTS users (
                id TEXT PRIMARY KEY,
                username TEXT UNIQUE NOT NULL,
                display_name TEXT NOT NULL,
                email TEXT NOT NULL,
                password_hash TEXT NOT NULL,
                role TEXT NOT NULL,
                active INTEGER NOT NULL DEFAULT 1,
                lang TEXT NOT NULL DEFAULT 'en',
                created_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS groups (
                id TEXT PRIMARY KEY,
                name TEXT UNIQUE NOT NULL,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS group_members (
                group_id TEXT NOT NULL,
                user_id TEXT NOT NULL,
                PRIMARY KEY (group_id, user_id)
            );
            CREATE TABLE IF NOT EXISTS shares (
                id TEXT PRIMARY KEY,
                node_id TEXT NOT NULL,
                target_kind TEXT NOT NULL,
                target_id TEXT NOT NULL,
                permission TEXT NOT NULL,
                created_by TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS spaces (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                root_id TEXT NOT NULL,
                root_path TEXT UNIQUE NOT NULL,
                color TEXT NOT NULL DEFAULT '#143642',
                owner_id TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS trash (
                id TEXT PRIMARY KEY,
                node_id TEXT NOT NULL,
                name TEXT NOT NULL,
                original_path TEXT NOT NULL,
                kind TEXT NOT NULL,
                size INTEGER NOT NULL,
                deleted_by TEXT NOT NULL,
                deleted_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS favorites (
                user_id TEXT NOT NULL,
                node_id TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                PRIMARY KEY (user_id, node_id)
            );
            CREATE TABLE IF NOT EXISTS external_apps (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                url TEXT NOT NULL,
                icon TEXT NOT NULL DEFAULT 'globe',
                sort_order INTEGER NOT NULL DEFAULT 100,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS group_app_overrides (
                group_id TEXT NOT NULL,
                app_id TEXT NOT NULL,
                enabled INTEGER NOT NULL,
                PRIMARY KEY (group_id, app_id)
            );
            CREATE TABLE IF NOT EXISTS task_lists (
                id TEXT PRIMARY KEY,
                owner_id TEXT NOT NULL,
                name TEXT NOT NULL,
                color TEXT NOT NULL DEFAULT '#3EE6B0',
                sort_order INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS task_list_shares (
                id TEXT PRIMARY KEY,
                list_id TEXT NOT NULL,
                target_kind TEXT NOT NULL,
                target_id TEXT NOT NULL,
                perm TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                UNIQUE(list_id, target_kind, target_id)
            );
            CREATE TABLE IF NOT EXISTS tasks (
                id TEXT PRIMARY KEY,
                list_id TEXT NOT NULL,
                title TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                priority INTEGER NOT NULL DEFAULT 0,
                due_date TEXT,
                completed INTEGER NOT NULL DEFAULT 0,
                completed_at INTEGER,
                assignee_id TEXT,
                created_by TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS task_tags (
                task_id TEXT NOT NULL,
                tag TEXT NOT NULL,
                PRIMARY KEY (task_id, tag)
            );
            CREATE TABLE IF NOT EXISTS task_attachments (
                task_id TEXT NOT NULL,
                node_id TEXT NOT NULL,
                added_by TEXT NOT NULL,
                added_at INTEGER NOT NULL,
                PRIMARY KEY (task_id, node_id)
            );
            CREATE INDEX IF NOT EXISTS idx_tasks_list_done ON tasks(list_id, completed, due_date);
            CREATE INDEX IF NOT EXISTS idx_tasks_assignee ON tasks(assignee_id, completed);
            CREATE INDEX IF NOT EXISTS idx_task_tags_tag ON task_tags(tag);
            CREATE TABLE IF NOT EXISTS api_tokens (
                id TEXT PRIMARY KEY,
                user_id TEXT NOT NULL,
                name TEXT NOT NULL,
                prefix TEXT NOT NULL,
                token_hash TEXT NOT NULL UNIQUE,
                scopes_json TEXT NOT NULL,
                expires_at INTEGER,
                last_used_at INTEGER,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS mcp_audit_log (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                created_at INTEGER NOT NULL,
                user_id TEXT NOT NULL,
                token_id TEXT NOT NULL,
                token_name TEXT NOT NULL,
                tool_name TEXT NOT NULL,
                target TEXT NOT NULL DEFAULT '',
                ok INTEGER NOT NULL,
                error_summary TEXT,
                duration_ms INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_api_tokens_user ON api_tokens(user_id);
            CREATE INDEX IF NOT EXISTS idx_mcp_audit_user_time ON mcp_audit_log(user_id, created_at DESC);
            CREATE INDEX IF NOT EXISTS idx_mcp_audit_time ON mcp_audit_log(created_at DESC);
            CREATE TABLE IF NOT EXISTS note_folders (
                id TEXT PRIMARY KEY,
                owner_id TEXT NOT NULL,
                name TEXT NOT NULL,
                sort_order INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS notes (
                id TEXT PRIMARY KEY,
                owner_id TEXT NOT NULL,
                folder_id TEXT,
                title TEXT NOT NULL,
                excerpt TEXT NOT NULL DEFAULT '',
                pinned INTEGER NOT NULL DEFAULT 0,
                version INTEGER NOT NULL DEFAULT 1,
                deleted_at INTEGER,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS note_tags (
                note_id TEXT NOT NULL,
                tag TEXT NOT NULL,
                source TEXT NOT NULL DEFAULT 'inline',
                PRIMARY KEY (note_id, tag)
            );
            CREATE TABLE IF NOT EXISTS note_shares (
                id TEXT PRIMARY KEY,
                resource_kind TEXT NOT NULL,
                resource_id TEXT NOT NULL,
                target_kind TEXT NOT NULL,
                target_id TEXT NOT NULL,
                perm TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                UNIQUE(resource_kind, resource_id, target_kind, target_id)
            );
            CREATE TABLE IF NOT EXISTS note_assets (
                id TEXT PRIMARY KEY,
                note_id TEXT NOT NULL,
                content_type TEXT NOT NULL,
                ext TEXT NOT NULL,
                size INTEGER NOT NULL,
                created_by TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );
            CREATE VIRTUAL TABLE IF NOT EXISTS notes_fts USING fts5(
                note_id UNINDEXED,
                title,
                body,
                tags,
                tokenize = 'unicode61 remove_diacritics 2'
            );
            CREATE INDEX IF NOT EXISTS idx_notes_owner_del ON notes(owner_id, deleted_at, pinned DESC, updated_at DESC);
            CREATE INDEX IF NOT EXISTS idx_notes_folder ON notes(folder_id, deleted_at);
            CREATE INDEX IF NOT EXISTS idx_note_tags_tag ON note_tags(tag);
            CREATE INDEX IF NOT EXISTS idx_note_assets_note ON note_assets(note_id);
            ",
        )?;

        let now = now_unix();
        let _ = conn.execute("ALTER TABLE nodes ADD COLUMN owner_id TEXT NOT NULL DEFAULT 'admin'", []);
        let _ = conn.execute("ALTER TABLE users ADD COLUMN lang TEXT NOT NULL DEFAULT 'en'", []);
        let _ = conn.execute("ALTER TABLE users ADD COLUMN avatar_mime TEXT NOT NULL DEFAULT ''", []);
        let _ = conn.execute("ALTER TABLE users ADD COLUMN last_seen_at INTEGER NOT NULL DEFAULT 0", []);
        let _ = conn.execute("ALTER TABLE tus_uploads ADD COLUMN owner_id TEXT NOT NULL DEFAULT 'admin'", []);
        let _ = conn.execute("ALTER TABLE nodes ADD COLUMN taken_at INTEGER", []);
        let _ = conn.execute("ALTER TABLE nodes ADD COLUMN media_width INTEGER", []);
        let _ = conn.execute("ALTER TABLE nodes ADD COLUMN media_height INTEGER", []);
        let _ = conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_nodes_media_time ON nodes(kind, COALESCE(taken_at, updated_at) DESC, id DESC)",
            [],
        );
        conn.execute(
            "INSERT OR IGNORE INTO nodes (id, parent_id, owner_id, path, name, kind, size, content_type, etag, created_at, updated_at)
             VALUES (?1, NULL, 'admin', '/', '', 'directory', 0, 'httpd/unix-directory', '\"root\"', ?2, ?2)",
            params!["root", now],
        )?;
        conn.execute(
            "INSERT INTO nodes (id, parent_id, owner_id, path, name, kind, size, content_type, etag, created_at, updated_at)
             SELECT 'trash-root', 'root', 'admin', ?1, '.trash', 'directory', 0, 'httpd/unix-directory', '\"trash\"', ?2, ?2
             WHERE NOT EXISTS (SELECT 1 FROM nodes WHERE path = ?1)",
            params![TRASH_ROOT, now],
        )?;

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            data_dir: data_dir.to_path_buf(),
            db_path,
            blobs_dir,
            tus_dir,
            oc_uploads_dir,
            avatars_dir,
            tmp_dir,
            notes_dir,
            note_assets_dir,
        })
    }

    pub fn blob_path(&self, id: &str) -> PathBuf {
        self.blobs_dir.join(id)
    }

    pub fn tmp_dir(&self) -> &Path {
        &self.tmp_dir
    }

    pub fn get_node(&self, raw_path: &str) -> Result<NodeMetadata, StorageError> {
        let path = normalize_path(raw_path)?;
        let conn = self.conn.lock().unwrap();
        get_node_by_path(&conn, &path)?.ok_or(StorageError::NotFound(path))
    }

    pub fn get_node_by_id(&self, id: &str) -> Result<NodeMetadata, StorageError> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT id, parent_id, owner_id, path, name, kind, size, content_type, etag, created_at, updated_at
             FROM nodes WHERE id = ?1",
            params![id],
            row_to_node,
        )
        .optional()?
        .ok_or_else(|| StorageError::NotFound(id.to_string()))
    }

    pub fn read_file_by_id(&self, id: &str) -> Result<(NodeMetadata, Vec<u8>), StorageError> {
        let node = self.get_node_by_id(id)?;
        if node.kind == NodeKind::Directory {
            return Err(StorageError::Conflict("cannot read directory body".to_string()));
        }
        let bytes = fs::read(self.blobs_dir.join(&node.id))?;
        Ok((node, bytes))
    }

    pub fn put_file_by_id(&self, id: &str, data: &[u8]) -> Result<NodeMetadata, StorageError> {
        let mut node = self.get_node_by_id(id)?;
        if node.kind == NodeKind::Directory {
            return Err(StorageError::Conflict("target is a directory".to_string()));
        }
        let updated_at = now_unix();
        let etag = compute_etag(data);
        fs::write(self.blobs_dir.join(&node.id), data)?;

        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE nodes SET size = ?1, etag = ?2, updated_at = ?3 WHERE id = ?4",
            params![data.len() as i64, etag, updated_at, node.id],
        )?;
        node.size = data.len() as u64;
        node.etag = etag;
        node.updated_at = updated_at;
        Ok(node)
    }

    pub fn get_wopi_lock(&self, file_id: &str) -> Result<Option<String>, StorageError> {
        let conn = self.conn.lock().unwrap();
        let now = now_unix();
        conn.execute("DELETE FROM wopi_locks WHERE expires_at <= ?1", params![now])?;
        let lock = conn
            .query_row(
                "SELECT lock_id FROM wopi_locks WHERE file_id = ?1",
                params![file_id],
                |r| r.get::<_, String>(0),
            )
            .optional()?;
        Ok(lock)
    }

    pub fn acquire_wopi_lock(&self, file_id: &str, lock_id: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        let now = now_unix();
        let _ = conn.execute("DELETE FROM wopi_locks WHERE expires_at <= ?1", params![now]);
        let existing: Option<String> = conn
            .query_row(
                "SELECT lock_id FROM wopi_locks WHERE file_id = ?1",
                params![file_id],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None);
        match existing {
            Some(cur) if cur != lock_id => Err(cur),
            _ => {
                let expires_at = now + 1800;
                let _ = conn.execute(
                    "INSERT OR REPLACE INTO wopi_locks (file_id, lock_id, expires_at) VALUES (?1, ?2, ?3)",
                    params![file_id, lock_id, expires_at],
                );
                Ok(())
            }
        }
    }

    pub fn refresh_wopi_lock(&self, file_id: &str, lock_id: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        let now = now_unix();
        let _ = conn.execute("DELETE FROM wopi_locks WHERE expires_at <= ?1", params![now]);
        let existing: Option<String> = conn
            .query_row(
                "SELECT lock_id FROM wopi_locks WHERE file_id = ?1",
                params![file_id],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None);
        match existing {
            Some(cur) if cur == lock_id => {
                let _ = conn.execute(
                    "UPDATE wopi_locks SET expires_at = ?1 WHERE file_id = ?2",
                    params![now + 1800, file_id],
                );
                Ok(())
            }
            Some(cur) => Err(cur),
            None => Err(String::new()),
        }
    }

    pub fn unlock_wopi_lock(&self, file_id: &str, lock_id: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        let now = now_unix();
        let _ = conn.execute("DELETE FROM wopi_locks WHERE expires_at <= ?1", params![now]);
        let existing: Option<String> = conn
            .query_row(
                "SELECT lock_id FROM wopi_locks WHERE file_id = ?1",
                params![file_id],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None);
        match existing {
            Some(cur) if cur == lock_id => {
                let _ = conn.execute("DELETE FROM wopi_locks WHERE file_id = ?1", params![file_id]);
                Ok(())
            }
            Some(cur) => Err(cur),
            None => Err(String::new()),
        }
    }

    pub fn unlock_and_relock_wopi_lock(
        &self,
        file_id: &str,
        old_lock: &str,
        new_lock: &str,
    ) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        let now = now_unix();
        let _ = conn.execute("DELETE FROM wopi_locks WHERE expires_at <= ?1", params![now]);
        let existing: Option<String> = conn
            .query_row(
                "SELECT lock_id FROM wopi_locks WHERE file_id = ?1",
                params![file_id],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None);
        match existing {
            Some(cur) if cur == old_lock => {
                let _ = conn.execute(
                    "UPDATE wopi_locks SET lock_id = ?1, expires_at = ?2 WHERE file_id = ?3",
                    params![new_lock, now + 1800, file_id],
                );
                Ok(())
            }
            Some(cur) => Err(cur),
            None => Err(String::new()),
        }
    }

    pub fn list_all_files(&self) -> Result<Vec<NodeMetadata>, StorageError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, parent_id, owner_id, path, name, kind, size, content_type, etag, created_at, updated_at
             FROM nodes WHERE kind = 'file' AND substr(path, 1, 8) != '/.trash/'",
        )?;
        let rows = stmt
            .query_map([], row_to_node)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn list_children(&self, raw_path: &str) -> Result<Vec<NodeMetadata>, StorageError> {
        let path = normalize_path(raw_path)?;
        let conn = self.conn.lock().unwrap();
        let parent = get_node_by_path(&conn, &path)?.ok_or_else(|| StorageError::NotFound(path.clone()))?;
        if parent.kind != NodeKind::Directory {
            return Ok(Vec::new());
        }
        let mut stmt = conn.prepare(
            "SELECT id, parent_id, owner_id, path, name, kind, size, content_type, etag, created_at, updated_at
             FROM nodes WHERE parent_id = ?1 ORDER BY kind DESC, name ASC",
        )?;
        let rows = stmt
            .query_map(params![parent.id], row_to_node)?
            .filter(|n| !matches!(n, Ok(node) if is_trash_path(&node.path)))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn create_dir(&self, raw_path: &str) -> Result<NodeMetadata, StorageError> {
        self.create_dir_owned(raw_path, "admin")
    }

    pub fn create_dir_owned(
        &self,
        raw_path: &str,
        owner_id: &str,
    ) -> Result<NodeMetadata, StorageError> {
        let path = normalize_path(raw_path)?;
        if path == "/" {
            return Err(StorageError::AlreadyExists(path));
        }
        let (parent_path, name) = split_parent(&path);
        let conn = self.conn.lock().unwrap();

        if get_node_by_path(&conn, &path)?.is_some() {
            return Err(StorageError::AlreadyExists(path));
        }
        let parent = get_node_by_path(&conn, &parent_path)?
            .ok_or_else(|| StorageError::Conflict(format!("missing parent {parent_path}")))?;
        if parent.kind != NodeKind::Directory {
            return Err(StorageError::Conflict("parent is not a directory".to_string()));
        }

        let now = now_unix();
        let id = Uuid::new_v4().to_string();
        let etag = format!("\"{}\"", &id[..8]);
        let node = NodeMetadata {
            id: id.clone(),
            parent_id: Some(parent.id.clone()),
            owner_id: owner_id.to_string(),
            path: path.clone(),
            name,
            kind: NodeKind::Directory,
            size: 0,
            content_type: "httpd/unix-directory".to_string(),
            etag: etag.clone(),
            created_at: now,
            updated_at: now,
        };
        conn.execute(
            "INSERT INTO nodes (id, parent_id, owner_id, path, name, kind, size, content_type, etag, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'directory', 0, ?6, ?7, ?8, ?8)",
            params![
                node.id,
                node.parent_id,
                node.owner_id,
                node.path,
                node.name,
                node.content_type,
                node.etag,
                now
            ],
        )?;
        Ok(node)
    }

    pub fn put_file(
        &self,
        raw_path: &str,
        data: &[u8],
        content_type: Option<&str>,
    ) -> Result<(NodeMetadata, bool), StorageError> {
        self.put_file_owned(raw_path, data, content_type, None, "admin")
    }

    pub fn put_file_with_mtime(
        &self,
        raw_path: &str,
        data: &[u8],
        content_type: Option<&str>,
        mtime_override: Option<i64>,
    ) -> Result<(NodeMetadata, bool), StorageError> {
        self.put_file_owned(raw_path, data, content_type, mtime_override, "admin")
    }

    pub fn put_file_owned(
        &self,
        raw_path: &str,
        data: &[u8],
        content_type: Option<&str>,
        mtime_override: Option<i64>,
        owner_id: &str,
    ) -> Result<(NodeMetadata, bool), StorageError> {
        let res = self.put_file_inner(
            raw_path,
            data.len() as u64,
            compute_etag(data),
            content_type,
            mtime_override,
            owner_id,
            |dst| fs::write(dst, data),
        )?;
        if res.0.content_type.starts_with("image/") {
            self.refresh_media_meta(&res.0.id);
        }
        Ok(res)
    }

    /// Stores a file whose content already sits in `src` (e.g. a finished
    /// TUS upload): it is moved into place instead of read into memory.
    pub fn put_file_from_path_owned(
        &self,
        raw_path: &str,
        src: &Path,
        content_type: Option<&str>,
        owner_id: &str,
    ) -> Result<(NodeMetadata, bool), StorageError> {
        let (size, etag) = compute_etag_file(src)?;
        let res = self.put_file_inner(raw_path, size, etag, content_type, None, owner_id, |dst| {
            fs::rename(src, dst).or_else(|_| fs::copy(src, dst).map(|_| ()))
        })?;
        if res.0.content_type.starts_with("image/") {
            self.refresh_media_meta(&res.0.id);
        }
        Ok(res)
    }

    /// Reads image header/EXIF (width, height, DateTimeOriginal) and caches it on `nodes`.
    pub fn refresh_media_meta(&self, node_id: &str) {
        let blob = self.blob_path(node_id);
        let meta = crate::image_meta::read_image_meta(&blob);
        let taken_at = meta.taken_at.as_deref().and_then(parse_iso_datetime_unix);
        let w = meta.width.map(|v| v as i64);
        let h = meta.height.map(|v| v as i64);
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute(
            "UPDATE nodes SET taken_at = ?1, media_width = ?2, media_height = ?3 WHERE id = ?4",
            params![taken_at, w, h, node_id],
        );
    }

    /// Backfills `taken_at`, `media_width`, `media_height` for up to `limit` existing image nodes.
    pub fn backfill_media_meta_batch(&self, limit: usize) -> usize {
        let ids: Vec<String> = {
            let conn = self.conn.lock().unwrap();
            let mut stmt = match conn.prepare(
                "SELECT id FROM nodes
                 WHERE kind = 'file' AND content_type LIKE 'image/%' AND media_width IS NULL
                 LIMIT ?1",
            ) {
                Ok(s) => s,
                Err(_) => return 0,
            };
            stmt.query_map(params![limit as i64], |r| r.get::<_, String>(0))
                .map(|it| it.filter_map(Result::ok).collect())
                .unwrap_or_default()
        };
        let count = ids.len();
        for id in ids {
            let blob = self.blob_path(&id);
            let meta = crate::image_meta::read_image_meta(&blob);
            let taken_at = meta.taken_at.as_deref().and_then(parse_iso_datetime_unix);
            // Store 0 if unreadable so we don't re-scan broken files forever
            let w = meta.width.unwrap_or(0) as i64;
            let h = meta.height.unwrap_or(0) as i64;
            let conn = self.conn.lock().unwrap();
            let _ = conn.execute(
                "UPDATE nodes SET taken_at = ?1, media_width = ?2, media_height = ?3 WHERE id = ?4",
                params![taken_at, w, h, id],
            );
        }
        count
    }

    #[allow(clippy::too_many_arguments)]
    fn put_file_inner(
        &self,
        raw_path: &str,
        size: u64,
        etag: String,
        content_type: Option<&str>,
        mtime_override: Option<i64>,
        owner_id: &str,
        store: impl FnOnce(&Path) -> std::io::Result<()>,
    ) -> Result<(NodeMetadata, bool), StorageError> {
        let path = normalize_path(raw_path)?;
        if path == "/" {
            return Err(StorageError::Conflict("cannot overwrite root".to_string()));
        }
        let (parent_path, name) = split_parent(&path);
        let conn = self.conn.lock().unwrap();

        let parent = get_node_by_path(&conn, &parent_path)?
            .ok_or_else(|| StorageError::Conflict(format!("missing parent {parent_path}")))?;
        if parent.kind != NodeKind::Directory {
            return Err(StorageError::Conflict("parent is not a directory".to_string()));
        }

        let existing = get_node_by_path(&conn, &path)?;
        if let Some(ref node) = existing {
            if node.kind == NodeKind::Directory {
                return Err(StorageError::Conflict("target is a directory".to_string()));
            }
        }

        let id = existing
            .as_ref()
            .map(|n| n.id.clone())
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let effective_owner = existing
            .as_ref()
            .map(|n| n.owner_id.clone())
            .unwrap_or_else(|| owner_id.to_string());
        let created_at = existing.as_ref().map(|n| n.created_at).unwrap_or_else(now_unix);
        let updated_at = mtime_override.unwrap_or_else(now_unix);
        let ctype = content_type
            .filter(|s| !s.is_empty())
            .unwrap_or("application/octet-stream")
            .to_string();

        store(&self.blobs_dir.join(&id))?;

        let node = NodeMetadata {
            id: id.clone(),
            parent_id: Some(parent.id),
            owner_id: effective_owner,
            path: path.clone(),
            name,
            kind: NodeKind::File,
            size,
            content_type: ctype,
            etag,
            created_at,
            updated_at,
        };

        if existing.is_some() {
            conn.execute(
                "UPDATE nodes SET size = ?1, content_type = ?2, etag = ?3, updated_at = ?4 WHERE id = ?5",
                params![node.size as i64, node.content_type, node.etag, updated_at, node.id],
            )?;
            Ok((node, false))
        } else {
            conn.execute(
                "INSERT INTO nodes (id, parent_id, owner_id, path, name, kind, size, content_type, etag, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'file', ?6, ?7, ?8, ?9, ?10)",
                params![
                    node.id,
                    node.parent_id,
                    node.owner_id,
                    node.path,
                    node.name,
                    node.size as i64,
                    node.content_type,
                    node.etag,
                    node.created_at,
                    node.updated_at
                ],
            )?;
            Ok((node, true))
        }
    }

    pub fn read_file(&self, raw_path: &str) -> Result<(NodeMetadata, Vec<u8>), StorageError> {
        let node = self.get_node(raw_path)?;
        if node.kind == NodeKind::Directory {
            return Err(StorageError::Conflict("cannot read directory body".to_string()));
        }
        let bytes = fs::read(self.blobs_dir.join(&node.id))?;
        Ok((node, bytes))
    }

    pub fn delete_node(&self, raw_path: &str) -> Result<NodeMetadata, StorageError> {
        let path = normalize_path(raw_path)?;
        if path == "/" {
            return Err(StorageError::Conflict("cannot delete root".to_string()));
        }
        let conn = self.conn.lock().unwrap();
        let node = get_node_by_path(&conn, &path)?.ok_or(StorageError::NotFound(path.clone()))?;

        if node.kind == NodeKind::File {
            let _ = fs::remove_file(self.blobs_dir.join(&node.id));
            conn.execute("DELETE FROM nodes WHERE id = ?1", params![node.id])?;
        } else {
            let prefix = format!("{path}/");
            let mut stmt = conn.prepare(&format!("SELECT id, kind FROM nodes WHERE path = ?1 OR {}", below(2)))?;
            let targets = stmt
                .query_map(params![path, prefix], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            drop(stmt);

            for (id, kind) in targets {
                if kind == "file" {
                    let _ = fs::remove_file(self.blobs_dir.join(&id));
                }
                conn.execute("DELETE FROM nodes WHERE id = ?1", params![id])?;
            }
        }
        Ok(node)
    }

    pub fn move_node(
        &self,
        raw_src: &str,
        raw_dst: &str,
        overwrite: bool,
    ) -> Result<(NodeMetadata, bool), StorageError> {
        let src_path = normalize_path(raw_src)?;
        let dst_path = normalize_path(raw_dst)?;
        if src_path == "/" || dst_path == "/" {
            return Err(StorageError::Conflict("cannot move root".to_string()));
        }
        if src_path == dst_path {
            let node = self.get_node(&src_path)?;
            return Ok((node, false));
        }
        if dst_path.starts_with(&format!("{src_path}/")) {
            return Err(StorageError::Conflict("cannot move directory into itself".to_string()));
        }

        let (dst_parent_path, dst_name) = split_parent(&dst_path);
        let replaced = {
            let conn = self.conn.lock().unwrap();
            let dst_exists = get_node_by_path(&conn, &dst_path)?.is_some();
            if dst_exists && !overwrite {
                return Err(StorageError::PreconditionFailed("destination exists".to_string()));
            }
            dst_exists
        };
        if replaced {
            self.delete_node(&dst_path)?;
        }

        let conn = self.conn.lock().unwrap();
        let src_node = get_node_by_path(&conn, &src_path)?.ok_or(StorageError::NotFound(src_path.clone()))?;
        let dst_parent = get_node_by_path(&conn, &dst_parent_path)?
            .ok_or_else(|| StorageError::Conflict(format!("missing parent {dst_parent_path}")))?;
        if dst_parent.kind != NodeKind::Directory {
            return Err(StorageError::Conflict("destination parent is not a directory".to_string()));
        }

        let now = now_unix();
        conn.execute(
            "UPDATE nodes SET parent_id = ?1, path = ?2, name = ?3, updated_at = ?4 WHERE id = ?5",
            params![dst_parent.id, dst_path, dst_name, now, src_node.id],
        )?;

        if src_node.kind == NodeKind::Directory {
            let old_prefix = format!("{src_path}/");
            let mut stmt = conn.prepare(&format!("SELECT id, path FROM nodes WHERE {}", below(1)))?;
            let descendants = stmt
                .query_map(params![old_prefix], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            drop(stmt);

            for (desc_id, desc_path) in descendants {
                let suffix = &desc_path[old_prefix.len()..];
                let new_desc_path = format!("{dst_path}/{suffix}");
                conn.execute(
                    "UPDATE nodes SET path = ?1, updated_at = ?2 WHERE id = ?3",
                    params![new_desc_path, now, desc_id],
                )?;
            }
        }

        let updated = get_node_by_path(&conn, &dst_path)?.unwrap();
        Ok((updated, !replaced))
    }

    pub fn copy_node(
        &self,
        raw_src: &str,
        raw_dst: &str,
        overwrite: bool,
    ) -> Result<(NodeMetadata, bool), StorageError> {
        let src_path = normalize_path(raw_src)?;
        let dst_path = normalize_path(raw_dst)?;
        if src_path == "/" || dst_path == "/" {
            return Err(StorageError::Conflict("cannot copy root".to_string()));
        }
        if dst_path.starts_with(&format!("{src_path}/")) {
            return Err(StorageError::Conflict("cannot copy directory into itself".to_string()));
        }

        let src_node = self.get_node(&src_path)?;
        let dst_exists = self.get_node(&dst_path).is_ok();
        if dst_exists && !overwrite {
            return Err(StorageError::PreconditionFailed("destination exists".to_string()));
        }
        if dst_exists {
            self.delete_node(&dst_path)?;
        }

        if src_node.kind == NodeKind::File {
            let (_, bytes) = self.read_file(&src_path)?;
            return self.put_file(&dst_path, &bytes, Some(&src_node.content_type));
        }

        let dir_node = self.create_dir(&dst_path)?;
        for child in self.list_children(&src_path)? {
            let child_dst = format!("{dst_path}/{}", child.name);
            self.copy_node(&child.path, &child_dst, true)?;
        }
        Ok((dir_node, !dst_exists))
    }

    pub fn create_tus_upload(
        &self,
        raw_target_path: &str,
        length: Option<u64>,
        content_type: Option<String>,
        owner_id: &str,
    ) -> Result<TusUploadSession, StorageError> {
        let target_path = normalize_path(raw_target_path)?;
        if target_path == "/" || is_trash_path(&target_path) {
            return Err(StorageError::Conflict("invalid target path".to_string()));
        }
        let (parent_path, _) = split_parent(&target_path);
        {
            let conn = self.conn.lock().unwrap();
            let parent = get_node_by_path(&conn, &parent_path)?
                .ok_or_else(|| StorageError::Conflict(format!("missing parent {parent_path}")))?;
            if parent.kind != NodeKind::Directory {
                return Err(StorageError::Conflict("parent is not a directory".to_string()));
            }
        }

        let id = Uuid::new_v4().to_string();
        let now = now_unix();
        fs::write(self.tus_dir.join(&id), b"")?;

        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO tus_uploads (id, target_path, offset, length, content_type, created_at, owner_id)
             VALUES (?1, ?2, 0, ?3, ?4, ?5, ?6)",
            params![id, target_path, length.map(|l| l as i64), content_type, now, owner_id],
        )?;

        Ok(TusUploadSession {
            id,
            target_path,
            offset: 0,
            length,
            content_type,
            created_at: now,
        })
    }

    /// The user who started an upload (only they may continue it).
    pub fn tus_upload_owner(&self, id: &str) -> Result<String, StorageError> {
        let conn = self.conn.lock().unwrap();
        conn.query_row("SELECT owner_id FROM tus_uploads WHERE id = ?1", params![id], |r| r.get(0))
            .optional()?
            .ok_or_else(|| StorageError::NotFound(id.to_string()))
    }

    pub fn get_tus_upload(&self, id: &str) -> Result<TusUploadSession, StorageError> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT id, target_path, offset, length, content_type, created_at FROM tus_uploads WHERE id = ?1",
            params![id],
            |r| {
                Ok(TusUploadSession {
                    id: r.get(0)?,
                    target_path: r.get(1)?,
                    offset: r.get::<_, i64>(2)? as u64,
                    length: r.get::<_, Option<i64>>(3)?.map(|v| v as u64),
                    content_type: r.get(4)?,
                    created_at: r.get(5)?,
                })
            },
        )
        .optional()?
        .ok_or_else(|| StorageError::NotFound(id.to_string()))
    }

    pub fn append_tus_chunk(
        &self,
        id: &str,
        expected_offset: u64,
        chunk: &[u8],
    ) -> Result<(TusUploadSession, Option<NodeMetadata>), StorageError> {
        let mut session = self.get_tus_upload(id)?;
        if session.offset != expected_offset {
            return Err(StorageError::Conflict(format!(
                "offset mismatch: expected {}, got {}",
                session.offset, expected_offset
            )));
        }

        let new_offset = session.offset + chunk.len() as u64;
        if let Some(max_len) = session.length {
            if new_offset > max_len {
                return Err(StorageError::Conflict("upload exceeds declared length".to_string()));
            }
        }

        let tus_file = self.tus_dir.join(id);
        let mut file = OpenOptions::new().write(true).open(&tus_file)?;
        file.seek(SeekFrom::Start(session.offset))?;
        file.write_all(chunk)?;
        file.flush()?;
        drop(file);

        {
            let conn = self.conn.lock().unwrap();
            conn.execute(
                "UPDATE tus_uploads SET offset = ?1 WHERE id = ?2",
                params![new_offset as i64, id],
            )?;
        }
        session.offset = new_offset;

        if session.length == Some(new_offset) {
            let owner = self.tus_upload_owner(id)?;
            let (node, _) = self.put_file_from_path_owned(
                &session.target_path,
                &tus_file,
                session.content_type.as_deref(),
                &owner,
            )?;
            let _ = fs::remove_file(&tus_file);
            let conn = self.conn.lock().unwrap();
            conn.execute("DELETE FROM tus_uploads WHERE id = ?1", params![id])?;
            return Ok((session, Some(node)));
        }

        Ok((session, None))
    }

    pub fn delete_tus_upload(&self, id: &str) -> Result<(), StorageError> {
        let _ = self.get_tus_upload(id)?;
        let _ = fs::remove_file(self.tus_dir.join(id));
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM tus_uploads WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn create_oc_upload(&self, user: &str, upload_id: &str) -> Result<(), StorageError> {
        let dir = self.oc_upload_dir(user, upload_id)?;
        if dir.exists() {
            return Err(StorageError::AlreadyExists(upload_id.to_string()));
        }
        fs::create_dir_all(&dir)?;
        Ok(())
    }

    pub fn put_oc_chunk(
        &self,
        user: &str,
        upload_id: &str,
        chunk_name: &str,
        data: &[u8],
    ) -> Result<(), StorageError> {
        validate_segment(chunk_name)?;
        let dir = self.oc_upload_dir(user, upload_id)?;
        if !dir.exists() {
            return Err(StorageError::NotFound(upload_id.to_string()));
        }
        fs::write(dir.join(chunk_name), data)?;
        Ok(())
    }

    pub fn assemble_oc_upload(
        &self,
        user: &str,
        upload_id: &str,
        target_path: &str,
        content_type: Option<&str>,
        mtime_override: Option<i64>,
    ) -> Result<(NodeMetadata, bool), StorageError> {
        let dir = self.oc_upload_dir(user, upload_id)?;
        if !dir.exists() {
            return Err(StorageError::NotFound(upload_id.to_string()));
        }
        let mut chunk_names: Vec<String> = fs::read_dir(&dir)?
            .filter_map(|e| e.ok())
            .filter(|e| e.path().is_file())
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        chunk_names.sort();

        let mut assembled = Vec::new();
        for name in chunk_names {
            let bytes = fs::read(dir.join(name))?;
            assembled.extend_from_slice(&bytes);
        }

        let res = self.put_file_with_mtime(target_path, &assembled, content_type, mtime_override)?;
        let _ = fs::remove_dir_all(&dir);
        Ok(res)
    }

    pub fn delete_oc_upload(&self, user: &str, upload_id: &str) -> Result<(), StorageError> {
        let dir = self.oc_upload_dir(user, upload_id)?;
        if !dir.exists() {
            return Err(StorageError::NotFound(upload_id.to_string()));
        }
        fs::remove_dir_all(&dir)?;
        Ok(())
    }

    pub fn ensure_seed_admin(&self, username: &str, password: &str) -> Result<(), StorageError> {
        let conn = self.conn.lock().unwrap();
        let exists: Option<String> = conn
            .query_row(
                "SELECT id FROM users WHERE username = ?1",
                params![username],
                |r| r.get(0),
            )
            .optional()?;
        if exists.is_none() {
            let now = now_unix();
            let hash = hash_password(password);
            conn.execute(
                "INSERT INTO users (id, username, display_name, email, password_hash, role, active, created_at)
                 VALUES ('admin', ?1, ?1, ?2, ?3, 'admin', 1, ?4)",
                params![username, format!("{username}@mokkabarista.local"), hash, now],
            )?;
        }
        Ok(())
    }

    pub fn authenticate_user(
        &self,
        username: &str,
        password: &str,
    ) -> Result<Option<UserAccount>, StorageError> {
        let conn = self.conn.lock().unwrap();
        let row = conn
            .query_row(
                "SELECT id, username, display_name, email, password_hash, role, active, lang, created_at
                 FROM users WHERE username = ?1",
                params![username],
                |r| {
                    let active: i64 = r.get(6)?;
                    let role_str: String = r.get(5)?;
                    let lang_str: String = r.get(7)?;
                    let hash: String = r.get(4)?;
                    Ok((
                        UserAccount {
                            id: r.get(0)?,
                            username: r.get(1)?,
                            display_name: r.get(2)?,
                            email: r.get(3)?,
                            role: UserRole::parse(&role_str).unwrap_or(UserRole::User),
                            active: active != 0,
                            lang: normalize_lang(&lang_str).to_string(),
                            created_at: r.get(8)?,
                        },
                        hash,
                    ))
                },
            )
            .optional()?;
        if let Some((user, hash)) = row {
            if user.active && verify_password(password, &hash) {
                // Record activity at most once a minute: crema signs in with
                // Basic auth on every request, so this must stay cheap.
                let now = now_unix();
                let _ = conn.execute(
                    "UPDATE users SET last_seen_at = ?1 WHERE id = ?2 AND last_seen_at < ?3",
                    params![now, user.id, now - 60],
                );
                return Ok(Some(user));
            }
        }
        Ok(None)
    }

    pub fn list_users(&self) -> Result<Vec<UserAccount>, StorageError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, username, display_name, email, role, active, lang, created_at
             FROM users ORDER BY username ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                let role_str: String = r.get(4)?;
                let active: i64 = r.get(5)?;
                let lang_str: String = r.get(6)?;
                Ok(UserAccount {
                    id: r.get(0)?,
                    username: r.get(1)?,
                    display_name: r.get(2)?,
                    email: r.get(3)?,
                    role: UserRole::parse(&role_str).unwrap_or(UserRole::User),
                    active: active != 0,
                    lang: normalize_lang(&lang_str).to_string(),
                    created_at: r.get(7)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn create_user(
        &self,
        username: &str,
        password: &str,
        display_name: &str,
        email: &str,
        role: UserRole,
        lang: &str,
    ) -> Result<UserAccount, StorageError> {
        let clean = username.trim();
        if clean.is_empty() {
            return Err(StorageError::InvalidPath("empty username".to_string()));
        }
        let norm_lang = normalize_lang(lang).to_string();
        let conn = self.conn.lock().unwrap();
        let exists: Option<String> = conn
            .query_row(
                "SELECT id FROM users WHERE username = ?1",
                params![clean],
                |r| r.get(0),
            )
            .optional()?;
        if exists.is_some() {
            return Err(StorageError::AlreadyExists(clean.to_string()));
        }

        let id = Uuid::new_v4().to_string();
        let now = now_unix();
        let hash = hash_password(password);
        conn.execute(
            "INSERT INTO users (id, username, display_name, email, password_hash, role, active, lang, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?8)",
            params![id, clean, display_name, email, hash, role.as_str(), norm_lang, now],
        )?;
        Ok(UserAccount {
            id,
            username: clean.to_string(),
            display_name: display_name.to_string(),
            email: email.to_string(),
            role,
            active: true,
            lang: norm_lang,
            created_at: now,
        })
    }

    pub fn update_user(
        &self,
        id: &str,
        role: Option<UserRole>,
        active: Option<bool>,
        lang: Option<&str>,
    ) -> Result<UserAccount, StorageError> {
        let conn = self.conn.lock().unwrap();
        if let Some(r) = role {
            conn.execute(
                "UPDATE users SET role = ?1 WHERE id = ?2",
                params![r.as_str(), id],
            )?;
        }
        if let Some(a) = active {
            conn.execute(
                "UPDATE users SET active = ?1 WHERE id = ?2",
                params![if a { 1i64 } else { 0i64 }, id],
            )?;
        }
        if let Some(l) = lang {
            conn.execute(
                "UPDATE users SET lang = ?1 WHERE id = ?2",
                params![normalize_lang(l), id],
            )?;
        }
        conn.query_row(
            "SELECT id, username, display_name, email, role, active, lang, created_at FROM users WHERE id = ?1",
            params![id],
            |r| {
                let role_str: String = r.get(4)?;
                let active_i: i64 = r.get(5)?;
                let lang_str: String = r.get(6)?;
                Ok(UserAccount {
                    id: r.get(0)?,
                    username: r.get(1)?,
                    display_name: r.get(2)?,
                    email: r.get(3)?,
                    role: UserRole::parse(&role_str).unwrap_or(UserRole::User),
                    active: active_i != 0,
                    lang: normalize_lang(&lang_str).to_string(),
                    created_at: r.get(7)?,
                })
            },
        )
        .optional()?
        .ok_or_else(|| StorageError::NotFound(id.to_string()))
    }

    pub fn set_user_lang(&self, id: &str, lang: &str) -> Result<String, StorageError> {
        let norm = normalize_lang(lang).to_string();
        let conn = self.conn.lock().unwrap();
        let changed = conn.execute(
            "UPDATE users SET lang = ?1 WHERE id = ?2",
            params![norm, id],
        )?;
        if changed == 0 {
            return Err(StorageError::NotFound(id.to_string()));
        }
        Ok(norm)
    }

    pub fn get_user_profile_meta(&self, id: &str) -> Option<(String, bool)> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT display_name, avatar_mime FROM users WHERE id = ?1",
            params![id],
            |r| {
                let d: String = r.get(0)?;
                let m: String = r.get(1)?;
                Ok((d, !m.is_empty()))
            },
        )
        .optional()
        .ok()
        .flatten()
    }

    pub fn update_display_name(&self, id: &str, display_name: &str) -> Result<String, StorageError> {
        let clean = display_name.trim();
        if clean.is_empty() {
            return Err(StorageError::InvalidPath("empty display_name".to_string()));
        }
        let conn = self.conn.lock().unwrap();
        let changed = conn.execute(
            "UPDATE users SET display_name = ?1 WHERE id = ?2",
            params![clean, id],
        )?;
        if changed == 0 {
            return Err(StorageError::NotFound(id.to_string()));
        }
        Ok(clean.to_string())
    }

    pub fn change_own_password(
        &self,
        id: &str,
        current_password: &str,
        new_password: &str,
    ) -> Result<(), StorageError> {
        let conn = self.conn.lock().unwrap();
        let stored: Option<String> = conn
            .query_row(
                "SELECT password_hash FROM users WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(hash) = stored else {
            return Err(StorageError::NotFound(id.to_string()));
        };
        if !verify_password(current_password, &hash) {
            return Err(StorageError::PreconditionFailed(
                "invalid current password".to_string(),
            ));
        }
        let new_hash = hash_password(new_password);
        conn.execute(
            "UPDATE users SET password_hash = ?1 WHERE id = ?2",
            params![new_hash, id],
        )?;
        let _ = conn.execute("DELETE FROM sessions WHERE user_id = ?1", params![id]);
        Ok(())
    }

    pub fn set_user_avatar(
        &self,
        id: &str,
        bytes: &[u8],
        mime: &str,
    ) -> Result<(), StorageError> {
        validate_segment(id)?;
        fs::write(self.avatars_dir.join(id), bytes)?;
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE users SET avatar_mime = ?1 WHERE id = ?2",
            params![mime, id],
        )?;
        Ok(())
    }

    /// Entfernt das Profilbild; ohne gesetztes Bild ist das kein Fehler.
    pub fn remove_user_avatar(&self, id: &str) -> Result<(), StorageError> {
        validate_segment(id)?;
        let path = self.avatars_dir.join(id);
        if path.exists() {
            fs::remove_file(path)?;
        }
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE users SET avatar_mime = '' WHERE id = ?1",
            params![id],
        )?;
        Ok(())
    }

    pub fn get_user_avatar(&self, id: &str) -> Result<Option<(Vec<u8>, String)>, StorageError> {
        validate_segment(id)?;
        let conn = self.conn.lock().unwrap();
        let mime: Option<String> = conn
            .query_row(
                "SELECT avatar_mime FROM users WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(m) = mime.filter(|s| !s.is_empty()) else {
            return Ok(None);
        };
        let path = self.avatars_dir.join(id);
        if !path.exists() {
            return Ok(None);
        }
        Ok(Some((fs::read(path)?, m)))
    }

    pub fn create_space(
        &self,
        name: &str,
        color: &str,
        owner_id: &str,
    ) -> Result<SpaceInfo, StorageError> {
        let clean_name = name.trim();
        if clean_name.is_empty() {
            return Err(StorageError::InvalidPath("empty space name".to_string()));
        }
        let clean_color = if color.starts_with('#') && (color.len() == 7 || color.len() == 4) {
            color.to_string()
        } else {
            "#143642".to_string()
        };

        if self.get_node("/spaces").is_err() {
            let _ = self.create_dir_owned("/spaces", "admin");
        }
        let space_id = Uuid::new_v4().to_string();
        let root_path = format!("/spaces/{space_id}");
        let root_node = self.create_dir_owned(&root_path, owner_id)?;
        let now = now_unix();

        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO spaces (id, name, root_id, root_path, color, owner_id, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                space_id,
                clean_name,
                root_node.id,
                root_path,
                clean_color,
                owner_id,
                now
            ],
        )?;

        Ok(SpaceInfo {
            id: space_id,
            name: clean_name.to_string(),
            root_id: root_node.id,
            root_path,
            color: clean_color,
            owner_id: owner_id.to_string(),
            created_at: now,
        })
    }

    pub fn list_spaces_for_user(
        &self,
        user_id: &str,
        role: UserRole,
    ) -> Result<Vec<SpaceInfo>, StorageError> {
        let all = {
            let conn = self.conn.lock().unwrap();
            let mut stmt = conn.prepare(
                "SELECT id, name, root_id, root_path, color, owner_id, created_at
                 FROM spaces ORDER BY created_at ASC",
            )?;
            let rows = stmt
                .query_map([], |r| {
                    Ok(SpaceInfo {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        root_id: r.get(2)?,
                        root_path: r.get(3)?,
                        color: r.get(4)?,
                        owner_id: r.get(5)?,
                        created_at: r.get(6)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };

        let mut visible = Vec::new();
        for sp in all {
            if role == UserRole::Admin
                || sp.owner_id == user_id
                || self.check_node_access(&sp.root_id, user_id, role, false)?
            {
                visible.push(sp);
            }
        }
        Ok(visible)
    }

    pub fn add_favorite(&self, user_id: &str, node_id: &str) -> Result<(), StorageError> {
        let _ = self.get_node_by_id(node_id)?;
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO favorites (user_id, node_id, created_at) VALUES (?1, ?2, ?3)",
            params![user_id, node_id, now_unix()],
        )?;
        Ok(())
    }

    pub fn remove_favorite(&self, user_id: &str, node_id: &str) -> Result<(), StorageError> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM favorites WHERE user_id = ?1 AND node_id = ?2",
            params![user_id, node_id],
        )?;
        Ok(())
    }

    pub fn list_favorites(&self, user_id: &str) -> Result<Vec<NodeMetadata>, StorageError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT n.id, n.parent_id, n.owner_id, n.path, n.name, n.kind, n.size, n.content_type, n.etag, n.created_at, n.updated_at
             FROM favorites f
             JOIN nodes n ON f.node_id = n.id
             WHERE f.user_id = ?1 AND substr(n.path, 1, 8) != '/.trash/'
             ORDER BY f.created_at DESC",
        )?;
        let rows = stmt
            .query_map(params![user_id], row_to_node)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn list_shared_by_user(
        &self,
        user_id: &str,
        role: UserRole,
    ) -> Result<Vec<(ShareEntry, NodeMetadata)>, StorageError> {
        let conn = self.conn.lock().unwrap();
        let sql = if role == UserRole::Admin {
            "SELECT s.id, s.node_id, s.target_kind, s.target_id, s.permission, s.created_by, s.created_at,
                    n.id, n.parent_id, n.owner_id, n.path, n.name, n.kind, n.size, n.content_type, n.etag, n.created_at, n.updated_at
             FROM shares s
             JOIN nodes n ON s.node_id = n.id
             WHERE substr(n.path, 1, 8) != '/.trash/'
             ORDER BY s.created_at DESC"
        } else {
            "SELECT s.id, s.node_id, s.target_kind, s.target_id, s.permission, s.created_by, s.created_at,
                    n.id, n.parent_id, n.owner_id, n.path, n.name, n.kind, n.size, n.content_type, n.etag, n.created_at, n.updated_at
             FROM shares s
             JOIN nodes n ON s.node_id = n.id
             WHERE (s.created_by = ?1 OR n.owner_id = ?1) AND substr(n.path, 1, 8) != '/.trash/'
             ORDER BY s.created_at DESC"
        };
        let mut stmt = conn.prepare(sql)?;
        let map_row = |r: &rusqlite::Row<'_>| {
            let kind_str: String = r.get(2)?;
            let perm_str: String = r.get(4)?;
            let share = ShareEntry {
                id: r.get(0)?,
                node_id: r.get(1)?,
                target_kind: ShareTargetKind::parse(&kind_str).unwrap_or(ShareTargetKind::User),
                target_id: r.get(3)?,
                permission: SharePermission::parse(&perm_str).unwrap_or(SharePermission::Read),
                created_by: r.get(5)?,
                created_at: r.get(6)?,
            };
            let nkind_str: String = r.get(12)?;
            let node = NodeMetadata {
                id: r.get(7)?,
                parent_id: r.get(8)?,
                owner_id: r.get(9)?,
                path: r.get(10)?,
                name: r.get(11)?,
                kind: if nkind_str == "directory" {
                    NodeKind::Directory
                } else {
                    NodeKind::File
                },
                size: r.get::<_, i64>(13)? as u64,
                content_type: r.get(14)?,
                etag: r.get(15)?,
                created_at: r.get(16)?,
                updated_at: r.get(17)?,
            };
            Ok((share, node))
        };
        let rows = if role == UserRole::Admin {
            stmt.query_map([], map_row)?
                .collect::<Result<Vec<_>, _>>()?
        } else {
            stmt.query_map(params![user_id], map_row)?
                .collect::<Result<Vec<_>, _>>()?
        };
        Ok(rows)
    }

    pub fn reset_user_password(&self, id: &str, new_password: &str) -> Result<(), StorageError> {
        let conn = self.conn.lock().unwrap();
        let hash = hash_password(new_password);
        let changed = conn.execute(
            "UPDATE users SET password_hash = ?1 WHERE id = ?2",
            params![hash, id],
        )?;
        if changed == 0 {
            return Err(StorageError::NotFound(id.to_string()));
        }
        let _ = conn.execute("DELETE FROM sessions WHERE user_id = ?1", params![id]);
        Ok(())
    }

    pub fn list_groups(&self) -> Result<Vec<GroupInfo>, StorageError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, name, created_at FROM groups ORDER BY name ASC")?;
        let groups = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);

        let mut out = Vec::with_capacity(groups.len());
        for (id, name, created_at) in groups {
            let mut mstmt = conn.prepare("SELECT user_id FROM group_members WHERE group_id = ?1")?;
            let members = mstmt
                .query_map(params![id], |r| r.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            let mut dstmt = conn.prepare(
                "SELECT app_id FROM group_app_overrides WHERE group_id = ?1 AND enabled = 0 ORDER BY app_id ASC",
            )?;
            let disabled_apps = dstmt
                .query_map(params![id], |r| r.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            out.push(GroupInfo {
                id,
                name,
                members,
                disabled_apps,
                created_at,
            });
        }
        Ok(out)
    }

    pub fn create_group(&self, name: &str) -> Result<GroupInfo, StorageError> {
        let clean = name.trim();
        if clean.is_empty() {
            return Err(StorageError::InvalidPath("empty group name".to_string()));
        }
        let conn = self.conn.lock().unwrap();
        let exists: Option<String> = conn
            .query_row("SELECT id FROM groups WHERE name = ?1", params![clean], |r| {
                r.get(0)
            })
            .optional()?;
        if exists.is_some() {
            return Err(StorageError::AlreadyExists(clean.to_string()));
        }
        let id = Uuid::new_v4().to_string();
        let now = now_unix();
        conn.execute(
            "INSERT INTO groups (id, name, created_at) VALUES (?1, ?2, ?3)",
            params![id, clean, now],
        )?;
        Ok(GroupInfo {
            id,
            name: clean.to_string(),
            members: Vec::new(),
            disabled_apps: Vec::new(),
            created_at: now,
        })
    }

    pub fn add_group_member(&self, group_id: &str, user_id: &str) -> Result<(), StorageError> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO group_members (group_id, user_id) VALUES (?1, ?2)",
            params![group_id, user_id],
        )?;
        Ok(())
    }

    pub fn remove_group_member(&self, group_id: &str, user_id: &str) -> Result<(), StorageError> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM group_members WHERE group_id = ?1 AND user_id = ?2",
            params![group_id, user_id],
        )?;
        Ok(())
    }

    pub fn get_user(&self, id: &str) -> Result<Option<UserAccount>, StorageError> {
        Ok(self.list_users()?.into_iter().find(|u| u.id == id))
    }

    /// Active admins other than `excluding_id` (to keep at least one admin).
    pub fn count_other_active_admins(&self, excluding_id: &str) -> Result<i64, StorageError> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.query_row(
            "SELECT COUNT(*) FROM users WHERE role = 'admin' AND active = 1 AND id != ?1",
            params![excluding_id],
            |r| r.get(0),
        )?)
    }

    /// Changes display name and/or e-mail; empty values are rejected.
    pub fn update_user_profile_fields(
        &self,
        id: &str,
        display_name: Option<&str>,
        email: Option<&str>,
    ) -> Result<(), StorageError> {
        let conn = self.conn.lock().unwrap();
        if let Some(name) = display_name {
            let clean = name.trim();
            if clean.is_empty() {
                return Err(StorageError::InvalidPath("empty display_name".to_string()));
            }
            conn.execute("UPDATE users SET display_name = ?1 WHERE id = ?2", params![clean, id])?;
        }
        if let Some(mail) = email {
            let clean = mail.trim();
            if clean.is_empty() || !clean.contains('@') {
                return Err(StorageError::InvalidPath("invalid email".to_string()));
            }
            conn.execute("UPDATE users SET email = ?1 WHERE id = ?2", params![clean, id])?;
        }
        Ok(())
    }

    /// Deletes a user account. Files and spaces are kept and handed over to
    /// `new_owner_id`; shares to the user, group memberships, favorites and
    /// the avatar are removed.
    pub fn delete_user(&self, id: &str, new_owner_id: &str) -> Result<(), StorageError> {
        {
            let mut conn = self.conn.lock().unwrap();
            let tx = conn.transaction()?;
            let exists: Option<String> = tx
                .query_row("SELECT id FROM users WHERE id = ?1", params![id], |r| r.get(0))
                .optional()?;
            if exists.is_none() {
                return Err(StorageError::NotFound(id.to_string()));
            }
            tx.execute("UPDATE nodes SET owner_id = ?1 WHERE owner_id = ?2", params![new_owner_id, id])?;
            tx.execute("UPDATE spaces SET owner_id = ?1 WHERE owner_id = ?2", params![new_owner_id, id])?;
            tx.execute(
                "DELETE FROM shares WHERE target_kind = 'user' AND target_id = ?1",
                params![id],
            )?;
            tx.execute("DELETE FROM group_members WHERE user_id = ?1", params![id])?;
            tx.execute("DELETE FROM favorites WHERE user_id = ?1", params![id])?;
            tx.execute(
                "DELETE FROM task_list_shares WHERE target_kind = 'user' AND target_id = ?1",
                params![id],
            )?;
            tx.execute("UPDATE tasks SET assignee_id = NULL WHERE assignee_id = ?1", params![id])?;
            tx.execute(
                "DELETE FROM task_tags WHERE task_id IN (SELECT t.id FROM tasks t JOIN task_lists l ON l.id = t.list_id WHERE l.owner_id = ?1)",
                params![id],
            )?;
            tx.execute(
                "DELETE FROM task_attachments WHERE task_id IN (SELECT t.id FROM tasks t JOIN task_lists l ON l.id = t.list_id WHERE l.owner_id = ?1)",
                params![id],
            )?;
            tx.execute(
                "DELETE FROM tasks WHERE list_id IN (SELECT id FROM task_lists WHERE owner_id = ?1)",
                params![id],
            )?;
            tx.execute(
                "DELETE FROM task_list_shares WHERE list_id IN (SELECT id FROM task_lists WHERE owner_id = ?1)",
                params![id],
            )?;
            tx.execute("DELETE FROM task_lists WHERE owner_id = ?1", params![id])?;
            tx.execute("DELETE FROM api_tokens WHERE user_id = ?1", params![id])?;
            tx.execute(
                "DELETE FROM note_shares WHERE target_kind = 'user' AND target_id = ?1",
                params![id],
            )?;
            tx.execute(
                "DELETE FROM note_tags WHERE note_id IN (SELECT id FROM notes WHERE owner_id = ?1)",
                params![id],
            )?;
            tx.execute(
                "DELETE FROM note_assets WHERE note_id IN (SELECT id FROM notes WHERE owner_id = ?1)",
                params![id],
            )?;
            tx.execute(
                "DELETE FROM notes_fts WHERE note_id IN (SELECT id FROM notes WHERE owner_id = ?1)",
                params![id],
            )?;
            tx.execute("DELETE FROM notes WHERE owner_id = ?1", params![id])?;
            tx.execute("DELETE FROM note_folders WHERE owner_id = ?1", params![id])?;
            tx.execute("UPDATE trash SET deleted_by = ?1 WHERE deleted_by = ?2", params![new_owner_id, id])?;
            tx.execute("DELETE FROM users WHERE id = ?1", params![id])?;
            tx.commit()?;
        }
        let _ = fs::remove_file(self.avatars_dir.join(id));
        Ok(())
    }

    pub fn rename_group(&self, id: &str, name: &str) -> Result<(), StorageError> {
        let clean = name.trim();
        if clean.is_empty() {
            return Err(StorageError::InvalidPath("empty group name".to_string()));
        }
        let conn = self.conn.lock().unwrap();
        let taken: Option<String> = conn
            .query_row(
                "SELECT id FROM groups WHERE name = ?1 AND id != ?2",
                params![clean, id],
                |r| r.get(0),
            )
            .optional()?;
        if taken.is_some() {
            return Err(StorageError::AlreadyExists(clean.to_string()));
        }
        let changed = conn.execute("UPDATE groups SET name = ?1 WHERE id = ?2", params![clean, id])?;
        if changed == 0 {
            return Err(StorageError::NotFound(id.to_string()));
        }
        Ok(())
    }

    /// Deletes a group with its memberships and the shares made to it.
    pub fn delete_group(&self, id: &str) -> Result<(), StorageError> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let changed = tx.execute("DELETE FROM groups WHERE id = ?1", params![id])?;
        if changed == 0 {
            return Err(StorageError::NotFound(id.to_string()));
        }
        tx.execute("DELETE FROM group_members WHERE group_id = ?1", params![id])?;
        tx.execute("DELETE FROM group_app_overrides WHERE group_id = ?1", params![id])?;
        tx.execute(
            "DELETE FROM task_list_shares WHERE target_kind = 'group' AND target_id = ?1",
            params![id],
        )?;
        tx.execute(
            "DELETE FROM note_shares WHERE target_kind = 'group' AND target_id = ?1",
            params![id],
        )?;
        tx.execute(
            "DELETE FROM shares WHERE target_kind = 'group' AND target_id = ?1",
            params![id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Users with activity and usage, groups, and spaces with members.
    pub fn admin_overview(&self) -> Result<AdminOverview, StorageError> {
        let users = self.list_users()?;
        let groups = self.list_groups()?;
        let conn = self.conn.lock().unwrap();

        let mut user_rows = Vec::with_capacity(users.len());
        for user in users {
            let (last_seen_at, avatar_mime): (i64, String) = conn.query_row(
                "SELECT last_seen_at, avatar_mime FROM users WHERE id = ?1",
                params![user.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let storage_bytes: i64 = conn.query_row(
                "SELECT COALESCE(SUM(size), 0) FROM nodes WHERE owner_id = ?1 AND kind = 'file'",
                params![user.id],
                |r| r.get(0),
            )?;
            user_rows.push(AdminUserSummary {
                user,
                last_seen_at,
                storage_bytes: storage_bytes.max(0) as u64,
                has_avatar: !avatar_mime.is_empty(),
            });
        }

        let user_name = |id: &str| {
            user_rows
                .iter()
                .find(|u| u.user.id == id)
                .map(|u| u.user.display_name.clone())
        };
        let group_name = |id: &str| groups.iter().find(|g| g.id == id).map(|g| g.name.clone());

        let mut stmt = conn.prepare(
            "SELECT id, name, root_id, root_path, color, owner_id, created_at FROM spaces ORDER BY name ASC",
        )?;
        let spaces = stmt
            .query_map([], |r| {
                Ok(SpaceInfo {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    root_id: r.get(2)?,
                    root_path: r.get(3)?,
                    color: r.get(4)?,
                    owner_id: r.get(5)?,
                    created_at: r.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);

        let mut space_rows = Vec::with_capacity(spaces.len());
        for space in spaces {
            let mut mstmt = conn.prepare(
                "SELECT target_kind, target_id, permission FROM shares WHERE node_id = ?1 ORDER BY created_at ASC",
            )?;
            let members = mstmt
                .query_map(params![space.root_id], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
                })?
                .collect::<Result<Vec<_>, _>>()?
                .into_iter()
                .map(|(kind, target, permission)| {
                    let name = if kind == "group" { group_name(&target) } else { user_name(&target) }
                        .unwrap_or_else(|| target.clone());
                    SpaceMember { target_kind: kind, target_id: target, name, permission }
                })
                .collect();
            let prefix = format!("{}/", space.root_path.trim_end_matches('/'));
            let storage_bytes: i64 = conn.query_row(
                &format!("SELECT COALESCE(SUM(size), 0) FROM nodes WHERE kind = 'file' AND {}", below(1)),
                params![prefix],
                |r| r.get(0),
            )?;
            space_rows.push(AdminSpaceSummary {
                owner_name: user_name(&space.owner_id).unwrap_or_default(),
                space,
                members,
                storage_bytes: storage_bytes.max(0) as u64,
            });
        }

        drop(conn);
        let apps = self.list_all_apps()?;
        Ok(AdminOverview { users: user_rows, groups, spaces: space_rows, apps })
    }

    pub fn record_event_failure(&self, target: &str, message: &str) {
        let conn = self.conn.lock().unwrap();
        let now = now_unix();
        let truncated: String = message.chars().take(500).collect();
        let _ = conn.execute(
            "INSERT INTO service_event_stats (target, failures, last_error_at, last_error)
             VALUES (?1, 1, ?2, ?3)
             ON CONFLICT(target) DO UPDATE SET
               failures = failures + 1,
               last_error_at = excluded.last_error_at,
               last_error = excluded.last_error",
            params![target, now, truncated],
        );
    }

    pub fn event_delivery_health(
        &self,
    ) -> Result<mokkabarista_core::health::EventDeliveryHealth, StorageError> {
        let conn = self.conn.lock().unwrap();
        let load = |target: &str| -> (u64, Option<i64>, Option<String>) {
            conn.query_row(
                "SELECT failures, last_error_at, last_error FROM service_event_stats WHERE target = ?1",
                params![target],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?.max(0) as u64,
                        r.get::<_, Option<i64>>(1)?,
                        r.get::<_, Option<String>>(2)?,
                    ))
                },
            )
            .optional()
            .ok()
            .flatten()
            .unwrap_or((0, None, None))
        };
        let (cupping_failures, cupping_last_error_at, cupping_last_error) = load("cupping");
        let (ristretto_failures, ristretto_last_error_at, ristretto_last_error) = load("ristretto");
        Ok(mokkabarista_core::health::EventDeliveryHealth {
            cupping_failures,
            cupping_last_error_at,
            cupping_last_error,
            ristretto_failures,
            ristretto_last_error_at,
            ristretto_last_error,
        })
    }

    pub fn tus_health(
        &self,
        stale_threshold_hours: u64,
    ) -> Result<mokkabarista_core::health::UploadHealth, StorageError> {
        let conn = self.conn.lock().unwrap();
        let cutoff = now_unix() - (stale_threshold_hours as i64 * 3600);
        let (active_tus, active_tus_bytes): (i64, i64) = conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(offset), 0) FROM tus_uploads WHERE created_at >= ?1",
            params![cutoff],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let (stale_tus, stale_tus_bytes): (i64, i64) = conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(offset), 0) FROM tus_uploads WHERE created_at < ?1",
            params![cutoff],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(mokkabarista_core::health::UploadHealth {
            active_tus: active_tus.max(0) as u64,
            active_tus_bytes: active_tus_bytes.max(0) as u64,
            stale_tus: stale_tus.max(0) as u64,
            stale_tus_bytes: stale_tus_bytes.max(0) as u64,
            stale_threshold_hours,
        })
    }

    pub fn cleanup_stale_tus(
        &self,
        stale_threshold_hours: u64,
    ) -> Result<mokkabarista_core::health::CleanupUploadsResult, StorageError> {
        let conn = self.conn.lock().unwrap();
        let cutoff = now_unix() - (stale_threshold_hours as i64 * 3600);
        let stale: Vec<(String, i64)> = {
            let mut stmt = conn.prepare(
                "SELECT id, offset FROM tus_uploads WHERE created_at < ?1",
            )?;
            let rows = stmt
                .query_map(params![cutoff], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };
        let mut removed = 0u64;
        let mut freed_bytes = 0u64;
        for (id, offset) in stale {
            let tus_file = self.tus_dir.join(&id);
            let file_size = fs::metadata(&tus_file)
                .map(|m| m.len())
                .unwrap_or(offset.max(0) as u64);
            let _ = fs::remove_file(&tus_file);
            conn.execute("DELETE FROM tus_uploads WHERE id = ?1", params![id])?;
            removed += 1;
            freed_bytes = freed_bytes.saturating_add(file_size);
        }
        Ok(mokkabarista_core::health::CleanupUploadsResult {
            removed,
            freed_bytes,
        })
    }

    pub fn storage_health(
        &self,
    ) -> Result<mokkabarista_core::health::StorageHealth, StorageError> {
        let conn = self.conn.lock().unwrap();
        let trash_prefix = format!("{TRASH_ROOT}/");
        let total_files: i64 = conn.query_row(
            &format!(
                "SELECT COUNT(*) FROM nodes WHERE kind = 'file' AND NOT {} AND path != ?2",
                below(1)
            ),
            params![trash_prefix, TRASH_ROOT],
            |r| r.get(0),
        )?;
        let total_dirs: i64 = conn.query_row(
            &format!(
                "SELECT COUNT(*) FROM nodes WHERE kind = 'directory' AND NOT {} AND path != ?2 AND path != '/'",
                below(1)
            ),
            params![trash_prefix, TRASH_ROOT],
            |r| r.get(0),
        )?;
        let (trash_files, trash_bytes): (i64, i64) = conn.query_row(
            &format!(
                "SELECT COUNT(*), COALESCE(SUM(size), 0) FROM nodes WHERE kind = 'file' AND {}",
                below(1)
            ),
            params![trash_prefix],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let active_shares: i64 =
            conn.query_row("SELECT COUNT(*) FROM shares", [], |r| r.get(0))?;
        drop(conn);

        let db_size_bytes = fs::metadata(&self.db_path).map(|m| m.len()).unwrap_or(0);
        let (disk_total_bytes, disk_used_bytes, disk_free_bytes, disk_used_percent) =
            disk_usage_for_path(&self.data_dir);

        Ok(mokkabarista_core::health::StorageHealth {
            disk_total_bytes,
            disk_used_bytes,
            disk_free_bytes,
            disk_used_percent,
            db_size_bytes,
            total_files: total_files.max(0) as u64,
            total_dirs: total_dirs.max(0) as u64,
            trash_files: trash_files.max(0) as u64,
            trash_bytes: trash_bytes.max(0) as u64,
            active_shares: active_shares.max(0) as u64,
        })
    }

    /// Returns `true` if an active admin account (`id = 'admin'` or `username = 'admin'`)
    /// still has the default seed password `"admin"`.
    pub fn has_default_admin_password(&self) -> bool {
        let hashes: Vec<String> = {
            let conn = self.conn.lock().unwrap();
            let Ok(mut stmt) = conn.prepare(
                "SELECT password_hash FROM users WHERE role = 'admin' AND active = 1 AND (id = 'admin' OR username = 'admin')",
            ) else {
                return false;
            };
            stmt.query_map([], |r| r.get::<_, String>(0))
                .ok()
                .map(|rows| rows.flatten().collect())
                .unwrap_or_default()
        };
        hashes.iter().any(|h| verify_password("admin", h))
    }

    pub const SESSION_PREFIX: &'static str = "mb_ses_";
    pub const SESSION_TTL_SECS: i64 = 30 * 86_400;

    pub fn create_session(
        &self,
        user_id: &str,
        ttl_secs: i64,
    ) -> Result<(String, i64), StorageError> {
        let mut raw_bytes = [0u8; 32];
        raw_bytes[..16].copy_from_slice(Uuid::new_v4().as_bytes());
        raw_bytes[16..].copy_from_slice(Uuid::new_v4().as_bytes());
        let token = format!("{}{}", Self::SESSION_PREFIX, hex::encode(raw_bytes));
        let token_hash = sha256_hex(token.as_bytes());
        let now = now_unix();
        let expires_at = now + ttl_secs;
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO sessions (token_hash, user_id, created_at, expires_at) VALUES (?1, ?2, ?3, ?4)",
            params![token_hash, user_id, now, expires_at],
        )?;
        Ok((token, expires_at))
    }

    pub fn authenticate_session(
        &self,
        raw_token: &str,
    ) -> Result<Option<UserAccount>, StorageError> {
        if !raw_token.starts_with(Self::SESSION_PREFIX) {
            return Ok(None);
        }
        let token_hash = sha256_hex(raw_token.as_bytes());
        let now = now_unix();
        let conn = self.conn.lock().unwrap();
        let row = conn
            .query_row(
                "SELECT u.id, u.username, u.display_name, u.email, u.role, u.active, u.lang, u.created_at, s.expires_at
                 FROM sessions s
                 JOIN users u ON u.id = s.user_id
                 WHERE s.token_hash = ?1",
                params![token_hash],
                |r| {
                    let role_str: String = r.get(4)?;
                    let active: i64 = r.get(5)?;
                    let lang_str: String = r.get(6)?;
                    let expires_at: i64 = r.get(8)?;
                    Ok((
                        UserAccount {
                            id: r.get(0)?,
                            username: r.get(1)?,
                            display_name: r.get(2)?,
                            email: r.get(3)?,
                            role: UserRole::parse(&role_str).unwrap_or(UserRole::User),
                            active: active != 0,
                            lang: normalize_lang(&lang_str).to_string(),
                            created_at: r.get(7)?,
                        },
                        expires_at,
                    ))
                },
            )
            .optional()?;
        match row {
            Some((acc, expires_at)) if acc.active && expires_at > now => {
                let _ = conn.execute(
                    "UPDATE users SET last_seen_at = ?1 WHERE id = ?2 AND last_seen_at < ?3",
                    params![now, acc.id, now - 60],
                );
                Ok(Some(acc))
            }
            Some((_, expires_at)) if expires_at <= now => {
                let _ = conn.execute("DELETE FROM sessions WHERE token_hash = ?1", params![token_hash]);
                Ok(None)
            }
            _ => Ok(None),
        }
    }

    pub fn revoke_session(&self, raw_token: &str) -> Result<(), StorageError> {
        let token_hash = sha256_hex(raw_token.as_bytes());
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM sessions WHERE token_hash = ?1", params![token_hash])?;
        Ok(())
    }

    pub fn revoke_user_sessions(&self, user_id: &str) -> Result<(), StorageError> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM sessions WHERE user_id = ?1", params![user_id])?;
        Ok(())
    }

    pub fn purge_expired_sessions(&self) -> Result<u64, StorageError> {
        let conn = self.conn.lock().unwrap();
        let n = conn.execute("DELETE FROM sessions WHERE expires_at <= ?1", params![now_unix()])?;
        Ok(n as u64)
    }

    pub fn builtin_apps() -> Vec<AppInfo> {
        vec![
            AppInfo {
                id: "drive".to_string(),
                kind: AppKind::Builtin,
                name: "Files".to_string(),
                url: "/".to_string(),
                icon: "folder".to_string(),
                sort_order: 0,
                always_enabled: true,
            },
            AppInfo {
                id: "tasks".to_string(),
                kind: AppKind::Builtin,
                name: "Tasks".to_string(),
                url: "/tasks".to_string(),
                icon: "tasks".to_string(),
                sort_order: 10,
                always_enabled: false,
            },
            AppInfo {
                id: "notes".to_string(),
                kind: AppKind::Builtin,
                name: "Notes".to_string(),
                url: "/notes".to_string(),
                icon: "notes".to_string(),
                sort_order: 20,
                always_enabled: false,
            },
        ]
    }

    pub fn list_all_apps(&self) -> Result<Vec<AppInfo>, StorageError> {
        let mut apps = Self::builtin_apps();
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, name, url, icon, sort_order FROM external_apps ORDER BY sort_order ASC, name ASC",
        )?;
        let ext = stmt
            .query_map([], |r| {
                Ok(AppInfo {
                    id: r.get(0)?,
                    kind: AppKind::External,
                    name: r.get(1)?,
                    url: r.get(2)?,
                    icon: r.get(3)?,
                    sort_order: r.get(4)?,
                    always_enabled: false,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        apps.extend(ext);
        apps.sort_by(|a, b| {
            a.sort_order
                .cmp(&b.sort_order)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        Ok(apps)
    }

    pub fn create_external_app(
        &self,
        name: &str,
        url: &str,
        icon: &str,
        sort_order: i32,
    ) -> Result<AppInfo, StorageError> {
        let clean_name = name.trim();
        if clean_name.is_empty() {
            return Err(StorageError::InvalidPath("empty app name".to_string()));
        }
        let clean_url = validate_external_url(url)?;
        let clean_icon = normalize_app_icon(icon);
        let id = Uuid::new_v4().to_string();
        let now = now_unix();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO external_apps (id, name, url, icon, sort_order, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, clean_name, clean_url, clean_icon, sort_order, now],
        )?;
        Ok(AppInfo {
            id,
            kind: AppKind::External,
            name: clean_name.to_string(),
            url: clean_url,
            icon: clean_icon.to_string(),
            sort_order,
            always_enabled: false,
        })
    }

    pub fn update_external_app(
        &self,
        id: &str,
        name: &str,
        url: &str,
        icon: &str,
        sort_order: i32,
    ) -> Result<AppInfo, StorageError> {
        if Self::builtin_apps().iter().any(|a| a.id == id) {
            return Err(StorageError::InvalidPath("cannot edit builtin app".to_string()));
        }
        let clean_name = name.trim();
        if clean_name.is_empty() {
            return Err(StorageError::InvalidPath("empty app name".to_string()));
        }
        let clean_url = validate_external_url(url)?;
        let clean_icon = normalize_app_icon(icon);
        let conn = self.conn.lock().unwrap();
        let changed = conn.execute(
            "UPDATE external_apps SET name = ?1, url = ?2, icon = ?3, sort_order = ?4 WHERE id = ?5",
            params![clean_name, clean_url, clean_icon, sort_order, id],
        )?;
        if changed == 0 {
            return Err(StorageError::NotFound(id.to_string()));
        }
        Ok(AppInfo {
            id: id.to_string(),
            kind: AppKind::External,
            name: clean_name.to_string(),
            url: clean_url,
            icon: clean_icon.to_string(),
            sort_order,
            always_enabled: false,
        })
    }

    pub fn delete_external_app(&self, id: &str) -> Result<(), StorageError> {
        if Self::builtin_apps().iter().any(|a| a.id == id) {
            return Err(StorageError::InvalidPath("cannot delete builtin app".to_string()));
        }
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let changed = tx.execute("DELETE FROM external_apps WHERE id = ?1", params![id])?;
        if changed == 0 {
            return Err(StorageError::NotFound(id.to_string()));
        }
        tx.execute("DELETE FROM group_app_overrides WHERE app_id = ?1", params![id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn set_group_app_enabled(
        &self,
        group_id: &str,
        app_id: &str,
        enabled: bool,
    ) -> Result<(), StorageError> {
        if app_id != "mcp" {
            let all_apps = self.list_all_apps()?;
            let Some(app) = all_apps.iter().find(|a| a.id == app_id) else {
                return Err(StorageError::NotFound(app_id.to_string()));
            };
            if !enabled && app.always_enabled {
                return Err(StorageError::InvalidPath("app_always_enabled".to_string()));
            }
        }
        let conn = self.conn.lock().unwrap();
        let group_exists: Option<String> = conn
            .query_row("SELECT id FROM groups WHERE id = ?1", params![group_id], |r| r.get(0))
            .optional()?;
        if group_exists.is_none() {
            return Err(StorageError::NotFound(group_id.to_string()));
        }
        conn.execute(
            "INSERT INTO group_app_overrides (group_id, app_id, enabled) VALUES (?1, ?2, ?3)
             ON CONFLICT(group_id, app_id) DO UPDATE SET enabled = excluded.enabled",
            params![group_id, app_id, if enabled { 1i64 } else { 0i64 }],
        )?;
        Ok(())
    }

    pub fn user_has_mcp(&self, user_id: &str, role: UserRole) -> Result<bool, StorageError> {
        if role == UserRole::Admin {
            return Ok(true);
        }
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT group_id FROM group_members WHERE user_id = ?1")?;
        let groups: Vec<String> = stmt
            .query_map(params![user_id], |r| r.get(0))?
            .collect::<Result<Vec<_>, _>>()?;
        if groups.is_empty() {
            return Ok(true);
        }
        for gid in groups {
            let disabled: Option<i64> = conn
                .query_row(
                    "SELECT enabled FROM group_app_overrides WHERE group_id = ?1 AND app_id = 'mcp'",
                    params![gid],
                    |r| r.get(0),
                )
                .optional()?;
            if disabled != Some(0) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub fn create_api_token(
        &self,
        user_id: &str,
        name: &str,
        scopes: &[String],
        expires_in_days: Option<u64>,
    ) -> Result<CreatedApiToken, StorageError> {
        let clean_name = name.trim();
        if clean_name.is_empty() || clean_name.chars().count() > 80 {
            return Err(StorageError::InvalidPath("invalid token name".to_string()));
        }
        let mut raw = [0u8; 32];
        let u1 = Uuid::new_v4();
        let u2 = Uuid::new_v4();
        raw[..16].copy_from_slice(u1.as_bytes());
        raw[16..].copy_from_slice(u2.as_bytes());
        let encoded = base64::Engine::encode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, raw);
        let secret = format!("mb_pat_{encoded}");
        let prefix: String = secret.chars().take(12).collect();
        let token_hash = hash_token_secret(&secret);
        let now = now_unix();
        let expires_at = expires_in_days
            .filter(|&d| d > 0)
            .map(|d| now + (d.min(3650) as i64) * 86_400);
        let id = Uuid::new_v4().to_string();
        let scopes_json = serde_json::to_string(scopes).unwrap_or_else(|_| "[]".to_string());
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO api_tokens (id, user_id, name, prefix, token_hash, scopes_json, expires_at, last_used_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, ?8)",
            params![id, user_id, clean_name, prefix, token_hash, scopes_json, expires_at, now],
        )?;
        Ok(CreatedApiToken {
            token: ApiTokenInfo {
                id,
                user_id: user_id.to_string(),
                name: clean_name.to_string(),
                prefix,
                scopes: scopes.to_vec(),
                expires_at,
                last_used_at: None,
                created_at: now,
            },
            secret,
        })
    }

    pub fn list_api_tokens(&self, user_id: &str) -> Result<Vec<ApiTokenInfo>, StorageError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, user_id, name, prefix, scopes_json, expires_at, last_used_at, created_at
             FROM api_tokens WHERE user_id = ?1 ORDER BY created_at DESC",
        )?;
        let rows = stmt
            .query_map(params![user_id], |r| {
                let sjson: String = r.get(4)?;
                let scopes: Vec<String> = serde_json::from_str(&sjson).unwrap_or_default();
                Ok(ApiTokenInfo {
                    id: r.get(0)?,
                    user_id: r.get(1)?,
                    name: r.get(2)?,
                    prefix: r.get(3)?,
                    scopes,
                    expires_at: r.get(5)?,
                    last_used_at: r.get(6)?,
                    created_at: r.get(7)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn delete_api_token(&self, user_id: &str, token_id: &str) -> Result<(), StorageError> {
        let conn = self.conn.lock().unwrap();
        let changed = conn.execute(
            "DELETE FROM api_tokens WHERE id = ?1 AND user_id = ?2",
            params![token_id, user_id],
        )?;
        if changed == 0 {
            return Err(StorageError::NotFound(token_id.to_string()));
        }
        Ok(())
    }

    pub fn authenticate_pat(
        &self,
        raw_secret: &str,
    ) -> Result<Option<(UserAccount, ApiTokenInfo)>, StorageError> {
        if !raw_secret.starts_with("mb_pat_") {
            return Ok(None);
        }
        let token_hash = hash_token_secret(raw_secret);
        let now = now_unix();
        let conn = self.conn.lock().unwrap();
        let row: Option<(ApiTokenInfo, UserAccount)> = conn
            .query_row(
                "SELECT t.id, t.user_id, t.name, t.prefix, t.scopes_json, t.expires_at, t.last_used_at, t.created_at,
                        u.id, u.username, u.display_name, u.email, u.role, u.active, u.lang, u.created_at
                 FROM api_tokens t
                 JOIN users u ON u.id = t.user_id
                 WHERE t.token_hash = ?1",
                params![token_hash],
                |r| {
                    let sjson: String = r.get(4)?;
                    let scopes: Vec<String> = serde_json::from_str(&sjson).unwrap_or_default();
                    let role_str: String = r.get(12)?;
                    let role = if role_str == "admin" { UserRole::Admin } else { UserRole::User };
                    Ok((
                        ApiTokenInfo {
                            id: r.get(0)?,
                            user_id: r.get(1)?,
                            name: r.get(2)?,
                            prefix: r.get(3)?,
                            scopes,
                            expires_at: r.get(5)?,
                            last_used_at: r.get(6)?,
                            created_at: r.get(7)?,
                        },
                        UserAccount {
                            id: r.get(8)?,
                            username: r.get(9)?,
                            display_name: r.get(10)?,
                            email: r.get(11)?,
                            role,
                            active: r.get::<_, i64>(13)? != 0,
                            lang: r.get(14)?,
                            created_at: r.get(15)?,
                        },
                    ))
                },
            )
            .optional()?;
        let Some((token, user)) = row else {
            return Ok(None);
        };
        if !user.active {
            return Ok(None);
        }
        if let Some(exp) = token.expires_at {
            if exp <= now {
                return Ok(None);
            }
        }
        if token.last_used_at.map(|lu| now - lu >= 60).unwrap_or(true) {
            let _ = conn.execute(
                "UPDATE api_tokens SET last_used_at = ?1 WHERE id = ?2",
                params![now, token.id],
            );
        }
        Ok(Some((user, token)))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_mcp_audit(
        &self,
        user_id: &str,
        token_id: &str,
        token_name: &str,
        tool_name: &str,
        target: &str,
        ok: bool,
        error_summary: Option<&str>,
        duration_ms: u64,
    ) {
        let now = now_unix();
        let clean_target: String = target.chars().take(200).collect();
        let clean_err = error_summary.map(|e| e.chars().take(240).collect::<String>());
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute(
            "INSERT INTO mcp_audit_log (created_at, user_id, token_id, token_name, tool_name, target, ok, error_summary, duration_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                now,
                user_id,
                token_id,
                token_name,
                tool_name,
                clean_target,
                if ok { 1i64 } else { 0i64 },
                clean_err,
                duration_ms as i64,
            ],
        );
    }

    pub fn list_mcp_audit(
        &self,
        user_filter: Option<&str>,
        tool_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<McpAuditEntry>, StorageError> {
        let cap = limit.clamp(1, 500) as i64;
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT a.id, a.created_at, a.user_id, COALESCE(u.username, a.user_id),
                    a.token_name, a.tool_name, a.target, a.ok, a.error_summary, a.duration_ms
             FROM mcp_audit_log a
             LEFT JOIN users u ON u.id = a.user_id
             WHERE (?1 IS NULL OR a.user_id = ?1)
               AND (?2 IS NULL OR a.tool_name = ?2)
             ORDER BY a.created_at DESC, a.id DESC
             LIMIT ?3",
        )?;
        let rows = stmt
            .query_map(params![user_filter, tool_filter, cap], |r| {
                Ok(McpAuditEntry {
                    id: r.get(0)?,
                    created_at: r.get(1)?,
                    user_id: r.get(2)?,
                    username: r.get(3)?,
                    token_name: r.get(4)?,
                    tool_name: r.get(5)?,
                    target: r.get(6)?,
                    ok: r.get::<_, i64>(7)? != 0,
                    error_summary: r.get(8)?,
                    duration_ms: r.get::<_, i64>(9)?.max(0) as u64,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn purge_old_mcp_audit(&self, retention_days: u64) -> usize {
        let cutoff = now_unix() - (retention_days as i64) * 86_400;
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM mcp_audit_log WHERE created_at < ?1", params![cutoff])
            .unwrap_or(0)
    }

    pub fn effective_apps_for_user(
        &self,
        user_id: &str,
        role: UserRole,
    ) -> Result<Vec<AppInfo>, StorageError> {
        let all_apps = self.list_all_apps()?;
        if role == UserRole::Admin {
            return Ok(all_apps);
        }
        let user_groups: Vec<String> = {
            let conn = self.conn.lock().unwrap();
            let mut stmt =
                conn.prepare("SELECT group_id FROM group_members WHERE user_id = ?1")?;
            let rows = stmt
                .query_map(params![user_id], |r| r.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };
        if user_groups.is_empty() {
            return Ok(all_apps);
        }

        let disabled_by_group: Vec<Vec<String>> = {
            let conn = self.conn.lock().unwrap();
            let mut out = Vec::with_capacity(user_groups.len());
            for gid in &user_groups {
                let mut stmt = conn.prepare(
                    "SELECT app_id FROM group_app_overrides WHERE group_id = ?1 AND enabled = 0",
                )?;
                let list = stmt
                    .query_map(params![gid], |r| r.get::<_, String>(0))?
                    .collect::<Result<Vec<_>, _>>()?;
                out.push(list);
            }
            out
        };

        Ok(all_apps
            .into_iter()
            .filter(|app| {
                if app.always_enabled {
                    return true;
                }
                disabled_by_group
                    .iter()
                    .any(|disabled| !disabled.iter().any(|d| d == &app.id))
            })
            .collect())
    }

    pub fn user_has_app(
        &self,
        user_id: &str,
        role: UserRole,
        app_id: &str,
    ) -> Result<bool, StorageError> {
        let apps = self.effective_apps_for_user(user_id, role)?;
        Ok(apps.iter().any(|a| a.id == app_id))
    }

    /// All files at or below `path` (for search/thumbnail events).
    pub fn files_in_subtree(&self, raw_path: &str) -> Result<Vec<NodeMetadata>, StorageError> {
        let path = normalize_path(raw_path)?;
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(&format!(
            "SELECT id, parent_id, owner_id, path, name, kind, size, content_type, etag, created_at, updated_at
             FROM nodes WHERE kind = 'file' AND (path = ?1 OR {})",
            below(2)
        ))?;
        let rows = stmt
            .query_map(params![path, format!("{path}/")], row_to_node)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Bytes used by the files a user owns.
    pub fn usage_for_user(&self, user_id: &str) -> Result<(u64, u64), StorageError> {
        let conn = self.conn.lock().unwrap();
        let (bytes, files): (i64, i64) = conn.query_row(
            "SELECT COALESCE(SUM(size), 0), COUNT(*) FROM nodes WHERE kind = 'file' AND owner_id = ?1",
            params![user_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok((bytes.max(0) as u64, files.max(0) as u64))
    }

    /// Entries for a ZIP download of `path`: (name inside the archive,
    /// blob file or `None` for a folder).
    pub fn zip_entries(&self, raw_path: &str) -> Result<Vec<(String, Option<PathBuf>)>, StorageError> {
        let path = normalize_path(raw_path)?;
        let node = self.get_node(&path)?;
        if node.kind == NodeKind::File {
            return Ok(vec![(node.name, Some(self.blobs_dir.join(&node.id)))]);
        }
        let mut out = vec![(format!("{}/", node.name), None)];
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(&format!(
            "SELECT id, path, kind FROM nodes WHERE {} ORDER BY path ASC",
            below(1)
        ))?;
        let prefix = format!("{path}/");
        let rows = stmt
            .query_map(params![prefix], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        for (id, p, kind) in rows {
            let rel = format!("{}/{}", node.name, &p[prefix.len()..]);
            if kind == "directory" {
                out.push((format!("{rel}/"), None));
            } else {
                out.push((rel, Some(self.blobs_dir.join(&id))));
            }
        }
        Ok(out)
    }

    /// Moves a node to the trash. Returns the entry and the files it held.
    pub fn trash_node(&self, raw_path: &str, user_id: &str) -> Result<(TrashEntry, Vec<NodeMetadata>), StorageError> {
        let path = normalize_path(raw_path)?;
        if is_protected_path(&path) {
            return Err(StorageError::Conflict("cannot move this item to the trash".to_string()));
        }
        let node = self.get_node(&path)?;
        let files = self.files_in_subtree(&path)?;
        let size = files.iter().map(|f| f.size).sum();
        let id = Uuid::new_v4().to_string();
        self.move_node(&path, &format!("{TRASH_ROOT}/{id}"), false)?;
        let entry = TrashEntry {
            id,
            node_id: node.id,
            name: node.name,
            original_path: path,
            kind: if node.kind == NodeKind::Directory { "directory" } else { "file" }.to_string(),
            size,
            deleted_by: user_id.to_string(),
            deleted_at: now_unix(),
        };
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO trash (id, node_id, name, original_path, kind, size, deleted_by, deleted_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                entry.id, entry.node_id, entry.name, entry.original_path, entry.kind,
                entry.size as i64, entry.deleted_by, entry.deleted_at
            ],
        )?;
        Ok((entry, files))
    }

    fn query_trash(&self, filter: &str, value: &dyn rusqlite::ToSql) -> Result<Vec<TrashEntry>, StorageError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(&format!(
            "SELECT id, node_id, name, original_path, kind, size, deleted_by, deleted_at
             FROM trash WHERE {filter} ORDER BY deleted_at DESC"
        ))?;
        let rows = stmt
            .query_map([value], |r| {
                Ok(TrashEntry {
                    id: r.get(0)?,
                    node_id: r.get(1)?,
                    name: r.get(2)?,
                    original_path: r.get(3)?,
                    kind: r.get(4)?,
                    size: r.get::<_, i64>(5)?.max(0) as u64,
                    deleted_by: r.get(6)?,
                    deleted_at: r.get(7)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// The trash of one user: what they deleted.
    pub fn list_trash(&self, user_id: &str) -> Result<Vec<TrashEntry>, StorageError> {
        self.query_trash("deleted_by = ?1", &user_id)
    }

    fn own_trash_entry(&self, id: &str, user_id: &str, role: UserRole) -> Result<TrashEntry, StorageError> {
        let entry = self
            .query_trash("id = ?1", &id)?
            .into_iter()
            .next()
            .ok_or_else(|| StorageError::NotFound(id.to_string()))?;
        if entry.deleted_by != user_id && role != UserRole::Admin {
            return Err(StorageError::NotFound(id.to_string()));
        }
        Ok(entry)
    }

    /// First free path for `name` in `dir`: "a.txt", "a (1).txt", …
    fn free_path(&self, dir: &str, name: &str) -> String {
        let join = |n: &str| if dir == "/" { format!("/{n}") } else { format!("{dir}/{n}") };
        let candidate = join(name);
        if self.get_node(&candidate).is_err() {
            return candidate;
        }
        let (stem, ext) = match name.rfind('.') {
            Some(i) if i > 0 => (&name[..i], &name[i..]),
            _ => (name, ""),
        };
        for n in 1..10_000 {
            let candidate = join(&format!("{stem} ({n}){ext}"));
            if self.get_node(&candidate).is_err() {
                return candidate;
            }
        }
        join(&format!("{stem} ({}){ext}", Uuid::new_v4()))
    }

    /// Puts an item back where it was (or into the root if that folder is
    /// gone); a name clash gets a " (1)" suffix.
    pub fn restore_trash(
        &self,
        id: &str,
        user_id: &str,
        role: UserRole,
    ) -> Result<(NodeMetadata, Vec<NodeMetadata>), StorageError> {
        let entry = self.own_trash_entry(id, user_id, role)?;
        let (parent, _) = split_parent(&entry.original_path);
        let dir = match self.get_node(&parent) {
            Ok(n) if n.kind == NodeKind::Directory && !is_trash_path(&n.path) => parent,
            _ => "/".to_string(),
        };
        let target = self.free_path(&dir, &entry.name);
        let (node, _) = self.move_node(&format!("{TRASH_ROOT}/{id}"), &target, false)?;
        {
            let conn = self.conn.lock().unwrap();
            conn.execute("DELETE FROM trash WHERE id = ?1", params![id])?;
        }
        let files = self.files_in_subtree(&node.path)?;
        Ok((node, files))
    }

    /// Deletes a trash item for good.
    pub fn purge_trash(&self, id: &str, user_id: &str, role: UserRole) -> Result<(), StorageError> {
        let entry = self.own_trash_entry(id, user_id, role)?;
        self.purge_entry(&entry.id)
    }

    fn purge_entry(&self, id: &str) -> Result<(), StorageError> {
        match self.delete_node(&format!("{TRASH_ROOT}/{id}")) {
            Ok(_) | Err(StorageError::NotFound(_)) => {}
            Err(e) => return Err(e),
        }
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM trash WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn empty_trash(&self, user_id: &str) -> Result<usize, StorageError> {
        let entries = self.list_trash(user_id)?;
        for e in &entries {
            self.purge_entry(&e.id)?;
        }
        Ok(entries.len())
    }

    /// Purges everything deleted before `cutoff` (unix seconds).
    pub fn purge_expired_trash(&self, cutoff: i64) -> Result<usize, StorageError> {
        let entries = self.query_trash("deleted_at < ?1", &cutoff)?;
        for e in &entries {
            self.purge_entry(&e.id)?;
        }
        Ok(entries.len())
    }

    pub fn list_shares_for_node(&self, node_id: &str) -> Result<Vec<ShareEntry>, StorageError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, node_id, target_kind, target_id, permission, created_by, created_at
             FROM shares WHERE node_id = ?1 ORDER BY created_at DESC",
        )?;
        let rows = stmt
            .query_map(params![node_id], |r| {
                let kind_str: String = r.get(2)?;
                let perm_str: String = r.get(4)?;
                Ok(ShareEntry {
                    id: r.get(0)?,
                    node_id: r.get(1)?,
                    target_kind: ShareTargetKind::parse(&kind_str).unwrap_or(ShareTargetKind::User),
                    target_id: r.get(3)?,
                    permission: SharePermission::parse(&perm_str).unwrap_or(SharePermission::Read),
                    created_by: r.get(5)?,
                    created_at: r.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn create_share(
        &self,
        node_id: &str,
        target_kind: ShareTargetKind,
        target_id: &str,
        permission: SharePermission,
        created_by: &str,
    ) -> Result<ShareEntry, StorageError> {
        let conn = self.conn.lock().unwrap();
        let id = Uuid::new_v4().to_string();
        let now = now_unix();
        conn.execute(
            "INSERT INTO shares (id, node_id, target_kind, target_id, permission, created_by, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                id,
                node_id,
                target_kind.as_str(),
                target_id,
                permission.as_str(),
                created_by,
                now
            ],
        )?;
        Ok(ShareEntry {
            id,
            node_id: node_id.to_string(),
            target_kind,
            target_id: target_id.to_string(),
            permission,
            created_by: created_by.to_string(),
            created_at: now,
        })
    }

    pub fn delete_share(&self, share_id: &str) -> Result<(), StorageError> {
        let conn = self.conn.lock().unwrap();
        let deleted = conn.execute("DELETE FROM shares WHERE id = ?1", params![share_id])?;
        if deleted == 0 {
            return Err(StorageError::NotFound(share_id.to_string()));
        }
        Ok(())
    }

    /// Whether the user may write to `raw_path` as a target: create it
    /// (write access on the parent folder) or replace it (write access on the
    /// existing node). Personal files share the root folder, so creating
    /// directly under `/` is allowed, the same as for WebDAV `MKCOL`/`PUT`.
    /// A missing parent counts as allowed: the write itself then fails.
    pub fn can_write_target(
        &self,
        raw_path: &str,
        user_id: &str,
        role: UserRole,
    ) -> Result<bool, StorageError> {
        let path = normalize_path(raw_path)?;
        if role == UserRole::Admin {
            return Ok(true);
        }
        if path == "/" {
            return Ok(false);
        }
        match self.get_node(&path) {
            Ok(existing) => return self.check_node_access(&existing.id, user_id, role, true),
            Err(StorageError::NotFound(_)) => {}
            Err(e) => return Err(e),
        }
        let (parent, _) = split_parent(&path);
        if parent == "/" {
            return Ok(true);
        }
        match self.get_node(&parent) {
            Ok(p) => self.check_node_access(&p.id, user_id, role, true),
            Err(StorageError::NotFound(_)) => Ok(true),
            Err(e) => Err(e),
        }
    }

    pub fn check_node_access(
        &self,
        node_id: &str,
        user_id: &str,
        role: UserRole,
        write_required: bool,
    ) -> Result<bool, StorageError> {
        if role == UserRole::Admin {
            return Ok(true);
        }
        let conn = self.conn.lock().unwrap();
        let owner: Option<String> = conn
            .query_row(
                "SELECT owner_id FROM nodes WHERE id = ?1",
                params![node_id],
                |r| r.get(0),
            )
            .optional()?;
        if owner.as_deref() == Some(user_id) {
            return Ok(true);
        }
        let perm_filter = if write_required {
            "permission = 'write'"
        } else {
            "permission IN ('read', 'write')"
        };
        let direct_sql = format!(
            "SELECT 1 FROM shares WHERE node_id = ?1 AND target_kind = 'user' AND target_id = ?2 AND {perm_filter} LIMIT 1"
        );
        let has_direct: Option<i64> = conn
            .query_row(&direct_sql, params![node_id, user_id], |r| r.get(0))
            .optional()?;
        if has_direct.is_some() {
            return Ok(true);
        }

        let group_sql = format!(
            "SELECT 1 FROM shares s
             JOIN group_members gm ON s.target_id = gm.group_id
             WHERE s.node_id = ?1 AND s.target_kind = 'group' AND gm.user_id = ?2 AND {perm_filter} LIMIT 1"
        );
        let has_group: Option<i64> = conn
            .query_row(&group_sql, params![node_id, user_id], |r| r.get(0))
            .optional()?;
        Ok(has_group.is_some())
    }

    fn oc_upload_dir(&self, user: &str, upload_id: &str) -> Result<PathBuf, StorageError> {
        validate_segment(user)?;
        validate_segment(upload_id)?;
        Ok(self.oc_uploads_dir.join(user).join(upload_id))
    }
}

/// Parses `"YYYY-MM-DD HH:MM:SS"` (or `"YYYY-MM-DD"`) into UTC Unix seconds.
pub(crate) fn parse_iso_datetime_unix(s: &str) -> Option<i64> {
    let trimmed = s.trim();
    if trimmed.len() < 10 {
        return None;
    }
    let y: i64 = trimmed.get(0..4)?.parse().ok()?;
    let m: i64 = trimmed.get(5..7)?.parse().ok()?;
    let d: i64 = trimmed.get(8..10)?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let (hh, mm, ss): (i64, i64, i64) = if trimmed.len() >= 19 {
        (
            trimmed.get(11..13)?.parse().ok()?,
            trimmed.get(14..16)?.parse().ok()?,
            trimmed.get(17..19)?.parse().ok()?,
        )
    } else {
        (0, 0, 0)
    };
    // Howard Hinnant days_from_civil
    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = (y_adj - era * 400) as u64;
    let mp = if m > 2 { m - 3 } else { m + 9 } as u64;
    let doy = (153 * mp + 2) / 5 + (d as u64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + (doe as i64) - 719_468;
    Some(days * 86_400 + hh * 3600 + mm * 60 + ss)
}

fn hash_token_secret(secret: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(secret.as_bytes());
    hex::encode(h.finalize())
}

fn validate_segment(seg: &str) -> Result<(), StorageError> {
    if seg.is_empty() || seg == "." || seg == ".." || seg.contains('/') || seg.contains('\\') || seg.contains('\0') {
        return Err(StorageError::InvalidPath(format!("invalid path segment: {seg}")));
    }
    Ok(())
}

fn validate_external_url(raw: &str) -> Result<String, StorageError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control()) {
        return Err(StorageError::InvalidPath("app_invalid_url".to_string()));
    }
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .ok_or_else(|| StorageError::InvalidPath("app_invalid_url".to_string()))?;
    let host = rest.split('/').next().unwrap_or("");
    if host.is_empty() || host.contains(' ') {
        return Err(StorageError::InvalidPath("app_invalid_url".to_string()));
    }
    Ok(trimmed.to_string())
}

fn normalize_app_icon(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "folder" => "folder",
        "calendar" => "calendar",
        "mail" => "mail",
        "chat" => "chat",
        "notes" => "notes",
        "code" => "code",
        "tasks" => "tasks",
        _ => "globe",
    }
}

pub fn normalize_path(raw: &str) -> Result<String, StorageError> {
    if raw.contains('\0') {
        return Err(StorageError::InvalidPath("null byte in path".to_string()));
    }
    let mut parts = Vec::new();
    for seg in raw.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return Err(StorageError::InvalidPath("path traversal not allowed".to_string()));
        }
        parts.push(seg);
    }
    if parts.is_empty() {
        Ok("/".to_string())
    } else {
        Ok(format!("/{}", parts.join("/")))
    }
}

fn split_parent(path: &str) -> (String, String) {
    match path.rfind('/') {
        Some(0) => ("/".to_string(), path[1..].to_string()),
        Some(idx) => (path[..idx].to_string(), path[idx + 1..].to_string()),
        None => ("/".to_string(), path.to_string()),
    }
}

fn get_node_by_path(conn: &Connection, path: &str) -> Result<Option<NodeMetadata>, rusqlite::Error> {
    conn.query_row(
        "SELECT id, parent_id, owner_id, path, name, kind, size, content_type, etag, created_at, updated_at
         FROM nodes WHERE path = ?1",
        params![path],
        row_to_node,
    )
    .optional()
}

fn row_to_node(r: &rusqlite::Row<'_>) -> Result<NodeMetadata, rusqlite::Error> {
    let kind_str: String = r.get(5)?;
    let kind = if kind_str == "directory" {
        NodeKind::Directory
    } else {
        NodeKind::File
    };
    Ok(NodeMetadata {
        id: r.get(0)?,
        parent_id: r.get(1)?,
        owner_id: r.get(2)?,
        path: r.get(3)?,
        name: r.get(4)?,
        kind,
        size: r.get::<_, i64>(6)? as u64,
        content_type: r.get(7)?,
        etag: r.get(8)?,
        created_at: r.get(9)?,
        updated_at: r.get(10)?,
    })
}

fn compute_etag_file(path: &Path) -> std::io::Result<(u64, String)> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    let mut size = 0u64;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        size += n as u64;
        hasher.update(&buf[..n]);
    }
    let digest = hex::encode(hasher.finalize());
    Ok((size, format!("\"{}\"", &digest[..16])))
}

fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

fn compute_etag(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    let digest = hex::encode(hasher.finalize());
    format!("\"{}\"", &digest[..16])
}

fn hash_password(password: &str) -> String {
    let salt = SaltString::encode_b64(Uuid::new_v4().as_bytes()).expect("valid salt");
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .expect("argon2id hashing failed")
        .to_string()
}

fn verify_password(password: &str, stored: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(stored) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

#[cfg(unix)]
fn disk_usage_for_path(path: &Path) -> (u64, u64, u64, f32) {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let Ok(cpath) = CString::new(path.as_os_str().as_bytes()) else {
        return (0, 0, 0, 0.0);
    };
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(cpath.as_ptr(), &mut stat) };
    if rc != 0 {
        return (0, 0, 0, 0.0);
    }
    let frsize = if stat.f_frsize > 0 {
        stat.f_frsize as u64
    } else {
        stat.f_bsize as u64
    };
    let total = (stat.f_blocks as u64).saturating_mul(frsize);
    let free = (stat.f_bavail as u64).saturating_mul(frsize);
    let used = total.saturating_sub(free);
    let pct = if total > 0 {
        (used as f64 / total as f64 * 100.0) as f32
    } else {
        0.0
    };
    (total, used, free, (pct * 10.0).round() / 10.0)
}

#[cfg(not(unix))]
fn disk_usage_for_path(_path: &Path) -> (u64, u64, u64, f32) {
    (0, 0, 0, 0.0)
}
