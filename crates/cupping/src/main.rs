use mokkabarista_core::ServiceInfo;
use mokkabarista_cupping::{AppState, build_router, config::Config, worker};

#[tokio::main]
async fn main() {
    let info = ServiceInfo {
        name: "mokkabarista-cupping",
        version: env!("CARGO_PKG_VERSION"),
    };
    let config = Config::from_env();
    let bind_addr = config.bind_addr.clone();
    let state = AppState::open(config).expect("failed to initialize cupping state");
    worker::spawn_background_tasks(state.clone());

    let app = build_router(state);
    let listener = tokio::net::TcpListener::bind(&bind_addr)
        .await
        .expect("failed to bind cupping listener");

    println!("{} v{} listening on {}", info.name, info.version, bind_addr);
    axum::serve(listener, app)
        .await
        .expect("cupping server failed");
}
