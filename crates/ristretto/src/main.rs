use mokkabarista_core::ServiceInfo;
use mokkabarista_ristretto::{AppState, build_router, cache::ThumbnailCache, config::Config};
use reqwest::Client;

#[tokio::main]
async fn main() {
    let info = ServiceInfo {
        name: "mokkabarista-ristretto",
        version: env!("CARGO_PKG_VERSION"),
    };
    let config = Config::from_env();
    let cache =
        ThumbnailCache::open(&config.cache_dir).expect("failed to initialize ristretto cache");
    let bind_addr = config.bind_addr.clone();

    let app = build_router(AppState {
        config,
        cache,
        client: Client::new(),
    });
    let listener = tokio::net::TcpListener::bind(&bind_addr)
        .await
        .expect("failed to bind ristretto listener");

    println!("{} v{} listening on {}", info.name, info.version, bind_addr);
    axum::serve(listener, app)
        .await
        .expect("ristretto server failed");
}
