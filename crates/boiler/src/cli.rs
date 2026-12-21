use std::fs;
use std::io::IsTerminal;
use std::path::Path;
use std::time::Duration;

use mokkabarista_core::health::{
    CleanupUploadsResult, HealthLevel, RebuildIndexResult, RebuildVisualResult, RetryIndexResult,
    SystemHealthReport,
};
use reqwest::Client;

/// Runs a CLI subcommand if arguments were passed (`health`, `repair ...`).
/// Returns `Some(exit_code)` if a subcommand was handled, or `None` to start the HTTP server.
pub async fn maybe_run_cli(args: &[String]) -> Option<i32> {
    let cmd = args.first()?.as_str();
    match cmd {
        "health" => Some(run_health(&args[1..]).await),
        "repair" => Some(run_repair(&args[1..]).await),
        "--help" | "-h" | "help" => {
            print_help();
            Some(0)
        }
        _ => {
            eprintln!("Unknown subcommand: {cmd}");
            print_help();
            Some(2)
        }
    }
}

fn print_help() {
    println!(
        "Mokka Barista Boiler v{}\n\n\
         USAGE:\n  \
           mokkabarista-boiler                         Start the HTTP server\n  \
           mokkabarista-boiler health [--json]         Show system health report\n  \
           mokkabarista-boiler repair retry-index      Re-queue failed indexing jobs\n  \
           mokkabarista-boiler repair cleanup-uploads  Remove stale TUS uploads (> 24h)\n  \
           mokkabarista-boiler repair rebuild-index --yes   Rebuild full-text search index\n  \
           mokkabarista-boiler repair rebuild-visual --yes  Rebuild visual image embeddings\n\n\
         ENVIRONMENT:\n  \
           BOILER_URL   Base URL of boiler (default: http://127.0.0.1:8080)\n  \
           AUTH_TOKEN   Service auth token (falls back to .env in current directory)",
        env!("CARGO_PKG_VERSION")
    );
}

/// Resolves `BOILER_URL` and `AUTH_TOKEN` from the environment, falling back to `.env`.
pub fn resolve_cli_connection(env_file: &Path) -> (String, String) {
    let dotenv = load_dotenv(env_file);
    let url = std::env::var("BOILER_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| dotenv.get("BOILER_URL").cloned())
        .unwrap_or_else(|| "http://127.0.0.1:8080".to_string());
    let token = std::env::var("AUTH_TOKEN")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| dotenv.get("AUTH_TOKEN").cloned())
        .unwrap_or_else(|| "dev-token".to_string());
    (url, token)
}

pub fn load_dotenv(path: &Path) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    let Ok(content) = fs::read_to_string(path) else {
        return map;
    };
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim().to_string();
            let val = v
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .to_string();
            if !key.is_empty() && !val.is_empty() {
                map.insert(key, val);
            }
        }
    }
    map
}

async fn run_health(args: &[String]) -> i32 {
    let as_json = args.iter().any(|a| a == "--json");
    let (base, token) = resolve_cli_connection(Path::new(".env"));
    let url = format!("{}/api/admin/health", base.trim_end_matches('/'));
    let client = Client::new();
    let resp = match client
        .get(&url)
        .bearer_auth(&token)
        .timeout(Duration::from_secs(10))
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            if as_json {
                println!(
                    "{}",
                    serde_json::json!({
                        "status": "down",
                        "error": format!("boiler unreachable at {url}: {e}")
                    })
                );
            } else {
                eprintln!("DOWN: boiler unreachable at {url}: {e}");
            }
            return HealthLevel::Down.exit_code();
        }
    };

    if !resp.status().is_success() {
        let code = resp.status().as_u16();
        let body = resp.text().await.unwrap_or_default();
        if as_json {
            println!(
                "{}",
                serde_json::json!({
                    "status": "down",
                    "error": format!("HTTP {code}: {body}")
                })
            );
        } else {
            eprintln!("DOWN: boiler returned HTTP {code}: {body}");
        }
        return HealthLevel::Down.exit_code();
    }

    let report: SystemHealthReport = match resp.json().await {
        Ok(r) => r,
        Err(e) => {
            eprintln!("DOWN: invalid health response: {e}");
            return HealthLevel::Down.exit_code();
        }
    };

    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_string())
        );
    } else {
        print_report(&report);
    }
    report.status.exit_code()
}

