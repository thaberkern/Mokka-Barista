use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use mokkabarista_core::health::FailedIndexJob;
use rusqlite::{Connection, OptionalExtension, params};

const BACKOFF_SECS: [i64; 3] = [60, 600, 3600];

#[derive(Debug, Clone)]
pub struct Job {
    pub node_id: String,
    pub path: String,
    pub content_type: String,
    pub size: u64,
    pub etag: String,
    pub kind: String,
    pub attempts: i64,
    pub not_before: i64,
    pub queued_at: i64,
}

#[derive(Debug, Clone)]
pub struct ExtractedRow {
    pub node_id: String,
    pub path: String,
    pub content_type: String,
    pub size: u64,
    pub etag: String,
    pub extractor: String,
    pub extractor_version: u32,
    pub body: String,
    pub ocr_text: String,
    pub photo_text: String,
    pub taken_at: Option<i64>,
    pub error: Option<String>,
    pub extracted_at: i64,
}

#[derive(Debug, Clone, Default)]
pub struct QueueCounts {
    pub indexed: u64,
    pub queued: u64,
    pub queued_due: u64,
    pub queued_backoff: u64,
    pub failed: u64,
}

#[derive(Clone)]
pub struct JobStore {
    conn: Arc<Mutex<Connection>>,
    db_path: PathBuf,
}

