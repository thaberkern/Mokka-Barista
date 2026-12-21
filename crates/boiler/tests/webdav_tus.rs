use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use http_body_util::BodyExt;
use mokkabarista_boiler::{
    AppState, build_router, config::Config, events::EventDispatcher, storage::Storage,
};
use mokkabarista_core::{events::JobEvent, protocol::TUS_PROTOCOL_VERSION};
use tokio::sync::mpsc;
use tower::ServiceExt;

fn test_app() -> (
    axum::Router,
    std::path::PathBuf,
    mpsc::UnboundedReceiver<JobEvent>,
) {
    let dir = std::env::temp_dir().join(format!("mokka_boiler_test_{}", uuid::Uuid::new_v4()));
    let config = Config {
        bind_addr: "127.0.0.1:0".to_string(),
        data_dir: dir.clone(),
        auth_user: "admin".to_string(),
        auth_pass: "secret".to_string(),
        auth_token: "tok123".to_string(),
        tus_max_size: 16 * 1024 * 1024,
        ristretto_url: None,
        cupping_url: None,
        collabora_url: None,
        wopi_secret: "test-wopi-secret".to_string(),
        wopi_src_url: "http://boiler:8080".to_string(),
        trust_proxy_headers: false,
    };
    let storage = Storage::open(&config.data_dir).unwrap();
    storage
        .ensure_seed_admin(&config.auth_user, &config.auth_pass)
        .unwrap();
    let (tx, rx) = mpsc::unbounded_channel();
    let events = EventDispatcher::new(None, None).with_test_sink(tx);
    (
        build_router(AppState {
            config,
            storage,
            events,
        }),
        dir,
        rx,
    )
}

fn basic_auth() -> String {
    format!("Basic {}", STANDARD.encode("admin:secret"))
}

