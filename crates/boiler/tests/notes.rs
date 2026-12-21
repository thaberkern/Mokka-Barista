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
use tokio::sync::mpsc;
use tower::ServiceExt;
use uuid::Uuid;

fn auth(user: &str, pw: &str) -> String {
    format!("Basic {}", STANDARD.encode(format!("{user}:{pw}")))
}

async fn json_call(
    app: &Router,
    method: Method,
    uri: &str,
    auth_hdr: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut req = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::AUTHORIZATION, auth_hdr);
    let b = if let Some(val) = body {
        req = req.header(header::CONTENT_TYPE, "application/json");
        Body::from(val.to_string())
    } else {
        Body::empty()
    };
    let res = app.clone().oneshot(req.body(b).unwrap()).await.unwrap();
    let st = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let v = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (st, v)
}

#[tokio::test]
async fn notes_crud_fts5_locking_shares_assets_trash_export_and_mcp_work() {
    let dir = std::env::temp_dir().join(format!("mokkabarista-notes-test-{}", Uuid::new_v4()));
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
    let (tx, mut rx) = mpsc::unbounded_channel();
    let events = EventDispatcher::new(None, None).with_test_sink(tx);
    let app = build_router(AppState {
        config,
        storage: storage.clone(),
        events,
    });

    let admin = auth("admin", "secret");
    let (_, alice_u) = json_call(
        &app,
        Method::POST,
        "/api/admin/users",
        &admin,
        Some(json!({"username":"alice","password":"pw1","role":"user"})),
    )
    .await;
    let alice_id = alice_u["id"].as_str().unwrap().to_string();
    let alice = auth("alice", "pw1");

    let (_, bob_u) = json_call(
        &app,
        Method::POST,
        "/api/admin/users",
        &admin,
        Some(json!({"username":"bob","password":"pw2","role":"user"})),
    )
    .await;
    let bob_id = bob_u["id"].as_str().unwrap().to_string();
    let bob = auth("bob", "pw2");

    // Create folder & note
    let (st, folder) = json_call(
        &app,
        Method::POST,
        "/api/notes/folders",
        &alice,
        Some(json!({"name": "Reisen"})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let folder_id = folder["id"].as_str().unwrap().to_string();

    let (st, note) = json_call(
        &app,
        Method::POST,
        "/api/notes",
        &alice,
        Some(json!({
            "folder_id": folder_id,
            "content": "# München Trip #urlaub\n\n- [ ] Zug buchen\n- [x] Hotel",
            "pinned": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let note_id = note["summary"]["id"].as_str().unwrap().to_string();
    assert_eq!(note["summary"]["version"], 1);
    assert!(dir.join("notes").join(format!("{note_id}.md")).exists());
    // Must NOT appear in Drive nodes
    assert!(storage.list_all_files().unwrap().is_empty());

    // FTS5 search with diacritics folding ("munchen") + tag filter
    let (st, found) = json_call(&app, Method::GET, "/api/notes?q=munchen&tag=urlaub", &alice, None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(found.as_array().unwrap().len(), 1);

    // Optimistic locking: PUT with stale version -> 409 Conflict
    let (st, updated) = json_call(
        &app,
        Method::PUT,
        &format!("/api/notes/{note_id}"),
        &alice,
        Some(json!({"content": "# München Trip #urlaub\n\n- [x] Zug buchen", "expected_version": 1})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(updated["summary"]["version"], 2);

    let (st, _) = json_call(
        &app,
        Method::PUT,
        &format!("/api/notes/{note_id}"),
        &alice,
        Some(json!({"content": "stale write", "expected_version": 1})),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);

    // Upload image asset: SVG rejected (400), PNG accepted (201)
    let res = app
        .clone()
        .oneshot(
            Request::post(format!("/api/notes/{note_id}/assets"))
                .header(header::AUTHORIZATION, &alice)
                .body(Body::from("<svg></svg>"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    let res = app
        .clone()
        .oneshot(
            Request::post(format!("/api/notes/{note_id}/assets"))
                .header(header::AUTHORIZATION, &alice)
                .body(Body::from(b"\x89PNG\r\n\x1a\nFAKEPNG".to_vec()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let asset: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let asset_url = asset["url"].as_str().unwrap().to_string();

    // Bob has no access to note or asset yet -> 403
    let (st, _) = json_call(&app, Method::GET, &format!("/api/notes/{note_id}"), &bob, None).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let res = app
        .clone()
        .oneshot(Request::get(&asset_url).header(header::AUTHORIZATION, &bob).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // Share folder with bob as READ -> bob can read note & asset, but cannot write (403)
    let (st, _) = json_call(
        &app,
        Method::POST,
        &format!("/api/notes/folders/{folder_id}/shares"),
        &alice,
        Some(json!({"target_kind":"user","target_id":bob_id,"perm":"read"})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    let (st, _) = json_call(&app, Method::GET, &format!("/api/notes/{note_id}"), &bob, None).await;
    assert_eq!(st, StatusCode::OK);
    let res = app
        .clone()
        .oneshot(Request::get(&asset_url).header(header::AUTHORIZATION, &bob).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let (st, _) = json_call(
        &app,
        Method::PUT,
        &format!("/api/notes/{note_id}"),
        &bob,
        Some(json!({"content": "hijack"})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Export note to Drive -> creates .md in Drive and emits FileUpserted
    let (st, exp) = json_call(
        &app,
        Method::POST,
        &format!("/api/notes/{note_id}/export-drive"),
        &alice,
        Some(json!({"path": "/exported-trip.md"})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(exp["path"], "/exported-trip.md");
    assert!(rx.try_recv().is_ok());

    // Exporting onto a file of another user (here: the admin's, in the
    // shared root folder) is refused and leaves the file untouched.
    let res = app
        .clone()
        .oneshot(
            Request::put("/dav/admin-plan.md")
                .header(header::AUTHORIZATION, &admin)
                .body(Body::from("admin content"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    for target in ["/admin-plan.md", "/admin-plan", "//.trash/x.md"] {
        let (st, _) = json_call(
            &app,
            Method::POST,
            &format!("/api/notes/{note_id}/export-drive"),
            &alice,
            Some(json!({ "path": target })),
        )
        .await;
        assert_eq!(st, StatusCode::FORBIDDEN, "export to {target}");
    }
    let res = app
        .clone()
        .oneshot(Request::get("/dav/admin-plan.md").header(header::AUTHORIZATION, &admin).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(&res.into_body().collect().await.unwrap().to_bytes()[..], b"admin content");

    // MCP notes_* tools with notes:read + notes:write PAT
    let (st, pat) = json_call(
        &app,
        Method::POST,
        "/api/tokens",
        &alice,
        Some(json!({"name": "NotesAgent", "scopes": ["notes:read", "notes:write"]})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let secret = pat["secret"].as_str().unwrap().to_string();
    let (st, mcp_search) = json_call(
        &app,
        Method::POST,
        "/mcp",
        &format!("Bearer {secret}"),
        Some(json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {"name": "notes_search", "arguments": {"q": "munchen"}}
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(mcp_search["result"]["isError"], false);

    // Soft delete -> trash -> restore -> purge removes .md and asset on disk
    let (st, _) = json_call(&app, Method::DELETE, &format!("/api/notes/{note_id}"), &alice, None).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (st, trash) = json_call(&app, Method::GET, "/api/notes?view=trash", &alice, None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(trash.as_array().unwrap().len(), 1);

    let (st, _) = json_call(&app, Method::POST, &format!("/api/notes/{note_id}/restore"), &alice, None).await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    let (st, _) = json_call(&app, Method::DELETE, &format!("/api/notes/{note_id}/purge"), &alice, None).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    assert!(!dir.join("notes").join(format!("{note_id}.md")).exists());

    // App guard: disable `notes` for alice's group -> 403
    let (_, grp) = json_call(&app, Method::POST, "/api/admin/groups", &admin, Some(json!({"name": "no-notes"}))).await;
    let grp_id = grp["id"].as_str().unwrap().to_string();
    let _ = json_call(&app, Method::POST, &format!("/api/admin/groups/{grp_id}/members"), &admin, Some(json!({"user_id": alice_id}))).await;
    let (st, _) = json_call(&app, Method::PUT, &format!("/api/admin/groups/{grp_id}/apps/notes"), &admin, Some(json!({"enabled": false}))).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (st, _) = json_call(&app, Method::GET, "/api/notes", &alice, None).await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    let _ = std::fs::remove_dir_all(dir);
}
