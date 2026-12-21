use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::{
    Extension, Json,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use mokkabarista_core::{
    events::JobEvent,
    health::{
        HealthLevel, IndexingHealth, RebuildIndexResult, RebuildVisualResult, RetryIndexResult,
        ServiceHealth, SystemHealthReport, ThumbnailHealth, VisualSearchHealth,
    },
    model::UserRole,
};
use reqwest::Client;

use crate::{AppState, auth::AuthContext};

pub const STALE_TUS_HOURS: u64 = 24;
const PROBE_TIMEOUT: Duration = Duration::from_secs(2);

static STARTED_AT: OnceLock<Instant> = OnceLock::new();

pub fn init_start_time() {
    let _ = STARTED_AT.get_or_init(Instant::now);
}

fn uptime_secs() -> u64 {
    STARTED_AT.get_or_init(Instant::now).elapsed().as_secs()
}

fn require_admin(auth: &AuthContext) -> Result<(), Response> {
    if auth.role == UserRole::Admin {
        Ok(())
    } else {
        Err((StatusCode::FORBIDDEN, "Admin role required").into_response())
    }
}

pub async fn get_health(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Response {
    if let Err(r) = require_admin(&auth) {
        return r;
    }

    let storage = match state.storage.storage_health() {
        Ok(s) => s,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("storage health error: {e:?}"),
            )
                .into_response();
        }
    };
    let uploads = match state.storage.tus_health(STALE_TUS_HOURS) {
        Ok(u) => u,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("upload health error: {e:?}"),
            )
                .into_response();
        }
    };
    let events = state.storage.event_delivery_health().unwrap_or_default();

    let client = Client::builder()
        .timeout(PROBE_TIMEOUT)
        .build()
        .unwrap_or_else(|_| Client::new());

    let crema_url = std::env::var("CREMA_URL").ok().filter(|s| !s.is_empty());
    let cupping_url = state.config.cupping_url.clone();
    let ristretto_url = state.config.ristretto_url.clone();
    let collabora_url = state.config.collabora_url.clone();
    let visual_enabled = std::env::var("EXTRACT_VISUAL")
        .ok()
        .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"));
    let grader_url = if visual_enabled {
        Some(
            std::env::var("GRADER_URL")
                .ok()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "http://grader:8083".to_string()),
        )
    } else {
        None
    };

    let (cupping_res, ristretto_res, crema_res, collabora_res, grader_res) = tokio::join!(
        probe_cupping(&client, cupping_url.as_deref()),
        probe_ristretto(&client, ristretto_url.as_deref()),
        probe_simple(&client, "crema", crema_url.as_deref(), "/healthz"),
        probe_simple(
            &client,
            "collabora",
            collabora_url.as_deref(),
            "/hosting/discovery"
        ),
        probe_grader(&client, grader_url.as_deref()),
    );

    let mut services = Vec::new();
    services.push(ServiceHealth {
        name: "boiler".to_string(),
        status: HealthLevel::Ok,
        latency_ms: Some(0),
        version: Some(env!("CARGO_PKG_VERSION").to_string()),
        uptime_secs: Some(uptime_secs()),
        detail: None,
    });

    if let Some(svc) = crema_res {
        services.push(svc);
    }

    let (cupping_svc, indexing) = cupping_res;
    let cupping_down = cupping_svc
        .as_ref()
        .is_some_and(|s| s.status == HealthLevel::Down);
    if let Some(svc) = cupping_svc {
        services.push(svc);
    }

    let (ristretto_svc, thumbnails, imagor_svc) = ristretto_res;
    let ristretto_down = ristretto_svc
        .as_ref()
        .is_some_and(|s| s.status == HealthLevel::Down);
    if let Some(svc) = ristretto_svc {
        services.push(svc);
    }
    if let Some(svc) = imagor_svc {
        services.push(svc);
    }
    if let Some(svc) = collabora_res {
        services.push(svc);
    }
    let (grader_svc, mut visual_search) = grader_res;
    if let (Some(vs), Some(idx)) = (visual_search.as_mut(), indexing.as_ref()) {
        vs.visual_indexed = idx.visual_indexed;
        vs.visual_pending = idx.visual_pending;
        vs.visual_failed = idx.visual_failed;
    }
    if let Some(svc) = grader_svc {
        services.push(svc);
    }

    let default_admin_pw_store = state.storage.clone();
    let has_default_admin_pw = tokio::task::spawn_blocking(move || {
        default_admin_pw_store.has_default_admin_password()
    })
    .await
    .unwrap_or(false);

    let mut warnings = Vec::new();
    if has_default_admin_pw {
        warnings.push("default_auth_pass".to_string());
    }
    if state.config.auth_token == "dev-token" {
        warnings.push("default_auth_token".to_string());
    }
    if state.config.wopi_secret == "dev-wopi-secret" {
        warnings.push("default_wopi_secret".to_string());
    }
    if storage.disk_used_percent >= 95.0 {
        warnings.push("disk_critical".to_string());
    } else if storage.disk_used_percent >= 85.0 {
        warnings.push("disk_high".to_string());
    }

    let non_core_issue = services.iter().any(|s| {
        !matches!(s.name.as_str(), "boiler" | "cupping" | "ristretto")
            && s.status != HealthLevel::Ok
    });
    let index_failures = indexing.as_ref().is_some_and(|i| i.failed > 0);
    let stale_uploads = uploads.stale_tus > 0;

    let status = if cupping_down || ristretto_down || storage.disk_used_percent >= 95.0 {
        HealthLevel::Down
    } else if non_core_issue
        || storage.disk_used_percent >= 85.0
        || index_failures
        || stale_uploads
        || !warnings.is_empty()
    {
        HealthLevel::Degraded
    } else {
        HealthLevel::Ok
    };

    let checked_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    Json(SystemHealthReport {
        status,
        checked_at,
        version: env!("CARGO_PKG_VERSION").to_string(),
        services,
        indexing,
        uploads,
        storage,
        thumbnails,
        events,
        visual_search,
        warnings,
    })
    .into_response()
}

