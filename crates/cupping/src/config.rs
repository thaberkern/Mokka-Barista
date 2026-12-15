use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Config {
    pub bind_addr: String,
    pub index_dir: PathBuf,
    pub boiler_url: String,
    pub boiler_auth_token: String,
    pub max_index_bytes: u64,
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
            max_index_bytes: std::env::var("MAX_INDEX_BYTES")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(2 * 1024 * 1024),
        }
    }
}
