use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Config {
    pub bind_addr: String,
    pub data_dir: PathBuf,
    pub auth_user: String,
    pub auth_pass: String,
    pub auth_token: String,
    pub tus_max_size: u64,
    pub ristretto_url: Option<String>,
    pub cupping_url: Option<String>,
    pub collabora_url: Option<String>,
    pub wopi_secret: String,
    /// Base URL under which Collabora reaches boiler's `/wopi/files/*` (WOPISrc).
    pub wopi_src_url: String,
    /// Trust `X-Forwarded-For` / `X-Real-IP` for the client address (login
    /// rate limit). Only set this when boiler is reachable solely through a
    /// reverse proxy that overwrites these headers.
    pub trust_proxy_headers: bool,
}

impl Config {
    pub fn from_env() -> Self {
        Self {
            bind_addr: std::env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".to_string()),
            data_dir: PathBuf::from(
                std::env::var("DATA_DIR").unwrap_or_else(|_| "./data/boiler".to_string()),
            ),
            auth_user: std::env::var("AUTH_USER").unwrap_or_else(|_| "admin".to_string()),
            auth_pass: std::env::var("AUTH_PASS").unwrap_or_else(|_| "admin".to_string()),
            auth_token: std::env::var("AUTH_TOKEN").unwrap_or_else(|_| "dev-token".to_string()),
            tus_max_size: std::env::var("TUS_MAX_SIZE")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(10 * 1024 * 1024 * 1024),
            ristretto_url: std::env::var("RISTRETTO_URL")
                .ok()
                .filter(|s| !s.is_empty()),
            cupping_url: std::env::var("CUPPING_URL")
                .ok()
                .filter(|s| !s.is_empty()),
            collabora_url: std::env::var("COLLABORA_URL")
                .ok()
                .filter(|s| !s.is_empty()),
            wopi_secret: std::env::var("WOPI_SECRET")
                .unwrap_or_else(|_| "dev-wopi-secret".to_string()),
            wopi_src_url: std::env::var("WOPI_SRC_URL")
                .unwrap_or_else(|_| "http://boiler:8080".to_string()),
            trust_proxy_headers: env_flag("TRUST_PROXY_HEADERS"),
        }
    }
}

/// `true`, `1`, `yes` or `on` (case-insensitive).
pub fn env_flag(name: &str) -> bool {
    std::env::var(name)
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes" | "on"))
        .unwrap_or(false)
}
