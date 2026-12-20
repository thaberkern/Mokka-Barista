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
                    "lang": "de"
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
    assert!(html.contains("Benutzerverwaltung"));
    assert!(html.contains("Gruppenverwaltung"));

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
