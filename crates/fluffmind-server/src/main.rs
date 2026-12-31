use std::io::IsTerminal;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use clap::{Args, Parser, Subcommand};
use fluffmind_server::auth::{tighten_data_dir, Lock, Secret, Store};
use fluffmind_server::config::{
    check_bind, default_vault_path, ensure_default_vault, is_loopback, load, load_entries,
    load_forward_auth, save_lock, start_auth, Auth, CONTAINER_VAULTS, DEFAULT_VAULT_ID,
    FIRST_VAULT_ID,
};
use fluffmind_server::server::{router_with_handle, Config, Handle};
use fluffmind_server::service::{self, AgentService, Build, Supervise};
use fluffmind_server::snapshot::{find_git, GitMode, DEFAULT_IDLE};
use fluffmind_server::team::{bootstrap_admin, issue_password_link, Role};
use fluffmind_server::writer::FolderLocks;
use fluffmind_server::{agent, appimage, cli, desktop, migrate};

/// Fluffmind core server (ADR-021). Saves write files only; no Git on the save path.
///
/// Desktop: `fluffmind` with no command serves on 127.0.0.1:8788 and opens the app on it, in
/// its own window on macOS and Windows (closing it stops fluffmind), else in your browser
/// (`--browser`: the browser anyway; `--no-open` or FLUFFMIND_NO_OPEN=1: neither); if a
/// fluffmind already runs there, it just opens the app on it. The serve options below apply
/// to it too.
///
/// First start: with no vault ever configured, `serve` creates vault `notes` in
/// FLUFFMIND_DEFAULT_VAULT (empty: none), else /vaults/notes when /vaults exists (the image),
/// else ~/Documents/FluffMind/notes.
///
/// Solo: open http://127.0.0.1:8788 for the UI. Unlocked (auth mode none) it listens on
/// loopback only unless FLUFFMIND_ALLOW_OPEN=1; `set-pin` locks it with a PIN (loopback
/// only), `set-password` with a master password (any bind; serve it over HTTPS).
///
/// Team (auth mode users): on a first start, FLUFFMIND_ADMIN_EMAIL with
/// FLUFFMIND_ADMIN_PASSWORD switches the instance to accounts and creates the first admin,
/// who adds vaults and invites people by link (any bind; serve it over HTTPS).
///
/// Behind an SSO proxy (Authelia, Authentik, Tailscale): [forward_auth] in fluffmind.toml
/// names the identity header and the proxy's addresses; it works with a lock or accounts.
///
/// Scripts: set FLUFFMIND_CORE_TOKEN to require `Authorization: Bearer <token>` on every
/// route except /health (the vault file API under /core/v1).
///
/// Agents: `fluffmind token create --vault <id> --scope read|write` prints a token
/// (`fm_agent_…`) for MCP at /api/mcp and the agent API (/api/agent/*);
/// `fluffmind mcp --vault …` serves MCP over stdio with no token. From any machine,
/// `fluffmind agent login --server <origin> --vault <id>` stores such a token and
/// `fluffmind note read|write|create|patch|query|search|move` uses it.
#[derive(Parser)]
#[command(name = "fluffmind", version, args_conflicts_with_subcommands = true)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    /// No command: `serve` with these options, opening the browser.
    #[command(flatten)]
    serve: ServeArgs,
}

#[derive(Subcommand)]
enum Command {
    /// Serve the UI and its API, and the vault file API (/core/v1)
    Serve(ServeArgs),
    /// Lock the instance with a PIN (6+ digits, loopback only), read from the terminal or
    /// stdin; ends every session
    SetPin(SecretArgs),
    /// Lock the instance with a master password (8+ characters), read from the terminal or
    /// stdin; ends every session
    SetPassword(SecretArgs),
    /// Serve one vault to an MCP client over stdin/stdout (write scope, no token needed)
    Mcp(McpArgs),
    /// Agent tokens for MCP (/api/mcp) and the fluffmind CLI (/api/agent/*); a running
    /// server sees changes at once
    Token(TokenArgs),
    /// Move a v1 install (Node + Postgres) into fluffmind.toml and fluffmind.db, once: vault
    /// entries, accounts, one team per organization, grants, and the mesh-live drafts
    /// flattened. Run it with --dry-run first; it never deletes a file, and a second run
    /// changes nothing
    MigrateFromV1(MigrateArgs),
    /// Print a new single-use set-password link (30 days) for an account (team mode): a
    /// migrated account whose link was lost, or a forgotten password. Once used, it replaces
    /// the password and ends the account's sessions
    PasswordLink(PasswordLinkArgs),
    /// Read and write notes of a server's vault through its agent API (JSON on stdout; exit 0
    /// ok, 1 business, 2 config or auth, 3 network, 4 queued in the outbox)
    Note(cli::NoteArgs),
    /// Keep a server's agent token for `fluffmind note` (login, status, logout)
    Agent(cli::AgentArgs),
    /// Changes `fluffmind note` could not send while Fluffmind was down (list, retry, drop,
    /// apply)
    Outbox(cli::OutboxArgs),
}

