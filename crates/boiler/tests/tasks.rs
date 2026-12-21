use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use http_body_util::BodyExt;
use mokkabarista_boiler::{
    AppState, build_router, config::Config, events::EventDispatcher, storage::Storage,
};
use tower::ServiceExt;
use uuid::Uuid;

fn test_app() -> (axum::Router, std::path::PathBuf, Storage) {
    let dir = std::env::temp_dir().join(format!("mokkabarista-tasks-test-{}", Uuid::new_v4()));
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
    let app = build_router(AppState {
        config,
        storage: storage.clone(),
        events,
    });
    (app, dir, storage)
}

fn auth(user: &str, pw: &str) -> String {
    format!("Basic {}", STANDARD.encode(format!("{user}:{pw}")))
}

async fn json_call(
    app: &axum::Router,
    method: Method,
    uri: &str,
    auth_hdr: &str,
    body: Option<serde_json::Value>,
) -> (StatusCode, serde_json::Value) {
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
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let json = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (status, json)
}

#[tokio::test]
async fn tasks_crud_sharing_smart_views_attachments_and_app_guard() {
    let (app, dir, storage) = test_app();
    let admin = auth("admin", "secret");

    // Create two regular users: alice & bob
    let (st, alice_u) = json_call(
        &app,
        Method::POST,
        "/api/admin/users",
        &admin,
        Some(serde_json::json!({"username":"alice","password":"pw1","role":"user"})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let alice_id = alice_u["id"].as_str().unwrap().to_string();
    let alice = auth("alice", "pw1");

    let (st, bob_u) = json_call(
        &app,
        Method::POST,
        "/api/admin/users",
        &admin,
        Some(serde_json::json!({"username":"bob","password":"pw2","role":"user"})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let bob_id = bob_u["id"].as_str().unwrap().to_string();
    let bob = auth("bob", "pw2");

    // Alice creates a private Drive file
    let (alice_node, _) = storage
        .put_file_owned("/alice-secret.txt", b"secret", Some("text/plain"), None, &alice_id)
        .unwrap();

    // Alice creates two task lists
    let (st, list1) = json_call(
        &app,
        Method::POST,
        "/api/tasks/lists",
        &alice,
        Some(serde_json::json!({"name":"Shopping","color":"#3EE6B0"})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let list1_id = list1["id"].as_str().unwrap().to_string();

    let (st, list2) = json_call(
        &app,
        Method::POST,
        "/api/tasks/lists",
        &alice,
        Some(serde_json::json!({"name":"Home","color":"#0B2545"})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let list2_id = list2["id"].as_str().unwrap().to_string();

    // Invalid due_date rejected
    let (st, _) = json_call(
        &app,
        Method::POST,
        "/api/tasks",
        &alice,
        Some(serde_json::json!({"list_id": list1_id, "title": "Bad date", "due_date": "2026-02-30"})),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Invalid assignee (bob has no access yet) rejected
    let (st, _) = json_call(
        &app,
        Method::POST,
        "/api/tasks",
        &alice,
        Some(serde_json::json!({"list_id": list1_id, "title": "Assign bob", "assignee_id": bob_id})),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Alice creates a task with tags, overdue date, and her private Drive attachment
    let (st, task1) = json_call(
        &app,
        Method::POST,
        "/api/tasks",
        &alice,
        Some(serde_json::json!({
            "list_id": list1_id,
            "title": "Buy espresso beans",
            "description": "See https://roaster.example/beans",
            "priority": "high",
            "due_date": "2020-01-01",
            "assignee_id": alice_id,
            "tags": ["  Coffee ", "coffee", "Errands"],
            "attachments": [alice_node.id]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let task1_id = task1["id"].as_str().unwrap().to_string();
    assert_eq!(task1["tags"].as_array().unwrap().len(), 2);
    assert_eq!(task1["attachments"][0]["accessible"], true);
    assert_eq!(task1["attachments"][0]["name"], "alice-secret.txt");

    // Share list1 with bob as READ
    let (st, share_r) = json_call(
        &app,
        Method::POST,
        &format!("/api/tasks/lists/{list1_id}/shares"),
        &alice,
        Some(serde_json::json!({"target_kind":"user","target_id":bob_id,"perm":"read"})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let _share_id = share_r["id"].as_str().unwrap().to_string();

    // Bob can read list1 tasks, but Alice's private attachment MUST NOT leak metadata!
    let (st, bob_tasks) = json_call(
        &app,
        Method::GET,
        &format!("/api/tasks?list_id={list1_id}"),
        &bob,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(bob_tasks.as_array().unwrap().len(), 1);
    assert_eq!(bob_tasks[0]["attachments"][0]["accessible"], false);
    assert!(bob_tasks[0]["attachments"][0]["name"].is_null());
    assert!(bob_tasks[0]["attachments"][0]["path"].is_null());

    // Bob with READ cannot create or modify tasks or delete list
    let (st, _) = json_call(
        &app,
        Method::POST,
        "/api/tasks",
        &bob,
        Some(serde_json::json!({"list_id": list1_id, "title": "Milk"})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = json_call(
        &app,
        Method::DELETE,
        &format!("/api/tasks/lists/{list1_id}"),
        &bob,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Put bob in group g_write and share list1 to g_write with WRITE -> WRITE wins over READ!
    let (_, grp) = json_call(
        &app,
        Method::POST,
        "/api/admin/groups",
        &admin,
        Some(serde_json::json!({"name":"writers"})),
    )
    .await;
    let grp_id = grp["id"].as_str().unwrap().to_string();
    let _ = json_call(
        &app,
        Method::POST,
        &format!("/api/admin/groups/{grp_id}/members"),
        &admin,
        Some(serde_json::json!({"user_id": bob_id})),
    )
    .await;
    let (st, _) = json_call(
        &app,
        Method::POST,
        &format!("/api/tasks/lists/{list1_id}/shares"),
        &alice,
        Some(serde_json::json!({"target_kind":"group","target_id":grp_id,"perm":"write"})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    // Bob can now create a task in list1, but NOT attach alice's private file (403)
    let (st, _) = json_call(
        &app,
        Method::POST,
        "/api/tasks",
        &bob,
        Some(serde_json::json!({"list_id": list1_id, "title": "Sneak", "attachments": [alice_node.id]})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    let (st, bob_task) = json_call(
        &app,
        Method::POST,
        "/api/tasks",
        &bob,
        Some(serde_json::json!({"list_id": list1_id, "title": "Oat milk", "assignee_id": bob_id})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let bob_task_id = bob_task["id"].as_str().unwrap().to_string();

    // Bob cannot move task into list2 (no write access on list2)
    let (st, _) = json_call(
        &app,
        Method::PATCH,
        &format!("/api/tasks/{bob_task_id}"),
        &bob,
        Some(serde_json::json!({"list_id": list2_id})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Smart views & search & tag filter for alice
    let (st, overdue) = json_call(&app, Method::GET, "/api/tasks?view=overdue", &alice, None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(overdue.as_array().unwrap().len(), 1);

    let (st, searched) = json_call(&app, Method::GET, "/api/tasks?q=espresso&tag=coffee&priority=high", &alice, None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(searched.as_array().unwrap().len(), 1);

    let (st, tags) = json_call(&app, Method::GET, "/api/tasks/tags", &alice, None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(tags.as_array().unwrap().len(), 2);

    // Complete task1 and verify completed smart view
    let (st, done) = json_call(
        &app,
        Method::PATCH,
        &format!("/api/tasks/{task1_id}"),
        &alice,
        Some(serde_json::json!({"completed": true})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(done["completed"], true);

    let (st, comp_list) = json_call(&app, Method::GET, "/api/tasks?view=completed", &alice, None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(comp_list.as_array().unwrap().len(), 1);

    // App guard: disable `tasks` for group `writers` (bob's only group) -> bob gets 403 on /api/tasks*
    let (st, _) = json_call(
        &app,
        Method::PUT,
        &format!("/api/admin/groups/{grp_id}/apps/tasks"),
        &admin,
        Some(serde_json::json!({"enabled": false})),
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    let (st, _) = json_call(&app, Method::GET, "/api/tasks/lists", &bob, None).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = json_call(&app, Method::GET, "/api/tasks", &bob, None).await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Delete list1 cascades tasks & shares
    let (st, _) = json_call(&app, Method::DELETE, &format!("/api/tasks/lists/{list1_id}"), &alice, None).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (st, all_after) = json_call(&app, Method::GET, "/api/tasks?view=all&completed=all", &alice, None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(all_after.as_array().unwrap().is_empty());

    let _ = std::fs::remove_dir_all(dir);
}
