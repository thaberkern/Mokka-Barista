use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
    routing::get,
};
use http_body_util::BodyExt;
use mokkabarista_core::events::JobEvent;
use mokkabarista_cupping::{AppState, build_router, config::Config, index::SearchIndex};
use reqwest::Client;
use serde_json::Value;
use tower::ServiceExt;

async fn start_mock_boiler() -> String {
    let app = Router::new().route(
        "/dav/docs/espresso.md",
        get(|| async { (StatusCode::OK, "Dark roast single origin espresso notes") }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}")
}

fn test_app(boiler_url: String) -> (Router, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("mokka_cupping_test_{}", uuid::Uuid::new_v4()));
    let config = Config {
        bind_addr: "127.0.0.1:0".to_string(),
        index_dir: dir.clone(),
        boiler_url,
        boiler_auth_token: "dev-token".to_string(),
        max_index_bytes: 1024 * 1024,
    };
    let index = SearchIndex::open(&config.index_dir).unwrap();
    (
        build_router(AppState {
            config,
            index,
            client: Client::new(),
        }),
        dir,
    )
}

#[tokio::test]
async fn event_indexing_search_and_deletion_work() {
    let boiler_url = start_mock_boiler().await;
    let (app, dir) = test_app(boiler_url);

    // Emit FileUpserted event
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
                .body(Body::from(evt))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);

    // Search by body content ("roast")
    let res = app
        .clone()
        .oneshot(Request::get("/search?q=roast").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["total"], 1);
    assert_eq!(json["hits"][0]["node_id"], "node-42");
    assert_eq!(json["hits"][0]["name"], "espresso.md");

    // Search by partial filename ("espr" -> "espresso.md")
    let res = app
        .clone()
        .oneshot(Request::get("/search?q=espr").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["total"], 1);
    assert_eq!(json["hits"][0]["name"], "espresso.md");

    // Delete via FileDeleted event
    let del = serde_json::to_vec(&JobEvent::FileDeleted {
        node_id: "node-42".to_string(),
        path: "/docs/espresso.md".to_string(),
    })
    .unwrap();
    let res = app
        .clone()
        .oneshot(
            Request::post("/events")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(del))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);

    // Search again -> 0 hits
    let res = app
        .clone()
        .oneshot(Request::get("/search?q=roast").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["total"], 0);

    let _ = std::fs::remove_dir_all(dir);
}
