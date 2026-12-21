use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::{
    Json,
    extract::{ConnectInfo, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use mokkabarista_core::model::UserRole;
use serde::{Deserialize, Serialize};

use crate::{AppState, storage::Storage};

const RATE_LIMIT_MAX_FAILURES: usize = 10;
const RATE_LIMIT_WINDOW: Duration = Duration::from_secs(300);

#[derive(Debug, Clone)]
pub struct AuthContext {
    pub user_id: String,
    pub username: String,
    pub role: UserRole,
    pub lang: String,
}

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Serialize)]
pub struct LoginResponse {
    pub token: String,
    pub expires_at: i64,
}

pub fn require_app(
    state: &AppState,
    auth: &AuthContext,
    app_id: &str,
) -> Result<(), Response> {
    match state.storage.user_has_app(&auth.user_id, auth.role, app_id) {
        Ok(true) => Ok(()),
        Ok(false) => Err((StatusCode::FORBIDDEN, "App access denied").into_response()),
        Err(_) => Err((StatusCode::INTERNAL_SERVER_ERROR, "App check failed").into_response()),
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

struct LoginRateLimiter {
    attempts: Mutex<HashMap<String, Vec<Instant>>>,
}

impl LoginRateLimiter {
    fn global() -> &'static Self {
        static LIMITER: OnceLock<LoginRateLimiter> = OnceLock::new();
        LIMITER.get_or_init(|| Self {
            attempts: Mutex::new(HashMap::new()),
        })
    }

    fn check(&self, key: &str) -> Result<(), u64> {
        let mut map = self.attempts.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let entry = map.entry(key.to_string()).or_default();
        entry.retain(|t| now.duration_since(*t) < RATE_LIMIT_WINDOW);
        if entry.len() >= RATE_LIMIT_MAX_FAILURES {
            let oldest = entry.first().copied().unwrap_or(now);
            let retry_after = RATE_LIMIT_WINDOW
                .saturating_sub(now.duration_since(oldest))
                .as_secs()
                .max(1);
            return Err(retry_after);
        }
        Ok(())
    }

    fn record_failure(&self, key: &str) {
        let mut map = self.attempts.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        // Bound memory under distributed probes by pruning empty/expired keys periodically.
        if map.len() > 4096 {
            map.retain(|_, v| {
                v.retain(|t| now.duration_since(*t) < RATE_LIMIT_WINDOW);
                !v.is_empty()
            });
        }
        let entry = map.entry(key.to_string()).or_default();
        entry.retain(|t| now.duration_since(*t) < RATE_LIMIT_WINDOW);
        entry.push(now);
    }

    fn clear(&self, key: &str) {
        let mut map = self.attempts.lock().unwrap_or_else(|e| e.into_inner());
        map.remove(key);
    }
}

/// crema logs users in on their behalf; it passes the browser's address in
/// this header together with the service token in [`PROXY_TOKEN_HEADER`].
pub const CLIENT_IP_HEADER: &str = "x-mokka-client-ip";
pub const PROXY_TOKEN_HEADER: &str = "x-mokka-proxy-token";

fn header_ip(headers: &HeaderMap, name: &str) -> Option<std::net::IpAddr> {
    headers.get(name)?.to_str().ok()?.trim().parse().ok()
}

/// The address failed logins are counted against. Client-supplied headers
/// are only believed when they come from a trusted source, so an attacker
/// cannot pick a fresh address for every attempt:
/// 1. crema's `x-mokka-client-ip`, if it carries the service token;
/// 2. with `TRUST_PROXY_HEADERS`, the right-most `X-Forwarded-For` entry
///    (the one the proxy in front of boiler appended) or `X-Real-IP`;
/// 3. otherwise the TCP peer address.
pub fn client_ip(config: &crate::config::Config, headers: &HeaderMap, peer: Option<SocketAddr>) -> String {
    let vouched = headers
        .get(PROXY_TOKEN_HEADER)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|t| !config.auth_token.is_empty() && constant_time_eq(t.as_bytes(), config.auth_token.as_bytes()));
    if let Some(ip) = header_ip(headers, CLIENT_IP_HEADER).filter(|_| vouched) {
        return ip.to_string();
    }
    if config.trust_proxy_headers {
        let forwarded = headers
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit(',').map(str::trim).find_map(|s| s.parse::<std::net::IpAddr>().ok()));
        if let Some(ip) = forwarded.or_else(|| header_ip(headers, "x-real-ip")) {
            return ip.to_string();
        }
    }
    peer.map(|p| p.ip().to_string()).unwrap_or_else(|| "unknown".to_string())
}

fn rate_key(config: &crate::config::Config, headers: &HeaderMap, peer: Option<SocketAddr>, username: &str) -> String {
    format!("{}:{}", client_ip(config, headers, peer), username.trim().to_ascii_lowercase())
}