impl JobStore {
    pub fn open(index_dir: &Path) -> rusqlite::Result<Self> {
        let _ = fs::create_dir_all(index_dir);
        let db_path = index_dir.join("jobs.sqlite");
        let conn = Connection::open(&db_path)?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA busy_timeout = 5000;
            CREATE TABLE IF NOT EXISTS jobs (
                node_id TEXT PRIMARY KEY,
                path TEXT NOT NULL,
                content_type TEXT NOT NULL,
                size INTEGER NOT NULL,
                etag TEXT NOT NULL,
                kind TEXT NOT NULL,
                attempts INTEGER NOT NULL DEFAULT 0,
                not_before INTEGER NOT NULL DEFAULT 0,
                queued_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS extracted (
                node_id TEXT PRIMARY KEY,
                path TEXT NOT NULL DEFAULT '',
                content_type TEXT NOT NULL DEFAULT 'application/octet-stream',
                size INTEGER NOT NULL DEFAULT 0,
                etag TEXT NOT NULL,
                extractor TEXT NOT NULL,
                extractor_version INTEGER NOT NULL,
                body TEXT NOT NULL,
                ocr_text TEXT NOT NULL,
                photo_text TEXT NOT NULL,
                taken_at INTEGER,
                error TEXT,
                extracted_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS image_embeddings (
                node_id TEXT PRIMARY KEY,
                etag TEXT NOT NULL,
                model_id TEXT NOT NULL,
                dim INTEGER NOT NULL,
                vec_f16 BLOB NOT NULL,
                error TEXT,
                extracted_at INTEGER NOT NULL
            );
            ",
        )?;
        let _ = conn.execute("ALTER TABLE extracted ADD COLUMN path TEXT NOT NULL DEFAULT ''", []);
        let _ = conn.execute(
            "ALTER TABLE extracted ADD COLUMN content_type TEXT NOT NULL DEFAULT 'application/octet-stream'",
            [],
        );
        let _ = conn.execute("ALTER TABLE extracted ADD COLUMN size INTEGER NOT NULL DEFAULT 0", []);
        let _ = conn.execute("ALTER TABLE extracted ADD COLUMN attempts INTEGER NOT NULL DEFAULT 0", []);

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            db_path,
        })
    }

    pub fn db_size_bytes(&self) -> u64 {
        fs::metadata(&self.db_path).map(|m| m.len()).unwrap_or(0)
    }

    pub fn enqueue_upsert(
        &self,
        node_id: &str,
        path: &str,
        content_type: &str,
        size: u64,
        etag: &str,
    ) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = now_unix();
        conn.execute(
            "INSERT INTO jobs (node_id, path, content_type, size, etag, kind, attempts, not_before, queued_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'upsert', 0, 0, ?6)
             ON CONFLICT(node_id) DO UPDATE SET
               path = excluded.path,
               content_type = excluded.content_type,
               size = excluded.size,
               etag = excluded.etag,
               kind = 'upsert',
               attempts = 0,
               not_before = 0,
               queued_at = excluded.queued_at",
            params![node_id, path, content_type, size as i64, etag, now],
        )?;
        Ok(())
    }

    pub fn enqueue_move(&self, node_id: &str, new_path: &str) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = now_unix();
        conn.execute(
            "INSERT INTO jobs (node_id, path, content_type, size, etag, kind, attempts, not_before, queued_at)
             VALUES (?1, ?2, '', 0, '', 'move', 0, 0, ?3)
             ON CONFLICT(node_id) DO UPDATE SET
               path = excluded.path,
               kind = CASE WHEN jobs.kind = 'upsert' THEN 'upsert' ELSE 'move' END,
               not_before = 0,
               queued_at = excluded.queued_at",
            params![node_id, new_path, now],
        )?;
        Ok(())
    }

    pub fn enqueue_delete(&self, node_id: &str, path: &str) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = now_unix();
        conn.execute(
            "INSERT INTO jobs (node_id, path, content_type, size, etag, kind, attempts, not_before, queued_at)
             VALUES (?1, ?2, '', 0, '', 'delete', 0, 0, ?3)
             ON CONFLICT(node_id) DO UPDATE SET
               path = excluded.path,
               kind = 'delete',
               attempts = 0,
               not_before = 0,
               queued_at = excluded.queued_at",
            params![node_id, path, now],
        )?;
        Ok(())
    }

    pub fn next_ready_job(&self, now: i64) -> rusqlite::Result<Option<Job>> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT node_id, path, content_type, size, etag, kind, attempts, not_before, queued_at
             FROM jobs WHERE not_before <= ?1 ORDER BY queued_at ASC LIMIT 1",
            params![now],
            |r| {
                Ok(Job {
                    node_id: r.get(0)?,
                    path: r.get(1)?,
                    content_type: r.get(2)?,
                    size: r.get::<_, i64>(3)? as u64,
                    etag: r.get(4)?,
                    kind: r.get(5)?,
                    attempts: r.get(6)?,
                    not_before: r.get(7)?,
                    queued_at: r.get(8)?,
                })
            },
        )
        .optional()
    }

    pub fn complete_job(&self, node_id: &str) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM jobs WHERE node_id = ?1", params![node_id])?;
        Ok(())
    }

    /// Marks a job attempt failed with exponential backoff (1 min, 10 min, 1 h).
    /// After 3 failed attempts the job is dropped from `jobs` and `error` remains in `extracted`.
    pub fn fail_job(&self, job: &Job, err_msg: &str, now: i64) -> rusqlite::Result<bool> {
        let conn = self.conn.lock().unwrap();
        let next_attempts = job.attempts + 1;
        if next_attempts >= BACKOFF_SECS.len() as i64 {
            conn.execute("DELETE FROM jobs WHERE node_id = ?1", params![job.node_id])?;
            conn.execute(
                "INSERT INTO extracted (node_id, path, content_type, size, etag, extractor, extractor_version, body, ocr_text, photo_text, taken_at, error, extracted_at, attempts)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'failed', 0, '', '', '', NULL, ?6, ?7, ?8)
                 ON CONFLICT(node_id) DO UPDATE SET
                   path = excluded.path,
                   content_type = excluded.content_type,
                   size = excluded.size,
                   etag = excluded.etag,
                   error = excluded.error,
                   extracted_at = excluded.extracted_at,
                   attempts = excluded.attempts",
                params![job.node_id, job.path, job.content_type, job.size as i64, job.etag, err_msg, now, next_attempts],
            )?;
            Ok(true)
        } else {
            let delay = BACKOFF_SECS[(next_attempts - 1) as usize];
            conn.execute(
                "UPDATE jobs SET attempts = ?1, not_before = ?2 WHERE node_id = ?3",
                params![next_attempts, now + delay, job.node_id],
            )?;
            Ok(false)
        }
    }

    pub fn get_extracted(&self, node_id: &str) -> rusqlite::Result<Option<ExtractedRow>> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT node_id, path, content_type, size, etag, extractor, extractor_version, body, ocr_text, photo_text, taken_at, error, extracted_at
             FROM extracted WHERE node_id = ?1",
            params![node_id],
            row_to_extracted,
        )
        .optional()
    }

    pub fn upsert_extracted(&self, row: &ExtractedRow) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO extracted (node_id, path, content_type, size, etag, extractor, extractor_version, body, ocr_text, photo_text, taken_at, error, extracted_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
             ON CONFLICT(node_id) DO UPDATE SET
               path = excluded.path,
               content_type = excluded.content_type,
               size = excluded.size,
               etag = excluded.etag,
               extractor = excluded.extractor,
               extractor_version = excluded.extractor_version,
               body = excluded.body,
               ocr_text = excluded.ocr_text,
               photo_text = excluded.photo_text,
               taken_at = excluded.taken_at,
               error = excluded.error,
               extracted_at = excluded.extracted_at",
            params![
                row.node_id,
                row.path,
                row.content_type,
                row.size as i64,
                row.etag,
                row.extractor,
                row.extractor_version as i64,
                row.body,
                row.ocr_text,
                row.photo_text,
                row.taken_at,
                row.error,
                row.extracted_at,
            ],
        )?;
        Ok(())
    }

    pub fn update_extracted_path(&self, node_id: &str, new_path: &str) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE extracted SET path = ?1 WHERE node_id = ?2",
            params![new_path, node_id],
        )?;
        Ok(())
    }

    pub fn delete_extracted(&self, node_id: &str) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM extracted WHERE node_id = ?1", params![node_id])?;
        Ok(())
    }

    pub fn list_all_extracted(&self) -> rusqlite::Result<Vec<ExtractedRow>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT node_id, path, content_type, size, etag, extractor, extractor_version, body, ocr_text, photo_text, taken_at, error, extracted_at
             FROM extracted",
        )?;
        let rows = stmt
            .query_map([], row_to_extracted)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn counts(&self) -> rusqlite::Result<QueueCounts> {
        let conn = self.conn.lock().unwrap();
        let now = now_unix();
        let queued: i64 = conn.query_row("SELECT COUNT(*) FROM jobs", [], |r| r.get(0))?;
        let queued_due: i64 = conn.query_row(
            "SELECT COUNT(*) FROM jobs WHERE not_before <= ?1",
            params![now],
            |r| r.get(0),
        )?;
        let queued_backoff = (queued - queued_due).max(0);
        let indexed: i64 = conn.query_row(
            "SELECT COUNT(*) FROM extracted WHERE error IS NULL",
            [],
            |r| r.get(0),
        )?;
        let failed: i64 = conn.query_row(
            "SELECT COUNT(*) FROM extracted WHERE error IS NOT NULL",
            [],
            |r| r.get(0),
        )?;
        Ok(QueueCounts {
            indexed: indexed as u64,
            queued: queued as u64,
            queued_due: queued_due as u64,
            queued_backoff: queued_backoff as u64,
            failed: failed as u64,
        })
    }

    pub fn recent_failures(&self, limit: usize) -> rusqlite::Result<Vec<FailedIndexJob>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT node_id, path, COALESCE(error, ''), attempts, extracted_at
             FROM extracted
             WHERE error IS NOT NULL
             ORDER BY extracted_at DESC
             LIMIT ?1",
        )?;
        let rows = stmt
            .query_map(params![limit as i64], |r| {
                Ok(FailedIndexJob {
                    node_id: r.get(0)?,
                    path: r.get(1)?,
                    error: r.get(2)?,
                    attempts: r.get::<_, i64>(3)?.max(0) as u32,
                    updated_at: r.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn retry_failed(&self) -> rusqlite::Result<u64> {
        let mut conn = self.conn.lock().unwrap();
        let now = now_unix();
        let tx = conn.transaction()?;
        let rows: Vec<(String, String, String, i64, String)> = {
            let mut stmt = tx.prepare(
                "SELECT node_id, path, content_type, size, etag FROM extracted WHERE error IS NOT NULL",
            )?;
            let mapped = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            mapped
        };
        let count = rows.len() as u64;
        for (node_id, path, content_type, size, etag) in rows {
            tx.execute(
                "INSERT INTO jobs (node_id, path, content_type, size, etag, kind, attempts, not_before, queued_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'upsert', 0, 0, ?6)
                 ON CONFLICT(node_id) DO UPDATE SET
                   path = excluded.path,
                   content_type = excluded.content_type,
                   size = excluded.size,
                   etag = excluded.etag,
                   kind = 'upsert',
                   attempts = 0,
                   not_before = 0,
                   queued_at = excluded.queued_at",
                params![node_id, path, content_type, size, etag, now],
            )?;
            tx.execute("DELETE FROM extracted WHERE node_id = ?1", params![node_id])?;
        }
        tx.commit()?;
        Ok(count)
    }

    pub fn clear_for_rebuild(&self) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute_batch("DELETE FROM jobs; DELETE FROM extracted; DELETE FROM image_embeddings;")?;
        Ok(())
    }

    pub fn get_embedding_meta(&self, node_id: &str) -> rusqlite::Result<Option<(String, String)>> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT etag, model_id FROM image_embeddings WHERE node_id = ?1 AND error IS NULL AND length(vec_f16) > 0",
            params![node_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
    }

    pub fn upsert_embedding(
        &self,
        node_id: &str,
        etag: &str,
        model_id: &str,
        dim: u32,
        vec_f16: &[u8],
    ) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = now_unix();
        conn.execute(
            "INSERT INTO image_embeddings (node_id, etag, model_id, dim, vec_f16, error, extracted_at)
             VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6)
             ON CONFLICT(node_id) DO UPDATE SET
               etag = excluded.etag,
               model_id = excluded.model_id,
               dim = excluded.dim,
               vec_f16 = excluded.vec_f16,
               error = NULL,
               extracted_at = excluded.extracted_at",
            params![node_id, etag, model_id, dim as i64, vec_f16, now],
        )?;
        Ok(())
    }

    pub fn record_embedding_failure(
        &self,
        node_id: &str,
        etag: &str,
        model_id: &str,
        err: &str,
    ) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = now_unix();
        let truncated: String = err.chars().take(400).collect();
        conn.execute(
            "INSERT INTO image_embeddings (node_id, etag, model_id, dim, vec_f16, error, extracted_at)
             VALUES (?1, ?2, ?3, 0, X'', ?4, ?5)
             ON CONFLICT(node_id) DO UPDATE SET
               etag = excluded.etag,
               model_id = excluded.model_id,
               error = excluded.error,
               extracted_at = excluded.extracted_at",
            params![node_id, etag, model_id, truncated, now],
        )?;
        Ok(())
    }

    pub fn delete_embedding(&self, node_id: &str) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM image_embeddings WHERE node_id = ?1", params![node_id])?;
        Ok(())
    }

    pub fn list_all_embeddings(&self) -> rusqlite::Result<Vec<(String, String, Vec<u8>)>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT node_id, model_id, vec_f16 FROM image_embeddings WHERE error IS NULL AND length(vec_f16) > 0",
        )?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn visual_counts(&self) -> rusqlite::Result<(u64, u64, u64, Option<String>)> {
        let conn = self.conn.lock().unwrap();
        let indexed: i64 = conn.query_row(
            "SELECT COUNT(*) FROM image_embeddings WHERE error IS NULL AND length(vec_f16) > 0",
            [],
            |r| r.get(0),
        )?;
        let failed: i64 = conn.query_row(
            "SELECT COUNT(*) FROM image_embeddings WHERE error IS NOT NULL",
            [],
            |r| r.get(0),
        )?;
        let total_images: i64 = conn.query_row(
            "SELECT COUNT(*) FROM extracted WHERE error IS NULL AND content_type LIKE 'image/%'",
            [],
            |r| r.get(0),
        )?;
        let model: Option<String> = conn
            .query_row(
                "SELECT model_id FROM image_embeddings WHERE error IS NULL AND length(vec_f16) > 0 ORDER BY extracted_at DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let pending = (total_images - indexed - failed).max(0);
        Ok((indexed as u64, pending as u64, failed as u64, model))
    }

    pub fn clear_embeddings(&self) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM image_embeddings", [])?;
        Ok(())
    }
}

fn row_to_extracted(r: &rusqlite::Row<'_>) -> rusqlite::Result<ExtractedRow> {
    Ok(ExtractedRow {
        node_id: r.get(0)?,
        path: r.get(1)?,
        content_type: r.get(2)?,
        size: r.get::<_, i64>(3)? as u64,
        etag: r.get(4)?,
        extractor: r.get(5)?,
        extractor_version: r.get::<_, i64>(6)? as u32,
        body: r.get(7)?,
        ocr_text: r.get(8)?,
        photo_text: r.get(9)?,
        taken_at: r.get(10)?,
        error: r.get(11)?,
        extracted_at: r.get(12)?,
    })
}

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