#[derive(Args)]
struct PasswordLinkArgs {
    /// The account's email
    #[arg(long)]
    user: String,
    /// Address of the instance, for the link
    #[arg(long, default_value = "http://127.0.0.1:8788")]
    url: String,
    /// Directory holding fluffmind.toml and fluffmind.db [default: ~/.fluffmind]
    #[arg(long, env = "FLUFFMIND_DATA_DIR")]
    data_dir: Option<PathBuf>,
}

#[derive(Args)]
struct MigrateArgs {
    /// Plain dump of the v1 database, e.g. `docker compose exec -T postgres pg_dump -U
    /// <user> --data-only <db> > v1.sql`
    #[arg(long)]
    dump: Option<PathBuf>,
    /// The v1 auth-off vault: becomes vault "default"
    #[arg(long, env = "VAULT_PATH")]
    vault_path: Option<PathBuf>,
    /// v1 SYNC_MODE of the auth-off vault (mesh-live turns its Git snapshot off)
    #[arg(long, env = "SYNC_MODE", default_value = "git-live")]
    sync_mode: String,
    /// Where the v1 workspace folders are now [default: the paths v1 stored]
    #[arg(long, env = "WORKSPACES_ROOT")]
    workspaces_root: Option<PathBuf>,
    /// Address of the new instance, for the set-password links
    #[arg(long, default_value = "http://127.0.0.1:8788")]
    url: String,
    /// Print the report and change nothing
    #[arg(long)]
    dry_run: bool,
    /// Directory holding fluffmind.toml and fluffmind.db [default: ~/.fluffmind]
    #[arg(long, env = "FLUFFMIND_DATA_DIR")]
    data_dir: Option<PathBuf>,
}

#[derive(Args)]
struct TokenArgs {
    #[command(subcommand)]
    action: TokenAction,
    /// Directory holding fluffmind.toml and fluffmind.db [default: ~/.fluffmind]
    #[arg(long, env = "FLUFFMIND_DATA_DIR", global = true)]
    data_dir: Option<PathBuf>,
}

#[derive(Subcommand)]
enum TokenAction {
    /// Create a token (turns agent access on for the vault); prints it once, on stdout
    Create {
        /// Vault id (`default` for `serve --vault <folder>`)
        #[arg(long)]
        vault: String,
        #[arg(long, value_parser = ["read", "write"])]
        scope: String,
        #[arg(long, default_value = "cli")]
        name: String,
        /// Team mode: the email of an account that owns the vault (the token acts for it)
        #[arg(long)]
        user: Option<String>,
    },
    /// List tokens (revoked ones included), never their secrets
    List {
        #[arg(long)]
        vault: Option<String>,
    },
    /// Revoke a token by its id (from `list`)
    Revoke { id: String },
}

#[derive(Args)]
struct McpArgs {
    /// A vault folder, or the id of a vault in fluffmind.toml
    #[arg(long)]
    vault: String,
    /// Directory holding fluffmind.toml (for a vault id) [default: ~/.fluffmind]
    #[arg(long, env = "FLUFFMIND_DATA_DIR")]
    data_dir: Option<PathBuf>,
}

#[derive(Args)]
struct SecretArgs {
    /// Directory holding fluffmind.toml and fluffmind.db [default: ~/.fluffmind]
    #[arg(long, env = "FLUFFMIND_DATA_DIR")]
    data_dir: Option<PathBuf>,
}

