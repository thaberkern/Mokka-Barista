use mokkabarista_boiler::{
    AppState, build_router, config::Config, events::EventDispatcher, storage::Storage,
};
use mokkabarista_core::ServiceInfo;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = mokkabarista_boiler::cli::maybe_run_cli(&args).await {
        std::process::exit(code);
    }

    mokkabarista_boiler::health::init_start_time();
    let info = ServiceInfo {
        name: "mokkabarista-boiler",
        version: env!("CARGO_PKG_VERSION"),
    };
    let config = Config::from_env();
    let storage = Storage::open(&config.data_dir).expect("failed to initialize boiler storage");
    storage
        .ensure_seed_admin(&config.auth_user, &config.auth_pass)
        .expect("failed to seed admin user");
    let events = EventDispatcher::new(config.ristretto_url.clone(), config.cupping_url.clone())
        .with_storage(storage.clone());
    if let Ok(existing_files) = storage.list_all_files() {
        for node in existing_files {
            events.emit(mokkabarista_core::events::JobEvent::FileUpserted {
                node_id: node.id,
                path: node.path,
                content_type: node.content_type,
                size: node.size,
                etag: node.etag,
            });
        }
    }
    let bind_addr = config.bind_addr.clone();

    // One-time background backfill for image media metadata (taken_at, width, height)
    let backfill_store = storage.clone();
    tokio::spawn(async move {
        loop {
            let s = backfill_store.clone();
            let done = tokio::task::spawn_blocking(move || s.backfill_media_meta_batch(50))
                .await
                .unwrap_or(0);
            if done == 0 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    });

    // Purge trash items older than the retention period, now and every 6 h.
    let janitor = storage.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(6 * 3600));
        loop {
            tick.tick().await;
            let cutoff = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0)
                - mokkabarista_boiler::storage::TRASH_RETENTION_SECS;
            let store = janitor.clone();
            if let Ok(Ok(n)) = tokio::task::spawn_blocking(move || store.purge_expired_trash(cutoff)).await {
                if n > 0 {
                    println!("trash: purged {n} expired item(s)");
                }
            }
            let audit_days: u64 = std::env::var("MCP_AUDIT_RETENTION_DAYS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(90);
            let store2 = janitor.clone();
            let _ = tokio::task::spawn_blocking(move || store2.purge_old_mcp_audit(audit_days)).await;
            let store3 = janitor.clone();
            let _ = tokio::task::spawn_blocking(move || {
                mokkabarista_boiler::notes::purge_expired_notes(&store3, cutoff)
            })
            .await;
            let store4 = janitor.clone();
            let _ = tokio::task::spawn_blocking(move || store4.purge_expired_sessions()).await;
        }
    });

    let app = build_router(AppState {
        config,
        storage,
        events,
    });
    let listener = tokio::net::TcpListener::bind(&bind_addr)
        .await
        .expect("failed to bind boiler listener");

    println!("{} v{} listening on {}", info.name, info.version, bind_addr);
    // The peer address feeds the login rate limit (see auth::client_ip).
    axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>())
        .await
        .expect("boiler server failed");
}