fn too_many_requests(retry_after: u64) -> Response {
    let mut res = (StatusCode::TOO_MANY_REQUESTS, "Too many failed login attempts").into_response();
    if let Ok(hv) = HeaderValue::from_str(&retry_after.to_string()) {
        res.headers_mut().insert(header::RETRY_AFTER, hv);
    }
    res
}

pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    connect: Option<axum::Extension<ConnectInfo<SocketAddr>>>,
    Json(req): Json<LoginRequest>,
) -> Response {
    let peer = connect.map(|c| c.0.0);
    let key = rate_key(&state.config, &headers, peer, &req.username);
    if let Err(retry_after) = LoginRateLimiter::global().check(&key) {
        return too_many_requests(retry_after);
    }

    let storage = state.storage.clone();
    let u = req.username.trim().to_string();
    let p = req.password;
    let auth_res = tokio::task::spawn_blocking(move || storage.authenticate_user(&u, &p)).await;

    match auth_res {
        Ok(Ok(Some(acc))) => {
            LoginRateLimiter::global().clear(&key);
            match state
                .storage
                .create_session(&acc.id, Storage::SESSION_TTL_SECS)
            {
                Ok((token, expires_at)) => Json(LoginResponse { token, expires_at }).into_response(),
                Err(_) => {
                    (StatusCode::INTERNAL_SERVER_ERROR, "Failed to create session").into_response()
                }
            }
        }
        _ => {
            LoginRateLimiter::global().record_failure(&key);
            (StatusCode::UNAUTHORIZED, "Invalid credentials").into_response()
        }
    }
}

pub async fn logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(auth_header) = headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
    {
        if let Some(token) = auth_header.strip_prefix("Bearer ") {
            if token.starts_with(Storage::SESSION_PREFIX) {
                let _ = state.storage.revoke_session(token);
            }
        }
    }
    StatusCode::NO_CONTENT.into_response()
}

pub async fn require_auth(
    State(state): State<AppState>,
    mut req: Request,
    next: Next,
) -> Response {
    let path = req.uri().path();
    if path == "/healthz"
        || path == "/status.php"
        || path == "/api/auth/login"
        || path.starts_with("/wopi/")
        || path == "/mcp"
    {
        return next.run(req).await;
    }

    if let Some(auth_header) = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .map(str::to_string)
    {
        if let Some(token) = auth_header.strip_prefix("Bearer ") {
            if token.starts_with(Storage::SESSION_PREFIX) {
                if let Ok(Some(acc)) = state.storage.authenticate_session(token) {
                    req.extensions_mut().insert(AuthContext {
                        user_id: acc.id,
                        username: acc.username,
                        role: acc.role,
                        lang: acc.lang,
                    });
                    return next.run(req).await;
                }
            } else if !state.config.auth_token.is_empty()
                && constant_time_eq(token.as_bytes(), state.config.auth_token.as_bytes())
            {
                req.extensions_mut().insert(AuthContext {
                    user_id: "admin".to_string(),
                    username: state.config.auth_user.clone(),
                    role: UserRole::Admin,
                    lang: "en".to_string(),
                });
                return next.run(req).await;
            }
        } else if let Some(encoded) = auth_header.strip_prefix("Basic ") {
            if let Ok(decoded) = STANDARD.decode(encoded.trim()) {
                if let Ok(creds) = String::from_utf8(decoded) {
                    if let Some((user, pass)) = creds.split_once(':') {
                        let peer = req.extensions().get::<ConnectInfo<SocketAddr>>().map(|c| c.0);
                        let key = rate_key(&state.config, req.headers(), peer, user);
                        if let Err(retry_after) = LoginRateLimiter::global().check(&key) {
                            return too_many_requests(retry_after);
                        }
                        let storage = state.storage.clone();
                        let u = user.to_string();
                        let p = pass.to_string();
                        if let Ok(Ok(Some(acc))) =
                            tokio::task::spawn_blocking(move || storage.authenticate_user(&u, &p))
                                .await
                        {
                            LoginRateLimiter::global().clear(&key);
                            req.extensions_mut().insert(AuthContext {
                                user_id: acc.id,
                                username: acc.username,
                                role: acc.role,
                                lang: acc.lang,
                            });
                            return next.run(req).await;
                        }
                        LoginRateLimiter::global().record_failure(&key);
                    }
                }
            }
        }
    }

    let mut res = (StatusCode::UNAUTHORIZED, "Unauthorized").into_response();
    res.headers_mut().insert(
        header::WWW_AUTHENTICATE,
        HeaderValue::from_static("Basic realm=\"Mokka Barista\""),
    );
    res
}