#[tokio::test]
async fn healthz_and_status_php_are_public_and_auth_protects_dav() {
    let (app, dir, _) = test_app();

    let res = app
        .clone()
        .oneshot(Request::get("/healthz").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(Request::get("/status.php").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PROPFIND")
                .uri("/dav/")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn webdav_crud_range_etag_mtime_and_events_work() {
    let (app, dir, mut rx) = test_app();
    let auth = basic_auth();

    // MKCOL /dav/docs
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("MKCOL")
                .uri("/dav/docs")
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);

    // PUT /dav/docs/hello.txt with X-OC-Mtime
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/dav/docs/hello.txt")
                .header(header::AUTHORIZATION, &auth)
                .header(header::CONTENT_TYPE, "text/plain")
                .header("x-oc-mtime", "1700000000")
                .body(Body::from("hello mokka"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    assert!(res.headers().contains_key("oc-fileid"));
    assert_eq!(res.headers().get("x-oc-mtime").unwrap(), "1700000000");
    let etag = res.headers().get(header::ETAG).unwrap().to_str().unwrap().to_string();

    assert!(matches!(rx.try_recv().unwrap(), JobEvent::FileUpserted { .. }));

    // If-None-Match: * should fail with 412 on existing file
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/dav/docs/hello.txt")
                .header(header::AUTHORIZATION, &auth)
                .header(header::IF_NONE_MATCH, "*")
                .body(Body::from("overwrite"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::PRECONDITION_FAILED);

    // If-Match wrong etag -> 412
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/dav/docs/hello.txt")
                .header(header::AUTHORIZATION, &auth)
                .header(header::IF_MATCH, "\"wrong\"")
                .body(Body::from("overwrite"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::PRECONDITION_FAILED);

    // If-Match correct etag -> 204
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/dav/docs/hello.txt")
                .header(header::AUTHORIZATION, &auth)
                .header(header::IF_MATCH, &etag)
                .body(Body::from("hello mokka"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert!(matches!(rx.try_recv().unwrap(), JobEvent::FileUpserted { .. }));

    // GET Range: bytes=6-10 -> 206 Partial Content ("mokka")
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/dav/docs/hello.txt")
                .header(header::AUTHORIZATION, &auth)
                .header(header::RANGE, "bytes=6-10")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(res.headers().get("content-range").unwrap(), "bytes 6-10/11");
    let body = res.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&body[..], b"mokka");

    // GET Range out of bounds -> 416
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/dav/docs/hello.txt")
                .header(header::AUTHORIZATION, &auth)
                .header(header::RANGE, "bytes=100-200")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::RANGE_NOT_SATISFIABLE);

    // MOVE /dav/docs/hello.txt -> /dav/docs/moved.txt
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("MOVE")
                .uri("/dav/docs/hello.txt")
                .header(header::AUTHORIZATION, &auth)
                .header("destination", "http://localhost:8080/dav/docs/moved.txt")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    assert!(matches!(rx.try_recv().unwrap(), JobEvent::NodeMoved { .. }));

    // DELETE /dav/docs
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri("/dav/docs")
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert!(matches!(rx.try_recv().unwrap(), JobEvent::FileDeleted { .. }));

    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn tus_resumable_upload_finalizes_into_webdav() {
    let (app, dir, mut rx) = test_app();
    let auth = basic_auth();

    let path_b64 = STANDARD.encode("/chunked.txt");
    let ctype_b64 = STANDARD.encode("text/plain");
    let meta = format!("path {path_b64},filetype {ctype_b64}");

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/tus")
                .header(header::AUTHORIZATION, &auth)
                .header("tus-resumable", TUS_PROTOCOL_VERSION)
                .header("upload-length", "11")
                .header("upload-metadata", meta)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let location = res
        .headers()
        .get(header::LOCATION)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri(&location)
                .header(header::AUTHORIZATION, &auth)
                .header("tus-resumable", TUS_PROTOCOL_VERSION)
                .header(header::CONTENT_TYPE, "application/offset+octet-stream")
                .header("upload-offset", "0")
                .body(Body::from("hello "))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri(&location)
                .header(header::AUTHORIZATION, &auth)
                .header("tus-resumable", TUS_PROTOCOL_VERSION)
                .header(header::CONTENT_TYPE, "application/offset+octet-stream")
                .header("upload-offset", "6")
                .body(Body::from("world"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert!(matches!(rx.try_recv().unwrap(), JobEvent::FileUpserted { .. }));

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/dav/chunked.txt")
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&body[..], b"hello world");

    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn opencloud_chunking_v1_and_ocs_user_and_graph_drives_work() {
    let (app, dir, mut rx) = test_app();
    let auth = basic_auth();

    // OCS user
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/ocs/v1.php/cloud/user")
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let text = String::from_utf8(body.to_vec()).unwrap();
    assert!(text.contains("\"id\":\"admin\""));

    // LibreGraph /graph/v1.0/me/drives
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/graph/v1.0/me/drives")
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let text = String::from_utf8(body.to_vec()).unwrap();
    assert!(text.contains("\"driveType\":\"personal\""));

    // OpenCloud Chunking v1: MKCOL -> PUT chunks -> MOVE .file
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("MKCOL")
                .uri("/remote.php/dav/uploads/admin/up-1")
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/remote.php/dav/uploads/admin/up-1/00001")
                .header(header::AUTHORIZATION, &auth)
                .body(Body::from("part1-"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/remote.php/dav/uploads/admin/up-1/00002")
                .header(header::AUTHORIZATION, &auth)
                .body(Body::from("part2"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("MOVE")
                .uri("/remote.php/dav/uploads/admin/up-1/.file")
                .header(header::AUTHORIZATION, &auth)
                .header(
                    "destination",
                    "http://localhost:8080/remote.php/dav/files/admin/assembled.txt",
                )
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    assert!(matches!(rx.try_recv().unwrap(), JobEvent::FileUpserted { .. }));

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/remote.php/dav/files/admin/assembled.txt")
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&body[..], b"part1-part2");

    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn wopi_session_check_file_info_lock_and_put_file_work() {
    let (app, dir, mut rx) = test_app();
    let auth = basic_auth();

    // Upload an .odt file
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/dav/report.odt")
                .header(header::AUTHORIZATION, &auth)
                .body(Body::from("v1-odt"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let file_id = res
        .headers()
        .get("oc-fileid")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    let _ = rx.try_recv().unwrap();

    // Mint WOPI session
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/wopi/session/{file_id}"))
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let sess: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let token = sess["access_token"].as_str().unwrap().to_string();

    // CheckFileInfo
    let res = app
        .clone()
        .oneshot(
            Request::get(format!("/wopi/files/{file_id}?access_token={token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let info: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(info["BaseFileName"], "report.odt");
    assert_eq!(info["SupportsLocks"], true);

    // LOCK
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/wopi/files/{file_id}?access_token={token}"))
                .header("x-wopi-override", "LOCK")
                .header("x-wopi-lock", "lock-abc")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // PutFile with wrong lock -> 409
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/wopi/files/{file_id}/contents?access_token={token}"))
                .header("x-wopi-lock", "wrong-lock")
                .body(Body::from("v2-odt"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CONFLICT);
    assert_eq!(res.headers().get("x-wopi-lock").unwrap(), "lock-abc");

    // PutFile with matching lock -> 200 + FileUpserted event
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/wopi/files/{file_id}/contents?access_token={token}"))
                .header("x-wopi-lock", "lock-abc")
                .body(Body::from("v2-odt"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert!(matches!(rx.try_recv().unwrap(), JobEvent::FileUpserted { .. }));

    // GetFile returns updated bytes
    let res = app
        .clone()
        .oneshot(
            Request::get(format!("/wopi/files/{file_id}/contents?access_token={token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&body[..], b"v2-odt");

    // UNLOCK
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/wopi/files/{file_id}?access_token={token}"))
                .header("x-wopi-override", "UNLOCK")
                .header("x-wopi-lock", "lock-abc")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn webdav_options_copy_depth0_and_ocs_capabilities_work() {
    let (app, dir, _) = test_app();
    let auth = basic_auth();

    // OPTIONS /dav
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::OPTIONS)
                .uri("/dav")
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert_eq!(res.headers().get("dav").unwrap(), "1, 2");

    // OPTIONS /tus
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::OPTIONS)
                .uri("/tus")
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert_eq!(res.headers().get("tus-resumable").unwrap(), TUS_PROTOCOL_VERSION);

    // GET /ocs/v1.php/cloud/capabilities
    let res = app
        .clone()
        .oneshot(
            Request::get("/ocs/v1.php/cloud/capabilities")
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["ocs"]["meta"]["statuscode"], 100);
    assert_eq!(json["ocs"]["data"]["capabilities"]["files"]["bigfilechunking"], true);

    // PUT + COPY + PROPFIND Depth: 0
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/dav/src.txt")
                .header(header::AUTHORIZATION, &auth)
                .body(Body::from("copy-me"))
                .unwrap(),
        )
        .await
        .unwrap();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("COPY")
                .uri("/dav/src.txt")
                .header(header::AUTHORIZATION, &auth)
                .header("destination", "http://localhost:8080/dav/dst.txt")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PROPFIND")
                .uri("/dav/dst.txt")
                .header(header::AUTHORIZATION, &auth)
                .header("depth", "0")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::MULTI_STATUS);

    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn multi_user_groups_shares_and_admin_rbac_work() {
    let (app, dir, _) = test_app();
    let admin_auth = basic_auth();

    // 1. Admin creates regular user alice
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/users")
                .header(header::AUTHORIZATION, &admin_auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"username":"alice","password":"pw1","role":"user"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let alice: serde_json::Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let alice_id = alice["id"].as_str().unwrap().to_string();
    let alice_auth = format!("Basic {}", STANDARD.encode("alice:pw1"));

    // 2. Non-admin alice gets 403 on Admin API
    let res = app
        .clone()
        .oneshot(
            Request::get("/api/admin/users")
                .header(header::AUTHORIZATION, &alice_auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // 3. Admin creates group "roasters" and adds alice
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/groups")
                .header(header::AUTHORIZATION, &admin_auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"name":"roasters"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let grp: serde_json::Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let group_id = grp["id"].as_str().unwrap().to_string();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/admin/groups/{group_id}/members"))
                .header(header::AUTHORIZATION, &admin_auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(format!(r#"{{"user_id":"{alice_id}"}}"#)))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);

    // 4. Admin uploads secret.txt; alice gets 403 before sharing
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/dav/secret.txt")
                .header(header::AUTHORIZATION, &admin_auth)
                .body(Body::from("top-secret"))
                .unwrap(),
        )
        .await
        .unwrap();
    let file_id = res
        .headers()
        .get("oc-fileid")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();

    let res = app
        .clone()
        .oneshot(
            Request::get("/dav/secret.txt")
                .header(header::AUTHORIZATION, &alice_auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // 5. Admin shares secret.txt with group "roasters" -> alice can read!
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/shares/{file_id}"))
                .header(header::AUTHORIZATION, &admin_auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(format!(
                    r#"{{"target_kind":"group","target_id":"{group_id}","permission":"read"}}"#
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let share: serde_json::Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let share_id = share["id"].as_str().unwrap().to_string();

    let res = app
        .clone()
        .oneshot(
            Request::get("/dav/secret.txt")
                .header(header::AUTHORIZATION, &alice_auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 6. Delete share -> alice gets 403 again
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/shares/{file_id}/{share_id}"))
                .header(header::AUTHORIZATION, &admin_auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);

    let res = app
        .clone()
        .oneshot(
            Request::get("/dav/secret.txt")
                .header(header::AUTHORIZATION, &alice_auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // 7. Per-user language preference & English fallback
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri("/api/me/lang")
                .header(header::AUTHORIZATION, &alice_auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"lang":"de"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(
            Request::get("/api/me")
                .header(header::AUTHORIZATION, &alice_auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let me_json: serde_json::Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(me_json["lang"], "de");

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri("/api/me/lang")
                .header(header::AUTHORIZATION, &alice_auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"lang":"es"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    let lang_json: serde_json::Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(lang_json["lang"], "en");

    // 8. Spaces: Admin creates Space, shares root_id with alice, alice lists Spaces
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/spaces")
                .header(header::AUTHORIZATION, &admin_auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r##"{"name":"Marketing","color":"#D9480F"}"##))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let sp: serde_json::Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let sp_root_id = sp["root_id"].as_str().unwrap().to_string();

    // Before sharing, alice does not see Marketing
    let res = app
        .clone()
        .oneshot(
            Request::get("/api/spaces")
                .header(header::AUTHORIZATION, &alice_auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let list: serde_json::Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 0);

    // Share space root_id with alice
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/shares/{sp_root_id}"))
                .header(header::AUTHORIZATION, &admin_auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(format!(
                    r#"{{"target_kind":"user","target_id":"{alice_id}","permission":"read"}}"#
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);

    let res = app
        .clone()
        .oneshot(
            Request::get("/api/spaces")
                .header(header::AUTHORIZATION, &alice_auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let list: serde_json::Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["name"], "Marketing");
    assert_eq!(list[0]["color"], "#D9480F");

    // 9. Favorites & GET /api/shares
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/favorites/{sp_root_id}"))
                .header(header::AUTHORIZATION, &admin_auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);

    let res = app
        .clone()
        .oneshot(
            Request::get("/api/favorites")
                .header(header::AUTHORIZATION, &admin_auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let favs: serde_json::Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(favs.as_array().unwrap().len(), 1);

    let res = app
        .clone()
        .oneshot(
            Request::get("/api/shares")
                .header(header::AUTHORIZATION, &admin_auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let all_shares: serde_json::Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(!all_shares.as_array().unwrap().is_empty());

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/favorites/{sp_root_id}"))
                .header(header::AUTHORIZATION, &admin_auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);

    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn own_avatar_can_be_uploaded_and_removed() {
    let dir = std::env::temp_dir().join(format!("mokka_boiler_avatar_{}", uuid::Uuid::new_v4()));
    let config = Config {
        bind_addr: "127.0.0.1:0".to_string(),
        data_dir: dir.clone(),
        auth_user: "admin".to_string(),
        auth_pass: "secret".to_string(),
        auth_token: "tok123".to_string(),
        tus_max_size: 1024 * 1024,
        ristretto_url: None,
        cupping_url: None,
        collabora_url: None,
        wopi_secret: "test-wopi-secret".to_string(),
        wopi_src_url: "http://boiler:8080".to_string(),
        trust_proxy_headers: false,
    };
    let storage = Storage::open(&config.data_dir).unwrap();
    storage.ensure_seed_admin("admin", "secret").unwrap();
    let app = build_router(AppState {
        config,
        storage,
        events: EventDispatcher::new(None, None),
    });
    let auth = basic_auth();
    let get_avatar = || {
        Request::get("/api/me/avatar/admin")
            .header(header::AUTHORIZATION, auth.clone())
            .body(Body::empty())
            .unwrap()
    };

    let res = app
        .clone()
        .oneshot(
            Request::post("/api/me/avatar")
                .header(header::AUTHORIZATION, auth.clone())
                .header(header::CONTENT_TYPE, "image/png")
                .body(Body::from(vec![0x89, b'P', b'N', b'G']))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    let res = app.clone().oneshot(get_avatar()).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(
            Request::delete("/api/me/avatar")
                .header(header::AUTHORIZATION, auth.clone())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    let res = app.clone().oneshot(get_avatar()).await.unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);

    // Erneutes Entfernen ohne Bild ist kein Fehler
    let res = app
        .clone()
        .oneshot(
            Request::delete("/api/me/avatar")
                .header(header::AUTHORIZATION, auth.clone())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);

    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn webdav_paths_are_percent_decoded_and_hrefs_encoded() {
    let (app, dir, _rx) = test_app();
    let auth = basic_auth();
    let send = |req: Request<Body>| {
        let app = app.clone();
        async move { app.oneshot(req).await.unwrap() }
    };
    let body_of = |res: axum::response::Response| async move {
        String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap()
    };

    let res = send(
        Request::builder()
            .method("MKCOL")
            .uri("/dav/Team%20Docs")
            .header(header::AUTHORIZATION, auth.clone())
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::CREATED);

    // OpenCloud path with spaces, umlaut and a literal '#' and '%'.
    let res = send(
        Request::put("/remote.php/dav/files/admin/Team%20Docs/Cold%20brew%20%C3%A4%20%231%20100%25.txt")
            .header(header::AUTHORIZATION, auth.clone())
            .body(Body::from("brew"))
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::CREATED);

    // Same file is reachable via /dav, decoded name is stored.
    let res = send(
        Request::get("/dav/Team%20Docs/Cold%20brew%20%C3%A4%20%231%20100%25.txt")
            .header(header::AUTHORIZATION, auth.clone())
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(body_of(res).await, "brew");

    let res = send(
        Request::builder()
            .method("PROPFIND")
            .uri("/dav/Team%20Docs")
            .header(header::AUTHORIZATION, auth.clone())
            .header("Depth", "1")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::MULTI_STATUS);
    let xml = body_of(res).await;
    assert!(xml.contains("<D:href>/dav/Team%20Docs/</D:href>"), "{xml}");
    assert!(
        xml.contains("<D:href>/dav/Team%20Docs/Cold%20brew%20%C3%A4%20%231%20100%25.txt</D:href>"),
        "{xml}"
    );
    assert!(!xml.contains("%2520"), "double-encoded: {xml}");

    // MOVE with an encoded absolute Destination URL.
    let res = send(
        Request::builder()
            .method("MOVE")
            .uri("/dav/Team%20Docs/Cold%20brew%20%C3%A4%20%231%20100%25.txt")
            .header(header::AUTHORIZATION, auth.clone())
            .header("Destination", "http://localhost:8080/dav/Team%20Docs/Fl%C3%BCssig%20Gold.txt")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::CREATED);
    let res = send(
        Request::get("/dav/Team%20Docs/Fl%C3%BCssig%20Gold.txt")
            .header(header::AUTHORIZATION, auth.clone())
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);

    // Encoded slashes and encoded traversal are rejected.
    for uri in ["/dav/a%2Fb.txt", "/dav/%2e%2e/escape.txt"] {
        let res = send(
            Request::put(uri)
                .header(header::AUTHORIZATION, auth.clone())
                .body(Body::from("x"))
                .unwrap(),
        )
        .await;
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "{uri}");
    }

    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn wopi_session_checks_access_and_carries_the_real_user() {
    let (app, dir, _rx) = test_app();
    let admin_auth = basic_auth();
    let send = |req: Request<Body>| {
        let app = app.clone();
        async move { app.oneshot(req).await.unwrap() }
    };
    let json_of = |res: axum::response::Response| async move {
        serde_json::from_slice::<serde_json::Value>(&res.into_body().collect().await.unwrap().to_bytes())
            .unwrap()
    };
    let create_user = |name: &'static str, display: &'static str| {
        Request::post("/api/admin/users")
            .header(header::AUTHORIZATION, basic_auth())
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(format!(
                r#"{{"username":"{name}","password":"pw-{name}","display_name":"{display}","role":"user"}}"#
            )))
            .unwrap()
    };
    let auth_of = |name: &str| format!("Basic {}", STANDARD.encode(format!("{name}:pw-{name}")));
    let session = |file_id: &str, auth: &str| {
        Request::post(format!("/api/wopi/session/{file_id}?origin=http%3A%2F%2Flocalhost%3A3001"))
            .header(header::AUTHORIZATION, auth)
            .body(Body::empty())
            .unwrap()
    };

    let res = send(create_user("bob", "Bob Barista")).await;
    assert_eq!(res.status(), StatusCode::CREATED);
    let bob_id = json_of(res).await["id"].as_str().unwrap().to_string();
    let res = send(create_user("eve", "Eve")).await;
    assert_eq!(res.status(), StatusCode::CREATED);

    // Admin owns the document.
    let res = send(
        Request::put("/dav/plan.odt")
            .header(header::AUTHORIZATION, &admin_auth)
            .body(Body::from("odt"))
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::CREATED);
    let file_id = res.headers()["oc-fileid"].to_str().unwrap().to_string();

    // Without any share, other users get no session.
    let res = send(session(&file_id, &auth_of("bob"))).await;
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // Read-only share for bob: session works, but read-only, as Bob.
    let res = send(
        Request::post(format!("/api/shares/{file_id}"))
            .header(header::AUTHORIZATION, &admin_auth)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(format!(
                r#"{{"target_kind":"user","target_id":"{bob_id}","permission":"read"}}"#
            )))
            .unwrap(),
    )
    .await;
    assert!(res.status().is_success(), "{}", res.status());
    let res = send(session(&file_id, &auth_of("bob"))).await;
    assert_eq!(res.status(), StatusCode::OK);
    let sess = json_of(res).await;
    let token = sess["access_token"].as_str().unwrap().to_string();
    assert!(sess["action_url"].as_str().unwrap().contains("closebutton=1"));

    let res = send(
        Request::get(format!("/wopi/files/{file_id}?access_token={token}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    let info = json_of(res).await;
    assert_eq!(info["UserId"], bob_id.as_str());
    assert_eq!(info["UserFriendlyName"], "Bob Barista");
    assert_eq!(info["UserCanWrite"], false);
    assert_eq!(info["PostMessageOrigin"], "http://localhost:3001");
    assert_eq!(info["ClosePostMessage"], true);

    // A read-only token can read the file but neither save nor lock it.
    let res = send(
        Request::get(format!("/wopi/files/{file_id}/contents?access_token={token}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    let res = send(
        Request::post(format!("/wopi/files/{file_id}/contents?access_token={token}"))
            .header("X-WOPI-Override", "PUT")
            .body(Body::from("overwritten"))
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    let res = send(
        Request::post(format!("/wopi/files/{file_id}?access_token={token}"))
            .header("X-WOPI-Override", "LOCK")
            .header("X-WOPI-Lock", "bob-lock")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // The owner (admin) still gets a writable session.
    let res = send(session(&file_id, &admin_auth)).await;
    let token = json_of(res).await["access_token"].as_str().unwrap().to_string();
    let res = send(
        Request::get(format!("/wopi/files/{file_id}?access_token={token}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(json_of(res).await["UserCanWrite"], true);

    // Eve has no share at all.
    let res = send(session(&file_id, &auth_of("eve"))).await;
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn admin_overview_user_lifecycle_and_lockout_protection() {
    let dir = std::env::temp_dir().join(format!("mokka_boiler_admin_{}", uuid::Uuid::new_v4()));
    let config = Config {
        bind_addr: "127.0.0.1:0".to_string(),
        data_dir: dir.clone(),
        auth_user: "admin".to_string(),
        auth_pass: "secret".to_string(),
        auth_token: "tok123".to_string(),
        tus_max_size: 1024 * 1024,
        ristretto_url: None,
        cupping_url: None,
        collabora_url: None,
        wopi_secret: "test-wopi-secret".to_string(),
        wopi_src_url: "http://boiler:8080".to_string(),
        trust_proxy_headers: false,
    };
    let storage = Storage::open(&config.data_dir).unwrap();
    storage.ensure_seed_admin("admin", "secret").unwrap();
    let app = build_router(AppState { config, storage, events: EventDispatcher::new(None, None) });
    let admin = basic_auth();
    let send = |req: Request<Body>| {
        let app = app.clone();
        async move { app.oneshot(req).await.unwrap() }
    };
    let json_req = |method: Method, uri: String, auth: &str, body: String| {
        Request::builder()
            .method(method)
            .uri(uri)
            .header(header::AUTHORIZATION, auth)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body))
            .unwrap()
    };
    let body_text = |res: axum::response::Response| async move {
        String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap()
    };
    let overview = || async {
        let res = send(
            Request::get("/api/admin/overview")
                .header(header::AUTHORIZATION, basic_auth())
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(res.status(), StatusCode::OK);
        serde_json::from_str::<serde_json::Value>(&body_text(res).await).unwrap()
    };

    let ov = overview().await;
    let admin_id = ov["users"][0]["id"].as_str().unwrap().to_string();
    assert!(ov["users"][0]["last_seen_at"].as_i64().unwrap() > 0, "sign-in recorded");

    // Admin can't demote or disable themselves, nor delete themselves.
    for body in [r#"{"role":"user"}"#, r#"{"active":false}"#] {
        let res = send(json_req(Method::PATCH, format!("/api/admin/users/{admin_id}"), &admin, body.into())).await;
        assert_eq!(res.status(), StatusCode::CONFLICT);
        assert_eq!(body_text(res).await, "cannot_lock_out_self");
    }
    let res = send(json_req(Method::DELETE, format!("/api/admin/users/{admin_id}"), &admin, String::new())).await;
    assert_eq!(res.status(), StatusCode::CONFLICT);

    // Create carol (user) with display name and e-mail; she uploads a file.
    let res = send(json_req(
        Method::POST,
        "/api/admin/users".into(),
        &admin,
        r#"{"username":"carol","password":"pw-carol","display_name":"Carol C.","email":"carol@example.test"}"#.into(),
    ))
    .await;
    assert_eq!(res.status(), StatusCode::CREATED);
    let carol_id = serde_json::from_str::<serde_json::Value>(&body_text(res).await).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let carol = format!("Basic {}", STANDARD.encode("carol:pw-carol"));
    let res = send(
        Request::put("/dav/carol-notes.txt")
            .header(header::AUTHORIZATION, &carol)
            .body(Body::from("0123456789"))
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::CREATED);
    let file_id = res.headers()["oc-fileid"].to_str().unwrap().to_string();

    // Edit display name / e-mail; empty display name is rejected.
    let res = send(json_req(
        Method::PATCH,
        format!("/api/admin/users/{carol_id}"),
        &admin,
        r#"{"display_name":"Carol Crema","email":"cc@example.test"}"#.into(),
    ))
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    let res = send(json_req(Method::PATCH, format!("/api/admin/users/{carol_id}"), &admin, r#"{"display_name":"  "}"#.into())).await;
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // Group: add carol, rename, check overview, space with a group share.
    let res = send(json_req(Method::POST, "/api/admin/groups".into(), &admin, r#"{"name":"Baristas"}"#.into())).await;
    let group_id = serde_json::from_str::<serde_json::Value>(&body_text(res).await).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let res = send(json_req(
        Method::POST,
        format!("/api/admin/groups/{group_id}/members"),
        &admin,
        format!(r#"{{"user_id":"{carol_id}"}}"#),
    ))
    .await;
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    let res = send(json_req(Method::PATCH, format!("/api/admin/groups/{group_id}"), &admin, r#"{"name":"Roasters"}"#.into())).await;
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    let res = send(json_req(Method::POST, "/api/spaces".into(), &admin, r##"{"name":"Lab","color":"#EE7A3C"}"##.into())).await;
    assert!(res.status().is_success());
    let space = serde_json::from_str::<serde_json::Value>(&body_text(res).await).unwrap();
    let root_id = space["root_id"].as_str().unwrap().to_string();
    let root_path = space["root_path"].as_str().unwrap().to_string();
    let res = send(json_req(
        Method::POST,
        format!("/api/shares/{root_id}"),
        &admin,
        format!(r#"{{"target_kind":"group","target_id":"{group_id}","permission":"write"}}"#),
    ))
    .await;
    assert!(res.status().is_success());
    let res = send(
        Request::put(format!("/dav{root_path}/plan.txt"))
            .header(header::AUTHORIZATION, &admin)
            .body(Body::from("12345"))
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::CREATED);

    let ov = overview().await;
    let carol_row = ov["users"].as_array().unwrap().iter().find(|u| u["id"] == carol_id.as_str()).unwrap();
    assert_eq!(carol_row["display_name"], "Carol Crema");
    assert_eq!(carol_row["email"], "cc@example.test");
    assert_eq!(carol_row["storage_bytes"], 10);
    assert!(carol_row["last_seen_at"].as_i64().unwrap() > 0);
    assert_eq!(ov["groups"][0]["name"], "Roasters");
    let lab = &ov["spaces"][0];
    assert_eq!(lab["name"], "Lab");
    assert_eq!(lab["color"], "#EE7A3C");
    assert_eq!(lab["storage_bytes"], 5);
    assert_eq!(lab["members"][0]["name"], "Roasters");
    assert_eq!(lab["members"][0]["permission"], "write");

    // With carol as a second admin, demoting her is fine again.
    let res = send(json_req(Method::PATCH, format!("/api/admin/users/{carol_id}"), &admin, r#"{"role":"admin"}"#.into())).await;
    assert_eq!(res.status(), StatusCode::OK);
    let res = send(json_req(Method::PATCH, format!("/api/admin/users/{carol_id}"), &admin, r#"{"role":"user"}"#.into())).await;
    assert_eq!(res.status(), StatusCode::OK, "another admin remains");

    // Delete carol: her file stays and now belongs to the deleting admin.
    let res = send(json_req(Method::DELETE, format!("/api/admin/users/{carol_id}"), &admin, String::new())).await;
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    let ov = overview().await;
    assert_eq!(ov["users"].as_array().unwrap().len(), 1);
    assert_eq!(ov["groups"][0]["members"].as_array().unwrap().len(), 0);
    let res = send(
        Request::get(format!("/api/access/{file_id}"))
            .header(header::AUTHORIZATION, &admin)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert!(res.status().is_success(), "file still exists");
    let res = send(
        Request::get("/dav/carol-notes.txt")
            .header(header::AUTHORIZATION, &carol)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED, "deleted account can't sign in");

    // Delete group: its space share goes away too.
    let res = send(json_req(Method::DELETE, format!("/api/admin/groups/{group_id}"), &admin, String::new())).await;
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    let ov = overview().await;
    assert!(ov["groups"].as_array().unwrap().is_empty());
    assert!(ov["spaces"][0]["members"].as_array().unwrap().is_empty());

    // Non-admins can't read the overview.
    let res = send(json_req(Method::POST, "/api/admin/users".into(), &admin, r#"{"username":"dave","password":"pw-dave"}"#.into())).await;
    assert_eq!(res.status(), StatusCode::CREATED);
    let res = send(
        Request::get("/api/admin/overview")
            .header(header::AUTHORIZATION, format!("Basic {}", STANDARD.encode("dave:pw-dave")))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn app_switcher_permissions_and_external_apps_crud_work() {
    let (app, dir, _) = test_app();
    let admin_auth = basic_auth();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/users")
                .header(header::AUTHORIZATION, &admin_auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"username":"alice","password":"pw1","role":"user"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let alice: serde_json::Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let alice_id = alice["id"].as_str().unwrap().to_string();
    let alice_auth = format!("Basic {}", STANDARD.encode("alice:pw1"));

    // Non-admin on /api/admin/apps -> 403
    let res = app
        .clone()
        .oneshot(
            Request::get("/api/admin/apps")
                .header(header::AUTHORIZATION, &alice_auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // Invalid URL (javascript:) -> 400
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/apps")
                .header(header::AUTHORIZATION, &admin_auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"name":"Bad","url":"javascript:alert(1)","icon":"globe","sort_order":10}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // Create valid external app
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/apps")
                .header(header::AUTHORIZATION, &admin_auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"name":"Wiki","url":"https://wiki.example.org","icon":"notes","sort_order":20}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let ext_app: serde_json::Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let wiki_id = ext_app["id"].as_str().unwrap().to_string();

    // User without group sees all apps (Opt-out: drive + tasks + notes + Wiki)
    let res = app
        .clone()
        .oneshot(
            Request::get("/api/apps")
                .header(header::AUTHORIZATION, &alice_auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let list: serde_json::Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 4);

    // Create group g1, add alice, disable Wiki in g1
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/groups")
                .header(header::AUTHORIZATION, &admin_auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"name":"g1"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    let g1: serde_json::Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let g1_id = g1["id"].as_str().unwrap().to_string();
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/admin/groups/{g1_id}/members"))
                .header(header::AUTHORIZATION, &admin_auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(format!(r#"{{"user_id":"{alice_id}"}}"#)))
                .unwrap(),
        )
        .await
        .unwrap();

    // Trying to disable builtin `drive` -> 400
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri(format!("/api/admin/groups/{g1_id}/apps/drive"))
                .header(header::AUTHORIZATION, &admin_auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"enabled":false}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // Disable Wiki in g1 -> alice sees only drive
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri(format!("/api/admin/groups/{g1_id}/apps/{wiki_id}"))
                .header(header::AUTHORIZATION, &admin_auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"enabled":false}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);

    let res = app
        .clone()
        .oneshot(
            Request::get("/api/apps")
                .header(header::AUTHORIZATION, &alice_auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let list: serde_json::Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 3);
    assert!(list.as_array().unwrap().iter().any(|a| a["id"] == "drive"));
    assert!(!list.as_array().unwrap().iter().any(|a| a["id"] == wiki_id));

    // Admin still sees all apps (bypass)
    let res = app
        .clone()
        .oneshot(
            Request::get("/api/apps")
                .header(header::AUTHORIZATION, &admin_auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let list: serde_json::Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 4);

    // Second group g2 (Wiki enabled) -> OR semantics -> alice sees Wiki again
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/groups")
                .header(header::AUTHORIZATION, &admin_auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"name":"g2"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    let g2: serde_json::Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let g2_id = g2["id"].as_str().unwrap().to_string();
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/admin/groups/{g2_id}/members"))
                .header(header::AUTHORIZATION, &admin_auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(format!(r#"{{"user_id":"{alice_id}"}}"#)))
                .unwrap(),
        )
        .await
        .unwrap();

    let res = app
        .clone()
        .oneshot(
            Request::get("/api/apps")
                .header(header::AUTHORIZATION, &alice_auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let list: serde_json::Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 4);

    // Update & delete external app
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri(format!("/api/admin/apps/{wiki_id}"))
                .header(header::AUTHORIZATION, &admin_auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"name":"Company Wiki","url":"https://wiki.example.org/home","icon":"globe","sort_order":10}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/admin/apps/{wiki_id}"))
                .header(header::AUTHORIZATION, &admin_auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);

    let _ = std::fs::remove_dir_all(dir);
}

async fn call(app: &axum::Router, method: Method, uri: &str, auth: &str, body: Body) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let mut req = Request::builder().method(method).uri(uri).header(header::AUTHORIZATION, auth);
    if uri.starts_with("/api/") {
        req = req.header(header::CONTENT_TYPE, "application/json");
    }
    let res = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    (status, headers, res.into_body().collect().await.unwrap().to_bytes().to_vec())
}

#[tokio::test]
async fn trash_restore_zip_and_tus_ownership() {
    let (app, dir, mut events) = test_app();
    let admin = basic_auth();
    let put = |p: &'static str, body: &'static str| (Method::PUT, p, body);
    for (m, p, b) in [
        (Method::from_bytes(b"MKCOL").unwrap(), "/dav/docs", ""),
        (Method::from_bytes(b"MKCOL").unwrap(), "/dav/docs/a_b", ""),
        (Method::from_bytes(b"MKCOL").unwrap(), "/dav/docs/axb", ""),
    ] {
        assert_eq!(call(&app, m, p, &admin, Body::from(b)).await.0, StatusCode::CREATED);
    }
    for (m, p, b) in [put("/dav/docs/a_b/x.txt", "xx"), put("/dav/docs/axb/y.txt", "yyy"), put("/dav/n.txt", "n")] {
        assert_eq!(call(&app, m, p, &admin, Body::from(b)).await.0, StatusCode::CREATED);
    }
    while events.try_recv().is_ok() {}

    // Trash a folder whose name contains "_": the sibling "axb" must survive.
    let (st, _, body) = call(&app, Method::POST, "/api/trash", &admin, Body::from(r#"{"paths":["/docs/a_b","/","/spaces"]}"#)).await;
    assert_eq!(st, StatusCode::OK);
    let res: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(res["items"].as_array().unwrap().len(), 1);
    assert_eq!(res["failed"].as_array().unwrap().len(), 2, "root and /spaces are protected");
    let trash_id = res["items"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(res["items"][0]["size"], 2);
    assert!(matches!(events.try_recv(), Ok(JobEvent::FileDeleted { .. })));
    assert_eq!(call(&app, Method::GET, "/dav/docs/axb/y.txt", &admin, Body::empty()).await.0, StatusCode::OK);
    assert_eq!(call(&app, Method::GET, "/dav/docs/a_b/x.txt", &admin, Body::empty()).await.0, StatusCode::NOT_FOUND);

    // The trash is invisible to WebDAV.
    let (_, _, listing) = call(&app, Method::from_bytes(b"PROPFIND").unwrap(), "/dav/", &admin, Body::empty()).await;
    assert!(!String::from_utf8_lossy(&listing).contains(".trash"));
    assert_eq!(call(&app, Method::from_bytes(b"PROPFIND").unwrap(), "/dav/.trash", &admin, Body::empty()).await.0, StatusCode::NOT_FOUND);

    let (_, _, body) = call(&app, Method::GET, "/api/trash", &admin, Body::empty()).await;
    let list: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(list[0]["original_path"], "/docs/a_b");

    // Restore puts it back with its content.
    let (st, _, _) = call(&app, Method::POST, &format!("/api/trash/{trash_id}/restore"), &admin, Body::empty()).await;
    assert_eq!(st, StatusCode::OK);
    let (st, _, b) = call(&app, Method::GET, "/dav/docs/a_b/x.txt", &admin, Body::empty()).await;
    assert_eq!((st, b.as_slice()), (StatusCode::OK, b"xx".as_slice()));
    assert!(matches!(events.try_recv(), Ok(JobEvent::FileUpserted { .. })));

    // Name clash on restore: "n (1).txt".
    let (_, _, body) = call(&app, Method::POST, "/api/trash", &admin, Body::from(r#"{"paths":["/n.txt"]}"#)).await;
    let id = serde_json::from_slice::<serde_json::Value>(&body).unwrap()["items"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(call(&app, Method::PUT, "/dav/n.txt", &admin, Body::from("new")).await.0, StatusCode::CREATED);
    let (_, _, body) = call(&app, Method::POST, &format!("/api/trash/{id}/restore"), &admin, Body::empty()).await;
    assert_eq!(serde_json::from_slice::<serde_json::Value>(&body).unwrap()["path"], "/n (1).txt");

    // Purge one item, then empty the rest.
    let (_, _, body) = call(&app, Method::POST, "/api/trash", &admin, Body::from(r#"{"paths":["/n (1).txt","/docs/axb"]}"#)).await;
    let items = serde_json::from_slice::<serde_json::Value>(&body).unwrap()["items"].clone();
    let first = items[0]["id"].as_str().unwrap();
    assert_eq!(call(&app, Method::DELETE, &format!("/api/trash/{first}"), &admin, Body::empty()).await.0, StatusCode::NO_CONTENT);
    let (_, _, body) = call(&app, Method::DELETE, "/api/trash", &admin, Body::empty()).await;
    assert_eq!(serde_json::from_slice::<serde_json::Value>(&body).unwrap()["purged"], 1);
    let (_, _, body) = call(&app, Method::GET, "/api/trash", &admin, Body::empty()).await;
    assert_eq!(body, b"[]");

    // ZIP of a folder.
    let (st, h, zip) = call(&app, Method::POST, "/api/zip", &admin, Body::from(r#"{"paths":["/docs"]}"#)).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(h[header::CONTENT_TYPE], "application/zip");
    assert!(h[header::CONTENT_DISPOSITION].to_str().unwrap().contains("docs.zip"));
    assert_eq!(&zip[..2], b"PK");
    assert!(String::from_utf8_lossy(&zip).contains("docs/a_b/x.txt"));

    // TUS: sessions belong to their creator, finished files too.
    let bearer = "Bearer tok123";
    for u in ["carol", "dave"] {
        let body = format!(r#"{{"username":"{u}","password":"pw-{u}-123"}}"#);
        assert_eq!(call(&app, Method::POST, "/api/admin/users", bearer, Body::from(body)).await.0, StatusCode::CREATED);
    }
    let carol = format!("Basic {}", STANDARD.encode("carol:pw-carol-123"));
    let dave = format!("Basic {}", STANDARD.encode("dave:pw-dave-123"));
    // A chunk above axum's default body limit of 2 MB.
    let big = vec![7u8; 3 * 1024 * 1024];
    let meta_big = format!("path {}", STANDARD.encode("/big.bin"));
    let res = app.clone().oneshot(Request::post("/tus").header(header::AUTHORIZATION, &admin)
        .header("tus-resumable", TUS_PROTOCOL_VERSION).header("upload-length", big.len().to_string())
        .header("upload-metadata", meta_big).body(Body::empty()).unwrap()).await.unwrap();
    let big_loc = res.headers()[header::LOCATION].to_str().unwrap().to_string();
    let res = app.clone().oneshot(Request::builder().method(Method::PATCH).uri(&big_loc).header(header::AUTHORIZATION, &admin)
        .header("tus-resumable", TUS_PROTOCOL_VERSION).header(header::CONTENT_TYPE, "application/offset+octet-stream")
        .header("upload-offset", "0").body(Body::from(big)).unwrap()).await.unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);

    let meta = format!("path {}", STANDARD.encode("/carol.bin"));
    let res = app
        .clone()
        .oneshot(
            Request::post("/tus")
                .header(header::AUTHORIZATION, &carol)
                .header("tus-resumable", TUS_PROTOCOL_VERSION)
                .header("upload-length", "4")
                .header("upload-metadata", meta)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let loc = res.headers()[header::LOCATION].to_str().unwrap().to_string();
    let patch = |auth: String| {
        Request::builder()
            .method(Method::PATCH)
            .uri(&loc)
            .header(header::AUTHORIZATION, auth)
            .header("tus-resumable", TUS_PROTOCOL_VERSION)
            .header(header::CONTENT_TYPE, "application/offset+octet-stream")
            .header("upload-offset", "0")
            .body(Body::from("abcd"))
            .unwrap()
    };
    assert_eq!(app.clone().oneshot(patch(dave.clone())).await.unwrap().status(), StatusCode::NOT_FOUND);
    assert_eq!(app.clone().oneshot(patch(carol.clone())).await.unwrap().status(), StatusCode::NO_CONTENT);
    let (_, _, body) = call(&app, Method::GET, "/api/me/usage", &carol, Body::empty()).await;
    assert_eq!(serde_json::from_slice::<serde_json::Value>(&body).unwrap()["bytes"], 4, "carol owns the upload");
    // dave may not trash carol's file.
    let (st, _, _) = call(&app, Method::POST, "/api/trash", &dave, Body::from(r#"{"paths":["/carol.bin"]}"#)).await;
    assert_eq!(st, StatusCode::CONFLICT);

    let _ = std::fs::remove_dir_all(dir);
}

/// One TIFF IFD entry: tag, type (2 ASCII, 3 SHORT, 4 LONG, 5 RATIONAL),
/// count and the big-endian value bytes.
type IfdEntry = (u16, u16, u32, Vec<u8>);

fn ifd_len(entries: &[IfdEntry]) -> u32 {
    let data: usize = entries.iter().filter(|e| e.3.len() > 4).map(|e| e.3.len()).sum();
    (2 + entries.len() * 12 + 4 + data) as u32
}

fn ifd_bytes(entries: &[IfdEntry], start: u32) -> Vec<u8> {
    let mut out = (entries.len() as u16).to_be_bytes().to_vec();
    let mut data: Vec<u8> = Vec::new();
    let data_start = start + 2 + entries.len() as u32 * 12 + 4;
    for (tag, typ, count, value) in entries {
        out.extend(tag.to_be_bytes());
        out.extend(typ.to_be_bytes());
        out.extend(count.to_be_bytes());
        if value.len() > 4 {
            out.extend((data_start + data.len() as u32).to_be_bytes());
            data.extend(value);
        } else {
            let mut v = value.clone();
            v.resize(4, 0);
            out.extend(v);
        }
    }
    out.extend(0u32.to_be_bytes());
    out.extend(data);
    out
}

fn rationals(parts: &[(u32, u32)]) -> Vec<u8> {
    parts.iter().flat_map(|(n, d)| n.to_be_bytes().into_iter().chain(d.to_be_bytes())).collect()
}

fn ascii(s: &str) -> (u32, Vec<u8>) {
    let mut v = s.as_bytes().to_vec();
    v.push(0);
    (v.len() as u32, v)
}

/// A minimal JPEG (640×480, rotated by 90° via EXIF orientation) with
/// camera, exposure and GPS data in its EXIF block.
fn jpeg_with_exif() -> Vec<u8> {
    let (make_n, make) = ascii("Apple");
    let (model_n, model) = ascii("Apple iPhone 15");
    let (date_n, date) = ascii("2024:05:01 12:34:56");
    let exif_ifd: Vec<IfdEntry> = vec![
        (0x829A, 5, 1, rationals(&[(1, 250)])),
        (0x829D, 5, 1, rationals(&[(18, 10)])),
        (0x8827, 3, 1, 100u16.to_be_bytes().to_vec()),
        (0x9003, 2, date_n, date),
        (0x9209, 3, 1, 16u16.to_be_bytes().to_vec()),
        (0x920A, 5, 1, rationals(&[(26, 1)])),
    ];
    let gps_ifd: Vec<IfdEntry> = vec![
        (0x0001, 2, 2, b"N\0".to_vec()),
        (0x0002, 5, 3, rationals(&[(48, 1), (8, 1), (1475, 100)])),
        (0x0003, 2, 2, b"W\0".to_vec()),
        (0x0004, 5, 3, rationals(&[(11, 1), (34, 1), (318, 10)])),
        (0x0006, 5, 1, rationals(&[(520, 1)])),
    ];
    let ifd0_template = |exif_at: u32, gps_at: u32| -> Vec<IfdEntry> {
        vec![
            (0x010F, 2, make_n, make.clone()),
            (0x0110, 2, model_n, model.clone()),
            (0x0112, 3, 1, 6u16.to_be_bytes().to_vec()),
            (0x8769, 4, 1, exif_at.to_be_bytes().to_vec()),
            (0x8825, 4, 1, gps_at.to_be_bytes().to_vec()),
        ]
    };
    let exif_at = 8 + ifd_len(&ifd0_template(0, 0));
    let gps_at = exif_at + ifd_len(&exif_ifd);
    let mut tiff = b"MM\0\x2a\0\0\0\x08".to_vec();
    tiff.extend(ifd_bytes(&ifd0_template(exif_at, gps_at), 8));
    tiff.extend(ifd_bytes(&exif_ifd, exif_at));
    tiff.extend(ifd_bytes(&gps_ifd, gps_at));

    let mut app1 = b"Exif\0\0".to_vec();
    app1.extend(tiff);
    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1];
    jpeg.extend(((app1.len() + 2) as u16).to_be_bytes());
    jpeg.extend(app1);
    // SOF0: 8 bit, 480 rows, 640 columns, 3 components.
    jpeg.extend([0xFF, 0xC0, 0x00, 0x11, 0x08, 0x01, 0xE0, 0x02, 0x80, 0x03]);
    jpeg.extend([1, 0x11, 0, 2, 0x11, 1, 3, 0x11, 1]);
    jpeg.extend([0xFF, 0xD9]);
    jpeg
}

#[tokio::test]
async fn image_meta_reads_exif_and_gps() {
    let (app, _dir, _events) = test_app();
    let admin = basic_auth();
    assert_eq!(call(&app, Method::PUT, "/dav/foto.jpg", &admin, Body::from(jpeg_with_exif())).await.0, StatusCode::CREATED);
    assert_eq!(call(&app, Method::PUT, "/dav/notiz.txt", &admin, Body::from("hallo")).await.0, StatusCode::CREATED);

    let (st, _, body) = call(&app, Method::GET, "/api/image-meta?path=/foto.jpg", &admin, Body::empty()).await;
    assert_eq!(st, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let m: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!((m["width"].as_u64(), m["height"].as_u64()), (Some(480), Some(640)), "orientation 6 swaps the sides: {m}");
    assert_eq!(m["camera_make"], "Apple");
    assert_eq!(m["camera_model"], "Apple iPhone 15");
    assert_eq!(m["taken_at"], "2024-05-01T12:34:56");
    assert_eq!(m["exposure_time"], "1/250");
    assert_eq!(m["f_number"], 1.8);
    assert_eq!(m["iso"], 100);
    assert_eq!(m["focal_length"], 26.0);
    assert_eq!(m["flash"], false);
    let lat = m["gps"]["latitude"].as_f64().unwrap();
    let lon = m["gps"]["longitude"].as_f64().unwrap();
    assert!((lat - 48.137431).abs() < 1e-5, "{lat}");
    assert!((lon + 11.5755).abs() < 1e-5, "west is negative: {lon}");
    assert_eq!(m["gps"]["altitude"], 520.0);

    // Files without EXIF give an empty answer, folders and missing files 404.
    let (st, _, body) = call(&app, Method::GET, "/api/image-meta?path=/notiz.txt", &admin, Body::empty()).await;
    assert_eq!(st, StatusCode::OK);
    let m: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(m["gps"].is_null() && m["camera_make"].is_null());
    assert_eq!(call(&app, Method::GET, "/api/image-meta?path=/gibtsnicht.jpg", &admin, Body::empty()).await.0, StatusCode::NOT_FOUND);
    assert_eq!(call(&app, Method::GET, "/api/image-meta?path=/", &admin, Body::empty()).await.0, StatusCode::NOT_FOUND);
}
