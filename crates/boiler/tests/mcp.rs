use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
    routing::get,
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

async fn json_req(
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

async fn mcp_call(app: &Router, pat: &str, method: &str, params: Value) -> (StatusCode, Value) {
    json_req(
        app,
        Method::POST,
        "/mcp",
        &format!("Bearer {pat}"),
        Some(json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": method,
            "params": params
        })),
    )
    .await
}

#[tokio::test]
async fn mcp_pats_discovery_drive_tasks_and_audit_work() {
    // Mock cupping for drive_search & drive_read_file (PDF extracted text)
    let cupping = Router::new()
        .route(
            "/extracted/{node_id}",
            get(|axum::extract::Path(node_id): axum::extract::Path<String>| async move {
                axum::Json(json!({
                    "node_id": node_id,
                    "etag": "e1",
                    "body": "Extracted PDF invoice #42",
                    "ocr_text": "",
                    "photo_text": "",
                    "error": null
                }))
            }),
        )
        .route(
            "/search",
            get(|| async {
                axum::Json(json!({
                    "hits": [
                        {"node_id": "nonexistent-private", "path": "/secret.txt", "name": "secret.txt", "score": 2.0}
                    ]
                }))
            }),
        );
    let c_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let c_addr = c_listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(c_listener, cupping).await.unwrap() });

    let dir = std::env::temp_dir().join(format!("mokkabarista-mcp-test-{}", Uuid::new_v4()));
    let config = Config {
        bind_addr: "127.0.0.1:0".to_string(),
        data_dir: dir.clone(),
        auth_user: "admin".to_string(),
        auth_pass: "secret".to_string(),
        auth_token: "tok123".to_string(),
        tus_max_size: 16 * 1024 * 1024,
        cupping_url: Some(format!("http://{c_addr}")),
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

    // Create user alice
    let (st, alice_u) = json_req(
        &app,
        Method::POST,
        "/api/admin/users",
        &admin,
        Some(json!({"username": "alice", "password": "pw1", "role": "user"})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let alice_id = alice_u["id"].as_str().unwrap().to_string();
    let alice = auth("alice", "pw1");

    // GET /mcp -> 405
    let (st, _) = json_req(&app, Method::GET, "/mcp", &alice, None).await;
    assert_eq!(st, StatusCode::METHOD_NOT_ALLOWED);

    // Alice creates a read-only drive PAT
    let (st, ro_tok) = json_req(
        &app,
        Method::POST,
        "/api/tokens",
        &alice,
        Some(json!({"name": "Reader", "scopes": ["drive:read"], "expires_in_days": 30})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let ro_secret = ro_tok["secret"].as_str().unwrap().to_string();
    let ro_id = ro_tok["token"]["id"].as_str().unwrap().to_string();
    assert!(ro_secret.starts_with("mb_pat_"));

    // initialize + ping
    let (st, init) = mcp_call(&app, &ro_secret, "initialize", json!({})).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(init["result"]["serverInfo"]["name"], "mokka-barista");

    let (st, _) = mcp_call(&app, &ro_secret, "ping", json!({})).await;
    assert_eq!(st, StatusCode::OK);

    // tools/list for drive:read shows only drive read tools (5 tools, no write, no tasks)
    let (st, list_res) = mcp_call(&app, &ro_secret, "tools/list", json!({})).await;
    assert_eq!(st, StatusCode::OK);
    let tools = list_res["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"drive_list"));
    assert!(names.contains(&"drive_read_file"));
    assert!(!names.contains(&"drive_write_file"));
    assert!(!names.contains(&"tasks_list_lists"));

    // Calling drive_write_file with read-only token fails with isError=true
    let (st, call_res) = mcp_call(
        &app,
        &ro_secret,
        "tools/call",
        json!({"name": "drive_write_file", "arguments": {"path": "/x.txt", "content": "hi"}}),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(call_res["result"]["isError"], true);

    // Create full-scope PAT for alice (drive + tasks read/write)
    let (st, rw_tok) = json_req(
        &app,
        Method::POST,
        "/api/tokens",
        &alice,
        Some(json!({
            "name": "Agent",
            "scopes": ["drive:read", "drive:write", "tasks:read", "tasks:write"]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let rw_secret = rw_tok["secret"].as_str().unwrap().to_string();

    // drive_write_file -> emits FileUpserted
    let (st, wr) = mcp_call(
        &app,
        &rw_secret,
        "tools/call",
        json!({"name": "drive_write_file", "arguments": {"path": "/notes.txt", "content": "Hello MCP world!"}}),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(wr["result"]["isError"], false);
    assert!(rx.try_recv().is_ok());

    // drive_read_file (UTF-8)
    let (st, rd) = mcp_call(
        &app,
        &rw_secret,
        "tools/call",
        json!({"name": "drive_read_file", "arguments": {"path": "/notes.txt"}}),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(rd["result"]["content"][0]["text"], "Hello MCP world!");

    // drive_read_file for PDF via mock cupping /extracted/{id}
    let _ = storage
        .put_file_owned("/invoice.pdf", b"%PDF-1.4", Some("application/pdf"), None, &alice_id)
        .unwrap();
    let (st, pdf_rd) = mcp_call(
        &app,
        &rw_secret,
        "tools/call",
        json!({"name": "drive_read_file", "arguments": {"path": "/invoice.pdf"}}),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(pdf_rd["result"]["content"][0]["text"], "Extracted PDF invoice #42");

    // drive_search filters out inaccessible hits
    let (st, sr) = mcp_call(
        &app,
        &rw_secret,
        "tools/call",
        json!({"name": "drive_search", "arguments": {"q": "secret"}}),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let sr_json: Value = serde_json::from_str(sr["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(sr_json["hits"].as_array().unwrap().is_empty());

    // drive_trash moves /notes.txt to trash
    let (st, tr) = mcp_call(
        &app,
        &rw_secret,
        "tools/call",
        json!({"name": "drive_trash", "arguments": {"path": "/notes.txt"}}),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(tr["result"]["isError"], false);

    // Tasks tools: create list via REST, then create/search/update/delete via MCP
    let (_, list_obj) = json_req(
        &app,
        Method::POST,
        "/api/tasks/lists",
        &alice,
        Some(json!({"name": "Inbox"})),
    )
    .await;
    let list_id = list_obj["id"].as_str().unwrap().to_string();

    let (st, tc) = mcp_call(
        &app,
        &rw_secret,
        "tools/call",
        json!({"name": "tasks_create", "arguments": {"list_id": list_id, "title": "Review PR", "priority": "high"}}),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(tc["result"]["isError"], false);
    let created_task: Value =
        serde_json::from_str(tc["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    let task_id = created_task["id"].as_str().unwrap().to_string();

    let (st, tu) = mcp_call(
        &app,
        &rw_secret,
        "tools/call",
        json!({"name": "tasks_update", "arguments": {"task_id": task_id, "completed": true}}),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(tu["result"]["isError"], false);

    let (st, td) = mcp_call(
        &app,
        &rw_secret,
        "tools/call",
        json!({"name": "tasks_delete", "arguments": {"task_id": task_id}}),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(td["result"]["isError"], false);

    // Audit log: alice sees her own entries, admin sees global entries
    let (st, my_audit) = json_req(&app, Method::GET, "/api/mcp/audit", &alice, None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(my_audit.as_array().unwrap().len() >= 8);

    let (st, adm_audit) = json_req(&app, Method::GET, "/api/admin/mcp/audit", &admin, None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(adm_audit.as_array().unwrap().len() >= 8);

    // Group disables `tasks` -> tasks_* disappear from tools/list even though token has tasks:write
    let (_, grp) = json_req(
        &app,
        Method::POST,
        "/api/admin/groups",
        &admin,
        Some(json!({"name": "restricted"})),
    )
    .await;
    let grp_id = grp["id"].as_str().unwrap().to_string();
    let _ = json_req(
        &app,
        Method::POST,
        &format!("/api/admin/groups/{grp_id}/members"),
        &admin,
        Some(json!({"user_id": alice_id})),
    )
    .await;
    let (st, _) = json_req(
        &app,
        Method::PUT,
        &format!("/api/admin/groups/{grp_id}/apps/tasks"),
        &admin,
        Some(json!({"enabled": false})),
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    let (_, list_res2) = mcp_call(&app, &rw_secret, "tools/list", json!({})).await;
    let names2: Vec<&str> = list_res2["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert!(!names2.contains(&"tasks_create"));

    // Group disables `mcp` -> /mcp returns 403 for alice
    let (st, _) = json_req(
        &app,
        Method::PUT,
        &format!("/api/admin/groups/{grp_id}/apps/mcp"),
        &admin,
        Some(json!({"enabled": false})),
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (st, _) = mcp_call(&app, &rw_secret, "ping", json!({})).await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Revoke ro_tok -> 401
    let (st, _) = json_req(&app, Method::DELETE, &format!("/api/tokens/{ro_id}"), &alice, None).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (st, _) = mcp_call(&app, &ro_secret, "ping", json!({})).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);

    let _ = std::fs::remove_dir_all(dir);
}

async fn raw_req(app: &Router, method: &str, uri: &str, auth_hdr: &str, extra: &[(&str, &str)], body: &str) -> (StatusCode, Vec<u8>) {
    let mut req = Request::builder()
        .method(Method::from_bytes(method.as_bytes()).unwrap())
        .uri(uri)
        .header(header::AUTHORIZATION, auth_hdr);
    for (k, v) in extra {
        req = req.header(*k, *v);
    }
    let res = app.clone().oneshot(req.body(Body::from(body.to_string())).unwrap()).await.unwrap();
    let st = res.status();
    (st, res.into_body().collect().await.unwrap().to_bytes().to_vec())
}

/// MCP and WebDAV may not create, move or copy anything into a folder the
/// user cannot write to, and may not reach the trash through `//.trash`.
#[tokio::test]
async fn write_targets_in_foreign_folders_are_refused() {
    let dir = std::env::temp_dir().join(format!("mokkabarista-mcp-acl-{}", Uuid::new_v4()));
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
    storage.ensure_seed_admin(&config.auth_user, &config.auth_pass).unwrap();
    let events = EventDispatcher::new(None, None);
    let app = build_router(AppState { config, storage: storage.clone(), events });
    let admin = auth("admin", "secret");

    let (st, _) = json_req(
        &app,
        Method::POST,
        "/api/admin/users",
        &admin,
        Some(json!({"username": "mallory", "password": "pw9", "role": "user"})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let mallory = auth("mallory", "pw9");

    // The admin's private folder, and a folder of mallory's own.
    assert_eq!(raw_req(&app, "MKCOL", "/dav/Privat", &admin, &[], "").await.0, StatusCode::CREATED);
    assert_eq!(raw_req(&app, "PUT", "/dav/Privat/geheim.txt", &admin, &[], "geheim").await.0, StatusCode::CREATED);
    assert_eq!(raw_req(&app, "MKCOL", "/dav/Mein", &mallory, &[], "").await.0, StatusCode::CREATED);
    assert_eq!(raw_req(&app, "PUT", "/dav/Mein/notiz.txt", &mallory, &[], "n").await.0, StatusCode::CREATED);

    let (_, tok) = json_req(
        &app,
        Method::POST,
        "/api/tokens",
        &mallory,
        Some(json!({"name": "Agent", "scopes": ["drive:read", "drive:write"]})),
    )
    .await;
    let pat = tok["secret"].as_str().unwrap().to_string();
    let tool = |name: &'static str, args: Value| {
        let app = app.clone();
        let pat = pat.clone();
        async move {
            let (st, res) = mcp_call(&app, &pat, "tools/call", json!({"name": name, "arguments": args})).await;
            assert_eq!(st, StatusCode::OK);
            res["result"]["isError"] == true
        }
    };

    // MCP: no folder, file or move target inside the admin's folder.
    assert!(tool("drive_mkdir", json!({"path": "/Privat/eingeschleust"})).await, "mkdir in foreign folder");
    assert!(storage.get_node("/Privat/eingeschleust").is_err());
    assert!(tool("drive_write_file", json!({"path": "/Privat/neu.txt", "content": "x"})).await);
    assert!(tool("drive_move", json!({"src": "/Mein/notiz.txt", "dst": "/Privat/notiz.txt"})).await, "move into foreign folder");
    assert!(storage.get_node("/Mein/notiz.txt").is_ok());
    // Paths that only name the trash after normalizing.
    assert!(tool("drive_write_file", json!({"path": "//.trash/x.txt", "content": "x"})).await);
    assert!(tool("drive_mkdir", json!({"path": "/./.trash/y"})).await);
    // In her own folder everything still works.
    assert!(!tool("drive_mkdir", json!({"path": "/Mein/Unterordner"})).await);
    assert!(!tool("drive_move", json!({"src": "/Mein/notiz.txt", "dst": "/Mein/Unterordner/notiz.txt"})).await);

    // WebDAV MOVE and COPY check the destination as well.
    let dest = |p: &str| format!("http://localhost/dav{p}");
    let to_foreign = dest("/Privat/n.txt");
    let onto_foreign = dest("/Privat/geheim.txt");
    for (m, d) in [("MOVE", &to_foreign), ("COPY", &to_foreign), ("COPY", &onto_foreign)] {
        let (st, _) = raw_req(&app, m, "/dav/Mein/Unterordner/notiz.txt", &mallory, &[("destination", d.as_str()), ("overwrite", "T")], "").await;
        assert_eq!(st, StatusCode::FORBIDDEN, "{m} to {d}");
    }
    let (_, body) = raw_req(&app, "GET", "/dav/Privat/geheim.txt", &admin, &[], "").await;
    assert_eq!(body, b"geheim");
    let own = dest("/Mein/kopie.txt");
    let (st, _) = raw_req(&app, "COPY", "/dav/Mein/Unterordner/notiz.txt", &mallory, &[("destination", own.as_str())], "").await;
    assert_eq!(st, StatusCode::CREATED);

    let _ = std::fs::remove_dir_all(dir);
}
