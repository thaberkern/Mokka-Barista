use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};

#[derive(Debug, Clone, Default)]
pub struct RistrettoStats {
    pub hits: u64,
    pub misses: u64,
    pub imagor_errors: u64,
    pub last_error_at: Option<i64>,
    pub last_error: Option<String>,
}

#[derive(Clone)]
pub struct StatsStore {
    conn: Arc<Mutex<Connection>>,
}

impl StatsStore {
    pub fn open(cache_dir: &Path) -> rusqlite::Result<Self> {
        let _ = fs::create_dir_all(cache_dir);
        let conn = Connection::open(cache_dir.join("stats.sqlite"))?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA busy_timeout = 5000;
            CREATE TABLE IF NOT EXISTS metrics (
                key TEXT PRIMARY KEY,
                value INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS last_error (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                ts INTEGER,
                message TEXT
            );
            ",
        )?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn record_hit(&self) {
        self.increment("hits");
    }

    pub fn record_miss(&self) {
        self.increment("misses");
    }

    pub fn record_imagor_error(&self, message: &str) {
        self.increment("imagor_errors");
        let conn = self.conn.lock().unwrap();
        let now = now_unix();
        let truncated: String = message.chars().take(500).collect();
        let _ = conn.execute(
            "INSERT INTO last_error (id, ts, message) VALUES (1, ?1, ?2)
             ON CONFLICT(id) DO UPDATE SET ts = excluded.ts, message = excluded.message",
            params![now, truncated],
        );
    }

    fn increment(&self, key: &str) {
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute(
            "INSERT INTO metrics (key, value) VALUES (?1, 1)
             ON CONFLICT(key) DO UPDATE SET value = value + 1",
            params![key],
        );
    }

    pub fn snapshot(&self) -> RistrettoStats {
        let conn = self.conn.lock().unwrap();
        let get = |k: &str| -> u64 {
            conn.query_row("SELECT value FROM metrics WHERE key = ?1", params![k], |r| {
                r.get::<_, i64>(0)
            })
            .optional()
            .ok()
            .flatten()
            .unwrap_or(0)
            .max(0) as u64
        };
        let (last_error_at, last_error): (Option<i64>, Option<String>) = conn
            .query_row("SELECT ts, message FROM last_error WHERE id = 1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()
            .ok()
            .flatten()
            .unwrap_or((None, None));
        RistrettoStats {
            hits: get("hits"),
            misses: get("misses"),
            imagor_errors: get("imagor_errors"),
            last_error_at,
            last_error,
        }
    }
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
