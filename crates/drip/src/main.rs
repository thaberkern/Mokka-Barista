use std::path::PathBuf;
use std::time::Duration;

use clap::{Parser, Subcommand};
use mokkabarista_core::ServiceInfo;
use mokkabarista_drip::{dav::DavClient, state::SyncState, sync::sync_once};

#[derive(Parser)]
#[command(name = "drip", version, about = "Mokka Barista desktop sync client")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Synchronize a local directory against mokkabarista-boiler
    Sync {
        #[arg(long, env = "DRIP_LOCAL_DIR")]
        local_dir: PathBuf,
        #[arg(long, env = "BOILER_URL", default_value = "http://localhost:8080")]
        server_url: String,
        #[arg(long, env = "AUTH_TOKEN", default_value = "dev-token")]
        token: String,
        #[arg(long, default_value_t = false)]
        watch: bool,
        #[arg(long, default_value_t = 5)]
        interval: u64,
    },
    /// Show local sync state summary
    Status {
        #[arg(long, env = "DRIP_LOCAL_DIR")]
        local_dir: PathBuf,
    },
}

#[tokio::main]
async fn main() {
    let info = ServiceInfo {
        name: "mokkabarista-drip",
        version: env!("CARGO_PKG_VERSION"),
    };
    let cli = Cli::parse();

    match cli.command {
        Commands::Sync {
            local_dir,
            server_url,
            token,
            watch,
            interval,
        } => {
            let client = DavClient::new(&server_url, &token);
            println!(
                "{} v{} syncing {:?} <-> {}",
                info.name, info.version, local_dir, server_url
            );
            loop {
                match sync_once(&client, &local_dir).await {
                    Ok(report) => println!("sync ok: {:?}", report),
                    Err(err) => eprintln!("sync error: {err}"),
                }
                if !watch {
                    break;
                }
                tokio::time::sleep(Duration::from_secs(interval)).await;
            }
        }
        Commands::Status { local_dir } => {
            let state = SyncState::load(&local_dir).expect("failed to load sync state");
            println!(
                "{} v{} tracked entries: {}",
                info.name,
                info.version,
                state.entries.len()
            );
            for (path, entry) in state.entries {
                println!(
                    "  {} ({}, {} B, etag={})",
                    path,
                    if entry.is_dir { "dir" } else { "file" },
                    entry.size,
                    entry.remote_etag
                );
            }
        }
    }
}
