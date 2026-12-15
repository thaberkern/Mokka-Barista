use mokkabarista_core::ServiceInfo;
use mokkabarista_cupping::{AppState, build_router, config::Config, index::SearchIndex};
use reqwest::Client;

#[tokio::main]
async fn main() {
    let info = ServiceInfo {
        name: "mokkabarista-cupping",
        version: env!("CARGO_PKG_VERSION"),
    };
    let config = Config::from_env();
    let index =
        SearchIndex::open(&config.index_dir).expect("failed to initialize cupping search index");
    let bind_addr = config.bind_addr.clone();

    let app = build_router(AppState {
        config,
        index,
        client: Client::new(),
    });
    let listener = tokio::net::TcpListener::bind(&bind_addr)
        .await
        .expect("failed to bind cupping listener");

    println!("{} v{} listening on {}", info.name, info.version, bind_addr);
    axum::serve(listener, app)
        .await
        .expect("cupping server failed");
}
