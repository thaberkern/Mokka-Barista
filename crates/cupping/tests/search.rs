use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
    routing::get,
};
use http_body_util::BodyExt;
use mokkabarista_core::events::JobEvent;
use mokkabarista_cupping::{AppState, build_router, config::Config, worker};
use serde_json::Value;
use tower::ServiceExt;

async fn start_mock_boiler(downloads: Arc<AtomicUsize>) -> String {
    let dl = downloads.clone();
    let app = Router::new()
        .route(
            "/dav/docs/espresso.md",
            get(move || {
                let dl = dl.clone();
                async move {
                    dl.fetch_add(1, Ordering::SeqCst);
                    (StatusCode::OK, "Dark roast single origin espresso notes")
                }
            }),
        )
        .route(
            "/dav/docs/broken.txt",
            get(|| async { (StatusCode::INTERNAL_SERVER_ERROR, "boom") }),
        )
        .route(
            "/api/image-meta",
            get(|| async {
                axum::Json(serde_json::json!({
                    "width": 4000,
                    "height": 3000,
                    "taken_at": "2023-05-06 14:20:00",
                    "camera_make": "Canon",
                    "camera_model": "EOS R6",
                    "lens": "RF 50mm",
                    "gps": { "latitude": 48.1351, "longitude": 11.5820, "altitude": 520.0 }
                }))
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}")
}

fn test_state(boiler_url: String) -> (AppState, Router, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("mokka_cupping_test_{}", uuid::Uuid::new_v4()));
    let config = Config {
        bind_addr: "127.0.0.1:0".to_string(),
        index_dir: dir.clone(),
        boiler_url,
        boiler_auth_token: "dev-token".to_string(),
        ristretto_url: "http://127.0.0.1:0".to_string(),
        max_index_bytes: 1024 * 1024,
        extract_workers: 1,
        commit_interval_ms: 50,
        extract_timeout_secs: 10,
        extract_office: true,
        extract_pdf: true,
        extract_ocr: false,
        extract_photo_meta: true,
        ocr_languages: "deu+eng+spa".to_string(),
        ocr_min_confidence: 60.0,
        ocr_pdf_max_pages: 10,
        pdf_max_pages: 50,
        geocode_data_path: None,
    };
    let state = AppState::open(config).unwrap();
    let app = build_router(state.clone());
    (state, app, dir)
}

#[tokio::test]
async fn event_queue_cache_move_delete_status_and_rebuild_work() {
    let downloads = Arc::new(AtomicUsize::new(0));
    let boiler_url = start_mock_boiler(downloads.clone()).await;
    let (state, app, dir) = test_state(boiler_url.clone());

    // 1. Emit FileUpserted -> enqueued immediately
    let evt = serde_json::to_vec(&JobEvent::FileUpserted {
        node_id: "node-42".to_string(),
        path: "/docs/espresso.md".to_string(),
        content_type: "text/markdown".to_string(),
        size: 37,
        etag: "\"abc\"".to_string(),
    })
    .unwrap();
    let res = app
        .clone()
        .oneshot(
            Request::post("/events")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(evt.clone()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);

    // Status shows 1 queued before worker drains
    let res = app
        .clone()
        .oneshot(Request::get("/status").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let st: Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(st["queued"], 1);

    worker::drain_ready_jobs(&state).await;
    assert_eq!(downloads.load(Ordering::SeqCst), 1);

    // Status shows 1 indexed, 0 queued
    let res = app
        .clone()
        .oneshot(Request::get("/status").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let st: Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(st["indexed"], 1);
    assert_eq!(st["queued"], 0);
    assert_eq!(st["failed"], 0);

    // Search by body ("roast") and partial filename ("espr")
    let res = app
        .clone()
        .oneshot(Request::get("/search?q=roast&scope=content").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let json: Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(json["total"], 1);
    assert_eq!(json["hits"][0]["node_id"], "node-42");
    assert!(json["hits"][0]["snippet"].as_str().unwrap().contains('\u{1}'));

    // scope=name should NOT match body-only word "roast"
    let res = app
        .clone()
        .oneshot(Request::get("/search?q=roast&scope=name").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let json: Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(json["total"], 0);

    let res = app
        .clone()
        .oneshot(Request::get("/search?q=espr").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let json: Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(json["total"], 1);

    // 2. Second FileUpserted with same ETag -> cache hit, NO download!
    let _ = app
        .clone()
        .oneshot(
            Request::post("/events")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(evt))
                .unwrap(),
        )
        .await
        .unwrap();
    worker::drain_ready_jobs(&state).await;
    assert_eq!(downloads.load(Ordering::SeqCst), 1);

    // 3. NodeMoved -> updates path/name with ZERO downloads, body stays searchable!
    let mv = serde_json::to_vec(&JobEvent::NodeMoved {
        node_id: "node-42".to_string(),
        old_path: "/docs/espresso.md".to_string(),
        new_path: "/archive/ristretto_notes.md".to_string(),
    })
    .unwrap();
    let _ = app
        .clone()
        .oneshot(
            Request::post("/events")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(mv))
                .unwrap(),
        )
        .await
        .unwrap();
    worker::drain_ready_jobs(&state).await;
    assert_eq!(downloads.load(Ordering::SeqCst), 1);

    let res = app
        .clone()
        .oneshot(Request::get("/search?q=roast").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let json: Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(json["total"], 1);
    assert_eq!(json["hits"][0]["path"], "/archive/ristretto_notes.md");
    assert_eq!(json["hits"][0]["name"], "ristretto_notes.md");

    // 4. Schema version mismatch rebuilds Tantivy from `extracted` without re-downloading!
    drop(state);
    drop(app);
    std::fs::write(dir.join("schema_version"), "1").unwrap();
    let reopened = AppState::open(Config {
        bind_addr: "127.0.0.1:0".to_string(),
        index_dir: dir.clone(),
        boiler_url: boiler_url.clone(),
        boiler_auth_token: "dev-token".to_string(),
        ristretto_url: "http://127.0.0.1:0".to_string(),
        max_index_bytes: 1024 * 1024,
        extract_workers: 1,
        commit_interval_ms: 50,
        extract_timeout_secs: 10,
        extract_office: true,
        extract_pdf: true,
        extract_ocr: false,
        extract_photo_meta: true,
        ocr_languages: "deu+eng+spa".to_string(),
        ocr_min_confidence: 60.0,
        ocr_pdf_max_pages: 10,
        pdf_max_pages: 50,
        geocode_data_path: None,
    })
    .unwrap();
    assert_eq!(downloads.load(Ordering::SeqCst), 1);
    let res = reopened.index.search("roast", 10).unwrap();
    assert_eq!(res.total, 1);
    assert_eq!(res.hits[0].path, "/archive/ristretto_notes.md");

    // 5. Failed download schedules backoff, file still findable by name
    let app2 = build_router(reopened.clone());
    let broken = serde_json::to_vec(&JobEvent::FileUpserted {
        node_id: "node-err".to_string(),
        path: "/docs/broken.txt".to_string(),
        content_type: "text/plain".to_string(),
        size: 10,
        etag: "\"e2\"".to_string(),
    })
    .unwrap();
    let _ = app2
        .clone()
        .oneshot(
            Request::post("/events")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(broken))
                .unwrap(),
        )
        .await
        .unwrap();
    worker::drain_ready_jobs(&reopened).await;
    let res = reopened.index.search("broken", 10).unwrap();
    assert_eq!(res.total, 1);

    // 6. Delete removes from index and extracted
    let del = serde_json::to_vec(&JobEvent::FileDeleted {
        node_id: "node-42".to_string(),
        path: "/archive/ristretto_notes.md".to_string(),
    })
    .unwrap();
    let _ = app2
        .clone()
        .oneshot(
            Request::post("/events")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(del))
                .unwrap(),
        )
        .await
        .unwrap();
    worker::drain_ready_jobs(&reopened).await;
    let res = reopened.index.search("roast", 10).unwrap();
    assert_eq!(res.total, 0);

    // 7. Photo EXIF + offline reverse-geocoding search ("Canon", "munchen")
    let photo = serde_json::to_vec(&JobEvent::FileUpserted {
        node_id: "node-img".to_string(),
        path: "/photos/trip.jpg".to_string(),
        content_type: "image/jpeg".to_string(),
        size: 12345,
        etag: "\"img1\"".to_string(),
    })
    .unwrap();
    let _ = app2
        .clone()
        .oneshot(
            Request::post("/events")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(photo))
                .unwrap(),
        )
        .await
        .unwrap();
    worker::drain_ready_jobs(&reopened).await;
    let res = reopened.index.search("munchen", 10).unwrap();
    assert_eq!(res.total, 1);
    assert_eq!(res.hits[0].node_id, "node-img");

    // 8. GET /extracted/{node_id} returns cached extracted content or 404
    let ext_res = app2
        .clone()
        .oneshot(Request::get("/extracted/node-img").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(ext_res.status(), StatusCode::OK);
    let ext_json: serde_json::Value =
        serde_json::from_slice(&ext_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(ext_json["node_id"], "node-img");
    assert!(ext_json["photo_text"].as_str().unwrap().contains("Canon"));

    let missing_res = app2
        .clone()
        .oneshot(Request::get("/extracted/does-not-exist").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(missing_res.status(), StatusCode::NOT_FOUND);

    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn status_reports_backoff_failures_retry_and_rebuild_work() {
    let (state, app, dir) = test_state("http://127.0.0.1:0".to_string());

    state
        .jobs
        .enqueue_upsert("node-fail", "/broken.pdf", "application/pdf", 123, "\"ef\"")
        .unwrap();
    state
        .jobs
        .enqueue_upsert("node-due", "/ok.txt", "text/plain", 10, "\"ok\"")
        .unwrap();

    let job = state.jobs.next_ready_job(i64::MAX).unwrap().unwrap();
    assert_eq!(job.node_id, "node-fail");
    let now = mokkabarista_cupping::jobs::now_unix();
    let _ = state.jobs.fail_job(&job, "err1", now).unwrap();

    // Now node-fail is in backoff and node-due is immediately due
    let st_mid = app
        .clone()
        .oneshot(Request::get("/status").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let st_mid_json: serde_json::Value =
        serde_json::from_slice(&st_mid.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(st_mid_json["queued"], 2);
    assert_eq!(st_mid_json["queued_due"], 1);
    assert_eq!(st_mid_json["queued_backoff"], 1);

    // Complete node-due, then fail node-fail two more times until dropped into extracted.error
    state.jobs.complete_job("node-due").unwrap();
    let job2 = state.jobs.next_ready_job(i64::MAX).unwrap().unwrap();
    assert_eq!(job2.node_id, "node-fail");
    let _ = state.jobs.fail_job(&job2, "err2", now).unwrap();
    let job3 = state.jobs.next_ready_job(i64::MAX).unwrap().unwrap();
    let dropped = state.jobs.fail_job(&job3, "final failure", now).unwrap();
    assert!(dropped);

    let st_res = app
        .clone()
        .oneshot(Request::get("/status").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(st_res.status(), StatusCode::OK);
    let st: serde_json::Value =
        serde_json::from_slice(&st_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(st["failed"], 1);
    assert_eq!(st["recent_failures"].as_array().unwrap().len(), 1);
    assert_eq!(st["recent_failures"][0]["path"], "/broken.pdf");
    assert_eq!(st["recent_failures"][0]["error"], "final failure");

    let retry_res = app
        .clone()
        .oneshot(Request::post("/admin/retry-failed").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(retry_res.status(), StatusCode::OK);
    let retry_json: serde_json::Value =
        serde_json::from_slice(&retry_res.into_body().collect().await.unwrap().to_bytes())
            .unwrap();
    assert_eq!(retry_json["requeued"], 1);

    let rebuild_res = app
        .clone()
        .oneshot(Request::post("/admin/rebuild").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(rebuild_res.status(), StatusCode::OK);
    let st_after = app
        .clone()
        .oneshot(Request::get("/status").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let st_after_json: serde_json::Value =
        serde_json::from_slice(&st_after.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(st_after_json["indexed"], 0);
    assert_eq!(st_after_json["queued"], 0);

    let _ = std::fs::remove_dir_all(dir);
}