pub async fn retry_index(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Response {
    if let Err(r) = require_admin(&auth) {
        return r;
    }
    let Some(base) = state.config.cupping_url.as_deref() else {
        return (StatusCode::SERVICE_UNAVAILABLE, "cupping is not configured").into_response();
    };
    let url = format!("{}/admin/retry-failed", base.trim_end_matches('/'));
    let client = Client::new();
    match client.post(&url).timeout(Duration::from_secs(10)).send().await {
        Ok(resp) if resp.status().is_success() => {
            let body: RetryIndexResult = resp.json().await.unwrap_or_default();
            Json(body).into_response()
        }
        Ok(resp) => (
            StatusCode::BAD_GATEWAY,
            format!("cupping returned HTTP {}", resp.status().as_u16()),
        )
            .into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, format!("cupping unreachable: {e}")).into_response(),
    }
}

pub async fn cleanup_uploads(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Response {
    if let Err(r) = require_admin(&auth) {
        return r;
    }
    match state.storage.cleanup_stale_tus(STALE_TUS_HOURS) {
        Ok(res) => Json(res).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("cleanup error: {e:?}"),
        )
            .into_response(),
    }
}

pub async fn rebuild_index(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Response {
    if let Err(r) = require_admin(&auth) {
        return r;
    }
    let Some(base) = state.config.cupping_url.as_deref() else {
        return (StatusCode::SERVICE_UNAVAILABLE, "cupping is not configured").into_response();
    };
    let url = format!("{}/admin/rebuild", base.trim_end_matches('/'));
    let client = Client::new();
    match client.post(&url).timeout(Duration::from_secs(15)).send().await {
        Ok(resp) if resp.status().is_success() => {
            // Re-enqueue all existing files so cupping rebuilds from current storage.
            if let Ok(files) = state.storage.list_all_files() {
                for node in files {
                    state.events.emit(JobEvent::FileUpserted {
                        node_id: node.id,
                        path: node.path,
                        content_type: node.content_type,
                        size: node.size,
                        etag: node.etag,
                    });
                }
            }
            Json(RebuildIndexResult { started: true }).into_response()
        }
        Ok(resp) => (
            StatusCode::BAD_GATEWAY,
            format!("cupping returned HTTP {}", resp.status().as_u16()),
        )
            .into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, format!("cupping unreachable: {e}")).into_response(),
    }
}