async fn run_repair(args: &[String]) -> i32 {
    let Some(action) = args.first().map(|s| s.as_str()) else {
        eprintln!("Missing repair action (retry-index | cleanup-uploads | rebuild-index --yes)");
        return 2;
    };
    let (base, token) = resolve_cli_connection(Path::new(".env"));
    let client = Client::new();

    match action {
        "retry-index" => {
            let url = format!("{}/api/admin/health/retry-index", base.trim_end_matches('/'));
            match client
                .post(&url)
                .bearer_auth(&token)
                .timeout(Duration::from_secs(15))
                .send()
                .await
            {
                Ok(r) if r.status().is_success() => {
                    let res: RetryIndexResult = r.json().await.unwrap_or_default();
                    println!("Re-queued {} failed indexing job(s).", res.requeued);
                    0
                }
                Ok(r) => {
                    eprintln!("Error: HTTP {}", r.status().as_u16());
                    2
                }
                Err(e) => {
                    eprintln!("Error: {e}");
                    2
                }
            }
        }
        "cleanup-uploads" => {
            let url = format!(
                "{}/api/admin/health/cleanup-uploads",
                base.trim_end_matches('/')
            );
            match client
                .post(&url)
                .bearer_auth(&token)
                .timeout(Duration::from_secs(15))
                .send()
                .await
            {
                Ok(r) if r.status().is_success() => {
                    let res: CleanupUploadsResult = r.json().await.unwrap_or_default();
                    println!(
                        "Removed {} stale TUS upload(s), freed {}.",
                        res.removed,
                        fmt_bytes(res.freed_bytes)
                    );
                    0
                }
                Ok(r) => {
                    eprintln!("Error: HTTP {}", r.status().as_u16());
                    2
                }
                Err(e) => {
                    eprintln!("Error: {e}");
                    2
                }
            }
        }
        "rebuild-index" => {
            if !args.iter().any(|a| a == "--yes" || a == "-y") {
                eprintln!(
                    "Refusing to rebuild full-text index without confirmation. Pass --yes to proceed."
                );
                return 2;
            }
            let url = format!(
                "{}/api/admin/health/rebuild-index",
                base.trim_end_matches('/')
            );
            match client
                .post(&url)
                .bearer_auth(&token)
                .timeout(Duration::from_secs(30))
                .send()
                .await
            {
                Ok(r) if r.status().is_success() => {
                    let res: RebuildIndexResult = r.json().await.unwrap_or_default();
                    if res.started {
                        println!("Full-text index rebuild started.");
                        0
                    } else {
                        eprintln!("Index rebuild did not start.");
                        1
                    }
                }
                Ok(r) => {
                    eprintln!("Error: HTTP {}", r.status().as_u16());
                    2
                }
                Err(e) => {
                    eprintln!("Error: {e}");
                    2
                }
            }
        }
        "rebuild-visual" => {
            if !args.iter().any(|a| a == "--yes" || a == "-y") {
                eprintln!(
                    "Refusing to rebuild visual embeddings without confirmation. Pass --yes to proceed."
                );
                return 2;
            }
            let url = format!(
                "{}/api/admin/health/rebuild-visual",
                base.trim_end_matches('/')
            );
            match client
                .post(&url)
                .bearer_auth(&token)
                .timeout(Duration::from_secs(30))
                .send()
                .await
            {
                Ok(r) if r.status().is_success() => {
                    let res: RebuildVisualResult = r.json().await.unwrap_or_default();
                    if res.started {
                        println!("Visual image embedding rebuild started.");
                        0
                    } else {
                        eprintln!("Visual rebuild did not start.");
                        1
                    }
                }
                Ok(r) => {
                    eprintln!("Error: HTTP {}", r.status().as_u16());
                    2
                }
                Err(e) => {
                    eprintln!("Error: {e}");
                    2
                }
            }
        }
        other => {
            eprintln!("Unknown repair action: {other}");
            2
        }
    }
}

