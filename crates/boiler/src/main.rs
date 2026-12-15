use mokkabarista_boiler::{
    AppState, build_router, config::Config, events::EventDispatcher, storage::Storage,
};
use mokkabarista_core::ServiceInfo;

#[tokio::main]
async fn main() {
    let info = ServiceInfo {
        name: "mokkabarista-boiler",
        version: env!("CARGO_PKG_VERSION"),
    };
    let config = Config::from_env();
    let storage = Storage::open(&config.data_dir).expect("failed to initialize boiler storage");
    storage
        .ensure_seed_admin(&config.auth_user, &config.auth_pass)
        .expect("failed to seed admin user");
    let events = EventDispatcher::new(config.ristretto_url.clone(), config.cupping_url.clone());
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

    let app = build_router(AppState {
        config,
        storage,
        events,
    });
    let listener = tokio::net::TcpListener::bind(&bind_addr)
        .await
        .expect("failed to bind boiler listener");

    println!("{} v{} listening on {}", info.name, info.version, bind_addr);
    axum::serve(listener, app)
        .await
        .expect("boiler server failed");
}