#[derive(Args, Clone)]
struct ServeArgs {
    /// Serve this one folder as vault "default" instead of the vaults in fluffmind.toml
    #[arg(long)]
    vault: Option<PathBuf>,
    /// Directory holding fluffmind.toml and fluffmind.db [default: ~/.fluffmind]
    #[arg(long, env = "FLUFFMIND_DATA_DIR")]
    data_dir: Option<PathBuf>,
    /// Listen port
    #[arg(long, default_value_t = 8788, value_parser = clap::value_parser!(u16).range(1..))]
    port: u16,
    /// Bind address; a non-loopback address requires a password lock, FLUFFMIND_CORE_TOKEN
    /// or FLUFFMIND_ALLOW_OPEN=1
    #[arg(long, default_value = "127.0.0.1")]
    host: String,
    /// Git snapshot of the --vault folder: off, commit or sync (fluffmind.toml sets it per vault)
    #[arg(long, default_value = "off", requires = "vault")]
    git: GitMode,
    /// Open the app in the default browser once listening (the default with no command;
    /// never off loopback or in a container)
    #[arg(long)]
    open: bool,
    /// Never open the app (also FLUFFMIND_NO_OPEN set to any value but empty or 0)
    #[arg(long)]
    no_open: bool,
    /// No command: open the default browser instead of the app window (builds with a window:
    /// macOS, Windows)
    #[arg(long)]
    browser: bool,
    /// This process is the agent service Settings → Agents registered (ADR-034 § 9)
    #[arg(long = "agent-service", hide = true)]
    agent_service: bool,
}

