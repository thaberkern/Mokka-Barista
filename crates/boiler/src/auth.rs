use axum::{
    extract::{Request, State},
    http::{HeaderValue, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use mokkabarista_core::model::UserRole;

use crate::AppState;

#[derive(Debug, Clone)]
pub struct AuthContext {
    pub user_id: String,
    pub username: String,
    pub role: UserRole,
    pub lang: String,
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

pub async fn require_auth(
    State(state): State<AppState>,
    mut req: Request,
    next: Next,
) -> Response {
    let path = req.uri().path();
    if path == "/healthz" || path == "/status.php" || path.starts_with("/wopi/") || path == "/mcp" {
        return next.run(req).await;
    }

    if let Some(auth_header) = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
    {
        if let Some(token) = auth_header.strip_prefix("Bearer ") {
            if token == state.config.auth_token {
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
                        if let Ok(Some(acc)) = state.storage.authenticate_user(user, pass) {
                            req.extensions_mut().insert(AuthContext {
                                user_id: acc.id,
                                username: acc.username,
                                role: acc.role,
                                lang: acc.lang,
                            });
                            return next.run(req).await;
                        }
                        if user == state.config.auth_user && pass == state.config.auth_pass {
                            req.extensions_mut().insert(AuthContext {
                                user_id: "admin".to_string(),
                                username: state.config.auth_user.clone(),
                                role: UserRole::Admin,
                                lang: "en".to_string(),
                            });
                            return next.run(req).await;
                        }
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
