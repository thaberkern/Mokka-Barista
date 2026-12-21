use axum::{
    Json, Router,
    body::Body,
    http::{Request, StatusCode, header},
    routing::{get, post},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use http_body_util::BodyExt;
use mokkabarista_boiler::{
    AppState, build_router, config::Config, events::EventDispatcher, storage::Storage,
};
use mokkabarista_core::health::{
    CleanupUploadsResult, ExtractorFlags, FailedIndexJob, HealthLevel, IndexingHealth,
    RebuildIndexResult, RetryIndexResult, SystemHealthReport, ThumbnailHealth,
};
use tower::ServiceExt;

fn auth(user: &str, pass: &str) -> String {
    format!("Basic {}", STANDARD.encode(format!("{user}:{pass}")))
}

async fn start_mock_cupping(failed: u64) -> String {
    let app = Router::new()
        .route(
            "/status",
            get(move || async move {
                let recent_failures = if failed > 0 {
                    vec![FailedIndexJob {
                        node_id: "n-bad".to_string(),
                        path: "/broken.pdf".to_string(),
                        error: "pdftotext failed".to_string(),
                        attempts: 3,
                        updated_at: 1_700_000_000,
                    }]
                } else {
                    vec![]
                };
                Json(IndexingHealth {
                    indexed: 42,
                    queued: 3,
                    queued_due: 2,
                    queued_backoff: 1,
                    failed,
                    workers: 1,
                    extractors: ExtractorFlags {
                        text: true,
                        ocr: true,
                        pdf: true,
                        office: true,
                        visual: false,
                    },
                    ocr_languages: Some("deu+eng".to_string()),
                    db_size_bytes: 16_384,
                    recent_failures,
                    visual_model: None,
                    visual_indexed: 0,
                    visual_pending: 0,
                    visual_failed: 0,
                    version: Some("0.29.0".to_string()),
                    uptime_secs: Some(120),
                })
            }),
        )
        .route(
            "/admin/retry-failed",
            post(move || async move { Json(RetryIndexResult { requeued: failed }) }),
        )
        .route(
            "/admin/rebuild",
            post(|| async { Json(RebuildIndexResult { started: true }) }),
        )
        .route("/events", post(|| async { StatusCode::NO_CONTENT }));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}")
}

async fn start_mock_ristretto(imagor_reachable: bool) -> String {
    let app = Router::new().route(
        "/status",
        get(move || async move {
            Json(ThumbnailHealth {
                cache_files: 12,
                cache_bytes: 204_800,
                hits: 90,
                misses: 10,
                imagor_errors: 0,
                last_error_at: None,
                last_error: None,
                imagor_reachable,
                version: Some("0.29.0".to_string()),
                uptime_secs: Some(120),
            })
        }),
    );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}")
}

fn make_app(
    cupping_url: Option<String>,
    ristretto_url: Option<String>,
    strong_secrets: bool,
) -> (Router, Storage, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("mokka_health_test_{}", uuid::Uuid::new_v4()));
    let config = Config {
        bind_addr: "127.0.0.1:0".to_string(),
        data_dir: dir.clone(),
        auth_user: "admin".to_string(),
        auth_pass: if strong_secrets {
            "strong-pass-123".to_string()
        } else {
            "admin".to_string()
        },
        auth_token: if strong_secrets {
            "strong-token-xyz".to_string()
        } else {
            "dev-token".to_string()
        },
        tus_max_size: 10 * 1024 * 1024,
        ristretto_url: ristretto_url.clone(),
        cupping_url: cupping_url.clone(),
        collabora_url: None,
        wopi_secret: if strong_secrets {
            "strong-wopi-xyz".to_string()
        } else {
            "dev-wopi-secret".to_string()
        },
        wopi_src_url: "http://boiler:8080".to_string(),
        trust_proxy_headers: false,
    };
    let storage = Storage::open(&config.data_dir).unwrap();
    storage
        .ensure_seed_admin(&config.auth_user, &config.auth_pass)
        .unwrap();
    let events = EventDispatcher::new(ristretto_url, cupping_url).with_storage(storage.clone());
    let app = build_router(AppState {
        config,
        storage: storage.clone(),
        events,
    });
    (app, storage, dir)
}

