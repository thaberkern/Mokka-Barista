use mokkabarista_core::ServiceInfo;
use mokkabarista_crema::{AppState, build_router, config::Config};
use reqwest::Client;

#[tokio::main]
async fn main() {
    let info = ServiceInfo {
        name: "mokkabarista-crema",
        version: env!("CARGO_PKG_VERSION"),
    };
    let config = Config::from_env();
    let bind_addr = config.bind_addr.clone();

    let app = build_router(AppState {
        config,
        client: Client::new(),
    });
    let listener = tokio::net::TcpListener::bind(&bind_addr)
        .await
        .expect("failed to bind crema listener");

    println!("{} v{} listening on {}", info.name, info.version, bind_addr);
    // The peer address is passed on to boiler for the login rate limit.
    axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>())
        .await
        .expect("crema server failed");
}
