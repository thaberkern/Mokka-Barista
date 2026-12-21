#[derive(Debug, Clone)]
pub struct Config {
    pub bind_addr: String,
    pub boiler_url: String,
    pub ristretto_url: String,
    pub cupping_url: String,
    pub boiler_auth_token: String,
    /// Adresse von boiler aus Sicht der Benutzer (für WebDAV-/Sync-Clients), z. B. http://localhost:8080
    pub public_boiler_url: String,
    /// Optional external documentation URL shown in Settings and profile menu (empty disables it).
    pub docs_url: Option<String>,
    /// Trust `X-Forwarded-For` / `X-Real-IP` for the client address. Only set
    /// this when crema is reachable solely through a reverse proxy.
    pub trust_proxy_headers: bool,
}

impl Config {
    pub fn from_env() -> Self {
        let docs_url = match std::env::var("DOCS_URL") {
            Ok(v) => {
                let t = v.trim();
                if t.is_empty() { None } else { Some(t.to_string()) }
            }
            Err(_) => Some("https://thaberkern.github.io/Mokka-Barista/".to_string()),
        };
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
            public_boiler_url: std::env::var("PUBLIC_BOILER_URL")
                .ok()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "http://localhost:8080".to_string()),
            docs_url,
            trust_proxy_headers: std::env::var("TRUST_PROXY_HEADERS")
                .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes" | "on"))
                .unwrap_or(false),
        }
    }
}