fn env_token() -> Option<String> {
    // Env only (never argv): a token on the command line leaks through `ps`.
    std::env::var("FLUFFMIND_CORE_TOKEN")
        .ok()
        .filter(|t| !t.trim().is_empty())
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

// shortcut: a home dotdir, not the OS app-data folder of PRD-043; card rust-core-os-data-dir.
fn data_dir(dir: Option<&PathBuf>) -> Result<PathBuf, String> {
    if let Some(dir) = dir {
        return Ok(dir.clone());
    }
    home()
        .map(|home| home.join(".fluffmind"))
        .ok_or_else(|| "Set --data-dir or FLUFFMIND_DATA_DIR (no home directory)".into())
}

/// Never from argv (`ps`): typed twice without echo on a terminal, else one stdin line.
fn read_secret(secret: Secret) -> Result<String, String> {
    let label = match secret {
        Secret::Pin => "PIN",
        Secret::Password => "Password",
    };
    let stdin = std::io::stdin();
    if !stdin.is_terminal() {
        let mut line = String::new();
        stdin.read_line(&mut line).map_err(|e| e.to_string())?;
        return Ok(line.trim_end_matches(['\r', '\n']).to_string());
    }
    let first = rpassword::prompt_password(format!("{label}: ")).map_err(|e| e.to_string())?;
    let again =
        rpassword::prompt_password(format!("{label} again: ")).map_err(|e| e.to_string())?;
    if first != again {
        return Err(format!("The two entries differ: {label} not changed"));
    }
    Ok(first)
}

async fn set_secret(secret: Secret, args: SecretArgs) -> Result<(), String> {
    let dir = data_dir(args.data_dir.as_ref())?;
    let lock = Lock::new(secret, &read_secret(secret)?)?;
    let file = save_lock(&dir, &lock).await?;
    // A new secret ends the sessions the old one opened.
    Store::open(&dir)?.revoke_all()?;
    println!(
        "Lock set ({}) in {}; every session ended. A running server uses a new secret of the same kind at once; restart it to switch between PIN and password.",
        secret.name(),
        file.display()
    );
    Ok(())
}

async fn serve(mut args: ServeArgs, bare: bool) -> Result<(), String> {
    // An AppImage's window changes the working folder (below): pin the relative paths first.
    let appdir = appimage::folder();
    if appdir.is_some() {
        for path in [&mut args.vault, &mut args.data_dir].into_iter().flatten() {
            *path = std::path::absolute(&*path).map_err(|e| e.to_string())?;
        }
    }
    if args.agent_service {
        // Windows: no console window for the service's life.
        service::detach_console();
    }
    let launch = desktop::Launch {
        bare,
        open: args.open,
        no_open: args.no_open,
        env_no_open: desktop::env_opt_out(std::env::var("FLUFFMIND_NO_OPEN").ok().as_deref()),
        browser: args.browser,
        window: desktop::WINDOW,
        container: desktop::in_container(),
        display: desktop::has_display(),
        host: &args.host,
    };
    let show = launch.show();
    if let desktop::Show::Refuse(why) = show {
        println!("not opening the app: {why}");
    }
    let dir = data_dir(args.data_dir.as_ref())?;
    if args.agent_service {
        service::trim_log(&dir);
    }
    // Before anything is written: a second double-click only brings the app up again. A window
    // attaches to the running one (the agent service, the brew service) and serves itself once
    // it goes (`service::supervise`).
    let window = show == desktop::Show::Window;
    let attach = match show {
        desktop::Show::Window => desktop::is_fluffmind(&args.host, args.port).await,
        desktop::Show::Browser => {
            if desktop::reuse_running(&args.host, args.port, desktop::open_in_browser).await {
                return Ok(());
            }
            false
        }
        desktop::Show::Skip | desktop::Show::Refuse(_) => false,
    };
    if attach {
        println!("Fluffmind is already running: opening it");
    }
    // Desktop (card A5): the agent service switch, not where FLUFFMIND_NO_OPEN marks a server
    // nor in a container (`AppState::agent_service` checks the rest), nor for `--vault` (the
    // service serves the data dir's vaults).
    let server_only = launch.container || launch.env_no_open;
    let agent_service = if server_only || args.vault.is_some() {
        None
    } else {
        agent_service(&args, &dir).map(AgentService::new)
    };
    let quit = Arc::new(tokio::sync::Notify::new());
    if !window {
        let quit = quit.clone();
        tokio::spawn(async move {
            shutdown_signal().await;
            quit.notify_one();
        });
    }
    let url = desktop::app_url(&args.host, args.port);
    let (ready, listening) = tokio::sync::oneshot::channel();
    let supervise = Supervise {
        host: args.host.clone(),
        port: args.port,
        service: agent_service,
        attach,
        quit: quit.clone(),
        poll: service::POLL,
        grace: service::GRACE,
        ready: Some(ready),
    };
    let build: Build = {
        let (args, dir, svc) = (
            Arc::new(args),
            Arc::new(dir.clone()),
            supervise.service.as_ref().map(|(svc, _)| svc.clone()),
        );
        Box::new(move |addr| {
            let (args, dir, svc) = (args.clone(), dir.clone(), svc.clone());
            Box::pin(async move { build_app(&args, &dir, server_only, svc, addr).await })
        })
    };
    // Off this thread: the window holds it until it closes (and closing ends the process).
    let serving = tokio::spawn(async move {
        let result = service::supervise(supervise, build).await;
        // With a window open (Ctrl+C, or its close once drained) nothing else ends the process.
        if window {
            if let Err(e) = &result {
                eprintln!("{e}");
            }
            std::process::exit(i32::from(result.is_err()));
        }
        result
    });
    // Listening (or attached) first; an error ends the task instead.
    if listening.await.is_err() {
        return serving.await.map_err(|e| e.to_string())?;
    }
    match show {
        desktop::Show::Window => {
            // No window after all (the browser opened instead): Ctrl+C drains at once.
            let fallback = quit.clone();
            let close = window_signals(move || fallback.notify_one());
            // The AppImage's bundled WebKitGTK finds its helper processes relative to here
            // (`scripts/linux-packages.mjs`).
            // No window from another folder: those relative paths would load whatever it holds.
            let entered = appdir.as_ref().map_or(Ok(()), |appdir| {
                appimage::work_dir(appdir, &dir).and_then(std::env::set_current_dir)
            });
            match entered {
                Ok(()) => desktop::open_window(
                    &url,
                    &dir,
                    Box::new(move || {
                        quit.notify_one();
                        // The serving task ends the process once drained and committed; this
                        // only bounds a stuck one.
                        std::thread::sleep(std::time::Duration::from_secs(30));
                    }),
                    close,
                ),
                Err(e) => {
                    eprintln!("Could not enter the AppImage folder: {e}. Opening the browser.");
                    // Ctrl+C then drains at once, as with no window.
                    drop(close);
                    desktop::open_in_browser(&url);
                }
            }
        }
        desktop::Show::Browser => desktop::open_in_browser(&url),
        desktop::Show::Skip | desktop::Show::Refuse(_) => {}
    }
    serving.await.map_err(|e| e.to_string())?
}

/// This machine's agent service (card A5): `serve` of this binary on `dir` and the bound
/// address; `None` on another OS, without a home or a path to this binary.
fn agent_service(args: &ServeArgs, dir: &Path) -> Option<service::Setup> {
    // A Homebrew install by its `opt/` path (the service survives `brew upgrade`), an AppImage
    // by its file.
    let binary = service::own_binary()?;
    let user = match (std::env::var("USERDOMAIN"), std::env::var("USERNAME")) {
        _ if !cfg!(windows) => String::new(),
        (Ok(domain), Ok(user)) => format!("{domain}\\{user}"),
        (_, user) => user.unwrap_or_default(),
    };
    let program = service::Program {
        binary,
        data_dir: std::path::absolute(dir).ok()?,
        host: args.host.clone(),
        port: args.port,
        path: std::env::var("PATH").ok().filter(|p| !p.is_empty()),
        user,
    };
    AgentService::here(program, args.agent_service)
}

/// The server on `addr`, built each time this process serves (a window serves again after the
/// agent service is turned off: the lock and the vaults are read again).
async fn build_app(
    args: &ServeArgs,
    dir: &Path,
    server_only: bool,
    agent_service: Option<Arc<AgentService>>,
    addr: SocketAddr,
) -> Result<(axum::Router, Handle), String> {
    let dir = dir.to_path_buf();
    let token = env_token();
    // Exactly "1", as the Node server's S0 guard.
    let allow_open = std::env::var("FLUFFMIND_ALLOW_OPEN").is_ok_and(|v| v == "1");
    let admin_password = std::env::var("FLUFFMIND_ADMIN_PASSWORD").ok();
    let admin_email = std::env::var("FLUFFMIND_ADMIN_EMAIL").ok();
    let (lock, users) =
        match start_auth(&dir, admin_password.as_deref(), admin_email.as_deref()).await? {
            Auth::Open => (None, false),
            Auth::Solo(lock) => (Some(lock), false),
            Auth::Users => (None, true),
        };
    if users {
        if let Some(email) =
            bootstrap_admin(&dir, admin_email.as_deref(), admin_password.as_deref())?
        {
            println!("created the first admin: {email}");
        }
    }
    if lock.is_some() || users {
        for path in tighten_data_dir(&dir)? {
            println!("tightened permissions to owner-only: {}", path.display());
        }
    }
    // Mode users binds anywhere, as a password lock does: every route needs an account.
    if !users {
        check_bind(
            &args.host,
            token.as_deref(),
            allow_open,
            lock.as_ref().map(|l| l.secret),
        )?;
    }
    let mut no_default = false;
    if args.vault.is_none() {
        let default = default_vault_path(
            std::env::var_os("FLUFFMIND_DEFAULT_VAULT"),
            Path::new(CONTAINER_VAULTS),
            home().as_deref(),
        );
        if let Some((path, explicit)) = default {
            match ensure_default_vault(&dir, Some(&path)) {
                Ok(Some(root)) => println!(
                    "created default vault {FIRST_VAULT_ID} at {}",
                    root.display()
                ),
                Ok(None) => {}
                Err(e) if explicit => return Err(e),
                Err(e) => {
                    eprintln!("warning: {e}\nStarting without a vault: add one from the app.");
                    no_default = true;
                }
            }
        }
    }
    let vaults = match &args.vault {
        Some(vault) => load(&PathBuf::new(), Some(vault), args.git)?,
        // A team instance may start empty: its admin adds the vaults (so may a solo owner
        // whose implicit default vault could not be created).
        None if users || no_default => load_entries(&dir)?,
        None => load(&dir, None, GitMode::Off)?,
    };
    let forward = load_forward_auth(&dir)?;
    if let Some(forward) = &forward {
        println!(
            "forward-auth: header {} from {} trusted proxy address(es)",
            forward.header,
            forward.trusted.len()
        );
    }
    let locked = match (&lock, users) {
        (Some(lock), _) => Some(lock.secret.name()),
        (None, true) => Some("users"),
        (None, false) => None,
    };
    let url = desktop::app_url(&args.host, args.port);
    // Desktop (card A4): a vault's agent switch also connects the command line, to the address
    // bound (`localhost` is never a credential's origin). Not in a container, nor where
    // FLUFFMIND_NO_OPEN marks a server; `AppState::cli_link` checks the rest (solo, loopback).
    let cli_link = match (server_only, cli::credentials_file()) {
        (false, Some(credentials)) => Some(agent::CliLink {
            origin: desktop::app_url(&addr.ip().to_string(), addr.port())
                .trim_end_matches('/')
                .to_string(),
            credentials,
            name: agent::CliLink::token_name().await,
        }),
        _ => None,
    };
    let (app, handle) = router_with_handle(Config {
        vaults: vaults.clone(),
        token,
        allow_open,
        spa_dir: None,
        git: find_git(),
        snapshot_idle: DEFAULT_IDLE,
        snapshot_long: None,
        // An `ssh` elsewhere than on PATH, for GitHub vaults.
        ssh: std::env::var_os("FLUFFMIND_GIT_SSH")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from),
        manual_gap: None,
        tree_caps: None,
        transfer_limits: None,
        folds_case: None,
        move_cap: None,
        move_budget: None,
        move_fail_swap_at: None,
        lock,
        users,
        data_dir: Some(dir.clone()),
        editable_vaults: args.vault.is_none(),
        secure_cookie: !is_loopback(&args.host),
        forward,
        session_recheck: None,
        test_module: false,
        sync_scheduler: true,
        sync_manual_gap: None,
        // A `fluffmind mcp` refused on one of these vaults is told this address.
        folder_locks: folder_locks(url.clone()),
        cli_link,
        agent_service,
        // Card A8: as `cli_link`, never on a server install.
        cli_path: if server_only {
            None
        } else {
            fluffmind_server::cli_path::CliPath::here()
        },
        menu_entry: if server_only {
            None
        } else {
            appimage::MenuEntry::here(&dir)
        },
        history_db: None,
        trash_cap: None,
        android: false,
    })?;

    // Status lines only: a reader that went away (a closed pipe or terminal) must not stop the
    // server and free its vault locks, as `println!`'s panic on a broken pipe would.
    let say = |line: std::fmt::Arguments| {
        use std::io::Write;
        let _ = writeln!(std::io::stdout(), "{line}");
    };
    say(format_args!("fluffmind listening on {url}"));
    if let Some(secret) = locked {
        say(format_args!("locked ({secret}): sessions in fluffmind.db"));
    }
    for vault in &vaults {
        say(format_args!(
            "vault {} = {}",
            vault.id,
            vault.path.display()
        ));
    }
    say(format_args!("Press Ctrl+C to stop."));
    Ok((app, handle))
}

