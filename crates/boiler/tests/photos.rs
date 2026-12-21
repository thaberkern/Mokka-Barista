use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use http_body_util::BodyExt;
use mokkabarista_boiler::{
    AppState, build_router, config::Config, events::EventDispatcher, storage::Storage,
};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

fn auth(user: &str, pw: &str) -> String {
    format!("Basic {}", STANDARD.encode(format!("{user}:{pw}")))
}

async fn get_json(app: &Router, uri: &str, auth_hdr: &str) -> (StatusCode, Value) {
    let res = app
        .clone()
        .oneshot(
            Request::get(uri)
                .header(header::AUTHORIZATION, auth_hdr)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let st = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let v = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (st, v)
}

/// Minimal valid 1x1 PNG bytes for dimension caching test.
fn minimal_png() -> Vec<u8> {
    vec![
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, // PNG signature
        0x00, 0x00, 0x00, 0x0D, // IHDR length
        0x49, 0x48, 0x44, 0x52, // "IHDR"
        0x00, 0x00, 0x00, 0x04, // width = 4
        0x00, 0x00, 0x00, 0x03, // height = 3
        0x08, 0x02, 0x00, 0x00, 0x00, // 8-bit RGB
        0x00, 0x00, 0x00, 0x00, // CRC placeholder (imagesize only checks header)
    ]
}

#[tokio::test]
async fn photo_stream_pagination_recursive_jump_month_timeline_and_auth_work() {
    let dir = std::env::temp_dir().join(format!("mokkabarista-photos-test-{}", Uuid::new_v4()));
    let config = Config {
        bind_addr: "127.0.0.1:0".to_string(),
        data_dir: dir.clone(),
        auth_user: "admin".to_string(),
        auth_pass: "secret".to_string(),
        auth_token: "tok123".to_string(),
        tus_max_size: 16 * 1024 * 1024,
        cupping_url: None,
        ristretto_url: None,
        collabora_url: None,
        wopi_secret: "test-wopi-secret".to_string(),
        wopi_src_url: "http://boiler:8080".to_string(),
        trust_proxy_headers: false,
    };
    let storage = Storage::open(&config.data_dir).unwrap();
    storage
        .ensure_seed_admin(&config.auth_user, &config.auth_pass)
        .unwrap();
    let app = build_router(AppState {
        config,
        storage: storage.clone(),
        events: EventDispatcher::new(None, None),
    });

    let admin = auth("admin", "secret");
    // Create alice & bob
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/users")
                .header(header::AUTHORIZATION, &admin)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({"username":"alice","password":"pw1","role":"user"}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let alice_u: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let alice_id = alice_u["id"].as_str().unwrap().to_string();
    let alice = auth("alice", "pw1");

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/users")
                .header(header::AUTHORIZATION, &admin)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({"username":"bob","password":"pw2","role":"user"}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let _bob_u: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let bob = auth("bob", "pw2");

    // Folder with `_` and `%` in name (verifies below() instead of LIKE)
    storage.create_dir_owned("/Photos_100%", &alice_id).unwrap();
    storage.create_dir_owned("/Photos_100%/Sub", &alice_id).unwrap();
    storage.create_dir_owned("/PhotosX1000", &alice_id).unwrap();

    // Upload images in different months + a video + a text file
    let png = minimal_png();
    // 2026-07-14
    let ts_jul = 1_784_030_400i64;
    // 2026-06-10
    let ts_jun = 1_781_092_800i64;
    // 2026-05-05
    let ts_may = 1_777_982_400i64;

    storage.put_file_owned("/Photos_100%/a_jul.png", &png, Some("image/png"), Some(ts_jul), &alice_id).unwrap();
    storage.put_file_owned("/Photos_100%/b_jun.mp4", b"video", Some("video/mp4"), Some(ts_jun), &alice_id).unwrap();
    storage.put_file_owned("/Photos_100%/notes.txt", b"hello", Some("text/plain"), Some(ts_jul), &alice_id).unwrap();
    storage.put_file_owned("/Photos_100%/Sub/c_may.png", &png, Some("image/png"), Some(ts_may), &alice_id).unwrap();
    storage.put_file_owned("/PhotosX1000/other.png", &png, Some("image/png"), Some(ts_jul), &alice_id).unwrap();
    // Trashed photo must never appear
    storage.put_file_owned("/Photos_100%/trashed.png", &png, Some("image/png"), Some(ts_jul), &alice_id).unwrap();
    storage.trash_node("/Photos_100%/trashed.png", &alice_id).unwrap();

    // Non-recursive: 2 media items (a_jul.png with cached 4x3 dims, b_jun.mp4), 1 other file, 1 subfolder
    let (st, page) = get_json(&app, "/api/photos?path=%2FPhotos_100%25&recursive=0", &alice).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(page["total_media"], 2);
    assert_eq!(page["other_files_count"], 1);
    assert_eq!(page["subfolders"].as_array().unwrap().len(), 1);
    let items = page["items"].as_array().unwrap();
    assert_eq!(items[0]["name"], "a_jul.png");
    assert_eq!(items[0]["width"], 4);
    assert_eq!(items[0]["height"], 3);
    assert_eq!(items[1]["name"], "b_jun.mp4");
    assert_eq!(items[1]["kind"], "video");

    // Recursive: 3 media items (includes Sub/c_may.png, excludes PhotosX1000/other.png & trashed.png)
    let (st, rec) = get_json(&app, "/api/photos?path=%2FPhotos_100%25&recursive=1&limit=2", &alice).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(rec["total_media"], 3);
    assert_eq!(rec["items"].as_array().unwrap().len(), 2);
    let cursor = rec["next_cursor"].as_str().unwrap();

    // Keyset pagination page 2
    let (st, rec2) = get_json(
        &app,
        &format!("/api/photos?path=%2FPhotos_100%25&recursive=1&limit=2&cursor={}", cursor.replace(':', "%3A")),
        &alice,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(rec2["items"].as_array().unwrap().len(), 1);
    assert_eq!(rec2["items"][0]["name"], "c_may.png");
    assert!(rec2["next_cursor"].is_null());

    // jump_month=2026-06 skips July and starts at June
    let (st, jumped) = get_json(&app, "/api/photos?path=%2FPhotos_100%25&recursive=1&jump_month=2026-06", &alice).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(jumped["items"][0]["name"], "b_jun.mp4");

    // Timeline buckets
    let (st, tl) = get_json(&app, "/api/photos/timeline?path=%2FPhotos_100%25&recursive=1", &alice).await;
    assert_eq!(st, StatusCode::OK);
    let buckets = tl.as_array().unwrap();
    assert_eq!(buckets.len(), 3);
    assert_eq!(buckets[0]["year"], 2026);
    assert_eq!(buckets[0]["month"], 7);
    assert_eq!(buckets[0]["count"], 1);

    // Unauthorized user bob gets 403 on alice's folder
    let (st, _) = get_json(&app, "/api/photos?path=%2FPhotos_100%25", &bob).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = get_json(&app, "/api/photos/timeline?path=%2FPhotos_100%25", &bob).await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    let _ = std::fs::remove_dir_all(dir);
}