#[tokio::test]
async fn health_endpoint_aggregates_services_enforces_admin_and_runs_repairs() {
    let cupping_url = start_mock_cupping(2).await;
    let ristretto_url = start_mock_ristretto(true).await;
    let (app, storage, dir) = make_app(Some(cupping_url), Some(ristretto_url), false);

    // Seed a regular user to verify 403 for non-admins
    storage
        .create_user(
            "alice",
            "password1234",
            "Alice",
            "",
            mokkabarista_core::model::UserRole::User,
            "en",
        )
        .unwrap();
    let res = app
        .clone()
        .oneshot(
            Request::get("/api/admin/health")
                .header(header::AUTHORIZATION, auth("alice", "password1234"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // Record a persistent event failure and verify it survives reopen
    storage.record_event_failure("cupping", "connection refused");
    let reopened = Storage::open(&dir).unwrap().event_delivery_health().unwrap();
    assert_eq!(reopened.cupping_failures, 1);
    assert_eq!(
        reopened.cupping_last_error.as_deref(),
        Some("connection refused")
    );

    // Create one active TUS upload and one stale TUS upload (older than 24h)
    let active = storage
        .create_tus_upload("/active.bin", Some(100), None, "admin")
        .unwrap();
    let stale = storage
        .create_tus_upload("/stale.bin", Some(200), None, "admin")
        .unwrap();
    let _ = storage.append_tus_chunk(&stale.id, 0, b"1234567890").unwrap();
    {
        let old_ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64
            - 48 * 3600;
        let conn = rusqlite::Connection::open(dir.join("metadata.db")).unwrap();
        conn.execute(
            "UPDATE tus_uploads SET created_at = ?1 WHERE id = ?2",
            rusqlite::params![old_ts, stale.id],
        )
        .unwrap();
    }

    // Fetch health as admin
    let res = app
        .clone()
        .oneshot(
            Request::get("/api/admin/health")
                .header(header::AUTHORIZATION, auth("admin", "admin"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let report: SystemHealthReport = serde_json::from_slice(&body).unwrap();
    assert_eq!(report.status, HealthLevel::Degraded);
    assert!(report.warnings.contains(&"default_auth_pass".to_string()));
    assert!(report.warnings.contains(&"default_auth_token".to_string()));
    assert!(report.warnings.contains(&"default_wopi_secret".to_string()));
    assert_eq!(report.uploads.active_tus, 1);
    assert_eq!(report.uploads.stale_tus, 1);
    assert_eq!(report.uploads.stale_tus_bytes, 10);
    assert_eq!(report.events.cupping_failures, 1);
    let idx = report.indexing.unwrap();
    assert_eq!(idx.indexed, 42);
    assert_eq!(idx.queued, 3);
    assert_eq!(idx.queued_due, 2);
    assert_eq!(idx.queued_backoff, 1);
    assert_eq!(idx.failed, 2);
    assert_eq!(idx.recent_failures.len(), 1);
    let th = report.thumbnails.unwrap();
    assert_eq!(th.hits, 90);
    assert_eq!(th.misses, 10);
    assert!(th.imagor_reachable);

    // Cleanup stale uploads removes stale, keeps active
    let res = app
        .clone()
        .oneshot(
            Request::post("/api/admin/health/cleanup-uploads")
                .header(header::AUTHORIZATION, auth("admin", "admin"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let cleaned: CleanupUploadsResult = serde_json::from_slice(&body).unwrap();
    assert_eq!(cleaned.removed, 1);
    assert_eq!(cleaned.freed_bytes, 10);
    assert!(storage.get_tus_upload(&active.id).is_ok());
    assert!(storage.get_tus_upload(&stale.id).is_err());

    // Retry failed index jobs proxies to cupping
    let res = app
        .clone()
        .oneshot(
            Request::post("/api/admin/health/retry-index")
                .header(header::AUTHORIZATION, auth("admin", "admin"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let retried: RetryIndexResult = serde_json::from_slice(&body).unwrap();
    assert_eq!(retried.requeued, 2);

    // Rebuild index proxies to cupping
    let res = app
        .clone()
        .oneshot(
            Request::post("/api/admin/health/rebuild-index")
                .header(header::AUTHORIZATION, auth("admin", "admin"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let rebuilt: RebuildIndexResult = serde_json::from_slice(&body).unwrap();
    assert!(rebuilt.started);

    // Changing the admin password in DB clears default_auth_pass even though config.auth_pass == "admin"
    // and immediately rejects the old seed password (no env fallback bypass).
    storage
        .reset_user_password("admin", "new-strong-password-123")
        .unwrap();
    let old_pw_res = app
        .clone()
        .oneshot(
            Request::get("/api/admin/health")
                .header(header::AUTHORIZATION, auth("admin", "admin"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(old_pw_res.status(), StatusCode::UNAUTHORIZED);
    let res = app
        .clone()
        .oneshot(
            Request::get("/api/admin/health")
                .header(header::AUTHORIZATION, auth("admin", "new-strong-password-123"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let report_after: SystemHealthReport = serde_json::from_slice(&body).unwrap();
    assert!(!report_after.warnings.contains(&"default_auth_pass".to_string()));

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn cli_dotenv_parser_reads_auth_token() {
    let path = std::env::temp_dir().join(format!("mokka_dotenv_{}", uuid::Uuid::new_v4()));
    std::fs::write(
        &path,
        "# comment\nAUTH_TOKEN=\"my-secret-token\"\nBOILER_URL=http://localhost:8080\n",
    )
    .unwrap();
    let map = mokkabarista_boiler::cli::load_dotenv(&path);
    assert_eq!(map.get("AUTH_TOKEN").map(String::as_str), Some("my-secret-token"));
    assert_eq!(
        map.get("BOILER_URL").map(String::as_str),
        Some("http://localhost:8080")
    );
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn session_login_logout_and_rate_limiting_work() {
    let (app, _storage, dir) = make_app(None, None, true);

    // 1. Login creates a server-side mb_ses_ token
    let res = app
        .clone()
        .oneshot(
            Request::post("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-forwarded-for", "10.0.0.1")
                .body(Body::from(
                    serde_json::json!({"username": "admin", "password": "strong-pass-123"})
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body: serde_json::Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let token = body["token"].as_str().unwrap().to_string();
    assert!(token.starts_with("mb_ses_"));

    // 2. Session token authenticates /api/me
    let me_res = app
        .clone()
        .oneshot(
            Request::get("/api/me")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(me_res.status(), StatusCode::OK);

    // 3. Logout revokes the session server-side
    let out_res = app
        .clone()
        .oneshot(
            Request::post("/api/auth/logout")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(out_res.status(), StatusCode::NO_CONTENT);

    let me_after = app
        .clone()
        .oneshot(
            Request::get("/api/me")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(me_after.status(), StatusCode::UNAUTHORIZED);

    // 4. Rate limiting triggers 429 after 10 failed login attempts from the same IP+user
    for _ in 0..10 {
        let r = app
            .clone()
            .oneshot(
                Request::post("/api/auth/login")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-forwarded-for", "192.0.2.99")
                    .body(Body::from(
                        serde_json::json!({"username": "ratelimit-user", "password": "wrong"})
                            .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    }
    let blocked = app
        .clone()
        .oneshot(
            Request::post("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-forwarded-for", "192.0.2.99")
                .body(Body::from(
                    serde_json::json!({"username": "ratelimit-user", "password": "wrong"})
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(blocked.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(blocked.headers().get(header::RETRY_AFTER).is_some());

    // A forged X-Forwarded-For does not give a fresh budget: without
    // TRUST_PROXY_HEADERS boiler ignores it.
    let login_attempt = |extra: Vec<(&'static str, &'static str)>| {
        let app = app.clone();
        async move {
            let mut req = Request::post("/api/auth/login").header(header::CONTENT_TYPE, "application/json");
            for (k, v) in extra {
                req = req.header(k, v);
            }
            app.oneshot(
                req.body(Body::from(
                    serde_json::json!({"username": "ratelimit-user", "password": "wrong"}).to_string(),
                ))
                .unwrap(),
            )
            .await
            .unwrap()
            .status()
        }
    };
    assert_eq!(login_attempt(vec![("x-forwarded-for", "203.0.113.7")]).await, StatusCode::TOO_MANY_REQUESTS);
    // crema's client address counts only with the service token ...
    assert_eq!(
        login_attempt(vec![("x-mokka-client-ip", "198.51.100.4"), ("x-mokka-proxy-token", "wrong-token")]).await,
        StatusCode::TOO_MANY_REQUESTS
    );
    // ... and with it, another browser is not locked out by someone else's failures.
    assert_eq!(
        login_attempt(vec![("x-mokka-client-ip", "198.51.100.4"), ("x-mokka-proxy-token", "strong-token-xyz")]).await,
        StatusCode::UNAUTHORIZED
    );

    let _ = std::fs::remove_dir_all(dir);
}