fn token(args: TokenArgs) -> Result<(), String> {
    let dir = data_dir(args.data_dir.as_ref())?;
    match args.action {
        TokenAction::Create {
            vault,
            scope,
            name,
            user,
        } => {
            let scope = Role::parse(&scope).ok_or("--scope must be read or write")?;
            let token = agent::issue(&dir, &vault, scope, &name, user.as_deref())?;
            // stdout holds the token alone, for `$(fluffmind token create …)`.
            println!("{token}");
            eprintln!(
                "Agent token for vault {vault} ({}): shown once, store it now.",
                scope.name()
            );
        }
        TokenAction::List { vault } => {
            for row in agent::list(&dir, vault.as_deref())? {
                let field = |key: &str| row[key].as_str().unwrap_or("-").to_string();
                let state = match row["revokedAt"].as_str() {
                    Some(at) => format!("revoked {at}"),
                    None => "active".into(),
                };
                println!(
                    "{}\t{}\t{}\tfm_agent_{}…\t{}\tcreated {}\tlast used {}\t{state}",
                    field("id"),
                    field("vault"),
                    field("scope"),
                    field("tokenPrefix"),
                    field("name"),
                    field("createdAt"),
                    field("lastUsedAt"),
                );
            }
        }
        TokenAction::Revoke { id } => {
            if !agent::revoke(&dir, &id)? {
                return Err(format!("No agent token {id}"));
            }
            println!("Revoked {id}");
        }
    }
    Ok(())
}