pub async fn rebuild_visual(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Response {
    if let Err(r) = require_admin(&auth) {
        return r;
    }
    let Some(base) = state.config.cupping_url.as_deref() else {
        return (StatusCode::SERVICE_UNAVAILABLE, "cupping is not configured").into_response();
    };
    let url = format!("{}/admin/rebuild-visual", base.trim_end_matches('/'));
    let client = Client::new();
    match client.post(&url).timeout(Duration::from_secs(15)).send().await {
        Ok(resp) if resp.status().is_success() => {
            if let Ok(files) = state.storage.list_all_files() {
                for node in files {
                    if node.content_type.to_ascii_lowercase().starts_with("image/") {
                        state.events.emit(JobEvent::FileUpserted {
                            node_id: node.id,
                            path: node.path,
                            content_type: node.content_type,
                            size: node.size,
                            etag: node.etag,
                        });
                    }
                }
            }
            Json(RebuildVisualResult { started: true }).into_response()
        }
        Ok(resp) => (
            StatusCode::BAD_GATEWAY,
            format!("cupping returned HTTP {}", resp.status().as_u16()),
        )
            .into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, format!("cupping unreachable: {e}")).into_response(),
    }
}

async fn probe_grader(
    client: &Client,
    base: Option<&str>,
) -> (Option<ServiceHealth>, Option<VisualSearchHealth>) {
    let Some(base) = base else {
        return (None, None);
    };
    let url = format!("{}/status", base.trim_end_matches('/'));
    let t0 = Instant::now();
    match client.get(&url).send().await {
        Ok(resp) if resp.status().is_success() => {
            let latency_ms = t0.elapsed().as_millis() as u64;
            match resp.json::<VisualSearchHealth>().await {
                Ok(vs) => {
                    let svc = ServiceHealth {
                        name: "grader".to_string(),
                        status: if vs.ready {
                            HealthLevel::Ok
                        } else {
                            HealthLevel::Degraded
                        },
                        latency_ms: Some(latency_ms),
                        version: Some(vs.preset.clone()),
                        uptime_secs: Some(vs.uptime_secs),
                        detail: if vs.ready {
                            Some(vs.model.clone())
                        } else {
                            Some(
                                vs.last_error
                                    .clone()
                                    .unwrap_or_else(|| "loading model".to_string()),
                            )
                        },
                    };
                    (Some(svc), Some(vs))
                }
                Err(e) => (
                    Some(ServiceHealth {
                        name: "grader".to_string(),
                        status: HealthLevel::Degraded,
                        latency_ms: Some(latency_ms),
                        version: None,
                        uptime_secs: None,
                        detail: Some(format!("invalid status payload: {e}")),
                    }),
                    None,
                ),
            }
        }
        Ok(resp) => (
            Some(ServiceHealth {
                name: "grader".to_string(),
                status: HealthLevel::Down,
                latency_ms: Some(t0.elapsed().as_millis() as u64),
                version: None,
                uptime_secs: None,
                detail: Some(format!("HTTP {}", resp.status().as_u16())),
            }),
            None,
        ),
        Err(e) => (
            Some(ServiceHealth {
                name: "grader".to_string(),
                status: HealthLevel::Down,
                latency_ms: Some(t0.elapsed().as_millis() as u64),
                version: None,
                uptime_secs: None,
                detail: Some(e.to_string()),
            }),
            None,
        ),
    }
}

async fn probe_cupping(
    client: &Client,
    base: Option<&str>,
) -> (Option<ServiceHealth>, Option<IndexingHealth>) {
    let Some(base) = base else {
        return (None, None);
    };
    let url = format!("{}/status", base.trim_end_matches('/'));
    let t0 = Instant::now();
    match client.get(&url).send().await {
        Ok(resp) if resp.status().is_success() => {
            let latency_ms = t0.elapsed().as_millis() as u64;
            match resp.json::<IndexingHealth>().await {
                Ok(idx) => {
                    let svc = ServiceHealth {
                        name: "cupping".to_string(),
                        status: if idx.failed > 0 {
                            HealthLevel::Degraded
                        } else {
                            HealthLevel::Ok
                        },
                        latency_ms: Some(latency_ms),
                        version: idx.version.clone(),
                        uptime_secs: idx.uptime_secs,
                        detail: if idx.failed > 0 {
                            Some(format!("{} failed job(s)", idx.failed))
                        } else {
                            None
                        },
                    };
                    (Some(svc), Some(idx))
                }
                Err(e) => (
                    Some(ServiceHealth {
                        name: "cupping".to_string(),
                        status: HealthLevel::Degraded,
                        latency_ms: Some(latency_ms),
                        version: None,
                        uptime_secs: None,
                        detail: Some(format!("invalid status payload: {e}")),
                    }),
                    None,
                ),
            }
        }
        Ok(resp) => (
            Some(ServiceHealth {
                name: "cupping".to_string(),
                status: HealthLevel::Down,
                latency_ms: Some(t0.elapsed().as_millis() as u64),
                version: None,
                uptime_secs: None,
                detail: Some(format!("HTTP {}", resp.status().as_u16())),
            }),
            None,
        ),
        Err(e) => (
            Some(ServiceHealth {
                name: "cupping".to_string(),
                status: HealthLevel::Down,
                latency_ms: Some(t0.elapsed().as_millis() as u64),
                version: None,
                uptime_secs: None,
                detail: Some(e.to_string()),
            }),
            None,
        ),
    }
}