fn print_report(r: &SystemHealthReport) {
    let color = std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    let badge = |lvl: HealthLevel| -> String {
        let label = match lvl {
            HealthLevel::Ok => "OK",
            HealthLevel::Degraded => "DEGRADED",
            HealthLevel::Down => "DOWN",
        };
        if !color {
            return format!("[{label}]");
        }
        let code = match lvl {
            HealthLevel::Ok => "32",
            HealthLevel::Degraded => "33",
            HealthLevel::Down => "31",
        };
        format!("\x1b[1;{code}m[{label}]\x1b[0m")
    };

    println!(
        "Mokka Barista v{} — Overall Status: {}",
        r.version,
        badge(r.status)
    );
    println!();

    println!("Services:");
    for svc in &r.services {
        let lat = svc
            .latency_ms
            .map(|ms| format!("{ms}ms"))
            .unwrap_or_else(|| "-".to_string());
        let up = svc
            .uptime_secs
            .map(fmt_uptime)
            .unwrap_or_else(|| "-".to_string());
        let detail = svc
            .detail
            .as_deref()
            .map(|d| format!("  ({d})"))
            .unwrap_or_default();
        println!(
            "  {:<11} {:<10} latency={:<7} uptime={}{}",
            svc.name,
            badge(svc.status),
            lat,
            up,
            detail
        );
    }
    println!();

    println!("Storage:");
    println!(
        "  Disk:   {} / {} ({:.1}% used, {} free)",
        fmt_bytes(r.storage.disk_used_bytes),
        fmt_bytes(r.storage.disk_total_bytes),
        r.storage.disk_used_percent,
        fmt_bytes(r.storage.disk_free_bytes)
    );
    println!(
        "  Data:   {} files, {} dirs, {} shares, DB {}",
        r.storage.total_files,
        r.storage.total_dirs,
        r.storage.active_shares,
        fmt_bytes(r.storage.db_size_bytes)
    );
    println!(
        "  Trash:  {} files ({})",
        r.storage.trash_files,
        fmt_bytes(r.storage.trash_bytes)
    );
    println!();

    println!("Uploads (TUS):");
    println!(
        "  Active: {} ({})   Stale (>{}h): {} ({})",
        r.uploads.active_tus,
        fmt_bytes(r.uploads.active_tus_bytes),
        r.uploads.stale_threshold_hours,
        r.uploads.stale_tus,
        fmt_bytes(r.uploads.stale_tus_bytes)
    );
    println!();

    if let Some(ref idx) = r.indexing {
        println!("Indexing (cupping):");
        println!(
            "  Indexed: {}   Queued: {} (due: {}, backoff: {})   Failed: {}   Workers: {}   DB: {}",
            idx.indexed,
            idx.queued,
            idx.queued_due,
            idx.queued_backoff,
            idx.failed,
            idx.workers,
            fmt_bytes(idx.db_size_bytes)
        );
        let ocr = if idx.extractors.ocr {
            format!(
                "on ({})",
                idx.ocr_languages.as_deref().unwrap_or("default")
            )
        } else {
            "off".to_string()
        };
        println!(
            "  Extractors: text={} pdf={} office={} ocr={}",
            on_off(idx.extractors.text),
            on_off(idx.extractors.pdf),
            on_off(idx.extractors.office),
            ocr
        );
        if !idx.recent_failures.is_empty() {
            println!("  Recent failures:");
            for f in idx.recent_failures.iter().take(10) {
                println!(
                    "    - {} (attempts: {}): {}",
                    f.path, f.attempts, f.error
                );
            }
        }
        println!();
    }

    if let Some(ref th) = r.thumbnails {
        let total = th.hits + th.misses;
        let hit_rate = if total > 0 {
            format!("{:.1}%", th.hits as f64 / total as f64 * 100.0)
        } else {
            "-".to_string()
        };
        println!("Thumbnails (ristretto):");
        println!(
            "  Cache:  {} files ({})   Hits: {}   Misses: {} (rate: {})   imagor errors: {}",
            th.cache_files,
            fmt_bytes(th.cache_bytes),
            th.hits,
            th.misses,
            hit_rate,
            th.imagor_errors
        );
        if let Some(ref err) = th.last_error {
            println!("  Last imagor error: {err}");
        }
        println!();
    }

    if let Some(ref vs) = r.visual_search {
        println!("Visual Search (grader):");
        println!(
            "  Model:  {} (preset: {}, dim: {}, ready: {})   RAM: {}",
            vs.model,
            vs.preset,
            vs.dim,
            if vs.ready { "yes" } else { "no" },
            fmt_bytes(vs.rss_bytes)
        );
        println!(
            "  Photos: embedded={}   pending={}   failed={}   queries={}   errors={}",
            vs.visual_indexed, vs.visual_pending, vs.visual_failed, vs.text_queries, vs.errors
        );
        if let Some(ref err) = vs.last_error {
            println!("  Last error: {err}");
        }
        println!();
    }

    if r.events.cupping_failures > 0 || r.events.ristretto_failures > 0 {
        println!("Internal Event Failures:");
        println!(
            "  cupping: {}   ristretto: {}",
            r.events.cupping_failures, r.events.ristretto_failures
        );
        println!();
    }

    if !r.warnings.is_empty() {
        println!("Warnings:");
        for w in &r.warnings {
            println!("  ! {w}");
        }
    }
}

fn on_off(b: bool) -> &'static str {
    if b { "on" } else { "off" }
}

fn fmt_uptime(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3600;
    let mins = (secs % 3600) / 60;
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {mins}m")
    } else {
        format!("{mins}m {}s", secs % 60)
    }
}

fn fmt_bytes(b: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let f = b as f64;
    if f >= GB {
        format!("{:.1} GB", f / GB)
    } else if f >= MB {
        format!("{:.1} MB", f / MB)
    } else if f >= KB {
        format!("{:.1} KB", f / KB)
    } else {
        format!("{b} B")
    }
}