fn migrate_from_v1(args: MigrateArgs) -> Result<(), String> {
    let dir = data_dir(args.data_dir.as_ref())?;
    let source = migrate::Source {
        dump: args.dump,
        vault_path: args.vault_path,
        sync_mode: args.sync_mode,
        workspaces_root: args.workspaces_root,
        url: args.url,
    };
    if args.dry_run {
        let report = migrate::plan(&dir, &source)?;
        println!(
            "Dry run for {}: nothing was written.\n{report}",
            dir.display()
        );
        let accounts = report
            .changes
            .iter()
            .filter(|c| {
                matches!(
                    c,
                    migrate::Change::User {
                        disabled: false,
                        ..
                    }
                )
            })
            .count();
        if accounts > 0 {
            println!("Apply prints one set-password link per new active account ({accounts}).");
        }
        return Ok(());
    }
    let applied = migrate::apply(&dir, &source)?;
    println!("Applied in {}.\n{}", dir.display(), applied.report);
    if !applied.links.is_empty() {
        println!("Set-password links (single use, 30 days; send each to its owner; a lost one: `fluffmind password-link --user <email>`):");
        for (email, link) in &applied.links {
            println!("  {email}: {link}");
        }
    }
    if !applied.report.changes.is_empty() {
        println!("Restart `fluffmind serve` to load the changes.");
    }
    Ok(())
}