async fn probe_ristretto(
    client: &Client,
    base: Option<&str>,
) -> (
    Option<ServiceHealth>,
    Option<ThumbnailHealth>,
    Option<ServiceHealth>,
) {
    let Some(base) = base else {
        return (None, None, None);
    };
    let url = format!("{}/status", base.trim_end_matches('/'));
    let t0 = Instant::now();
    match client.get(&url).send().await {
        Ok(resp) if resp.status().is_success() => {
            let latency_ms = t0.elapsed().as_millis() as u64;
            match resp.json::<ThumbnailHealth>().await {
                Ok(th) => {
                    let imagor_svc = ServiceHealth {
                        name: "imagor".to_string(),
                        status: if th.imagor_reachable {
                            HealthLevel::Ok
                        } else {
                            HealthLevel::Down
                        },
                        latency_ms: None,
                        version: None,
                        uptime_secs: None,
                        detail: if th.imagor_reachable {
                            None
                        } else {
                            Some("unreachable from ristretto".to_string())
                        },
                    };
                    let svc = ServiceHealth {
                        name: "ristretto".to_string(),
                        status: HealthLevel::Ok,
                        latency_ms: Some(latency_ms),
                        version: th.version.clone(),
                        uptime_secs: th.uptime_secs,
                        detail: None,
                    };
                    (Some(svc), Some(th), Some(imagor_svc))
                }
                Err(e) => (
                    Some(ServiceHealth {
                        name: "ristretto".to_string(),
                        status: HealthLevel::Degraded,
                        latency_ms: Some(latency_ms),
                        version: None,
                        uptime_secs: None,
                        detail: Some(format!("invalid status payload: {e}")),
                    }),
                    None,
                    None,
                ),
            }
        }
        Ok(resp) => (
            Some(ServiceHealth {
                name: "ristretto".to_string(),
                status: HealthLevel::Down,
                latency_ms: Some(t0.elapsed().as_millis() as u64),
                version: None,
                uptime_secs: None,
                detail: Some(format!("HTTP {}", resp.status().as_u16())),
            }),
            None,
            None,
        ),
        Err(e) => (
            Some(ServiceHealth {
                name: "ristretto".to_string(),
                status: HealthLevel::Down,
                latency_ms: Some(t0.elapsed().as_millis() as u64),
                version: None,
                uptime_secs: None,
                detail: Some(e.to_string()),
            }),
            None,
            None,
        ),
    }
}

async fn probe_simple(
    client: &Client,
    name: &str,
    base: Option<&str>,
    path: &str,
) -> Option<ServiceHealth> {
    let base = base?;
    let url = format!("{}{}", base.trim_end_matches('/'), path);
    let t0 = Instant::now();
    match client.get(&url).send().await {
        Ok(resp) if resp.status().is_success() => Some(ServiceHealth {
            name: name.to_string(),
            status: HealthLevel::Ok,
            latency_ms: Some(t0.elapsed().as_millis() as u64),
            version: None,
            uptime_secs: None,
            detail: None,
        }),
        Ok(resp) => Some(ServiceHealth {
            name: name.to_string(),
            status: HealthLevel::Down,
            latency_ms: Some(t0.elapsed().as_millis() as u64),
            version: None,
            uptime_secs: None,
            detail: Some(format!("HTTP {}", resp.status().as_u16())),
        }),
        Err(e) => Some(ServiceHealth {
            name: name.to_string(),
            status: HealthLevel::Down,
            latency_ms: Some(t0.elapsed().as_millis() as u64),
            version: None,
            uptime_secs: None,
            detail: Some(e.to_string()),
        }),
    }
}
