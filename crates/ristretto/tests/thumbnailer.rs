use std::time::Instant;

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
    routing::get,
};
use http_body_util::BodyExt;
use mokkabarista_core::events::JobEvent;
use mokkabarista_ristretto::{
    AppState, build_router, cache::ThumbnailCache, config::Config, stats::StatsStore,
};
use reqwest::Client;
use tower::ServiceExt;

async fn start_mock_imagor() -> String {
    let app = Router::new().route(
        "/{*rest}",
        get(|| async { (StatusCode::OK, b"FAKE_WEBP_BYTES".to_vec()) }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}")
}

fn test_app(imagor_url: String) -> (Router, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("mokka_ristretto_test_{}", uuid::Uuid::new_v4()));
    let config = Config {
        bind_addr: "127.0.0.1:0".to_string(),
        cache_dir: dir.clone(),
        imagor_url,
        imagor_secret: "test-secret".to_string(),
        boiler_url: "http://127.0.0.1:0".to_string(),
        boiler_auth_token: "dev-token".to_string(),
        self_url: "http://ristretto:8081".to_string(),
    };
    let cache = ThumbnailCache::open(&config.cache_dir).unwrap();
    let stats = StatsStore::open(&config.cache_dir).unwrap();
    (
        build_router(AppState {
            config,
            cache,
            stats,
            client: Client::new(),
            started_at: Instant::now(),
        }),
        dir,
    )
}

#[tokio::test]
async fn thumbnail_fetches_from_imagor_caches_and_invalidates_on_event() {
    let imagor_url = start_mock_imagor().await;
    let (app, dir) = test_app(imagor_url);

    // Unsupported extension -> 415
    let res = app
        .clone()
        .oneshot(
            Request::get("/thumbnails/n1?path=/notes.txt")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);

    // First request -> MISS
    let res = app
        .clone()
        .oneshot(
            Request::get("/thumbnails/n1?path=/photo.png&w=128&h=128&etag=e1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers().get("x-cache").unwrap(), "MISS");
    let body = res.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&body[..], b"FAKE_WEBP_BYTES");

    // Second request -> HIT
    let res = app
        .clone()
        .oneshot(
            Request::get("/thumbnails/n1?path=/photo.png&w=128&h=128&etag=e1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers().get("x-cache").unwrap(), "HIT");

    // Invalidate via JobEvent::FileDeleted
    let evt = serde_json::to_vec(&JobEvent::FileDeleted {
        node_id: "n1".to_string(),
        path: "/photo.png".to_string(),
    })
    .unwrap();
    let res = app
        .clone()
        .oneshot(
            Request::post("/events")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(evt))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);

    // After invalidation -> MISS again
    let res = app
        .clone()
        .oneshot(
            Request::get("/thumbnails/n1?path=/photo.png&w=128&h=128&etag=e1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers().get("x-cache").unwrap(), "MISS");

    // PDF thumbnailing is forwarded to imagor
    let res = app
        .clone()
        .oneshot(
            Request::get("/thumbnails/n2?path=/doc.pdf&w=128&h=128&etag=e2")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Status reports persistent hits, misses, cache files and imagor reachability
    let res = app
        .clone()
        .oneshot(Request::get("/status").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let st: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(st["hits"], 1);
    assert_eq!(st["misses"], 3);
    assert_eq!(st["imagor_errors"], 0);
    assert_eq!(st["imagor_reachable"], true);
    assert_eq!(st["cache_files"], 2);

    // Reopening StatsStore preserves counters across restarts
    let reopened = StatsStore::open(&dir).unwrap().snapshot();
    assert_eq!(reopened.hits, 1);
    assert_eq!(reopened.misses, 3);

    let _ = std::fs::remove_dir_all(dir);
}
