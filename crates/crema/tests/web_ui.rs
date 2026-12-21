use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
    routing::{any, get, patch, post},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use http_body_util::BodyExt;
use mokkabarista_crema::{AppState, build_router, config::Config};
use reqwest::Client;
use serde_json::json;
use tower::ServiceExt;

async fn start_mock_backends() -> (String, String, String) {
    let boiler = Router::new()
        .route(
            "/api/me",
            get(|| async {
                axum::Json(json!({
                    "user_id": "admin",
                    "username": "admin",
                    "role": "admin",
                    "lang": "de",
                    "apps": [
                        {"id": "drive", "kind": "builtin", "name": "Files", "url": "/", "icon": "folder", "sort_order": 0, "always_enabled": true},
                        {"id": "ext-1", "kind": "external", "name": "Wiki", "url": "https://wiki.example.org", "icon": "notes", "sort_order": 10, "always_enabled": false},
                        {"id": "ext-bad", "kind": "external", "name": "Evil", "url": "javascript:alert(1)", "icon": "globe", "sort_order": 20, "always_enabled": false}
                    ]
                }))
            }),
        )
        .route(
            "/api/me/profile",
            patch(|| async { StatusCode::NO_CONTENT }),
        )
        .route(
            "/api/me/password",
            // boiler antwortet bei falschem aktuellem Passwort mit 412
            post(|axum::Json(body): axum::Json<serde_json::Value>| async move {
                if body["current_password"] == "admin" {
                    StatusCode::NO_CONTENT
                } else {
                    StatusCode::PRECONDITION_FAILED
                }
            }),
        )
        .route(
            "/api/me/avatar",
            post(|| async { StatusCode::NO_CONTENT }).delete(|| async { StatusCode::NO_CONTENT }),
        )
        .route(
            "/api/access/filter",
            post(|| async { axum::Json(json!({"allowed": ["n-latte"]})) }),
        )
        .route(
            "/api/access/{id}",
            get(|| async { StatusCode::OK }),
        )
        .route(
            "/api/admin/overview",
            get(|| async {
                axum::Json(json!({
                    "users": [
                        {"id": "admin", "username": "admin", "display_name": "Ada Admin", "email": "ada@example.test",
                         "role": "admin", "active": true, "lang": "de", "created_at": 1,
                         "last_seen_at": 0, "storage_bytes": 2048, "has_avatar": false},
                        {"id": "u-bob", "username": "bob", "display_name": "Bob <Barista>", "email": "bob@example.test",
                         "role": "user", "active": false, "lang": "en", "created_at": 2,
                         "last_seen_at": 5, "storage_bytes": 3145728, "has_avatar": true}
                    ],
                    "groups": [{"id": "g-1", "name": "Roasters", "members": ["u-bob"], "disabled_apps": [], "created_at": 3}],
                    "apps": [
                        {"id": "drive", "kind": "builtin", "name": "Files", "url": "/", "icon": "folder", "sort_order": 0, "always_enabled": true},
                        {"id": "ext-1", "kind": "external", "name": "Wiki", "url": "https://wiki.example.org", "icon": "notes", "sort_order": 10, "always_enabled": false}
                    ],
                    "spaces": [{"id": "s-1", "name": "Lab", "root_id": "n-lab", "root_path": "/spaces/s-1",
                                "color": "red;background:url(x)", "owner_id": "admin", "created_at": 4,
                                "owner_name": "Ada Admin", "storage_bytes": 10,
                                "members": [{"target_kind": "group", "target_id": "g-1", "name": "Roasters", "permission": "write"}]}]
                }))
            }),
        )
        .route(
            "/api/admin/health",
            get(|| async {
                axum::Json(json!({
                    "status": "degraded",
                    "checked_at": 1700000000,
                    "version": "0.29.0",
                    "services": [
                        {"name": "boiler", "status": "ok", "latency_ms": 0, "version": "0.29.0", "uptime_secs": 3600, "detail": null},
                        {"name": "cupping", "status": "degraded", "latency_ms": 4, "version": "0.29.0", "uptime_secs": 3600, "detail": "1 failed job(s)"}
                    ],
                    "indexing": {
                        "indexed": 15,
                        "queued": 2,
                        "queued_due": 1,
                        "queued_backoff": 1,
                        "failed": 1,
                        "workers": 1,
                        "extractors": {"text": true, "ocr": true, "pdf": true, "office": true},
                        "ocr_languages": "deu+eng",
                        "db_size_bytes": 4096,
                        "recent_failures": [{"node_id": "n-1", "path": "/bad.pdf", "error": "ocr failed", "attempts": 3, "updated_at": 1700000000}]
                    },
                    "uploads": {"active_tus": 1, "active_tus_bytes": 1024, "stale_tus": 2, "stale_tus_bytes": 4096, "stale_threshold_hours": 24},
                    "storage": {"disk_total_bytes": 1000000, "disk_used_bytes": 500000, "disk_free_bytes": 500000, "disk_used_percent": 50.0, "db_size_bytes": 8192, "total_files": 20, "total_dirs": 5, "trash_files": 1, "trash_bytes": 512, "active_shares": 3},
                    "thumbnails": {"cache_files": 7, "cache_bytes": 14000, "hits": 50, "misses": 5, "imagor_errors": 0, "last_error_at": null, "last_error": null, "imagor_reachable": true},
                    "events": {"cupping_failures": 0, "cupping_last_error_at": null, "cupping_last_error": null, "ristretto_failures": 0, "ristretto_last_error_at": null, "ristretto_last_error": null},
                    "warnings": ["default_auth_pass"]
                }))
            }),
        )
        .route("/api/admin/health/retry-index", post(|| async { axum::Json(json!({"requeued": 1})) }))
        .route("/api/admin/health/cleanup-uploads", post(|| async { axum::Json(json!({"removed": 2, "freed_bytes": 4096})) }))
        .route("/api/admin/health/rebuild-index", post(|| async { axum::Json(json!({"started": true})) }))
        .route("/api/admin/health/rebuild-visual", post(|| async { axum::Json(json!({"started": true})) }))
        .route(
            "/api/admin/users",
            post(|axum::Json(body): axum::Json<serde_json::Value>| async move {
                if body["username"] == "admin" {
                    (StatusCode::CONFLICT, "admin".to_string())
                } else {
                    (StatusCode::CREATED, "{}".to_string())
                }
            }),
        )
        .route(
            "/api/admin/users/{id}",
            patch(|axum::extract::Path(id): axum::extract::Path<String>| async move {
                if id == "admin" {
                    (StatusCode::CONFLICT, "cannot_lock_out_self")
                } else {
                    (StatusCode::OK, "{}")
                }
            })
            .delete(|axum::extract::Path(id): axum::extract::Path<String>| async move {
                if id == "admin" { (StatusCode::CONFLICT, "last_admin") } else { (StatusCode::NO_CONTENT, "") }
            }),
        )
        .route(
            "/api/admin/groups/{id}",
            patch(|| async { (StatusCode::CONFLICT, "Roasters") }),
        )
        .route(
            "/api/shares/{id}",
            get(|| async { axum::Json(json!([])) }),
        )
        .route(
            "/api/shares",
            get(|| async { axum::Json(json!([])) }),
        )
        .route(
            "/api/favorites",
            get(|| async { axum::Json(json!([])) }),
        )
        .route(
            "/api/favorites/{id}",
            post(|| async { StatusCode::NO_CONTENT }).delete(|| async { StatusCode::NO_CONTENT }),
        )
        .route(
            "/api/spaces",
            get(|| async {
                axum::Json(json!([{
                    "id": "sp-1",
                    "name": "Design",
                    "root_id": "n-sp-1",
                    "root_path": "/spaces/sp-1",
                    "color": "#D9480F",
                    "owner_id": "admin",
                    "created_at": 100
                }]))
            })
            .post(|| async {
                (
                    StatusCode::CREATED,
                    axum::Json(json!({
                        "id": "sp-2",
                        "name": "NewSpace",
                        "root_id": "n-sp-2",
                        "root_path": "/spaces/sp-2",
                        "color": "#3B5BDB",
                        "owner_id": "admin",
                        "created_at": 101
                    })),
                )
            }),
        )
        .route(
            "/api/wopi/session/{id}",
            post(|axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>| async move {
                // Echo the page origin so the test can check crema sends it.
                let origin = q.get("origin").cloned().unwrap_or_default();
                axum::Json(json!({
                    "action_url": format!("http://collabora:9980/browser/dist/cool.html?origin_seen={origin}"),
                    "access_token": "wopi-tok-123",
                    "access_token_ttl": 3600000
                }))
            }),
        )
        .route(
            "/dav/{*path}",
            axum::routing::put(|| async {
                (StatusCode::CREATED, [("oc-fileid", "new-office-1")], "")
            })
            .get(|| async { ([(header::CONTENT_TYPE, "text/html")], "<script>alert(1)</script>") }),
        )
        .route(
            "/tus",
            post(|headers: axum::http::HeaderMap| async move {
                // Only the user's own credentials may reach boiler.
                let basic = headers.get(header::AUTHORIZATION).map(|v| v.to_str().unwrap().starts_with("Basic ")).unwrap_or(false);
                if !basic || headers.get("upload-metadata").is_none() {
                    return (StatusCode::FORBIDDEN, axum::http::HeaderMap::new());
                }
                let mut h = axum::http::HeaderMap::new();
                h.insert(header::LOCATION, "http://boiler:8080/tus/up-1".parse().unwrap());
                h.insert("tus-resumable", "1.0.0".parse().unwrap());
                (StatusCode::CREATED, h)
            }),
        )
        .route(
            "/tus/{id}",
            any(|headers: axum::http::HeaderMap, body: axum::body::Bytes| async move {
                let offset: usize = headers.get("upload-offset").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).unwrap_or(0);
                (StatusCode::NO_CONTENT, [("upload-offset", (offset + body.len()).to_string())])
            }),
        )
        .route(
            "/api/trash",
            get(|| async {
                axum::Json(json!([{ "id": "t-1", "node_id": "n-old", "name": "old <notes>.txt", "original_path": "/docs/old <notes>.txt",
                    "kind": "file", "size": 2048, "deleted_by": "admin", "deleted_at": 1 }]))
            })
            .post(|axum::Json(body): axum::Json<serde_json::Value>| async move {
                axum::Json(json!({ "items": [{ "id": "t-2", "name": body["paths"][0].as_str().unwrap().trim_start_matches('/') }], "failed": [] }))
            })
            .delete(|| async { axum::Json(json!({ "purged": 1 })) }),
        )
        .route("/api/trash/{id}/restore", post(|| async { axum::Json(json!({})) }))
        .route("/api/trash/{id}", axum::routing::delete(|| async { StatusCode::INTERNAL_SERVER_ERROR }))
        .route("/api/me/usage", get(|| async { axum::Json(json!({ "bytes": 4096, "files": 3 })) }))
        .route(
            "/api/image-meta",
            get(|axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>| async move {
                // The path arrives decoded and normalized.
                let lat = if q.get("path").map(String::as_str) == Some("/Fotos/Strand Bild.jpg") { 54.1 } else { 0.0 };
                axum::Json(json!({ "width": 4032, "height": 3024, "gps": { "latitude": lat, "longitude": 7.9, "altitude": null } }))
            }),
        )
        .route(
            "/api/zip",
            post(|| async { ([(header::CONTENT_TYPE, "application/zip"), (header::CONTENT_DISPOSITION, "attachment; filename=\"docs.zip\"")], "PK\x03\x04") }),
        )
        .route(
            "/dav/",
            any(|| async {
                (
                    StatusCode::MULTI_STATUS,
                    r#"<?xml version="1.0" encoding="utf-8"?>
<D:multistatus xmlns:D="DAV:" xmlns:oc="http://owncloud.org/ns">
  <D:response>
    <D:href>/dav/</D:href>
    <D:propstat><D:prop>
      <D:resourcetype><D:collection/></D:resourcetype>
      <oc:id>root</oc:id>
    </D:prop></D:propstat>
  </D:response>
  <D:response>
    <D:href>/dav/latte.png</D:href>
    <D:propstat><D:prop>
      <D:resourcetype/>
      <D:getcontentlength>128</D:getcontentlength>
      <D:getcontenttype>image/png</D:getcontenttype>
      <D:getetag>"e1"</D:getetag>
      <oc:id>n-latte</oc:id>
    </D:prop></D:propstat>
  </D:response>
  <D:response>
    <D:href>/dav/spec.odt</D:href>
    <D:propstat><D:prop>
      <D:resourcetype/>
      <D:getcontentlength>64</D:getcontentlength>
      <D:getcontenttype>application/vnd.oasis.opendocument.text</D:getcontenttype>
      <D:getetag>"e2"</D:getetag>
      <oc:id>n-odt</oc:id>
    </D:prop></D:propstat>
  </D:response>
</D:multistatus>"#,
                )
            }),
        );
    let b_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let b_addr = b_listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(b_listener, boiler).await.unwrap() });

    let ristretto = Router::new().route(
        "/thumbnails/{id}",
        get(|| async { (StatusCode::OK, b"WEBP_THUMB".to_vec()) }),
    );
    let r_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let r_addr = r_listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(r_listener, ristretto).await.unwrap() });

    let cupping = Router::new().route(
        "/search",
        get(|| async {
            axum::Json(json!({
                "query": "latte",
                "total": 1,
                "hits": [{
                    "node_id": "n-latte",
                    "path": "/latte.png",
                    "name": "latte.png",
                    "content_type": "image/png",
                    "size": 128,
                    "score": 1.5
                }]
            }))
        }),
    );
    let c_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let c_addr = c_listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(c_listener, cupping).await.unwrap() });

    (
        format!("http://{b_addr}"),
        format!("http://{r_addr}"),
        format!("http://{c_addr}"),
    )
}

