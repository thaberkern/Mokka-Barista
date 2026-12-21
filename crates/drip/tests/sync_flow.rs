use std::fs;

use mokkabarista_boiler::{
    AppState, build_router, config::Config, events::EventDispatcher, storage::Storage,
};
use mokkabarista_drip::{dav::DavClient, sync::sync_once};

async fn start_boiler() -> (String, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("mokka_drip_boiler_{}", uuid::Uuid::new_v4()));
    let config = Config {
        bind_addr: "127.0.0.1:0".to_string(),
        data_dir: dir.clone(),
        auth_user: "admin".to_string(),
        auth_pass: "secret".to_string(),
        auth_token: "dev-token".to_string(),
        tus_max_size: 1024 * 1024,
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
    let app = build_router(AppState {
        config,
        storage,
        events: EventDispatcher::new(None, None),
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (format!("http://{addr}"), dir)
}

#[tokio::test]
async fn drip_bidirectional_sync_and_conflict_handling_work() {
    let (server_url, boiler_dir) = start_boiler().await;
    let local_dir = std::env::temp_dir().join(format!("mokka_drip_local_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(local_dir.join("notes")).unwrap();
    fs::write(local_dir.join("notes/local.txt"), b"from-local").unwrap();

    let client = DavClient::new(&server_url, "dev-token");

    // 1. Initial sync uploads local.txt
    let r1 = sync_once(&client, &local_dir).await.unwrap();
    assert_eq!(r1.uploaded, 1);
    assert_eq!(r1.downloaded, 0);

    // 2. Remote creates a new file -> second sync downloads it
    client
        .upload("/remote.txt", b"from-remote", None)
        .await
        .unwrap();
    let r2 = sync_once(&client, &local_dir).await.unwrap();
    assert_eq!(r2.downloaded, 1);
    assert_eq!(
        fs::read(local_dir.join("remote.txt")).unwrap(),
        b"from-remote"
    );

    // 3. Conflict: both local and remote edit /notes/local.txt
    fs::write(local_dir.join("notes/local.txt"), b"local-edit").unwrap();
    client
        .upload("/notes/local.txt", b"remote-edit", None)
        .await
        .unwrap();
    let r3 = sync_once(&client, &local_dir).await.unwrap();
    assert_eq!(r3.conflicts, 1);
    assert_eq!(
        fs::read(local_dir.join("notes/local.txt")).unwrap(),
        b"remote-edit"
    );
    let has_conflict_copy = fs::read_dir(local_dir.join("notes"))
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().contains(".conflict-"));
    assert!(has_conflict_copy);

    // 4. Local delete propagates to remote
    fs::remove_file(local_dir.join("remote.txt")).unwrap();
    let r4 = sync_once(&client, &local_dir).await.unwrap();
    assert_eq!(r4.deleted_remote, 1);
    assert!(client.download("/remote.txt").await.is_err());

    let _ = fs::remove_dir_all(local_dir);
    let _ = fs::remove_dir_all(boiler_dir);
}