fn password_link(args: PasswordLinkArgs) -> Result<(), String> {
    let dir = data_dir(args.data_dir.as_ref())?;
    let token = issue_password_link(&dir, &args.user)?;
    // stdout holds the link alone.
    println!("{}/password/{token}", args.url.trim_end_matches('/'));
    eprintln!(
        "Set-password link for {}: single use, 30 days; send it to its owner.",
        args.user
    );
    Ok(())
}

/// The folder locks of this process (ADR-034 § 5), `holder` written for the processes they
/// refuse; without a state dir, none (warned).
fn folder_locks(holder: String) -> Option<FolderLocks> {
    let locks = FolderLocks::new(holder);
    if locks.is_none() {
        eprintln!("fluffmind: WARNING: no state dir (HOME): vault folders are not locked against other processes");
    }
    locks
}

/// stdout carries the protocol: nothing else is printed there. The vault's folder is locked:
/// a running `serve` (or another `mcp`) on it refuses this one (ADR-034 § 5).
async fn mcp(args: McpArgs) -> Result<(), String> {
    let folder = PathBuf::from(&args.vault);
    let (mut vaults, id) = if folder.is_dir() {
        let vaults = load(&PathBuf::new(), Some(&folder), GitMode::Off)?;
        (vaults, DEFAULT_VAULT_ID.to_string())
    } else {
        let dir = data_dir(args.data_dir.as_ref())?;
        (load(&dir, None, GitMode::Off)?, args.vault)
    };
    // Only the vault it serves is opened (and locked).
    vaults.retain(|v| v.id == id);
    let config = Config {
        vaults,
        git: find_git(),
        snapshot_idle: DEFAULT_IDLE,
        snapshot_long: None,
        folder_locks: folder_locks(format!("fluffmind mcp (pid {})", std::process::id())),
        ..Default::default()
    };
    fluffmind_server::mcp::stdio(config, &id).await
}

/// Ctrl+C or SIGTERM with the app window open: the window closes as its button does (the page
/// saves first, `desktop::CloseFlow`), and past its save limit the process ends anyway (a
/// question to the user then goes unanswered). With no window listening, `fallback` runs.
fn window_signals(fallback: impl FnOnce() + Send + 'static) -> tokio::sync::oneshot::Receiver<()> {
    let (close, closed) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        shutdown_signal().await;
        if close.send(()).is_err() {
            return fallback();
        }
        let grace = desktop::CLOSE_SAVE_LIMIT + std::time::Duration::from_secs(5);
        tokio::time::sleep(grace).await;
        eprintln!("The window did not close in time: stopping.");
        std::process::exit(130);
    });
    closed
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

