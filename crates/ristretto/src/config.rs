use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Config {
    pub bind_addr: String,
    pub cache_dir: PathBuf,
    pub imagor_url: String,
    pub imagor_secret: String,
    pub boiler_url: String,
    pub boiler_auth_token: String,
    pub self_url: String,
}

impl Config {
    pub fn from_env() -> Self {
        Self {
            bind_addr: std::env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8081".to_string()),
            cache_dir: PathBuf::from(
                std::env::var("CACHE_DIR").unwrap_or_else(|_| "./cache/ristretto".to_string()),
            ),
            imagor_url: std::env::var("IMAGOR_URL")
                .unwrap_or_else(|_| "http://imagor:8000".to_string()),
            imagor_secret: std::env::var("IMAGOR_SECRET")
                .unwrap_or_else(|_| "dev-secret".to_string()),
            boiler_url: std::env::var("BOILER_URL")
                .unwrap_or_else(|_| "http://boiler:8080".to_string()),
            boiler_auth_token: std::env::var("BOILER_AUTH_TOKEN")
                .unwrap_or_else(|_| "dev-token".to_string()),
            self_url: std::env::var("RISTRETTO_SELF_URL")
                .unwrap_or_else(|_| "http://ristretto:8081".to_string()),
        }
    }
}