#[tokio::test]
async fn crema_login_browser_shares_admin_and_collabora_work() {
    let (boiler_url, ristretto_url, cupping_url) = start_mock_backends().await;
    let app = build_router(AppState {
        config: Config {
            bind_addr: "127.0.0.1:0".to_string(),
            boiler_url,
            ristretto_url,
            cupping_url,
            docs_url: Some("https://docs.example.test/".to_string()),
            trust_proxy_headers: false,
            boiler_auth_token: "dev-token".to_string(),
            public_boiler_url: "http://files.example.test:8080".to_string(),
        },
        client: Client::new(),
    });

    // Unauthenticated / redirects to /login
    let res = app
        .clone()
        .oneshot(Request::get("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER);

    let cookie = format!("mokka_auth={}", STANDARD.encode("admin:admin"));

    // Authenticated root browser
    let res = app
        .clone()
        .oneshot(
            Request::get("/")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let html = String::from_utf8(
        res.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
    .unwrap();
    assert!(html.contains("latte.png"));
    assert!(html.contains("/api/thumbnails/n-latte"));
    assert!(html.contains("/edit/n-odt"));
    assert!(html.contains("/shares/n-latte"));
    assert!(html.contains("/admin"));
    assert!(html.contains("Design"));
    assert!(html.contains("#D9480F"));
    assert!(html.contains("multiple"));
    assert!(html.contains("drop-zone"));

    // Search view
    let res = app
        .clone()
        .oneshot(
            Request::get("/?q=latte")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let html = String::from_utf8(
        res.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
    .unwrap();
    assert!(html.contains("Suchergebnisse"));

    // Admin page
    let res = app
        .clone()
        .oneshot(
            Request::get("/admin")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let html = String::from_utf8(
        res.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
    .unwrap();
    assert!(html.contains("Verwaltung"));
    assert!(html.contains("Neuer Benutzer"));
    // App switcher & PWA head tags
    assert!(html.contains("id=\"app-switcher-btn\""));
    assert!(html.contains("id=\"app-switcher-menu\""));
    assert!(html.contains("Dateien"));
    assert!(html.contains("href=\"https://wiki.example.org\" target=\"_blank\" rel=\"noopener noreferrer\""));
    assert!(!html.contains("javascript:alert(1)"));
    assert!(html.contains("href=\"/apps/drive/manifest.webmanifest\""));
    assert!(html.contains("href=\"https://docs.example.test/\" target=\"_blank\" rel=\"noopener noreferrer\""));
    assert!(html.contains("href=\"/apps/drive/apple-touch-icon.png\""));
    assert!(html.contains("name=\"apple-mobile-web-app-title\" content=\"Dateien\""));

    // Admin Apps & Groups tabs
    let res = app
        .clone()
        .oneshot(
            Request::get("/admin?tab=apps")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let apps_html = String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(apps_html.contains("Eingebaute Apps"));
    assert!(apps_html.contains("Externe App-Links"));
    assert!(apps_html.contains("https://wiki.example.org"));

    let res = app
        .clone()
        .oneshot(
            Request::get("/admin?tab=groups")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let grp_html = String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(grp_html.contains("/admin/groups/g-1/apps/ext-1"));
    assert!(grp_html.contains("Immer aktiv"));

    // PWA endpoints
    let res = app
        .clone()
        .oneshot(Request::get("/apps/drive/manifest.webmanifest").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let ct = res.headers().get(header::CONTENT_TYPE).unwrap().to_str().unwrap().to_string();
    assert!(ct.contains("application/manifest+json"));
    let manifest: serde_json::Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(manifest["id"], "/apps/drive");
    assert_eq!(manifest["start_url"], "/");
    assert_eq!(manifest["scope"], "/");

    let res = app
        .clone()
        .oneshot(Request::get("/apps/drive/apple-touch-icon.png").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(Request::get("/apps/unknown/manifest.webmanifest").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);

    // Login ?next= redirect (safe internal path vs rejected external)
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/login")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from("username=admin&password=admin&next=%2Fadmin"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER);
    assert_eq!(res.headers().get(header::LOCATION).unwrap(), "/admin");

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/login")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from("username=admin&password=admin&next=%2F%2Fevil.example"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER);
    assert_eq!(res.headers().get(header::LOCATION).unwrap(), "/");

    // Collabora edit page renders iframe + form POST with access_token
    let res = app
        .clone()
        .oneshot(
            Request::get("/edit/n-odt?path=/Team/spec.odt")
                .header(header::COOKIE, &cookie)
                .header(header::HOST, "files.example.test:3001")
                .header("x-forwarded-proto", "https")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let html = String::from_utf8(
        res.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
    .unwrap();
    assert!(html.contains("collabora-frame"));
    assert!(html.contains("wopi-tok-123"));
    // Full screen: no app sidebar, Collabora's close button returns to the folder.
    assert!(!html.contains("class=\"side\""));
    assert!(html.contains("origin_seen=https://files.example.test:3001"));
    assert!(html.contains("'UI_Close'"));
    assert!(html.contains("var backHref = \"/browse/Team\""), "{html}");

    // Thumbnail proxy
    let res = app
        .clone()
        .oneshot(
            Request::get("/api/thumbnails/n-latte?path=/latte.png&etag=e1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&body[..], b"WEBP_THUMB");

    // Login page with unknown lang falls back to English
    let res = app
        .clone()
        .oneshot(Request::get("/login?lang=fr").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let html = String::from_utf8(
        res.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
    .unwrap();
    assert!(html.contains("Sign in"));

    // Login page with ?lang=de renders German
    let res = app
        .clone()
        .oneshot(Request::get("/login?lang=de").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let html = String::from_utf8(
        res.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
    .unwrap();
    assert!(html.contains("Anmeldung"));

    // Favicon & logo SVG
    let res = app
        .clone()
        .oneshot(Request::get("/favicon.svg").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let svg = String::from_utf8(
        res.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
    .unwrap();
    assert!(svg.contains("<svg"));
    assert!(!html.contains("toggleMode"));

    // Move / Copy action
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/actions/transfer")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from("src=%2Flattee.png&dst=%2Fcopy.png&back=%2F&mode=copy"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER);

    // File preview page renders image + details sidebar
    let res = app
        .clone()
        .oneshot(
            Request::get("/preview/n-latte?path=/latte.png")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let html = String::from_utf8(
        res.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
    .unwrap();
    assert!(html.contains("/api/download?path=%2Flatte.png"));
    assert!(html.contains("details-panel"));

    // Create new empty file via /actions/mkfile (with auto-extension .txt)
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/actions/mkfile")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from("parent=%2F&name=todo&ext=txt"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER);

    // Profile & Settings pages
    let res = app
        .clone()
        .oneshot(
            Request::get("/profile")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let html = String::from_utf8(
        res.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
    .unwrap();
    assert!(html.contains("/profile/name"));
    assert!(html.contains("/profile/password"));
    assert!(html.contains("/profile/avatar"));

    let res = app
        .clone()
        .oneshot(
            Request::get("/settings")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let html = String::from_utf8(
        res.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
    .unwrap();
    assert!(html.contains("applyThemePref"));
    assert!(html.contains("/actions/lang"));

    // Markdown editor renders Syntax + WYSIWYG mode toggle
    let res = app
        .clone()
        .oneshot(
            Request::get("/text-edit/n-md?path=/notes.md")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let html = String::from_utf8(
        res.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
    .unwrap();
    assert!(html.contains("setMdMode('syntax')"));
    assert!(html.contains("setMdMode('wysiwyg')"));

    // Save text action
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/actions/save-text")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from("node_id=n-md&path=%2Fnotes.md&content=%23+Hi"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER);

    // Favorites, Shared & Rename
    let res = app
        .clone()
        .oneshot(
            Request::get("/favorites")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(
            Request::get("/shared")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/actions/rename")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from("src_path=%2Flattee.png&new_name=renamed.png&back=%2F"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER);

    // Bulk action (copy multiple files to a Space)
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/actions/bulk")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(
                    "action=copy&paths=%2Flattee.png%0A%2Fspec.odt&ids=n-latte%0An-odt&dst_dir=%2Fspaces%2Fsp-1&back=%2F",
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER);
}

#[tokio::test]
async fn tasks_app_renders_sidebar_enforces_app_guard_and_pwa_manifest() {
    let boiler = Router::new()
        .route(
            "/api/me",
            get(|headers: axum::http::HeaderMap| async move {
                let auth = headers
                    .get(header::AUTHORIZATION)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                if auth.contains("bm90YXNrczp") {
                    // user "notasks" without tasks app enabled
                    axum::Json(json!({
                        "user_id": "u-no",
                        "username": "notasks",
                        "role": "user",
                        "lang": "de",
                        "apps": [
                            {"id": "drive", "kind": "builtin", "name": "Files", "url": "/", "icon": "folder", "sort_order": 0, "always_enabled": true}
                        ]
                    }))
                } else {
                    axum::Json(json!({
                        "user_id": "u-1",
                        "username": "alice",
                        "role": "user",
                        "lang": "de",
                        "apps": [
                            {"id": "drive", "kind": "builtin", "name": "Files", "url": "/", "icon": "folder", "sort_order": 0, "always_enabled": true},
                            {"id": "tasks", "kind": "builtin", "name": "Tasks", "url": "/tasks", "icon": "tasks", "sort_order": 10, "always_enabled": false}
                        ]
                    }))
                }
            }),
        )
        .route(
            "/api/tasks/lists",
            get(|| async {
                axum::Json(json!({
                    "lists": [
                        {"id": "l-1", "owner_id": "u-1", "name": "Einkäufe", "color": "#3EE6B0", "sort_order": 0, "created_at": 1, "updated_at": 1, "access": "owner", "open_count": 1}
                    ],
                    "counts": {"today": 1, "upcoming": 1, "overdue": 0, "assigned": 1, "all": 1, "completed": 0}
                }))
            }),
        )
        .route("/api/tasks/tags", get(|| async { axum::Json(json!(["Kaffee"])) }))
        .route(
            "/api/tasks",
            get(|| async {
                axum::Json(json!([{
                    "id": "t-1",
                    "list_id": "l-1",
                    "title": "Bohnen kaufen",
                    "description": "https://roaster.example",
                    "priority": "high",
                    "due_date": "2026-12-21",
                    "completed": false,
                    "completed_at": null,
                    "assignee_id": "u-1",
                    "assignee_name": "Alice",
                    "tags": ["Kaffee"],
                    "attachments": [
                        {"node_id": "n-secret", "accessible": false, "name": null, "path": null, "kind": null}
                    ],
                    "created_by": "u-1",
                    "created_at": 1,
                    "updated_at": 1
                }]))
            }),
        );

    let b_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let b_addr = b_listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(b_listener, boiler).await.unwrap() });
    let app = build_router(AppState {
        config: Config {
            bind_addr: "127.0.0.1:0".to_string(),
            boiler_url: format!("http://{b_addr}"),
            public_boiler_url: format!("http://{b_addr}"),
            boiler_auth_token: String::new(),
            ristretto_url: "http://127.0.0.1:9".to_string(),
            cupping_url: "http://127.0.0.1:9".to_string(),
            docs_url: None,
            trust_proxy_headers: false,
        },
        client: reqwest::Client::new(),
    });

    // Authorized user sees Tasks sidebar, smart views, list, task, neutral inaccessible attachment notice, and tasks PWA tags
    let alice_cookie = format!("mokka_auth={}", base64::Engine::encode(&base64::engine::general_purpose::STANDARD, "alice:pw"));
    let res = app
        .clone()
        .oneshot(Request::get("/tasks").header(header::COOKIE, &alice_cookie).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let html = String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(html.contains("Heute"));
    assert!(html.contains("Demnächst"));
    assert!(html.contains("Überfällig"));
    assert!(html.contains("Einkäufe"));
    assert!(html.contains("Bohnen kaufen"));
    assert!(html.contains("Kein Zugriff auf Datei"));
    assert!(html.contains("href=\"/apps/tasks/manifest.webmanifest\""));
    assert!(html.contains("name=\"apple-mobile-web-app-title\" content=\"Aufgaben\""));

    // User without `tasks` app enabled gets 403 Forbidden
    let no_tasks_cookie = format!("mokka_auth={}", base64::Engine::encode(&base64::engine::general_purpose::STANDARD, "notasks:pw"));
    let res = app
        .clone()
        .oneshot(Request::get("/tasks").header(header::COOKIE, &no_tasks_cookie).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // PWA manifest for tasks
    let res = app
        .clone()
        .oneshot(Request::get("/apps/tasks/manifest.webmanifest").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let manifest: serde_json::Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(manifest["id"], "/apps/tasks");
    assert_eq!(manifest["start_url"], "/tasks");
    assert_eq!(manifest["scope"], "/");
}

#[tokio::test]
async fn mcp_settings_and_admin_audit_render_correctly() {
    let boiler = Router::new()
        .route(
            "/api/me",
            get(|headers: axum::http::HeaderMap| async move {
                let auth = headers
                    .get(header::AUTHORIZATION)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                let mcp_on = !auth.contains("bm9tY3A6");
                axum::Json(json!({
                    "user_id": "admin",
                    "username": "admin",
                    "role": "admin",
                    "lang": "de",
                    "mcp_enabled": mcp_on,
                    "apps": [
                        {"id": "drive", "kind": "builtin", "name": "Files", "url": "/", "icon": "folder", "sort_order": 0, "always_enabled": true}
                    ]
                }))
            }),
        )
        .route("/api/spaces", get(|| async { axum::Json(json!([])) }))
        .route(
            "/api/tokens",
            get(|| async {
                axum::Json(json!({
                    "tokens": [
                        {"id": "t-1", "user_id": "admin", "name": "OpenCode", "prefix": "mb_pat_12345", "scopes": ["drive:read"], "expires_at": null, "last_used_at": null, "created_at": 1}
                    ],
                    "available_scopes": ["drive:read", "drive:write", "tasks:read", "tasks:write"]
                }))
            })
            .post(|| async {
                (
                    StatusCode::CREATED,
                    axum::Json(json!({
                        "token": {"id": "t-2", "user_id": "admin", "name": "NewAgent", "prefix": "mb_pat_abcde", "scopes": ["drive:read"], "expires_at": null, "last_used_at": null, "created_at": 2},
                        "secret": "mb_pat_abcdef1234567890"
                    })),
                )
            }),
        )
        .route(
            "/api/mcp/audit",
            get(|| async {
                axum::Json(json!([
                    {"id": 1, "created_at": 100, "user_id": "admin", "username": "admin", "token_name": "OpenCode", "tool_name": "drive_list", "target": "/", "ok": true, "error_summary": null, "duration_ms": 5}
                ]))
            }),
        )
        .route(
            "/api/admin/overview",
            get(|| async {
                axum::Json(json!({
                    "users": [],
                    "groups": [{"id": "g-1", "name": "Devs", "members": [], "disabled_apps": [], "created_at": 1}],
                    "spaces": [],
                    "apps": []
                }))
            }),
        )
        .route(
            "/api/admin/mcp/audit",
            get(|| async {
                axum::Json(json!([
                    {"id": 1, "created_at": 100, "user_id": "admin", "username": "admin", "token_name": "OpenCode", "tool_name": "drive_search", "target": "invoice", "ok": true, "error_summary": null, "duration_ms": 12}
                ]))
            }),
        );

    let b_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let b_addr = b_listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(b_listener, boiler).await.unwrap() });
    let app = build_router(AppState {
        config: Config {
            bind_addr: "127.0.0.1:0".to_string(),
            boiler_url: format!("http://{b_addr}"),
            public_boiler_url: "https://files.example.org".to_string(),
            boiler_auth_token: String::new(),
            ristretto_url: "http://127.0.0.1:9".to_string(),
            cupping_url: "http://127.0.0.1:9".to_string(),
            docs_url: None,
            trust_proxy_headers: false,
        },
        client: reqwest::Client::new(),
    });

    // Settings with MCP enabled
    let ok_cookie = format!("mokka_auth={}", base64::Engine::encode(&base64::engine::general_purpose::STANDARD, "admin:pw"));
    let res = app
        .clone()
        .oneshot(Request::get("/settings").header(header::COOKIE, &ok_cookie).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let html = String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(html.contains("MCP &amp; API-Tokens") || html.contains("MCP & API-Tokens"));
    assert!(html.contains("https://files.example.org/mcp"));
    assert!(html.contains("drive_list"));

    // Creating a token shows the one-time secret and MCP JSON snippet
    let res = app
        .clone()
        .oneshot(
            Request::post("/settings/tokens")
                .header(header::COOKIE, &ok_cookie)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from("name=NewAgent&expires_in_days=90&scope=drive%3Aread"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let created_html = String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(created_html.contains("mb_pat_abcdef1234567890"));
    assert!(created_html.contains("mcpServers"));

    // Settings with MCP disabled hides the section
    let nomcp_cookie = format!("mokka_auth={}", base64::Engine::encode(&base64::engine::general_purpose::STANDARD, "nomcp:pw"));
    let res = app
        .clone()
        .oneshot(Request::get("/settings").header(header::COOKIE, &nomcp_cookie).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let nomcp_html = String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(!nomcp_html.contains("MCP Endpoint"));

    // Admin Groups tab has MCP toggle & Admin MCP-Audit tab shows global audit log
    let res = app
        .clone()
        .oneshot(Request::get("/admin?tab=groups").header(header::COOKIE, &ok_cookie).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let grp_html = String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(grp_html.contains("/admin/groups/g-1/apps/mcp"));

    let res = app
        .clone()
        .oneshot(Request::get("/admin?tab=mcp").header(header::COOKIE, &ok_cookie).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let audit_html = String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(audit_html.contains("drive_search"));
    assert!(audit_html.contains("invoice"));
}

#[tokio::test]
async fn notes_app_renders_three_column_layout_enforces_guard_and_pwa_manifest() {
    let boiler = Router::new()
        .route(
            "/api/me",
            get(|headers: axum::http::HeaderMap| async move {
                let auth = headers
                    .get(header::AUTHORIZATION)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                if auth.contains("bm9ub3Rlczp") {
                    axum::Json(json!({
                        "user_id": "u-no",
                        "username": "nonotes",
                        "role": "user",
                        "lang": "de",
                        "apps": [
                            {"id": "drive", "kind": "builtin", "name": "Files", "url": "/", "icon": "folder", "sort_order": 0, "always_enabled": true}
                        ]
                    }))
                } else {
                    axum::Json(json!({
                        "user_id": "u-1",
                        "username": "alice",
                        "role": "user",
                        "lang": "de",
                        "apps": [
                            {"id": "drive", "kind": "builtin", "name": "Files", "url": "/", "icon": "folder", "sort_order": 0, "always_enabled": true},
                            {"id": "notes", "kind": "builtin", "name": "Notes", "url": "/notes", "icon": "notes", "sort_order": 20, "always_enabled": false}
                        ]
                    }))
                }
            }),
        )
        .route(
            "/api/notes/folders",
            get(|| async {
                axum::Json(json!({
                    "folders": [
                        {"id": "f-1", "owner_id": "u-1", "name": "Rezepte", "sort_order": 0, "access": "owner", "note_count": 1, "created_at": 1, "updated_at": 1}
                    ],
                    "counts": {"all": 1, "pinned": 1, "shared": 0, "trash": 0},
                    "tags": [{"tag": "kaffee", "count": 1}]
                }))
            }),
        )
        .route(
            "/api/notes",
            get(|| async {
                axum::Json(json!([{
                    "id": "n-1",
                    "owner_id": "u-1",
                    "folder_id": "f-1",
                    "title": "Espresso Guide",
                    "excerpt": "18g in 36g out",
                    "pinned": true,
                    "tags": ["kaffee"],
                    "access": "owner",
                    "version": 1,
                    "deleted_at": null,
                    "created_at": 1,
                    "updated_at": 100
                }]))
            }),
        );

    let b_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let b_addr = b_listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(b_listener, boiler).await.unwrap() });
    let app = build_router(AppState {
        config: Config {
            bind_addr: "127.0.0.1:0".to_string(),
            boiler_url: format!("http://{b_addr}"),
            public_boiler_url: format!("http://{b_addr}"),
            boiler_auth_token: String::new(),
            ristretto_url: "http://127.0.0.1:9".to_string(),
            cupping_url: "http://127.0.0.1:9".to_string(),
            docs_url: None,
            trust_proxy_headers: false,
        },
        client: reqwest::Client::new(),
    });

    let alice_cookie = format!("mokka_auth={}", base64::Engine::encode(&base64::engine::general_purpose::STANDARD, "alice:pw"));
    let res = app
        .clone()
        .oneshot(Request::get("/notes").header(header::COOKIE, &alice_cookie).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let html = String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(html.contains("Alle Notizen"));
    assert!(html.contains("Rezepte"));
    assert!(html.contains("Espresso Guide"));
    assert!(html.contains("href=\"/apps/notes/manifest.webmanifest\""));
    assert!(html.contains("name=\"apple-mobile-web-app-title\" content=\"Notizen\""));

    // Disabled notes app -> 403
    let no_cookie = format!("mokka_auth={}", base64::Engine::encode(&base64::engine::general_purpose::STANDARD, "nonotes:pw"));
    let res = app
        .clone()
        .oneshot(Request::get("/notes").header(header::COOKIE, &no_cookie).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // PWA manifest & icon
    let res = app
        .clone()
        .oneshot(Request::get("/apps/notes/manifest.webmanifest").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let manifest: serde_json::Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(manifest["id"], "/apps/notes");
    assert_eq!(manifest["start_url"], "/notes");
    assert_eq!(manifest["scope"], "/");

    let res = app
        .clone()
        .oneshot(Request::get("/apps/notes/apple-touch-icon.png").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn photo_stream_toolbar_button_and_proxy_routes_work() {
    let boiler = Router::new()
        .route(
            "/api/me",
            get(|| async {
                axum::Json(json!({
                    "user_id": "u-1",
                    "username": "alice",
                    "role": "user",
                    "lang": "de",
                    "apps": [
                        {"id": "drive", "kind": "builtin", "name": "Files", "url": "/", "icon": "folder", "sort_order": 0, "always_enabled": true}
                    ]
                }))
            }),
        )
        .route("/api/spaces", get(|| async { axum::Json(json!([])) }))
        .route("/api/favorites", get(|| async { axum::Json(json!([])) }))
        .route(
            "/dav/",
            axum::routing::any(|| async {
                (
                    StatusCode::MULTI_STATUS,
                    r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:"><d:response><d:href>/dav/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response></d:multistatus>"#,
                )
            }),
        )
        .route(
            "/api/photos",
            get(|| async {
                axum::Json(json!({
                    "items": [],
                    "next_cursor": null,
                    "total_media": 0,
                    "other_files_count": 0,
                    "subfolders": []
                }))
            }),
        )
        .route(
            "/api/photos/timeline",
            get(|| async { axum::Json(json!([{"year": 2026, "month": 7, "count": 5}])) }),
        );

    let b_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let b_addr = b_listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(b_listener, boiler).await.unwrap() });
    let app = build_router(AppState {
        config: Config {
            bind_addr: "127.0.0.1:0".to_string(),
            boiler_url: format!("http://{b_addr}"),
            public_boiler_url: format!("http://{b_addr}"),
            boiler_auth_token: String::new(),
            ristretto_url: "http://127.0.0.1:9".to_string(),
            cupping_url: "http://127.0.0.1:9".to_string(),
            docs_url: None,
            trust_proxy_headers: false,
        },
        client: reqwest::Client::new(),
    });

    // Unauthenticated proxy calls return 401
    let res = app.clone().oneshot(Request::get("/api/photos?path=/").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    let res = app.clone().oneshot(Request::get("/api/photos/timeline?path=/").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

    // Authenticated toolbar contains Foto-Stream button and proxy forwards to boiler
    let cookie = format!("mokka_auth={}", base64::Engine::encode(&base64::engine::general_purpose::STANDARD, "alice:pw"));
    let res = app.clone().oneshot(Request::get("/").header(header::COOKIE, &cookie).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let html = String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(html.contains("data-view=\"stream\""));
    assert!(html.contains("Foto-Stream"));
    assert!(!html.contains("https://docs.example.test/"));

    let res = app.clone().oneshot(Request::get("/api/photos?path=/").header(header::COOKIE, &cookie).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let res = app.clone().oneshot(Request::get("/api/photos/timeline?path=/").header(header::COOKIE, &cookie).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let tl: serde_json::Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(tl[0]["count"], 5);
}

async fn post_form(app: &Router, cookie: &str, uri: &str, form: &str) -> axum::response::Response {
    app.clone()
        .oneshot(
            Request::post(uri)
                .header(header::COOKIE, cookie)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(form.to_string()))
                .unwrap(),
        )
        .await
        .unwrap()
}

fn location(res: &axum::response::Response) -> String {
    res.headers()
        .get(header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string()
}

async fn get_html(app: &Router, cookie: &str, uri: &str) -> String {
    let res = app
        .clone()
        .oneshot(
            Request::get(uri)
                .header(header::COOKIE, cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap()
}

#[tokio::test]
async fn profile_actions_report_status_and_settings_show_client_urls() {
    let (boiler_url, ristretto_url, cupping_url) = start_mock_backends().await;
    let app = build_router(AppState {
        config: Config {
            bind_addr: "127.0.0.1:0".to_string(),
            boiler_url,
            ristretto_url,
            cupping_url,
            docs_url: Some("https://docs.example.test/".to_string()),
            trust_proxy_headers: false,
            boiler_auth_token: "dev-token".to_string(),
            public_boiler_url: "http://files.example.test:8080/".to_string(),
        },
        client: Client::new(),
    });
    let cookie = format!("mokka_auth={}", STANDARD.encode("admin:admin"));

    // Passwort: zu kurz, Wiederholung abweichend, aktuelles falsch, erfolgreich
    let res = post_form(&app, &cookie, "/profile/password",
        "current_password=admin&new_password=short&confirm_password=short").await;
    assert_eq!(location(&res), "/profile?status=pw_short");
    let res = post_form(&app, &cookie, "/profile/password",
        "current_password=admin&new_password=longenough1&confirm_password=different1").await;
    assert_eq!(location(&res), "/profile?status=pw_mismatch");
    let res = post_form(&app, &cookie, "/profile/password",
        "current_password=wrong&new_password=longenough1&confirm_password=longenough1").await;
    assert_eq!(location(&res), "/profile?status=pw_wrong");
    assert!(res.headers().get(header::SET_COOKIE).is_none());
    let res = post_form(&app, &cookie, "/profile/password",
        "current_password=admin&new_password=longenough1&confirm_password=longenough1").await;
    assert_eq!(location(&res), "/profile?status=pw_ok");
    let set_cookie = res.headers().get(header::SET_COOKIE).unwrap().to_str().unwrap();
    assert!(set_cookie.contains(&STANDARD.encode("admin:longenough1")));

    // Anzeigename: leer ist ein Fehler, sonst gespeichert
    let res = post_form(&app, &cookie, "/profile/name", "display_name=+++").await;
    assert_eq!(location(&res), "/profile?status=name_err");
    let res = post_form(&app, &cookie, "/profile/name", "display_name=Barista").await;
    assert_eq!(location(&res), "/profile?status=name_ok");

    // Avatar entfernen
    let res = post_form(&app, &cookie, "/profile/avatar/delete", "").await;
    assert_eq!(location(&res), "/profile?status=avatar_removed");

    // Meldung erscheint auf der Profilseite (Benutzer im Mock ist deutsch)
    let html = get_html(&app, &cookie, "/profile?status=pw_wrong").await;
    assert!(html.contains("alert-err"));
    assert!(html.contains("Das aktuelle Passwort ist falsch."));
    assert!(html.contains("name=\"confirm_password\""));
    let html = get_html(&app, &cookie, "/profile?status=unknown").await;
    assert!(!html.contains("class=\"alert "));

    // Einstellungen: Adressen für Clients, Sprache ohne Speichern-Button
    let html = get_html(&app, &cookie, "/settings").await;
    assert!(html.contains("value=\"http://files.example.test:8080\""));
    assert!(html.contains("http://files.example.test:8080/remote.php/dav/files/admin/"));
    assert!(html.contains("name=\"lang\" value=\"de\" class=\"choice inline active\""));
    assert!(html.contains("data-theme-choice=\"auto\""));
}

#[tokio::test]
async fn new_menu_offers_office_formats_and_opens_them_in_collabora() {
    let (boiler_url, ristretto_url, cupping_url) = start_mock_backends().await;
    let app = build_router(AppState {
        config: Config {
            bind_addr: "127.0.0.1:0".to_string(),
            boiler_url,
            ristretto_url,
            cupping_url,
            docs_url: Some("https://docs.example.test/".to_string()),
            trust_proxy_headers: false,
            boiler_auth_token: "dev-token".to_string(),
            public_boiler_url: "http://localhost:8080".to_string(),
        },
        client: Client::new(),
    });
    let cookie = format!("mokka_auth={}", STANDARD.encode("admin:admin"));

    let html = get_html(&app, &cookie, "/").await;
    assert!(html.contains("class=\"submenu-wrap\""));
    for ext in ["odt", "docx", "doc", "rtf", "ods", "xlsx", "xls", "csv", "odp", "pptx", "ppt", "odg"] {
        assert!(html.contains(&format!("openCreateModal('office','{ext}'")), "missing {ext}");
        assert!(mokkabarista_core::wopi::is_supported_office_file(&format!("x.{ext}")), "{ext} not editable");
    }

    // Office file: extension appended, redirect to the Collabora editor.
    let res = post_form(&app, &cookie, "/actions/mkfile", "parent=%2FTeam+Docs&name=Budget+2027&ext=xlsx").await;
    assert_eq!(location(&res), "/edit/new-office-1?path=%2FTeam%20Docs%2FBudget%202027.xlsx");

    // Plain text file still goes back to the folder.
    let res = post_form(&app, &cookie, "/actions/mkfile", "parent=%2F&name=notes&ext=txt").await;
    assert_eq!(location(&res), "/");
}

#[tokio::test]
async fn admin_area_shows_overview_and_reports_action_status() {
    let (boiler_url, ristretto_url, cupping_url) = start_mock_backends().await;
    let app = build_router(AppState {
        config: Config {
            bind_addr: "127.0.0.1:0".to_string(),
            boiler_url,
            ristretto_url,
            cupping_url,
            docs_url: Some("https://docs.example.test/".to_string()),
            trust_proxy_headers: false,
            boiler_auth_token: "dev-token".to_string(),
            public_boiler_url: "http://localhost:8080".to_string(),
        },
        client: Client::new(),
    });
    let cookie = format!("mokka_auth={}", STANDARD.encode("admin:admin"));

    // Users tab: stats, names, badges, lock for the own account, escaping.
    let html = get_html(&app, &cookie, "/admin").await;
    assert!(html.contains("class=\"stat-grid\""));
    assert!(html.contains("3.0 MB"), "total storage");
    assert!(html.contains("Ada Admin") && html.contains("@bob"));
    assert!(html.contains("Bob &lt;Barista&gt;") && !html.contains("Bob <Barista>"));
    assert!(html.contains("data-lock=\"self\""), "own account is locked");
    assert!(html.contains("/api/avatar/u-bob"));
    assert!(html.contains("Nie"), "admin never signed in with a password");
    assert!(html.contains("id=\"m-new\"") && html.contains("name=\"confirm_password\""));
    assert!(!html.contains("id=\"m-member\""), "group dialogs only on the groups tab");

    // Groups tab: member chips with names, picker with users, no raw IDs as text.
    let html = get_html(&app, &cookie, "/admin?tab=groups").await;
    assert!(html.contains("Roasters"));
    assert!(html.contains("data-members=\"u-bob\""));
    assert!(html.contains("<span class=\"chip-name\">Bob &lt;Barista&gt;</span>"));
    assert!(html.contains("id=\"m-member\"") && html.contains("class=\"picker-item\""));

    // Spaces tab: members and a sanitized color.
    let html = get_html(&app, &cookie, "/admin?tab=spaces").await;
    assert!(html.contains("Lab") && html.contains("Ada Admin"));
    assert!(html.contains("· schreiben"));
    assert!(!html.contains("url(x)") && html.contains("background:#143642"));

    // Health tab: renders services, indexing failures, warnings, and maintenance buttons.
    let html = get_html(&app, &cookie, "/admin?tab=health").await;
    assert!(html.contains("Systemzustand"));
    assert!(html.contains("/bad.pdf") && html.contains("ocr failed"));
    assert!(html.contains("Standard-Passwort (admin)"));
    assert!(html.contains("/admin/health/retry-index"));
    assert!(html.contains("/admin/health/cleanup-uploads"));
    assert!(html.contains("/admin/health/rebuild-index"));

    // Status messages.
    let html = get_html(&app, &cookie, "/admin?tab=users&status=last_admin").await;
    assert!(html.contains("Mindestens ein aktiver Admin muss erhalten bleiben."));

    // Actions map boiler's answers to ?status=.
    for (uri, form, expected) in [
        ("/admin/health/retry-index", "", "/admin?tab=health&status=health_retried"),
        ("/admin/health/cleanup-uploads", "", "/admin?tab=health&status=health_cleaned"),
        ("/admin/health/rebuild-index", "", "/admin?tab=health&status=health_rebuilding"),
        ("/admin/health/rebuild-visual", "", "/admin?tab=health&status=health_visual_rebuilding"),
        ("/admin/users", "username=carol&password=longenough1&confirm_password=longenough1&role=user&lang=de", "/admin?tab=users&status=user_created"),
        ("/admin/users", "username=admin&password=longenough1&confirm_password=longenough1", "/admin?tab=users&status=user_exists"),
        ("/admin/users", "username=carol&password=short&confirm_password=short", "/admin?tab=users&status=pw_short"),
        ("/admin/users", "username=carol&password=longenough1&confirm_password=other12345", "/admin?tab=users&status=pw_mismatch"),
        ("/admin/users", "username=++&password=longenough1", "/admin?tab=users&status=invalid"),
        ("/admin/users/u-bob/update", "display_name=Bob&email=bob%40x.test&role=user&active=true&lang=en", "/admin?tab=users&status=user_updated"),
        ("/admin/users/admin/update", "role=user", "/admin?tab=users&status=self_lockout"),
        ("/admin/users/u-bob/active", "active=true", "/admin?tab=users&status=user_enabled"),
        ("/admin/users/u-bob/active", "active=false", "/admin?tab=users&status=user_disabled"),
        ("/admin/users/u-bob/delete", "", "/admin?tab=users&status=user_deleted"),
        ("/admin/users/admin/delete", "", "/admin?tab=users&status=last_admin"),
        ("/admin/users/u-bob/password", "password=short&confirm_password=short", "/admin?tab=users&status=pw_short"),
        ("/admin/groups/g-1/rename", "name=Roasters", "/admin?tab=groups&status=group_exists"),
        ("/admin/groups/g-1/rename", "name=+", "/admin?tab=groups&status=invalid"),
    ] {
        let res = post_form(&app, &cookie, uri, form).await;
        assert_eq!(res.status(), StatusCode::SEE_OTHER, "{uri} {form}");
        assert_eq!(location(&res), expected, "{uri} {form}");
    }
}

#[tokio::test]
async fn trash_uploads_and_downloads_go_through_crema() {
    let (boiler_url, ristretto_url, cupping_url) = start_mock_backends().await;
    let app = build_router(AppState {
        config: Config {
            bind_addr: "127.0.0.1:0".to_string(),
            boiler_url,
            ristretto_url,
            cupping_url,
            docs_url: Some("https://docs.example.test/".to_string()),
            trust_proxy_headers: false,
            boiler_auth_token: "dev-token".to_string(),
            public_boiler_url: "http://localhost:8080".to_string(),
        },
        client: Client::new(),
    });
    let cookie = format!("mokka_auth={}", STANDARD.encode("admin:admin"));
    let send = |req: Request<Body>| {
        let app = app.clone();
        async move { app.oneshot(req).await.unwrap() }
    };

    // TUS: the Location points back at crema, chunks are forwarded.
    let res = send(Request::post("/tus").header(header::COOKIE, &cookie).header("tus-resumable", "1.0.0")
        .header("upload-length", "5").header("upload-metadata", "path L2EudHh0").body(Body::empty()).unwrap()).await;
    assert_eq!(res.status(), StatusCode::CREATED);
    assert_eq!(location(&res), "/tus/up-1");
    let res = send(Request::patch("/tus/up-1").header(header::COOKIE, &cookie).header("tus-resumable", "1.0.0")
        .header("upload-offset", "0").header(header::CONTENT_TYPE, "application/offset+octet-stream").body(Body::from("hello")).unwrap()).await;
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert_eq!(res.headers()["upload-offset"], "5");
    // Without a session nothing is forwarded (and no service token is used).
    let res = send(Request::post("/tus").header("tus-resumable", "1.0.0").body(Body::empty()).unwrap()).await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

    // Delete goes to the trash and reports the entry for "undo".
    let res = send(Request::post("/api/fs/trash").header(header::COOKIE, &cookie).header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"paths":["/latte.png"]}"#)).unwrap()).await;
    assert_eq!(res.status(), StatusCode::OK);
    let body: serde_json::Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["items"][0]["id"], "t-2");
    let res = send(Request::post("/api/fs/restore").header(header::COOKIE, &cookie).header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"ids":["t-2"]}"#)).unwrap()).await;
    let body: serde_json::Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["restored"], 1);

    // Trash page: escaped names, restore and a confirmed permanent delete.
    let html = get_html(&app, &cookie, "/trash").await;
    assert!(html.contains("old &lt;notes&gt;.txt"));
    assert!(!html.contains("old <notes>"));
    assert!(html.contains("action=\"/actions/trash/restore\""));
    assert!(html.contains("data-purge=\"t-1\""));
    assert!(html.contains("Papierkorb leeren"));
    assert!(html.contains("30 Tage"));
    let res = post_form(&app, &cookie, "/actions/trash/restore", "id=t-1").await;
    assert_eq!(location(&res), "/trash?status=trash_restored");
    let res = post_form(&app, &cookie, "/actions/trash/purge", "id=t-1").await;
    assert_eq!(location(&res), "/trash?status=trash_error");
    let res = post_form(&app, &cookie, "/actions/trash/empty", "").await;
    assert_eq!(location(&res), "/trash?status=trash_emptied");
    let html = get_html(&app, &cookie, "/trash?status=trash_emptied").await;
    assert!(html.contains("Papierkorb geleert."));

    // The browser page carries upload, trash and preview parts.
    let html = get_html(&app, &cookie, "/").await;
    assert!(html.contains("id=\"up-folder\" webkitdirectory"));
    assert!(html.contains("href=\"/trash\" data-drop-trash"));
    assert!(html.contains("data-drop=\"/spaces/sp-1\""));
    assert!(html.contains("id=\"side-usage\""));
    assert!(html.contains("id=\"pv\""));
    assert!(html.contains("<html lang=\"de\">"));
    assert!(html.contains("--ft-doc"));

    // Download: needs a session, streams, can be forced to attachment and
    // never runs scripts on crema's origin.
    let res = send(Request::get("/api/download?path=/x.html").body(Body::empty()).unwrap()).await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    let res = send(Request::get("/api/download?path=/x.html&dl=1").header(header::COOKIE, &cookie).body(Body::empty()).unwrap()).await;
    assert_eq!(res.status(), StatusCode::OK);
    assert!(res.headers()[header::CONTENT_DISPOSITION].to_str().unwrap().starts_with("attachment; filename=\"x.html\""));
    assert_eq!(res.headers()["content-security-policy"], "sandbox");

    // ZIP and usage.
    let res = post_form(&app, &cookie, "/api/zip", "paths=%2Fdocs").await;
    assert_eq!(res.headers()[header::CONTENT_TYPE], "application/zip");
    let html = get_html(&app, &cookie, "/api/usage").await;
    assert!(html.contains("4096"));

    // Image metadata is passed through, and only with a login.
    let html = get_html(&app, &cookie, "/api/image-meta?path=Fotos%2FStrand%20Bild.jpg").await;
    let meta: serde_json::Value = serde_json::from_str(&html).unwrap();
    assert_eq!(meta["gps"]["latitude"], 54.1, "{meta}");
    assert_eq!(meta["width"], 4032);
    let res = send(Request::get("/api/image-meta?path=%2Fx.jpg").body(Body::empty()).unwrap()).await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    // The details panel has a place for it.
    let page = get_html(&app, &cookie, "/").await;
    assert!(page.contains("id=\"d-exif\"") && page.contains("id=\"pv-exif\""));
}

/// crema passes the browser's address to boiler only together with the
/// service token, and believes `X-Forwarded-For` only behind a trusted
/// proxy (right-most entry, the one the proxy appended).
#[tokio::test]
async fn login_passes_client_address_to_boiler_only_when_trusted() {
    type Seen = std::sync::Arc<std::sync::Mutex<Vec<(Option<String>, Option<String>, Option<String>)>>>;
    let seen: Seen = Default::default();
    let rec = seen.clone();
    let boiler = Router::new().route(
        "/api/auth/login",
        post(move |headers: axum::http::HeaderMap| {
            let rec = rec.clone();
            async move {
                let h = |n: &str| headers.get(n).and_then(|v| v.to_str().ok()).map(str::to_string);
                rec.lock().unwrap().push((h("x-mokka-client-ip"), h("x-mokka-proxy-token"), h("x-forwarded-for")));
                axum::Json(json!({ "token": "mb_ses_test", "expires_at": 0 }))
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, boiler).await.unwrap() });

    for trust in [false, true] {
        let app = build_router(AppState {
            config: Config {
                bind_addr: "127.0.0.1:0".to_string(),
                boiler_url: format!("http://{addr}"),
                ristretto_url: "http://127.0.0.1:9".to_string(),
                cupping_url: "http://127.0.0.1:9".to_string(),
                docs_url: None,
                trust_proxy_headers: trust,
                boiler_auth_token: "svc-token".to_string(),
                public_boiler_url: "http://localhost:8080".to_string(),
            },
            client: Client::new(),
        });
        let res = app
            .oneshot(
                Request::post("/login")
                    .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                    .header("x-forwarded-for", "6.6.6.6, 203.0.113.9")
                    .body(Body::from("username=alice&password=pw"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::SEE_OTHER, "trust={trust}");
    }
    let seen = seen.lock().unwrap();
    // Without a trusted proxy (and, in this in-process test, without a peer
    // address) nothing is vouched for, and the forged header is not passed on.
    assert_eq!(seen[0], (None, None, None));
    // Behind a trusted proxy the right-most address counts.
    assert_eq!(seen[1], (Some("203.0.113.9".to_string()), Some("svc-token".to_string()), None));
}