fn main() -> ExitCode {
    // Finder may pass `-psn_<n>` to Fluffmind.app's executable (a first launch): not ours.
    let args: Vec<_> = std::env::args_os()
        .filter(|arg| !arg.to_string_lossy().starts_with("-psn_"))
        .collect();
    let cli = match Cli::try_parse_from(&args) {
        Ok(cli) => cli,
        // The agent CLI's callers read JSON on stderr, usage mistakes included (`cli.rs`).
        Err(e) if cli::is_agent_command(args.get(1)) && cli::is_usage_error(&e) => {
            return cli::usage_error(&e)
        }
        Err(e) => e.exit(),
    };
    // The window run (the only one with a window): the environment is set while this is the
    // only thread, before the runtime and GTK.
    if cfg!(target_os = "linux") && desktop::WINDOW && cli.command.is_none() && !cli.serve.browser {
        desktop::apply_nvidia_wayland_workaround();
    }
    match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime.block_on(run(cli)),
        Err(e) => {
            eprintln!("Could not start: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn run(cli: Cli) -> ExitCode {
    let result = match cli.command {
        None => serve(cli.serve, true).await,
        Some(Command::Serve(args)) => serve(args, false).await,
        Some(Command::SetPin(args)) => set_secret(Secret::Pin, args).await,
        Some(Command::SetPassword(args)) => set_secret(Secret::Password, args).await,
        Some(Command::Mcp(args)) => mcp(args).await,
        Some(Command::Token(args)) => token(args),
        Some(Command::MigrateFromV1(args)) => migrate_from_v1(args),
        Some(Command::PasswordLink(args)) => password_link(args),
        // Their own exit codes and JSON errors (`cli.rs`).
        Some(Command::Note(args)) => return cli::note(args).await,
        Some(Command::Agent(args)) => return cli::agent(args).await,
        Some(Command::Outbox(args)) => return cli::outbox(args).await,
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_scope_is_read_or_write_never_owner() {
        let create = |scope: &str| {
            Cli::try_parse_from([
                "fluffmind",
                "token",
                "create",
                "--vault",
                "v",
                "--scope",
                scope,
            ])
        };
        assert!(create("owner").is_err(), "as the API: tokens never own");
        assert!(create("read").is_ok());
        assert!(create("write").is_ok());
    }

    #[test]
    fn note_targets_do_not_clash_with_the_bare_vault_folder() {
        let parse = |args: &[&str]| Cli::try_parse_from([&["fluffmind"], args].concat());
        let note = parse(&[
            "note",
            "read",
            "a",
            "--server",
            "https://x.example",
            "--vault",
            "v",
        ]);
        assert!(matches!(note.unwrap().command, Some(Command::Note(_))));
        let before = parse(&["note", "--vault", "v", "--server", "https://x", "read", "a"]);
        assert!(before.is_ok(), "the target flags are global to `note`");
        assert!(parse(&["--vault", "/tmp/notes"])
            .unwrap()
            .serve
            .vault
            .is_some());
        assert!(
            parse(&["note", "write", "a", "--stdin"]).is_err(),
            "--expect or --create"
        );
        assert!(
            parse(&["note", "create", "a"]).is_err(),
            "--template, --file or --stdin"
        );
        assert!(
            parse(&["note", "patch", "a", "--expect", "h"]).is_err(),
            "--set or --unset"
        );
    }

    #[test]
    fn no_command_is_serve_on_loopback() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
        let cli = Cli::try_parse_from(["fluffmind"]).unwrap();
        assert!(cli.command.is_none());
        assert_eq!(
            (cli.serve.host.as_str(), cli.serve.port),
            ("127.0.0.1", 8788)
        );
        assert!(!cli.serve.no_open);
        let cli = Cli::try_parse_from(["fluffmind", "--no-open", "--port", "9000"]).unwrap();
        assert!(cli.serve.no_open && cli.serve.port == 9000);
        assert!(!Cli::try_parse_from(["fluffmind"]).unwrap().serve.browser);
        assert!(
            Cli::try_parse_from(["fluffmind", "--browser"])
                .unwrap()
                .serve
                .browser
        );
        // Serve options belong to the bare run or to `serve`, never both.
        assert!(Cli::try_parse_from(["fluffmind", "--port", "9000", "serve"]).is_err());
        let Some(Command::Serve(serve)) =
            Cli::try_parse_from(["fluffmind", "serve"]).unwrap().command
        else {
            panic!("serve");
        };
        assert!(!serve.open);
    }
}
