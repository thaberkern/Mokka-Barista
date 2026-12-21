use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Config {
    pub bind_addr: String,
    pub index_dir: PathBuf,
    pub boiler_url: String,
    pub boiler_auth_token: String,
    pub ristretto_url: String,
    pub max_index_bytes: u64,
    pub extract_workers: usize,
    pub commit_interval_ms: u64,
    pub extract_timeout_secs: u64,
    pub extract_office: bool,
    pub extract_pdf: bool,
    pub extract_ocr: bool,
    pub extract_photo_meta: bool,
    pub ocr_languages: String,
    pub ocr_min_confidence: f32,
    pub ocr_pdf_max_pages: u32,
    pub pdf_max_pages: u32,
    pub geocode_data_path: Option<PathBuf>,
    pub extract_visual: bool,
    pub vision_url: String,
    pub vision_min_score: f32,
    pub vision_similar_min_score: f32,
    pub vision_timeout_secs: u64,
}

impl Config {
    pub fn from_env() -> Self {
        Self {
            bind_addr: std::env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8082".to_string()),
            index_dir: PathBuf::from(
                std::env::var("INDEX_DIR").unwrap_or_else(|_| "./data/cupping".to_string()),
            ),
            boiler_url: std::env::var("BOILER_URL")
                .unwrap_or_else(|_| "http://boiler:8080".to_string()),
            boiler_auth_token: std::env::var("BOILER_AUTH_TOKEN")
                .unwrap_or_else(|_| "dev-token".to_string()),
            ristretto_url: std::env::var("RISTRETTO_URL")
                .unwrap_or_else(|_| "http://ristretto:8081".to_string()),
            max_index_bytes: env_u64("MAX_INDEX_BYTES", 2 * 1024 * 1024),
            extract_workers: env_u64("EXTRACT_WORKERS", 1).max(1) as usize,
            commit_interval_ms: env_u64("COMMIT_INTERVAL_MS", 2000),
            extract_timeout_secs: env_u64("EXTRACT_TIMEOUT_SECS", 60),
            extract_office: env_bool("EXTRACT_OFFICE", true),
            extract_pdf: env_bool("EXTRACT_PDF", true),
            extract_ocr: env_bool("EXTRACT_OCR", true),
            extract_photo_meta: env_bool("EXTRACT_PHOTO_META", true),
            ocr_languages: std::env::var("OCR_LANGUAGES")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "deu+eng+spa".to_string()),
            ocr_min_confidence: std::env::var("OCR_MIN_CONFIDENCE")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(60.0),
            ocr_pdf_max_pages: env_u64("OCR_PDF_MAX_PAGES", 10).max(1) as u32,
            pdf_max_pages: env_u64("PDF_MAX_PAGES", 200).max(1) as u32,
            geocode_data_path: std::env::var("GEOCODE_DATA_PATH")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .map(PathBuf::from),
            extract_visual: env_bool("EXTRACT_VISUAL", false),
            vision_url: std::env::var("VISION_URL")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "http://vision:8083".to_string()),
            vision_min_score: std::env::var("VISION_MIN_SCORE")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.22),
            vision_similar_min_score: std::env::var("VISION_SIMILAR_MIN_SCORE")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.70),
            vision_timeout_secs: env_u64("VISION_TIMEOUT_SECS", 30).max(5),
        }
    }
}

fn env_u64(key: &str, default: u64) -> u64 {
    std::env::var(key)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn env_bool(key: &str, default: bool) -> bool {
    std::env::var(key)
        .ok()
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"))
        .unwrap_or(default)
}
