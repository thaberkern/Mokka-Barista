#[derive(Debug, Clone)]
pub struct Config {
    pub bind_addr: String,
    pub boiler_url: String,
    pub ristretto_url: String,
    pub cupping_url: String,
    pub boiler_auth_token: String,
}

impl Config {
    pub fn from_env() -> Self {
        Self {
            bind_addr: std::env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:3001".to_string()),
            boiler_url: std::env::var("BOILER_URL")
                .unwrap_or_else(|_| "http://boiler:8080".to_string()),
            ristretto_url: std::env::var("RISTRETTO_URL")
                .unwrap_or_else(|_| "http://ristretto:8081".to_string()),
            cupping_url: std::env::var("CUPPING_URL")
                .unwrap_or_else(|_| "http://cupping:8082".to_string()),
            boiler_auth_token: std::env::var("BOILER_AUTH_TOKEN")
                .unwrap_or_else(|_| "dev-token".to_string()),
        }
    }
}
