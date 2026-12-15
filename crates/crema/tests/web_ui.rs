use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
    routing::{any, get, post},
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
                    "lang": "de"
                }))
            }),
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
            "/api/admin/users",
            get(|| async { axum::Json(json!([])) }),
        )
        .route(
            "/api/admin/groups",
            get(|| async { axum::Json(json!([])) }),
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
            post(|| async {
                axum::Json(json!({
                    "action_url": "http://collabora:9980/browser/dist/cool.html",
                    "access_token": "wopi-tok-123",
                    "access_token_ttl": 3600000
                }))
            }),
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
            boiler_auth_token: "dev-token".to_string(),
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
    assert!(html.contains("Benutzerverwaltung"));
    assert!(html.contains("Gruppenverwaltung"));

    // Collabora edit page renders iframe + form POST with access_token
    let res = app
        .clone()
        .oneshot(
            Request::get("/edit/n-odt?path=/spec.odt")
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
    assert!(html.contains("collabora-frame"));
    assert!(html.contains("wopi-tok-123"));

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
