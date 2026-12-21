use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthLevel {
    Ok,
    Degraded,
    Down,
}

impl HealthLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Degraded => "degraded",
            Self::Down => "down",
        }
    }

    pub fn exit_code(self) -> i32 {
        match self {
            Self::Ok => 0,
            Self::Degraded => 1,
            Self::Down => 2,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceHealth {
    pub name: String,
    pub status: HealthLevel,
    pub latency_ms: Option<u64>,
    pub version: Option<String>,
    pub uptime_secs: Option<u64>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExtractorFlags {
    pub text: bool,
    pub ocr: bool,
    pub pdf: bool,
    pub office: bool,
    #[serde(default)]
    pub visual: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FailedIndexJob {
    pub node_id: String,
    pub path: String,
    pub error: String,
    pub attempts: u32,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct IndexingHealth {
    pub indexed: u64,
    pub queued: u64,
    #[serde(default)]
    pub queued_due: u64,
    #[serde(default)]
    pub queued_backoff: u64,
    pub failed: u64,
    #[serde(default)]
    pub workers: u32,
    #[serde(default)]
    pub extractors: ExtractorFlags,
    #[serde(default)]
    pub ocr_languages: Option<String>,
    #[serde(default)]
    pub db_size_bytes: u64,
    #[serde(default)]
    pub recent_failures: Vec<FailedIndexJob>,
    #[serde(default)]
    pub visual_model: Option<String>,
    #[serde(default)]
    pub visual_indexed: u64,
    #[serde(default)]
    pub visual_pending: u64,
    #[serde(default)]
    pub visual_failed: u64,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub uptime_secs: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UploadHealth {
    pub active_tus: u64,
    pub active_tus_bytes: u64,
    pub stale_tus: u64,
    pub stale_tus_bytes: u64,
    pub stale_threshold_hours: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StorageHealth {
    pub disk_total_bytes: u64,
    pub disk_used_bytes: u64,
    pub disk_free_bytes: u64,
    pub disk_used_percent: f32,
    pub db_size_bytes: u64,
    pub total_files: u64,
    pub total_dirs: u64,
    pub trash_files: u64,
    pub trash_bytes: u64,
    pub active_shares: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ThumbnailHealth {
    pub cache_files: u64,
    pub cache_bytes: u64,
    pub hits: u64,
    pub misses: u64,
    pub imagor_errors: u64,
    pub last_error_at: Option<i64>,
    pub last_error: Option<String>,
    pub imagor_reachable: bool,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub uptime_secs: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EventDeliveryHealth {
    pub cupping_failures: u64,
    pub cupping_last_error_at: Option<i64>,
    pub cupping_last_error: Option<String>,
    pub ristretto_failures: u64,
    pub ristretto_last_error_at: Option<i64>,
    pub ristretto_last_error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VisualSearchHealth {
    pub ready: bool,
    pub model: String,
    pub preset: String,
    pub dim: u32,
    pub uptime_secs: u64,
    pub rss_bytes: u64,
    pub images_embedded: u64,
    pub text_queries: u64,
    pub errors: u64,
    pub last_error: Option<String>,
    #[serde(default)]
    pub visual_indexed: u64,
    #[serde(default)]
    pub visual_pending: u64,
    #[serde(default)]
    pub visual_failed: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemHealthReport {
    pub status: HealthLevel,
    pub checked_at: i64,
    pub version: String,
    pub services: Vec<ServiceHealth>,
    pub indexing: Option<IndexingHealth>,
    pub uploads: UploadHealth,
    pub storage: StorageHealth,
    pub thumbnails: Option<ThumbnailHealth>,
    pub events: EventDeliveryHealth,
    #[serde(default)]
    pub visual_search: Option<VisualSearchHealth>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RetryIndexResult {
    pub requeued: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CleanupUploadsResult {
    pub removed: u64,
    pub freed_bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RebuildIndexResult {
    pub started: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RebuildVisualResult {
    pub started: bool,
}
