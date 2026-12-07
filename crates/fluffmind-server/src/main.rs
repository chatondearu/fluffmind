use std::future::IntoFuture;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use fluffmind_server::api::Legacy;
use fluffmind_server::config::{check_bind, load};
use fluffmind_server::server::{router, Config};
use fluffmind_server::snapshot::{find_git, GitMode, DEFAULT_IDLE};

/// Fluffmind core server (ADR-021). Saves write files only; no Git on the save path.
///
/// Solo: open http://127.0.0.1:8788 for the UI (auth mode none, loopback only unless
/// FLUFFMIND_ALLOW_OPEN=1). FLUFFMIND_LEGACY_URL=http://host:port sends the /api/* routes
/// not ported yet to the Node server.
///
/// Behind the Node server: set FLUFFMIND_CORE_TOKEN to require `Authorization: Bearer <token>`
/// on every route except /health.
#[derive(Parser)]
#[command(name = "fluffmind", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Serve the UI and its API, and the vault file API (/core/v1) for the Node server
    Serve(ServeArgs),
}

#[derive(Args)]
struct ServeArgs {
    /// Serve this one folder as vault "default" instead of the vaults in fluffmind.toml
    #[arg(long)]
    vault: Option<PathBuf>,
    /// Directory holding fluffmind.toml [default: ~/.fluffmind]
    #[arg(long, env = "FLUFFMIND_DATA_DIR")]
    data_dir: Option<PathBuf>,
    /// Listen port
    #[arg(long, default_value_t = 8788, value_parser = clap::value_parser!(u16).range(1..))]
    port: u16,
    /// Bind address; a non-loopback address requires FLUFFMIND_CORE_TOKEN or FLUFFMIND_ALLOW_OPEN=1
    #[arg(long, default_value = "127.0.0.1")]
    host: String,
    /// Git snapshot of the --vault folder: off, commit or sync (fluffmind.toml sets it per vault)
    #[arg(long, default_value = "off", requires = "vault")]
    git: GitMode,
}

fn env_token() -> Option<String> {
    // Env only (never argv): a token on the command line leaks through `ps`.
    std::env::var("FLUFFMIND_CORE_TOKEN")
        .ok()
        .filter(|t| !t.trim().is_empty())
}

// shortcut: a home dotdir, not the OS app-data folder of PRD-043; move it with packaging (R7).
fn data_dir(args: &ServeArgs) -> Result<PathBuf, String> {
    if let Some(dir) = &args.data_dir {
        return Ok(dir.clone());
    }
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(|home| PathBuf::from(home).join(".fluffmind"))
        .ok_or_else(|| "Set --data-dir or FLUFFMIND_DATA_DIR (no home directory)".into())
}

async fn serve(args: ServeArgs) -> Result<(), String> {
    let token = env_token();
    // Exactly "1", as the Node server's S0 guard.
    let allow_open = std::env::var("FLUFFMIND_ALLOW_OPEN").is_ok_and(|v| v == "1");
    check_bind(&args.host, token.as_deref(), allow_open)?;
    let legacy = match std::env::var("FLUFFMIND_LEGACY_URL") {
        Ok(url) if !url.trim().is_empty() => Some(Legacy::new(&url)?),
        _ => None,
    };
    let vaults = match &args.vault {
        Some(vault) => load(&PathBuf::new(), Some(vault), args.git)?,
        None => load(&data_dir(&args)?, None, GitMode::Off)?,
    };
    let app = router(Config {
        vaults: vaults.clone(),
        token,
        allow_open,
        legacy,
        spa_dir: None,
        git: find_git(),
        snapshot_idle: DEFAULT_IDLE,
    })?;
    let listener = tokio::net::TcpListener::bind((args.host.as_str(), args.port))
        .await
        .map_err(|e| format!("Cannot listen on {}:{}: {e}", args.host, args.port))?;

    println!("fluffmind listening on http://{}:{}", args.host, args.port);
    for vault in &vaults {
        println!("vault {} = {}", vault.id, vault.path.display());
    }
    // An open event stream never ends by itself: give connections 1 s after the signal.
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let server = axum::serve(listener, app).with_graceful_shutdown(async move {
        shutdown_signal().await;
        let _ = stop.send(());
    });
    tokio::select! {
        result = server.into_future() => result.map_err(|e| e.to_string()),
        _ = async {
            let _ = stopped.await;
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        } => Ok(()),
    }
}

/// Ctrl+C, plus SIGTERM on unix (`docker stop`).
async fn shutdown_signal() {
    #[cfg(unix)]
    if let Ok(mut term) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
    {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
        return;
    }
    let _ = tokio::signal::ctrl_c().await;
}

#[tokio::main]
async fn main() -> ExitCode {
    let Command::Serve(args) = Cli::parse().command;
    match serve(args).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
