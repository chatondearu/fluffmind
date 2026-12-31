//! HTTP API of the core (PLAN-043 R1, R2a, R2b): the vault file API by vault id (the former
//! Node server's backend, kept for scripts and the parity runner); the guards are copied from
//! `fluffmind-daemon` (frozen).
//!
//! `GET /health` · `GET /core/v1/events` (SSE) · `GET /core/v1/vaults/{vault}/notes`
//! (list + folders) · `GET …/graph` · `GET …/search?q=&limit=` ·
//! `GET|PUT|PATCH|DELETE /core/v1/vaults/{vault}/notes/{*id}` ·
//! `POST /core/v1/vaults/{vault}/folders` · `PATCH|DELETE /core/v1/vaults/{vault}/folders/{*path}` ·
//! `GET|POST /core/v1/vaults/{vault}/snapshot` (R3: status, "Snapshot now")
//!
//! R4a, the front door: the UI's `/api/*` (`api.rs`) and the SPA (`spa.rs`) for every other
//! `GET`. R8 removed the Node server: there is no other process behind it.
//!
//! R4b, the solo lock (`auth.rs`): `GET|POST /login`, `POST /logout`; the gate asks every
//! other route for a session.
//!
//! R5a, team mode (`team.rs`): accounts and per-vault roles; the gate (`need`) gives each
//! route its class (vault read / write / owner, admin, any account). `GET /api/session`
//! (who is signed in) and `GET /api/vaults` (the vaults the caller can read) answer in every
//! mode. Vaults open and close while running (admins edit `fluffmind.toml`).
//!
//! R5b, forward-auth (`forward.rs`): a trusted proxy's identity header stands for a session.
//!
//! R5c, per-user preferences (`prefs.rs`): `GET|PUT /api/vaults/{vault}/prefs/pins`, in every
//! mode, for anyone who can read the vault.
//!
//! R6, agents (`agent.rs`, `mcp.rs`): `/api/mcp` and `/api/agent/*` take an agent token only;
//! vault owners manage the tokens under `/api/vaults/{vault}/agent`. Card A10: `/api/agent/*`
//! also takes a device credential on a vault whose agent access is on (another machine's app
//! relaying its agents).
//!
//! UI-9, settings: `PUT /api/lock` (the solo owner sets or changes the lock, `auth.rs`); in
//! team mode a member's own sessions and password, admins' invitation list and per-user
//! actions (`team.rs`).
//!
//! RS1, device credentials (ADR-025 § 3): `POST /login` with a `device` name answers a bearer
//! token (`fm_device_…`, a session row of kind `device`) that opens `device_route` only; the
//! solo owner lists and ends them at `GET|DELETE /api/devices[/{id}]` (`auth.rs`).
//!
//! RS2, remote servers (ADR-025 § 4–6): `/api/remotes*` (`remote.rs`), routed only on a solo
//! loopback instance without `FLUFFMIND_ALLOW_OPEN=1` (`AppState::remotes_on`).
//!
//! Public links (ADR-033, `page_links.rs`): `GET|HEAD /s/<token>` and `/s/v/<view id>` answer
//! without a session; vault owners manage them at `/api/vaults/{vault}/pages/links`.
//!
//! Attachments (ADR-026, `attachments.rs`): `GET /api/attachments` (list) and
//! `GET|HEAD /api/attachments/{*path}` (serve), UI vault routes with the `read` role;
//! `POST /api/attachments` (upload, the one `application/octet-stream` write; `folder=` since
//! ADR-029), `PATCH /api/attachments/{*path}` (move or rename one, links followed) and
//! `DELETE /api/attachments/{*path}` with the `write` role.
//!
//! RS3, the proxy (ADR-025 § 1–2, 6–7): there, a UI call on vault `<server>~<vault>`
//! (`proxied_route`) is relayed to that server (`remote::proxy`), and `GET /api/vaults` lists
//! each server's vaults too. RS4: its `GET /api/events` relays the remote's stream
//! (`remote::stream`).
//!
//! Modules (ADR-031 § 1, `modules.rs`): `GET /api/modules`, `PUT /api/admin/modules/{id}` (the
//! instance switch) and `PUT /api/vaults/{vault}/modules/{id}` (a vault's owners).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{DefaultBodyLimit, Path as UrlPath, Query, Request, State};
use axum::http::{header, HeaderMap, Method, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post, put};
use axum::{Extension, Json, Router};
use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::broadcast;
use tokio_stream::wrappers::errors::BroadcastStreamRecvError;
use tokio_stream::wrappers::{BroadcastStream, IntervalStream};
use tokio_stream::{Stream, StreamExt};

use crate::agent;
use crate::agent::AgentAuth;
use crate::api;
use crate::attachments;
use crate::auth::{self, Lock, Prompt, Secret, Solo, Store};
use crate::config::{check_roots, is_loopback, VaultEntry};
use crate::forward::ForwardAuth;
use crate::github;
use crate::history::History;
use crate::mcp;
use crate::page_links;
use crate::prefs;
use crate::snapshot::identity;
use crate::snapshot::{Actor, Author, Change, Remote, Snapshotter, Status, Via};
use crate::team::{self, Member, Role, Team};
use crate::vault::{MoveOptions, Relinked, Vault, VaultError};

/// Notes are text; this only bounds a runaway client.
pub(crate) const BODY_LIMIT: usize = 16 * 1024 * 1024;

/// The version of the routes a device credential opens (`device_route`, ADR-025 § 8): on
/// `/health` and in the device login's answer. A breaking change to one of them bumps it
/// (2: the agent routes, card A10).
pub(crate) const REMOTE_API: u32 = 2;

/// The routes a device credential (RS1, ADR-025 § 3) opens, in every mode: the UI vault
/// routes (`Need::Ui`), the `path_vault` routes, `/api/vaults`, `/api/session`, `/logout`, and
/// the agent routes (not MCP) of a vault whose agent access is on (`agent::authenticate_device`,
/// card A10). Everything else (admin, lock, account, sessions, agent tokens, GitHub,
/// `/core/v1`, MCP, pages) answers 403 to it, whatever the account's role.
pub(crate) fn device_route(need: &Need, path: &str) -> bool {
    matches!(need, Need::Ui(_))
        || path_vault(path).is_some()
        || matches!(path, "/api/vaults" | "/api/session" | "/logout")
        || (*need == Need::Agent && path.starts_with("/api/agent/"))
}

/// The routes the local binary relays to a remote vault (RS3, ADR-025 § 1–2): the UI vault
/// routes a device credential opens there, on one vault; `/api/events` as a stream (RS4); the
/// agent routes for a local agent token of a remote vault (card A10).
pub(crate) fn proxied_route(path: &str) -> bool {
    let need = need(&Method::GET, path);
    path_vault(path).is_some()
        || matches!(need, Need::Ui(_))
        || (need == Need::Agent && path.starts_with("/api/agent/"))
}

/// `(vault, rest)` of the routes that name their vault in the path and only need to read it:
/// `/api/vaults/{vault}/prefs/pins` (R5c, the caller's pins) and `…/templates/files[/…]`
/// (PRD-049 § 9 D12).
pub(crate) fn path_vault(path: &str) -> Option<(&str, &str)> {
    let (vault, rest) = path.strip_prefix("/api/vaults/")?.split_once('/')?;
    let ours =
        rest == "prefs/pins" || rest == "templates/files" || rest.starts_with("templates/files/");
    ours.then_some((vault, rest))
}

/// How often open event streams re-check their session when nothing else wakes them: a
/// session ended by another process (`fluffmind set-pin`) closes its streams this late.
const SESSION_RECHECK: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct Config {
    /// The first one is the vault the UI edits (`api.rs`).
    pub vaults: Vec<VaultEntry>,
    /// Bearer token; `None` disables the gate (auth mode `none`: loopback only unless
    /// `allow_open`, enforced at startup).
    pub token: Option<String>,
    /// `FLUFFMIND_ALLOW_OPEN=1`: without a token, also answer non-loopback `Host` headers.
    pub allow_open: bool,
    /// Serve the SPA from this folder instead of the build embedded in the binary (tests).
    pub spa_dir: Option<PathBuf>,
    /// The host `git` (`snapshot::find_git`); `None` = snapshots `unavailable`.
    pub git: Option<PathBuf>,
    /// An author's pause before their changes are committed (`snapshot::DEFAULT_IDLE`).
    pub snapshot_idle: Duration,
    /// The writing time after which a short pause commits, and that pause
    /// (`DEFAULT_LONG_AFTER`, `DEFAULT_LONG_PAUSE` when unset; tests shorten them).
    pub snapshot_long: Option<(Duration, Duration)>,
    /// The `ssh` program GitHub vaults use (`FLUFFMIND_GIT_SSH`); `ssh` on `PATH` when unset.
    pub ssh: Option<PathBuf>,
    /// Least time between two "Snapshot now", "Check now" (or "Apply") of a vault
    /// (`snapshot::DEFAULT_MANUAL_GAP` when unset; tests shorten it).
    pub manual_gap: Option<Duration>,
    /// The tree caps (bytes, files) uploads to a GitHub vault must keep
    /// (`snapshot::MAX_TREE_BYTES`, `MAX_TREE_FILES` when unset; tests lower them).
    pub tree_caps: Option<(u64, u64)>,
    /// What an export may hold and an import accepts (`transfer::Limits::default` when unset;
    /// tests lower them).
    pub transfer_limits: Option<crate::transfer::Limits>,
    /// Whether vault file systems fold case (ADR-028 § 6); probed per vault when unset (tests
    /// set it, so Linux CI runs the case-insensitive checks).
    pub folds_case: Option<bool>,
    /// The most entries a moved folder may hold (`vault::MOVE_CAP` when unset; tests lower it).
    pub move_cap: Option<usize>,
    /// A move's link rewrite plans within this (`vault::MOVE_BUDGET` when unset; tests lower it).
    pub move_budget: Option<Duration>,
    /// Tests: a move's swap fails before its file of that index, and is rolled back.
    pub move_fail_swap_at: Option<usize>,
    /// Solo lock (R4b): every route except `/health` and `/login` needs a session (or the
    /// bearer token, when set). It must be the lock of `data_dir`'s `fluffmind.toml`, which
    /// each login reads again.
    pub lock: Option<Lock>,
    /// Auth mode `users` (R5a): accounts, teams and grants in `data_dir`'s `fluffmind.db`.
    pub users: bool,
    /// Holds `fluffmind.db` (sessions); required with `lock` or `users`.
    pub data_dir: Option<PathBuf>,
    /// `vaults` are `data_dir`'s `fluffmind.toml` entries (not `--vault`): team admins may
    /// edit them.
    pub editable_vaults: bool,
    /// `Secure` session cookie: the server is reached over the network (non-loopback bind),
    /// which must be HTTPS.
    pub secure_cookie: bool,
    /// `[forward_auth]` (R5b): with `lock` or `users` only.
    pub forward: Option<ForwardAuth>,
    /// How often open event streams re-check their session (`SESSION_RECHECK` when unset;
    /// tests shorten it).
    pub session_recheck: Option<Duration>,
    /// Tests: the registry also holds `modules::TEST_MODULE` (and its route) and the `folder`
    /// sync module and backend (`sync/folder.rs`).
    pub test_module: bool,
    /// Sync targets run by themselves (`sync/schedule.rs`): `serve` sets it; tests run them by
    /// hand.
    pub sync_scheduler: bool,
    /// Least time between two Sync now of one target (`sync::schedule::MANUAL_GAP` when unset).
    pub sync_manual_gap: Option<Duration>,
    /// Lock each vault folder against other processes (ADR-034 § 5): `serve` and `fluffmind
    /// mcp` set it; tests leave it unset.
    pub folder_locks: Option<crate::writer::FolderLocks>,
    /// Desktop (card A4): a vault's agent switch also connects the command line. `serve` sets
    /// it outside a container; it acts only where `AppState::cli_link` holds. Tests set a
    /// temporary `credentials.toml`.
    pub cli_link: Option<crate::agent::CliLink>,
    /// Desktop (card A5): the agent service switch. `serve` sets it outside a container and
    /// without `--vault`; it acts only where `AppState::agent_service` holds. Tests give it a
    /// fake `service::Runner` and temporary paths.
    pub agent_service: Option<Arc<crate::service::AgentService>>,
    /// Desktop (card A8): Settings → Agents puts the `fluffmind` command on `PATH`. `serve` sets
    /// it outside a container; it acts only where `AppState::cli_path` holds. Tests give it a
    /// temporary folder.
    pub cli_path: Option<crate::cli_path::CliPath>,
    /// The AppImage's "Add to the menu" offer (ADR-027 § 5); `serve` sets it from an AppImage
    /// only, and it acts only where `AppState::menu_entry` holds.
    pub menu_entry: Option<crate::appimage::MenuEntry>,
    /// The version store (ADR-036); `<data_dir>/history.db` when unset, none without a data
    /// dir.
    pub history_db: Option<PathBuf>,
    /// The most bytes one delete keeps in the trash (`history::trash::TRASH_CAP` when unset;
    /// tests lower it).
    pub trash_cap: Option<u64>,
    /// The server runs inside the Android app (ADR-037): `/api/session` says so, and the SPA
    /// hides what cannot work on a phone (PRD-055 O11). Nothing else changes.
    pub android: bool,
}

/// A change made through this API, sent on `GET /core/v1/events`. `change` is
/// `created`, `changed` or `deleted` (with the note `id`), `tree` after a folder
/// change, or `moved` (`id` the old path, `to` the new one, `folder`; ADR-028 § 7). Like
/// Node's vault invalidate events, edits made outside the API send nothing. `agent`: made
/// through the agent API (card A10).
#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct VaultEvent {
    pub(crate) vault: String,
    pub(crate) change: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) folder: Option<bool>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(crate) agent: bool,
}

/// Events buffered per subscriber; a slower one gets `{ "change": "lagged" }` and should
/// refetch everything.
const EVENT_BUFFER: usize = 256;

/// The open vaults, in `fluffmind.toml` order.
#[derive(Default)]
pub(crate) struct Vaults {
    entries: Vec<VaultEntry>,
    open: HashMap<String, Arc<Vault>>,
    snapshots: HashMap<String, Arc<Snapshotter>>,
}

pub(crate) struct AppState {
    vaults: RwLock<Vaults>,
    git: Option<PathBuf>,
    snapshot_idle: Duration,
    snapshot_long: Option<(Duration, Duration)>,
    /// `fluffmind.db` for the snapshotters (table `git_identity`).
    identities: Option<Arc<Store>>,
    history: Option<History>,
    /// The store should be open and is not: vaults refuse non-permanent deletes.
    history_broken: bool,
    trash_cap: u64,
    ssh: PathBuf,
    manual_gap: Duration,
    tree_caps: (u64, u64),
    transfer_limits: crate::transfer::Limits,
    moves: MoveOptions,
    folder_locks: Option<crate::writer::FolderLocks>,
    cli_link: Option<crate::agent::CliLink>,
    agent_service: Option<Arc<crate::service::AgentService>>,
    cli_path: Option<crate::cli_path::CliPath>,
    menu_entry: Option<crate::appimage::MenuEntry>,
    android: bool,
    /// This data dir's instance id (`fluffmind.db`): the writer marker names it (ADR-034 § 5).
    pub(crate) instance: Option<String>,
    /// No vault may be this folder, a parent of it or inside it (`check_roots`).
    data_dir: Option<PathBuf>,
    token: Option<String>,
    allow_open: bool,
    pub(crate) spa_dir: Option<PathBuf>,
    pub(crate) events: broadcast::Sender<VaultEvent>,
    /// A session ended (logout, a disabled account): open event streams re-check theirs.
    pub(crate) revoked: broadcast::Sender<()>,
    /// …and every this long anyway (`Config::session_recheck`).
    session_recheck: Duration,
    /// The solo owner (any mode but `users`, with a data dir): the lock, if any, and
    /// `fluffmind.db` (sessions, preferences). An instance without a lock may get one while
    /// it runs (`PUT /api/lock`, UI-9).
    pub(crate) solo: Option<Solo>,
    pub(crate) team: Option<Team>,
    pub(crate) forward: Option<ForwardAuth>,
    /// Bound to loopback only (no `Secure` cookie): a PIN may lock it.
    loopback: bool,
    /// Vault entries come from `data_dir`'s `fluffmind.toml` (not `--vault`): editable.
    pub(crate) editable_vaults: bool,
    /// One `fluffmind.toml` edit at a time.
    config_edit: Mutex<()>,
    /// Rate limits of the agent routes (R6).
    pub(crate) agents: crate::agent::Agents,
    /// Rate limits of the public page links (their own, never the login counters).
    pub(crate) links: page_links::Limits,
    /// One HTTP client per remote server (RS2).
    pub(crate) remotes: crate::remote::Clients,
    /// The built-in modules (ADR-031 § 1, `modules.rs`).
    pub(crate) registry: Vec<&'static crate::modules::ModuleSpec>,
    /// `[modules] enabled` of `fluffmind.toml`, as written.
    pub(crate) modules_enabled: RwLock<Vec<String>>,
    /// The sync backends, by module id (ADR-031 § 2.1).
    pub(crate) sync_backends: Vec<&'static crate::sync::BackendSpec>,
    /// Sync targets' run locks and schedules (`sync/schedule.rs`).
    pub(crate) syncs: crate::sync::schedule::Syncs,
}

impl AppState {
    /// `fluffmind.db`, in every mode that has a data dir.
    pub(crate) fn store(&self) -> Option<&Store> {
        match (&self.solo, &self.team) {
            (Some(solo), _) => Some(&solo.store),
            (None, team) => team.as_ref().map(|team| &team.store),
        }
    }

    /// The solo lock in force now (`None`: no lock, or team mode).
    pub(crate) fn solo_secret(&self) -> Option<Secret> {
        self.solo.as_ref().and_then(Solo::secret)
    }

    pub(crate) fn loopback(&self) -> bool {
        self.loopback
    }

    /// The sync backend of module `kind`, if any.
    pub(crate) fn sync_backend(&self, kind: &str) -> Option<&'static crate::sync::BackendSpec> {
        self.sync_backends
            .iter()
            .copied()
            .find(|b| b.module.id == kind)
    }

    /// Remote servers (RS2) exist only on a solo instance bound to loopback, with a
    /// `fluffmind.db`, without `FLUFFMIND_ALLOW_OPEN=1` and without `[forward_auth]` (ADR-025
    /// § 5, PRD-045 Q8): a public server must not relay to other servers (one behind a proxy on
    /// the same host binds loopback too), and an open one has no `Host` check.
    pub(crate) fn remotes_on(&self) -> bool {
        self.solo.is_some()
            && self.team.is_none()
            && self.forward.is_none()
            && self.loopback
            && !self.allow_open
    }

    /// A desktop install (PRD-052 § 5): solo, loopback, not open, no `[forward_auth]` (as
    /// `remotes_on`), and `serve` outside a container. A server install writes no file
    /// outside its data dir.
    pub(crate) fn cli_link(&self) -> Option<&crate::agent::CliLink> {
        self.cli_link.as_ref().filter(|_| self.remotes_on())
    }

    /// The agent service switch (PRD-052 § 5, card A5): a desktop install, as `cli_link`.
    pub(crate) fn agent_service(&self) -> Option<&crate::service::AgentService> {
        self.agent_service.as_deref().filter(|_| self.remotes_on())
    }

    /// The command on `PATH` (PRD-052 § 6, card A8): a desktop install, as `cli_link`.
    pub(crate) fn cli_path(&self) -> Option<&crate::cli_path::CliPath> {
        self.cli_path.as_ref().filter(|_| self.remotes_on())
    }

    /// The AppImage's menu entry offer: a desktop install, as `cli_link`.
    pub(crate) fn menu_entry(&self) -> Option<&crate::appimage::MenuEntry> {
        self.menu_entry.as_ref().filter(|_| self.remotes_on())
    }

    /// A note or folder moved (`to`) or went away (`None`) through the API: the pins follow
    /// (R5c), and the public links to pages under a folder are revoked (`page_links.rs`). The
    /// file change is done, so a database error only loses pins, never the change.
    pub(crate) fn pins_moved(&self, vault: &str, from: &str, to: Option<&str>, folder: bool) {
        if folder {
            let opened = crate::server::vault(self, vault).ok();
            let fold = |path: &str| match &opened {
                Some(vault) => vault.fold(path),
                None => path.to_string(),
            };
            if let Some(Err(e)) = self
                .store()
                .map(|store| store.revoke_links_under(vault, from, fold))
            {
                eprintln!("public links of vault {vault} not revoked: {e}");
            }
        }
        if let Some(Err(e)) = self
            .store()
            .map(|store| store.move_pins(vault, from, to, folder))
        {
            eprintln!("pins of vault {vault} not updated: {}", e.1);
        }
    }

    pub(crate) fn data_dir(&self) -> Option<&std::path::Path> {
        self.data_dir.as_deref()
    }

    /// The host `git`, if any.
    pub(crate) fn git(&self) -> Option<&std::path::Path> {
        self.git.as_deref()
    }

    /// The `ssh` program of GitHub vaults.
    pub(crate) fn ssh(&self) -> &std::path::Path {
        &self.ssh
    }

    pub(crate) fn config_edit(&self) -> MutexGuard<'_, ()> {
        self.config_edit.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// No token, lock or accounts, and `FLUFFMIND_ALLOW_OPEN=1`: anyone who reaches it is
    /// the owner.
    pub(crate) fn open_off_loopback(&self) -> bool {
        self.allow_open
            && self.token.is_none()
            && self.solo_secret().is_none()
            && self.team.is_none()
    }

    fn vaults(&self) -> std::sync::RwLockReadGuard<'_, Vaults> {
        self.vaults.read().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn vault_entries(&self) -> Vec<VaultEntry> {
        self.vaults().entries.clone()
    }

    /// The name of vault `id`, else its id (`GET /api/vaults`).
    pub(crate) fn vault_name(&self, id: &str) -> String {
        self.vaults()
            .entries
            .iter()
            .find(|entry| entry.id == id)
            .and_then(|entry| entry.name.clone())
            .unwrap_or_else(|| id.to_string())
    }

    pub(crate) fn transfer_limits(&self) -> crate::transfer::Limits {
        self.transfer_limits
    }

    /// Where an export or an import keeps its zip meanwhile: the data dir (the system's temp
    /// folder is not writable on Android).
    pub(crate) fn spool_dir(&self) -> PathBuf {
        self.data_dir.clone().unwrap_or_else(std::env::temp_dir)
    }

    /// Each open vault's snapshotter, in `fluffmind.toml` order.
    pub(crate) fn snapshotters(&self) -> Vec<(String, Arc<Snapshotter>)> {
        let vaults = self.vaults();
        vaults
            .entries
            .iter()
            .filter_map(|e| Some((e.id.clone(), vaults.snapshots.get(&e.id)?.clone())))
            .collect()
    }

    pub(crate) fn vault_ids(&self) -> Vec<String> {
        self.vaults().entries.iter().map(|e| e.id.clone()).collect()
    }

    /// Opens (canonicalizes) every vault root of `entries`; an entry that did not change
    /// keeps its open vault (index, watcher, pending snapshot). A missing folder fails.
    pub(crate) fn open_vaults(&self, entries: Vec<VaultEntry>) -> Result<Vaults, String> {
        check_roots(&entries, self.data_dir.as_deref())?;
        let current = self.vaults();
        let mut next = Vaults::default();
        for entry in &entries {
            // The templates folder, the module switches and the sync targets are read from
            // `entries`: changing them alone keeps the vault open.
            let unchanged = current.entries.iter().any(|e| {
                *e == VaultEntry {
                    templates: e.templates.clone(),
                    modules: e.modules.clone(),
                    sync: e.sync.clone(),
                    history_days: e.history_days,
                    ..entry.clone()
                }
            });
            if let (true, Some(vault), Some(snapshot)) = (
                unchanged,
                current.open.get(&entry.id),
                current.snapshots.get(&entry.id),
            ) {
                next.open.insert(entry.id.clone(), vault.clone());
                next.snapshots.insert(entry.id.clone(), snapshot.clone());
                continue;
            }
            let vault = Vault::open(
                &entry.path,
                entry.content_roots.clone(),
                self.moves.clone(),
                self.folder_locks.as_ref(),
            )?;
            let mut snapshot = Snapshotter::new(
                entry.git,
                self.git.clone(),
                entry.git_init,
                entry.path.clone(),
                self.snapshot_idle,
                vault.write_lock(),
            )
            .with_instance(self.instance.clone())
            .with_manual_gap(self.manual_gap)
            .with_authors(&entry.id, self.identities.clone())
            .with_after_run({
                let (events, id) = (self.events.clone(), entry.id.clone());
                Box::new(move || {
                    let _ = events.send(VaultEvent {
                        vault: id.clone(),
                        change: "snapshot",
                        ..Default::default()
                    });
                })
            });
            if let Some((after, pause)) = self.snapshot_long {
                snapshot = snapshot.with_long_writes(after, pause);
            }
            // The store names versions as the snapshotter names commits.
            let vault = vault.with_trash_cap(self.trash_cap);
            let vault = Arc::new(match &self.history {
                Some(history) => vault.with_history(history, &entry.id, snapshot.who()),
                None if self.history_broken => vault.requiring_trash(),
                None => vault,
            });
            if let Some(sink) = vault.history().cloned() {
                snapshot = snapshot.with_session_end(Box::new(move |author| {
                    sink.session_end(Some(author));
                }));
            }
            if let Some(remote) = &entry.remote {
                let data_dir = self
                    .data_dir
                    .as_deref()
                    .ok_or_else(|| format!("vault \"{}\": a remote needs a data dir", entry.id))?;
                let env = github::remote_env(data_dir, &entry.id, &self.ssh, remote.ssh())?;
                // Remote commits landed: rescan, and tell the UI (not a save: no snapshot).
                let (changed, events, id) = (vault.clone(), self.events.clone(), entry.id.clone());
                let on_change = Box::new(move || {
                    changed.rescan();
                    let _ = events.send(VaultEvent {
                        vault: id.clone(),
                        change: "tree",
                        ..Default::default()
                    });
                });
                snapshot = snapshot.with_remote(
                    Remote {
                        branch: remote.branch.clone(),
                        update: remote.update,
                        interval: Duration::from_secs(remote.interval_minutes * 60),
                        env,
                        tree_caps: self.tree_caps,
                    },
                    on_change,
                );
            }
            let snapshot = Arc::new(snapshot);
            // Before anything reads or writes the vault (ADR-035 § 4b). Not while a snapshotter
            // of this process is on the folder (a vault edit): its checkout may be running,
            // and every commit recovers first anyway.
            let opened = !current
                .entries
                .iter()
                .any(|e| e.id == entry.id && e.path == entry.path);
            if opened {
                snapshot.recover_at_open();
            }
            snapshot.check_waiting(opened);
            // Sessions a crash left open end now.
            if let Some(sink) = vault.history().filter(|_| opened) {
                sink.session_end(None);
            }
            // A list never installed drops it, which ends its update task too.
            snapshot.start_updates();
            next.open.insert(entry.id.clone(), vault);
            next.snapshots.insert(entry.id.clone(), snapshot);
        }
        next.entries = entries;
        Ok(next)
    }

    /// Requests already holding a vault finish on it. Sync targets added get their schedule,
    /// removed ones lose it.
    pub(crate) fn install_vaults(&self, vaults: Vaults) {
        let targets: Vec<(String, String, Duration)> = vaults
            .entries
            .iter()
            .flat_map(|e| {
                e.sync
                    .iter()
                    .map(|t| (e.id.clone(), t.id.clone(), crate::sync::engine::interval(t)))
            })
            .collect();
        {
            let mut current = self.vaults.write().unwrap_or_else(|e| e.into_inner());
            // What an edited vault had not committed yet moves to its new snapshotter.
            for (id, snapshot) in &vaults.snapshots {
                if let Some(old) = current.snapshots.get(id) {
                    if !Arc::ptr_eq(old, snapshot) {
                        snapshot.inherit(old);
                    }
                }
            }
            *current = vaults;
        }
        self.syncs.refresh(&targets);
        // At start, and at once when a retention changes.
        self.prune_history();
    }

    /// Drops what each open vault's retention no longer keeps (ADR-036 § 8).
    fn prune_history(&self) {
        let Some(history) = &self.history else {
            return;
        };
        let vaults = self.vaults();
        let due: Vec<_> = vaults
            .entries
            .iter()
            .filter_map(|e| {
                let sink = vaults.open.get(&e.id)?.history()?;
                Some((sink.vault(), e.history_retention()))
            })
            .collect();
        drop(vaults);
        history.prune(due);
    }

    /// The vault the UI edits when none is chosen: the first one configured.
    pub(crate) fn first_vault(&self) -> Option<String> {
        self.vaults().entries.first().map(|e| e.id.clone())
    }

    /// Every successful change goes through here: it also records it for the vault's
    /// snapshot, under its author.
    pub(crate) fn emit(&self, actor: &Actor, vault: &str, change: &'static str, id: Option<&str>) {
        self.emit_by(actor, vault, change, id, false);
    }

    /// `emit` for a change made through the agent API (event `agent: true`, card A10).
    pub(crate) fn emit_agent(&self, auth: &AgentAuth, change: &'static str, id: Option<&str>) {
        self.emit_by(&auth.actor, &auth.vault, change, id, true);
    }

    fn emit_by(
        &self,
        actor: &Actor,
        vault: &str,
        change: &'static str,
        id: Option<&str>,
        agent: bool,
    ) {
        let id = id.map(|id| id.trim().to_string());
        // What the event changed on disk: a note by its id, an attachment by its path.
        let path = id.as_deref().and_then(|id| match change {
            "attachment" | "page" => Some(id.to_string()),
            "created" | "changed" | "deleted" => Some(format!("{id}.md")),
            _ => None,
        });
        let changes: Vec<Change> = path.into_iter().map(Change::file).collect();
        let event = VaultEvent {
            vault: vault.to_string(),
            change,
            id,
            agent,
            ..Default::default()
        };
        self.send(actor, &changes, event);
    }

    /// An import wrote `paths`: one `tree` event (one per file would overflow the streams),
    /// each path recorded for the vault's snapshot.
    pub(crate) fn emit_imported(
        &self,
        actor: &Actor,
        vault: &str,
        paths: impl Iterator<Item = String>,
    ) {
        let changes: Vec<Change> = paths.map(Change::file).collect();
        let event = VaultEvent {
            vault: vault.to_string(),
            change: "tree",
            ..Default::default()
        };
        self.send(actor, &changes, event);
    }

    /// The trash changed: an event only, nothing for the snapshot.
    pub(crate) fn emit_trash(&self, vault: &str) {
        let _ = self.events.send(VaultEvent {
            vault: vault.to_string(),
            change: "trash",
            ..Default::default()
        });
    }

    /// A folder created or deleted: a `tree` event.
    pub(crate) fn emit_folder(&self, actor: &Actor, vault: &str, path: &str) {
        let change = Change {
            path: path.trim().trim_matches('/').to_string(),
            from: None,
            folder: true,
        };
        let event = VaultEvent {
            vault: vault.to_string(),
            change: "tree",
            ..Default::default()
        };
        self.send(actor, &[change], event);
    }

    /// A note or folder moved from `from` to `to` (ADR-028 § 7): one `moved`, then the events
    /// today's listeners know (`deleted` + `created` for a note, `tree` for a folder), then
    /// `changed` for each note whose links it rewrote (`rewritten`, ids after the move).
    /// `agent`: moved through the agent API.
    pub(crate) fn emit_moved(
        &self,
        actor: &Actor,
        vault: &str,
        (from, to): (&str, &str),
        folder: bool,
        rewritten: &[String],
        agent: bool,
    ) {
        let (from, to) = (from.trim(), to.trim());
        let path = |id: &str| match folder {
            true => id.to_string(),
            false => format!("{id}.md"),
        };
        // The target, with where it came from, then what left the source.
        let changes = [
            Change {
                path: path(to),
                from: Some(path(from)),
                folder,
            },
            Change {
                path: path(from),
                from: None,
                folder,
            },
        ];
        let event = VaultEvent {
            vault: vault.to_string(),
            change: "moved",
            id: Some(from.to_string()),
            to: Some(to.to_string()),
            folder: Some(folder),
            agent,
        };
        self.send(actor, &changes, event);
        if folder {
            self.emit_by(actor, vault, "tree", None, agent);
        } else {
            self.emit_by(actor, vault, "deleted", Some(from), agent);
            self.emit_by(actor, vault, "created", Some(to), agent);
        }
        for id in rewritten {
            self.emit_by(actor, vault, "changed", Some(id), agent);
        }
    }

    /// One attachment moved alone (ADR-029 § 3): `moved` (`folder: false`), then `attachment`
    /// (the new path: the SPA's file list), then `changed` for each note whose links it rewrote.
    pub(crate) fn emit_file_moved(
        &self,
        actor: &Actor,
        vault: &str,
        from: &str,
        to: &str,
        rewritten: &[String],
    ) {
        let (from, to) = (from.trim(), to.trim());
        let changes = [
            Change {
                path: to.to_string(),
                from: Some(from.to_string()),
                folder: false,
            },
            Change::file(from.to_string()),
        ];
        let event = VaultEvent {
            vault: vault.to_string(),
            change: "moved",
            id: Some(from.to_string()),
            to: Some(to.to_string()),
            folder: Some(false),
            ..Default::default()
        };
        self.send(actor, &changes, event);
        self.emit(actor, vault, "attachment", Some(to));
        for id in rewritten {
            self.emit(actor, vault, "changed", Some(id));
        }
    }

    fn send(&self, actor: &Actor, changes: &[Change], event: VaultEvent) {
        // A local write through the app: the vault's sync targets run once it settles.
        self.syncs.touched(&event.vault);
        self.send_quiet(actor, changes, event);
    }

    /// A change the sync engine made to `path` (ADR-031 § 2.6): the event and the instance's
    /// snapshot timer, but never a new sync run (`change` `sync`, no path: a target's status
    /// changed).
    pub(crate) fn emit_from_sync(
        &self,
        vault: &str,
        change: &'static str,
        id: Option<&str>,
        path: Option<&str>,
    ) {
        let changes: Vec<Change> = path
            .map(|p| Change::file(p.to_string()))
            .into_iter()
            .collect();
        let event = VaultEvent {
            vault: vault.to_string(),
            change,
            id: id.map(str::to_string),
            ..Default::default()
        };
        self.send_quiet(&Actor::INSTANCE, &changes, event);
    }

    fn send_quiet(&self, actor: &Actor, changes: &[Change], event: VaultEvent) {
        if let Some(snapshot) = self.vaults().snapshots.get(&event.vault) {
            snapshot.touched(actor, changes);
        }
        // No subscriber is not an error.
        let _ = self.events.send(event);
    }
}

pub(crate) type Shared = Arc<AppState>;

/// `{ error, reason? }`: `reason` names a refusal the SPA words itself (ADR-028 § 6).
#[derive(Debug)]
pub struct ApiError(
    pub(crate) StatusCode,
    pub(crate) String,
    pub(crate) Option<&'static str>,
);

impl ApiError {
    pub(crate) fn new(status: StatusCode, message: &str) -> Self {
        Self(status, message.to_string(), None)
    }

    pub(crate) fn bad_request(message: &str) -> Self {
        Self::new(StatusCode::BAD_REQUEST, message)
    }

    pub(crate) fn not_found(message: &str) -> Self {
        Self::new(StatusCode::NOT_FOUND, message)
    }

    pub(crate) fn body(&self) -> Value {
        match self.2 {
            Some(reason) => json!({ "error": self.1, "reason": reason }),
            None => json!({ "error": self.1 }),
        }
    }
}

impl From<VaultError> for ApiError {
    fn from(error: VaultError) -> Self {
        match error {
            VaultError::Invalid(m) => Self::new(StatusCode::BAD_REQUEST, &m),
            VaultError::NotFound(m) => Self::new(StatusCode::NOT_FOUND, &m),
            VaultError::Conflict(m) => Self::new(StatusCode::CONFLICT, &m),
            VaultError::Refused(status, reason, m) => Self(
                StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
                m,
                Some(reason),
            ),
            VaultError::Stale(_) => Self(
                StatusCode::CONFLICT,
                crate::vault::STALE.into(),
                Some("conflict"),
            ),
            VaultError::Io(e) => Self::new(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(self.body())).into_response()
    }
}

/// Opens (canonicalizes) every vault root; a missing folder fails startup.
pub fn router(config: Config) -> Result<Router, String> {
    router_with_handle(config).map(|(router, _)| router)
}

/// The running server's state, for the process that serves it (`service::supervise`, the
/// Android app).
#[derive(Clone)]
pub struct Handle(Shared);

impl Handle {
    /// Closes every vault (they go to the agent service): each folder lock goes once the
    /// requests still holding its vault finish.
    pub fn close_vaults(&self) {
        self.0.install_vaults(Vaults::default());
    }

    /// Runs every vault's sync targets now and returns once they ended, as the Android app does
    /// when it comes to the foreground and when it is left (PRD-055 O1). A stopped target
    /// (signed out, forbidden) stays stopped and one whose module is off does not run; one in a
    /// failure's backoff runs too.
    /// A run already going is waited for, then the target runs again, for what changed since
    /// that run began (`engine::asked`). Dropping the future never cuts a run.
    pub async fn sync_all(&self) {
        let mut runs = Vec::new();
        for entry in self.0.vault_entries() {
            for target in &entry.sync {
                let (state, vault, target) = (self.0.clone(), entry.id.clone(), target.id.clone());
                runs.push(tokio::spawn(async move {
                    crate::sync::engine::asked(&state, &vault, &target).await
                }));
            }
        }
        for run in runs {
            let _ = run.await;
        }
    }

    /// The server stops: every vault's pending changes are committed, with no network call.
    pub async fn commit_pending(&self) {
        self.0.commit_pending().await;
    }
}

impl AppState {
    pub(crate) async fn commit_pending(&self) {
        let snapshots: Vec<_> = self.vaults().snapshots.values().cloned().collect();
        for snapshot in snapshots {
            snapshot.shutdown().await;
        }
        // Every writing session ends: the version store takes each author's notes.
        if let Some(history) = &self.history {
            for vault in self.vaults().open.values() {
                if let Some(sink) = vault.history() {
                    sink.session_end(None);
                }
            }
            history.flush().await;
        }
    }
}

/// `router`, and a `Handle` on its state.
pub fn router_with_handle(config: Config) -> Result<(Router, Handle), String> {
    let state = state(config)?;
    let routes = api::routes()
        .merge(attachments::routes())
        .merge(crate::pages::routes())
        .merge(crate::transfer::routes())
        .merge(page_links::routes())
        .merge(crate::history::routes())
        .merge(crate::history::trash::routes())
        .merge(prefs::routes())
        .merge(crate::templates::routes())
        .merge(agent::routes())
        .merge(team::vault_routes())
        .merge(github::admin_routes())
        .merge(github::vault_routes())
        .merge(crate::modules::routes(state.module("test").is_some()))
        .merge(crate::sync::api::routes());
    // The solo routes answer once a lock is set, even one set while running.
    let routes = if state.team.is_some() {
        routes.merge(team::routes())
    } else {
        routes.merge(auth::routes())
    };
    // Elsewhere `/api/remotes*` is an unknown route (404).
    let remotes = state.remotes_on();
    let routes = if remotes {
        routes.merge(crate::remote::routes())
    } else {
        routes
    };
    // Elsewhere `/api/system/agent-service` is an unknown route too.
    let routes = if state.agent_service().is_some() {
        routes.merge(crate::service::routes())
    } else {
        routes
    };
    // So is `/api/system/cli-path`.
    let routes = if state.cli_path().is_some() {
        routes.merge(crate::cli_path::routes())
    } else {
        routes
    };
    let routes = if state.menu_entry().is_some() {
        routes.merge(crate::appimage::routes())
    } else {
        routes
    };
    let routes = routes
        .route_service("/api/mcp", mcp::http_service(state.clone()))
        .route("/api/lock", put(auth::set_lock))
        .route("/api/session", get(session))
        .route(
            "/api/account/git-identity",
            get(identity::get_identity).put(identity::put_identity),
        )
        .route("/api/vaults", get(list_vaults))
        .route("/health", get(health))
        .route("/core/v1/events", get(events))
        .route("/core/v1/vaults/{vault}/notes", get(list_notes))
        .route("/core/v1/vaults/{vault}/graph", get(graph))
        .route("/core/v1/vaults/{vault}/search", get(search))
        .route(
            "/core/v1/vaults/{vault}/notes/{*id}",
            get(get_note)
                .put(put_note)
                .patch(rename_note)
                .delete(delete_note),
        )
        .route("/core/v1/vaults/{vault}/folders", post(create_folder))
        .route(
            "/core/v1/vaults/{vault}/folders/{*path}",
            patch(rename_folder).delete(delete_folder),
        )
        .route(
            "/core/v1/vaults/{vault}/snapshot",
            get(snapshot_status).post(snapshot_now),
        )
        .fallback(api::fallback)
        .method_not_allowed_fallback(api::fallback)
        .layer(DefaultBodyLimit::max(BODY_LIMIT));
    // Calls on a remote vault (RS3) leave for that server once the gate let them in.
    let routes = if remotes {
        routes.layer(middleware::from_fn_with_state(
            state.clone(),
            crate::remote::proxy,
        ))
    } else {
        routes
    };
    let routes = routes
        .layer(middleware::from_fn_with_state(state.clone(), gate))
        .with_state(state.clone());
    Ok((routes, Handle(state)))
}

/// The server's state without its routes (`router`; `fluffmind mcp` serves it over stdio).
pub(crate) fn state(config: Config) -> Result<Shared, String> {
    let secret = config.lock.as_ref().map(|lock| lock.secret);
    let solo = match (secret, config.users, config.data_dir.as_deref()) {
        (Some(_), true, _) => return Err("Auth mode users takes no PIN or password".into()),
        (Some(_), false, None) => return Err("A lock needs a data dir for its sessions".into()),
        (Some(_), false, Some(dir)) => Some(Solo::new(secret, dir, config.secure_cookie)?),
        // An open instance served without a database before R5c: a data dir it cannot write
        // only turns the pins (and a lock set from the UI) off, it does not stop the server.
        (None, false, Some(dir)) => Solo::new(None, dir, config.secure_cookie)
            .inspect_err(|e| eprintln!("preferences off (no fluffmind.db): {e}"))
            .ok(),
        (None, _, _) => None,
    };
    let team = match config.users {
        true => {
            let dir = config
                .data_dir
                .as_deref()
                .ok_or("Auth mode users needs a data dir for its accounts")?;
            Some(Team::new(dir, config.secure_cookie)?)
        }
        false => None,
    };
    if config.forward.is_some() && secret.is_none() && team.is_none() {
        return Err(
            "[forward_auth] needs an [auth] mode: \"password\", \"pin\" or \"users\" (an open instance has no one to sign in)"
                .into(),
        );
    }
    // A data dir it cannot read turns every module off (the safe side), as the preferences.
    let modules_enabled = match config.data_dir.as_deref() {
        Some(dir) => crate::config::load_modules(dir)
            .inspect_err(|e| eprintln!("modules off: {e}"))
            .unwrap_or_default(),
        None => Vec::new(),
    };
    let store = solo
        .as_ref()
        .map(|solo| &solo.store)
        .or(team.as_ref().map(|team| &team.store));
    let instance = store.and_then(|store| {
        store
            .instance_id()
            .inspect_err(|e| eprintln!("no instance id (writer claims off): {e}"))
            .ok()
    });
    // A connection of their own: snapshotters outlive no request and hold no lock of the gate.
    let identities = match (&instance, config.data_dir.as_deref()) {
        (Some(_), Some(dir)) => Store::open(dir)
            .inspect_err(|e| eprintln!("no git identities: {e}"))
            .ok()
            .map(Arc::new),
        _ => None,
    };
    // A store that does not open turns the history off, it does not stop the server.
    let history_path = config
        .history_db
        .clone()
        .or_else(|| config.data_dir.as_ref().map(|dir| dir.join("history.db")));
    let history_wanted = history_path.is_some();
    let history = history_path.and_then(|path| {
        History::open(&path)
            .inspect_err(|e| eprintln!("no note history: {e}"))
            .ok()
    });
    let state: Shared = Arc::new(AppState {
        vaults: RwLock::default(),
        history_broken: history_wanted && history.is_none(),
        trash_cap: config.trash_cap.unwrap_or(crate::history::trash::TRASH_CAP),
        history,
        git: config.git,
        snapshot_idle: config.snapshot_idle,
        snapshot_long: config.snapshot_long,
        identities,
        ssh: config.ssh.unwrap_or_else(|| PathBuf::from("ssh")),
        manual_gap: config
            .manual_gap
            .unwrap_or(crate::snapshot::DEFAULT_MANUAL_GAP),
        tree_caps: config.tree_caps.unwrap_or((
            crate::snapshot::MAX_TREE_BYTES,
            crate::snapshot::MAX_TREE_FILES,
        )),
        transfer_limits: config.transfer_limits.unwrap_or_default(),
        moves: MoveOptions {
            folds_case: config.folds_case,
            cap: config.move_cap.unwrap_or(crate::vault::MOVE_CAP),
            budget: config.move_budget.unwrap_or(crate::vault::MOVE_BUDGET),
            fail_swap_at: config.move_fail_swap_at,
        },
        folder_locks: config.folder_locks,
        cli_link: config.cli_link,
        agent_service: config.agent_service,
        cli_path: config.cli_path,
        menu_entry: config.menu_entry,
        android: config.android,
        instance,
        data_dir: config.data_dir,
        token: config.token,
        allow_open: config.allow_open,
        spa_dir: config.spa_dir,
        events: broadcast::channel(EVENT_BUFFER).0,
        revoked: broadcast::channel(16).0,
        session_recheck: config.session_recheck.unwrap_or(SESSION_RECHECK),
        solo,
        team,
        forward: config.forward,
        // `secure_cookie` is set exactly when the server binds a non-loopback host.
        loopback: !config.secure_cookie,
        editable_vaults: config.editable_vaults,
        config_edit: Mutex::new(()),
        agents: Default::default(),
        links: Default::default(),
        remotes: Default::default(),
        registry: crate::modules::BUILTIN
            .iter()
            .copied()
            .chain(config.test_module.then_some(&crate::modules::TEST_MODULE))
            .chain(config.test_module.then_some(&crate::sync::folder::MODULE))
            .collect(),
        modules_enabled: RwLock::new(modules_enabled),
        sync_backends: crate::sync::BACKENDS
            .iter()
            .copied()
            .chain(config.test_module.then_some(&crate::sync::folder::BACKEND))
            .collect(),
        syncs: crate::sync::schedule::Syncs::new(
            config.sync_scheduler,
            crate::sync::schedule::DEBOUNCE,
            config
                .sync_manual_gap
                .unwrap_or(crate::sync::schedule::MANUAL_GAP),
        ),
    });
    state.syncs.bind(Arc::downgrade(&state));
    state.install_vaults(state.open_vaults(config.vaults)?);
    if let (Some(_), Ok(runtime)) = (&state.history, tokio::runtime::Handle::try_current()) {
        let state = Arc::downgrade(&state);
        runtime.spawn(async move {
            loop {
                tokio::time::sleep(crate::history::PRUNE_EVERY).await;
                let Some(state) = state.upgrade() else {
                    break;
                };
                state.prune_history();
            }
        });
    }
    Ok(state)
}

fn tokens_match(expected: &str, given: &str) -> bool {
    // Constant-time on equal lengths; the length itself is not secret.
    expected.len() == given.len()
        && expected
            .bytes()
            .zip(given.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

/// `Host` names a loopback address (port optional): the same set the bind check accepts.
/// Blocks DNS rebinding on the tokenless loopback server: a rebound page still sends its
/// own hostname.
pub(crate) fn is_loopback_host(host: &str) -> bool {
    let name = match host.rsplit_once(':') {
        Some((name, port)) if port.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => host,
    };
    let name = name
        .strip_prefix('[')
        .and_then(|n| n.strip_suffix(']'))
        .unwrap_or(name);
    is_loopback(name)
}

/// The request's media type is `mime` (parameters ignored).
pub(crate) fn content_type_is(headers: &axum::http::HeaderMap, mime: &str) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case(mime))
}

/// Writes must be `application/json`: a cross-origin page can only send it after a CORS
/// preflight, which the server never grants (no-cors `text/plain` would otherwise pass).
/// The exceptions are raw uploads, as `application/octet-stream` (not CORS-safelisted
/// either): `POST /api/attachments` (ADR-026 § 4) and a vault's import.
fn csrf_safe(request: &Request) -> bool {
    let path = request.uri().path();
    let upload = path == "/api/attachments"
        || path
            .strip_prefix("/api/vaults/")
            .and_then(|rest| rest.strip_suffix("/import"))
            .is_some_and(|vault| !vault.contains('/'));
    content_type_is(request.headers(), "application/json")
        || (request.method() == Method::POST
            && upload
            && content_type_is(request.headers(), "application/octet-stream"))
}

fn has_bearer(token: &str, request: &Request) -> bool {
    request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .is_some_and(|(_, given)| tokens_match(token, given))
}

/// What a route asks of a team-mode caller (`gate`). Classified from the method and the raw
/// path only: the vault id is the same first segment the router extracts, and a granted id
/// never contains `%`, so an encoded path cannot name another vault (it fails closed).
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Need {
    Public,
    /// Any signed-in account.
    Signed,
    /// At least this role on the vault named in the path.
    Vault(String, Role),
    /// At least this role on the caller's UI vault (`api.rs`, no vault in the path).
    Ui(Role),
    Admin,
    /// An agent token, never a session, in every mode (`agent::authenticate`, R6).
    Agent,
}

pub(crate) fn need(method: &Method, path: &str) -> Need {
    let read_or_write = if matches!(*method, Method::GET | Method::HEAD) {
        Role::Read
    } else {
        Role::Write
    };
    let first = |rest: &str| rest.split('/').next().unwrap_or("").to_string();
    // `/invite/{token}` and `/password/{token}` only: a deeper path would reach the SPA
    // fallback without a session.
    let invitation = ["/invite/", "/password/"].iter().any(|prefix| {
        path.strip_prefix(prefix)
            .is_some_and(|token| !token.contains('/'))
    });
    // A public page link (ADR-033): `/s/{token}` and `/s/v/{view id}` only; the gate answers
    // 404 to anything else under `/s/`.
    if path == "/health" || path == "/login" || invitation || page_links::is_public_path(path) {
        return Need::Public;
    }
    // App-wide Settings → Agents (card A4): a person's list, never an agent token's.
    if path == "/api/agent/vaults" {
        return Need::Signed;
    }
    if path == "/api/mcp" || path.starts_with("/api/agent/") {
        return Need::Agent;
    }
    if let Some(rest) = path.strip_prefix("/core/v1/vaults/") {
        return Need::Vault(first(rest), read_or_write);
    }
    if let Some(rest) = path.strip_prefix("/api/vaults/") {
        // The caller's own pins (R5c): anyone who reads the vault may pin, so a write too.
        // Templates are read with it as well.
        if let Some((vault, _)) = path_vault(path) {
            return Need::Vault(vault.to_string(), Role::Read);
        }
        // Sync targets (ADR-031 § 3, Q6a; Sync1 2026-12-14): writers read their status and
        // conflicts, run Sync now and confirm a paused run; owners configure them (and test
        // unsaved settings, `…/sync/probe`; create, import or remove the vault's key,
        // `…/sync/key`, whose recipient writers may read).
        if let Some((vault, sync)) = rest.split_once("/sync/") {
            let writer = *method == Method::GET
                || (*method == Method::POST
                    && sync.starts_with("targets/")
                    && (sync.ends_with("/run") || sync.ends_with("/confirm")));
            let role = if writer { Role::Write } else { Role::Owner };
            return Need::Vault(vault.to_string(), role);
        }
        // The version retention (ADR-036 § 9): readers see it, owners set it.
        if let Some(vault) = rest.strip_suffix("/history/settings") {
            let role = if read_or_write == Role::Read {
                Role::Read
            } else {
                Role::Owner
            };
            return Need::Vault(vault.to_string(), role);
        }
        // Export and import (card android-3): readers take a copy out, writers bring one in.
        match rest.split_once('/') {
            Some((vault, "export")) => return Need::Vault(vault.to_string(), Role::Read),
            Some((vault, "import")) => return Need::Vault(vault.to_string(), Role::Write),
            _ => {}
        }
        // Grants and invitations of one vault.
        return Need::Vault(first(rest), Role::Owner);
    }
    if path == "/api/admin" || path.starts_with("/api/admin/") {
        return Need::Admin;
    }
    let ui = [
        "/api/notes",
        "/api/folders",
        "/api/attachments",
        "/api/pages",
        "/api/history",
        "/api/trash",
    ]
    .iter()
    .any(|p| path == *p || path.starts_with(&format!("{p}/")))
        || matches!(
            path,
            "/api/graph"
                | "/api/search"
                | "/api/daily-template"
                | "/api/sync-status"
                | "/api/sync/snapshot"
                | "/api/events"
        );
    if ui {
        return Need::Ui(read_or_write);
    }
    // A member's own sessions and password (UI-9).
    if path == "/api/sessions" || path.starts_with("/api/sessions/") {
        return Need::Signed;
    }
    if path == "/api" || path.starts_with("/api/") {
        return match path {
            // `/api/modules`: each account sees the modules of the vaults it reads.
            "/api/session"
            | "/api/vaults"
            | "/api/account/password"
            | "/api/account/git-identity"
            | "/api/modules" => Need::Signed,
            // Unknown routes (404): only an admin learns that, others get 403.
            _ => Need::Admin,
        };
    }
    // `/logout`, `/core/v1/events` (filtered per event), the SPA.
    Need::Signed
}

/// The vault the UI edits for a team member: the one it asks for (`requested_vault`), else
/// the first configured one they can read.
#[derive(Clone, Debug)]
pub(crate) struct UiVault(pub(crate) String);

/// The vault a UI call names with `?vault=<id>` (PRD-044 UI-3: the vault of the page's
/// `/v/<vault>/…` URL), read the same way by the gate and `api::Ui`. Not decoded: a vault id
/// never needs encoding, so an encoded value names no vault and fails closed.
pub(crate) fn requested_vault(uri: &Uri) -> Option<String> {
    uri.query()?
        .split('&')
        .find_map(|pair| pair.strip_prefix("vault="))
        .filter(|id| !id.is_empty())
        .map(str::to_string)
}

/// Checks `need` for `member`; `Err` is the 403 to answer.
fn authorize(
    state: &AppState,
    team: &Team,
    member: &Member,
    need: &Need,
    requested: Option<&str>,
) -> Result<Option<UiVault>, ApiError> {
    let forbidden = || ApiError(StatusCode::FORBIDDEN, "Forbidden".into(), None);
    match need {
        Need::Public | Need::Signed => Ok(None),
        Need::Admin if member.admin => Ok(None),
        // The gate never asks a session for an agent route.
        Need::Admin | Need::Agent => Err(forbidden()),
        Need::Vault(vault, role) => match team.store.role(member, vault) {
            Some(granted) if granted >= *role => Ok(None),
            _ => Err(forbidden()),
        },
        Need::Ui(role) => {
            let (vault, granted) = match requested {
                Some(id) => (
                    id.to_string(),
                    team.store.role(member, id).ok_or_else(forbidden)?,
                ),
                None => state
                    .vault_ids()
                    .into_iter()
                    .find_map(|id| team.store.role(member, &id).map(|role| (id, role)))
                    .ok_or_else(|| {
                        ApiError(
                            StatusCode::FORBIDDEN,
                            "No vault is shared with you".into(),
                            None,
                        )
                    })?,
            };
            if granted < *role {
                return Err(forbidden());
            }
            Ok(Some(UiVault(vault)))
        }
    }
}

/// Every route except `/health`, the PWA files (and `/login` when locked, `/invite/*` and `/password/*` in
/// team mode) needs
/// the bearer token (when set) or a session (when locked or in team mode); a page request
/// without either gets the lock or sign-in page. A team session also needs the route's role
/// (`need`), else 403. Without a token, a password or accounts, loopback `Host` only (unless
/// `FLUFFMIND_ALLOW_OPEN=1`). Every write (DELETE included) must be JSON: with no CORS ever
/// granted, that keeps other sites' pages from writing (the UI's CSRF guard).
///
/// Forward-auth (R5b): the identity header is removed from every request and believed only
/// from a trusted proxy; it then stands for a session (the owner, or the account it names).
///
/// Agent routes (R6) take an agent token instead, whatever the mode (`agent::authenticate`).
///
/// A device credential (RS1, `Authorization: Bearer fm_device_…`) stands for its session (the
/// solo owner, or its account in team mode) on `device_route` only: 403 elsewhere, 401 once
/// its row is gone.
async fn gate(State(state): State<Shared>, mut request: Request, next: Next) -> Response {
    let forwarded = state
        .forward
        .as_ref()
        .and_then(|forward| forward.take_identity(&mut request));
    // Read once per request: the owner may set a lock while the server runs (UI-9).
    let secret = state.solo_secret();
    let password = secret == Some(Secret::Password);
    if state.token.is_none() && !state.allow_open && !password && state.team.is_none() {
        // A missing Host is not a browser (they always send it): HTTP/1.0 probes and
        // in-process tests.
        let host = request.headers().get(header::HOST);
        if host.is_some_and(|h| !h.to_str().is_ok_and(is_loopback_host)) {
            return ApiError(StatusCode::FORBIDDEN, "Forbidden host".into(), None).into_response();
        }
    }
    let path = request.uri().path();
    let read = matches!(*request.method(), Method::GET | Method::HEAD);
    // Nothing under `/s/` but a page link's two GETs ever reaches a route or the SPA.
    if page_links::is_link_area(path) && !(read && page_links::is_public_path(path)) {
        return page_links::not_found(request.headers());
    }
    let need = need(request.method(), path);
    let is_page = matches!(*request.method(), Method::GET | Method::HEAD)
        && !path.starts_with("/api/")
        && !path.starts_with("/core/");
    let agent = need == Need::Agent;
    // Who a write of this request is committed as (PRD-053 A1).
    let mut actor = Actor {
        author: match state.team {
            Some(_) => Author::Instance,
            None => Author::Owner,
        },
        via: Some(Via::Web),
    };
    let public = path == "/health"
        || PWA_FILES.contains(&path)
        || (path == "/login" && (secret.is_some() || state.team.is_some()))
        // In every mode, unlike the invitation paths: a stranger has no session.
        || page_links::is_public_path(path)
        || (need == Need::Public && state.team.is_some());
    let locked = state.token.is_some() || secret.is_some() || state.team.is_some();
    if agent {
        // A device credential is never an agent token: it reaches the agent routes (not MCP)
        // of a vault whose agent access is on, as its account (ADR-034 § 6, card A10).
        let auth = match auth::device_token(request.headers()) {
            Some(_) if !device_route(&need, path) => {
                return ApiError(StatusCode::FORBIDDEN, "Forbidden".into(), None).into_response()
            }
            Some(token) => agent::authenticate_device(&state, &request, &token),
            None => agent::authenticate(&state, &request),
        };
        match auth {
            Ok(auth) => {
                actor = auth.actor.clone();
                request.extensions_mut().insert(auth);
            }
            Err(refused) => return refused,
        }
    } else if !public && locked {
        let bearer = state
            .token
            .as_deref()
            .is_some_and(|token| has_bearer(token, &request));
        // A device credential (RS1) stands for its session on its routes only, never a page.
        let device = auth::device_token(request.headers()).filter(|_| !bearer);
        if device.is_some() && (is_page || !device_route(&need, path)) {
            return ApiError(StatusCode::FORBIDDEN, "Forbidden".into(), None).into_response();
        }
        let solo_session = state
            .solo
            .as_ref()
            .and_then(|solo| solo.session(request.headers(), device.as_deref()));
        let solo = secret.is_some()
            && ((forwarded.is_some() && device.is_none()) || solo_session.is_some());
        if let Some(key) = solo_session {
            request.extensions_mut().insert(SoloSession(key));
        }
        let member = match (&state.team, bearer, &device, &forwarded) {
            (Some(team), false, Some(token), _) => team.device(token),
            (Some(team), false, None, Some(identity)) => {
                let auto_create = state.forward.as_ref().is_some_and(|f| f.auto_create);
                match team.forwarded(identity, auto_create) {
                    Ok(member) => Some(member),
                    // A person sent here by the SSO proxy reads why, never a JSON body
                    // (one page for every reason: it names no account).
                    Err(_) if is_page => {
                        return auth::lock_page(
                            Prompt::Refused,
                            request.headers(),
                            StatusCode::FORBIDDEN,
                        )
                    }
                    Err(forbidden) => return forbidden.into_response(),
                }
            }
            (Some(team), false, None, None) => team.member(request.headers()),
            _ => None,
        };
        if let (false, Some(token), Some(store)) = (bearer, &device, state.store()) {
            actor.via = Some(Via::Device(store.device_label(token)));
        }
        if let (Some(team), Some(member)) = (&state.team, member) {
            actor.author = Author::User(member.id);
            let requested = requested_vault(request.uri());
            match authorize(&state, team, &member, &need, requested.as_deref()) {
                Ok(ui) => {
                    if let Some(ui) = ui {
                        request.extensions_mut().insert(ui);
                    }
                    request.extensions_mut().insert(member);
                }
                Err(forbidden) => return forbidden.into_response(),
            }
        } else if !bearer && !solo {
            let prompt = match &state.team {
                Some(_) => Some(Prompt::SignIn),
                None => state.solo.as_ref().and_then(Solo::prompt),
            };
            return match prompt {
                Some(prompt) if is_page => {
                    auth::lock_page(prompt, request.headers(), StatusCode::UNAUTHORIZED)
                }
                _ => {
                    ApiError(StatusCode::UNAUTHORIZED, "Unauthorized".into(), None).into_response()
                }
            };
        }
    }
    if !matches!(*request.method(), Method::GET | Method::HEAD) && !csrf_safe(&request) {
        return ApiError(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "Content-Type must be application/json".into(),
            None,
        )
        .into_response();
    }
    request.extensions_mut().insert(actor);
    next.run(request).await
}

/// The installable app's manifest and icons (desktop light mode): static build files with no
/// data, public so a browser fetching them without the session cookie still can install.
const PWA_FILES: [&str; 4] = [
    "/manifest.webmanifest",
    "/icon-192.png",
    "/icon-512.png",
    "/apple-touch-icon.png",
];

/// `app` tells a second `fluffmind` run that this port is already its app (`desktop.rs`);
/// `api` and `signIn` tell another machine's app whether and how it can sign in here
/// (ADR-025 § 8); `relink` that a move here rewrites links (ADR-028 § 9, PRD-047 Q1);
/// `attachmentWrites` that attachment uploads (with `folder=`), moves and deletes may be relayed
/// here (ADR-026 § 8, ADR-029); `agentApi` the agent API's version (2: content hashes, create,
/// frontmatter patch, query and move, PRD-052 § 1), so a CLI can name an older server.
/// The header names this process (a random id, `service::process_id`): the agent service switch
/// tells another fluffmind on its address from itself.
async fn health(State(state): State<Shared>) -> impl IntoResponse {
    let sign_in = match (state.solo_secret(), &state.team) {
        (Some(secret), _) => secret.name(),
        (None, Some(_)) => "email-password",
        (None, None) => "none",
    };
    (
        [(crate::service::PROCESS_HEADER, crate::service::process_id())],
        Json(json!({
            "ok": true, "app": "fluffmind", "api": REMOTE_API, "signIn": sign_in, "relink": true,
            "attachmentWrites": true, "history": true, "agentApi": agent::AGENT_API,
        })),
    )
}

/// A note or folder move with its follow-ups (pins, events), run as its own task: a caller that
/// goes away (a closed tab, the relay's 30 s deadline) never cuts it between its swaps and its
/// events (ADR-028 § 5). Returns where the item landed and the links it rewrote. `agent`: a
/// move through the agent API (its events say so).
pub(crate) async fn move_item(
    state: &Shared,
    (vault_id, vault): (&str, Arc<Vault>),
    (from, to): (&str, &str),
    folder: bool,
    actor: &Actor,
    agent: bool,
) -> Result<(String, Relinked), ApiError> {
    let actor = actor.clone();
    let (state, vault_id) = (state.clone(), vault_id.to_string());
    let (from, to) = (from.to_string(), to.to_string());
    tokio::spawn(async move {
        let (landed, links) = match folder {
            true => vault.rename_folder(&from, &to, &actor).await?,
            false => vault.rename_note(&from, &to, &actor).await?,
        };
        state.pins_moved(&vault_id, &from, Some(&landed), folder);
        state.emit_moved(
            &actor,
            &vault_id,
            (&from, &landed),
            folder,
            &links.notes,
            agent,
        );
        Ok((landed, links))
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?
}

pub(crate) fn vault(state: &AppState, id: &str) -> Result<Arc<Vault>, ApiError> {
    state
        .vaults()
        .open
        .get(id)
        .cloned()
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "Unknown vault".into(), None))
}

/// `{ mode, git, user? }`: the auth mode, whether snapshots can run (a host `git`, UI-8
/// onboarding), and in team mode the signed-in account. Outside team mode also (UI-9)
/// `loopback` (a PIN may lock it), `lockEditable` (`PUT /api/lock` may set the lock) and,
/// for a PIN, `pinLength`; `remotes: true` where `/api/remotes` exists (RS5: Settings → Servers),
/// never to a device credential (as `list_vaults`: another machine's app does not relay here);
/// `android: true` inside the Android app (`Config::android`).
async fn session(
    State(state): State<Shared>,
    member: Option<Extension<Member>>,
    headers: HeaderMap,
) -> Json<Value> {
    let secret = state.solo_secret();
    let mode = match (secret, &state.team) {
        (Some(secret), _) => secret.name(),
        (None, Some(_)) => "users",
        (None, None) => "none",
    };
    let mut body = json!({ "mode": mode, "git": state.git.is_some() });
    if let Some(Extension(m)) = member {
        body["user"] = json!({ "id": m.id, "email": m.email, "name": m.name, "admin": m.admin });
    }
    if state.team.is_none() {
        body["loopback"] = json!(state.loopback);
        body["lockEditable"] = json!(state.solo.is_some() && !state.open_off_loopback());
    }
    if let (Some(Secret::Pin), Some(solo)) = (secret, &state.solo) {
        body["pinLength"] = json!(solo.pin_length());
    }
    if state.remotes_on() && auth::device_token(&headers).is_none() {
        body["remotes"] = json!(true);
    }
    // The AppImage only: the SPA asks `/api/system/menu-entry` where this is set.
    if state.menu_entry().is_some() && auth::device_token(&headers).is_none() {
        body["menuEntry"] = json!(true);
    }
    if state.android {
        body["android"] = json!(true);
    }
    Json(body)
}

/// `[{ id, name, role, templates, roots? }]` in `fluffmind.toml` order (`name` is the id
/// without one; `templates`: its templates folder, `VaultEntry::templates_folder`; `roots`:
/// the content roots, when the entry has any): in team
/// mode only the vaults the caller can read; otherwise (one owner, or the core's bearer)
/// every vault, as `owner`. Then each remote server's vaults (RS3, `remote::vaults`), never
/// to a device credential (another machine's app does not relay through this one).
async fn list_vaults(
    State(state): State<Shared>,
    member: Option<Extension<Member>>,
    headers: HeaderMap,
) -> Json<Value> {
    let mut vaults: Vec<Value> = state
        .vault_entries()
        .into_iter()
        .filter_map(|entry| {
            let role = match (&state.team, &member) {
                (Some(team), Some(Extension(m))) => team.store.role(m, &entry.id)?,
                _ => Role::Owner,
            };
            // Its templates folder (PRD-049 § 6), resolved: never absent from a local vault.
            let templates = entry.templates_folder();
            let name = entry.name.unwrap_or_else(|| entry.id.clone());
            let mut vault =
                json!({ "id": entry.id, "name": name, "role": role, "templates": templates });
            // Where the app may move items (PRD-047 Q4: the first is its "Vault root").
            if !entry.content_roots.is_empty() {
                vault["roots"] = json!(entry.content_roots);
            }
            Some(vault)
        })
        .collect();
    if state.remotes_on() && auth::device_token(&headers).is_none() {
        vaults.extend(crate::remote::vaults(&state).await);
    }
    Json(json!(vaults))
}

/// Whether an event stream still sends `vault`'s events: for the solo owner, while the
/// session that opened it lives (always for the bearer, an open instance or a proxy-named
/// owner); for a team member, while their session lives (`End` once it is gone: logged out,
/// disabled, revoked) and only for vaults they can read now.
pub(crate) enum Delivery {
    Send,
    Skip,
    End,
}

/// The stored key of the solo session (cookie or device credential) of a request, inserted
/// by the gate: its event streams end with it.
#[derive(Clone, Debug)]
pub(crate) struct SoloSession(pub(crate) String);

/// `vault: None` is a revocation tick (`ticks`): nothing to send, only the session to check.
pub(crate) fn delivery(
    state: &AppState,
    member: Option<&Member>,
    solo: Option<&SoloSession>,
    vault: Option<&str>,
) -> Delivery {
    let (Some(team), Some(member)) = (&state.team, member) else {
        let live = solo.is_none_or(|s| state.store().is_some_and(|store| store.live(&s.0)));
        return match (live, vault) {
            (false, _) => Delivery::End,
            (true, Some(_)) => Delivery::Send,
            (true, None) => Delivery::Skip,
        };
    };
    match (team.store.current(member), vault) {
        (None, _) => Delivery::End,
        (Some(now), Some(vault)) if team.store.role(&now, vault).is_some() => Delivery::Send,
        (Some(_), _) => Delivery::Skip,
    }
}

/// The changes an event stream sees, merged with `None` each time a session ends somewhere
/// (and every `session_recheck`, for one ended by another process), so an idle stream of that
/// session closes at once rather than at the next change.
pub(crate) fn ticks(
    state: &AppState,
) -> impl Stream<Item = Option<Result<VaultEvent, BroadcastStreamRecvError>>> {
    let revoked = BroadcastStream::new(state.revoked.subscribe()).map(|_| None);
    let recheck = IntervalStream::new(tokio::time::interval(state.session_recheck)).map(|_| None);
    BroadcastStream::new(state.events.subscribe())
        .map(Some)
        .merge(revoked)
        .merge(recheck)
}

/// Empty body = `{}`. Keeps the `{ error }` shape for the 413 raised by the body limit.
pub(crate) fn json_body(body: Result<Bytes, BytesRejection>) -> Result<Value, ApiError> {
    let body = body.map_err(|e| ApiError(e.status(), e.body_text(), None))?;
    if body.iter().all(u8::is_ascii_whitespace) {
        return Ok(json!({}));
    }
    serde_json::from_slice(&body).map_err(|_| ApiError::bad_request("Invalid JSON body"))
}

/// A delete's body: `{ "permanent": true }` skips the trash (ADR-036 § 6).
pub(crate) fn permanent(body: Result<Bytes, BytesRejection>) -> Result<bool, ApiError> {
    Ok(json_body(body)?["permanent"] == json!(true))
}

pub(crate) fn required_str<'a>(body: &'a Value, field: &str) -> Result<&'a str, ApiError> {
    body.get(field)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| ApiError::bad_request(&format!("Body must include string \"{field}\"")))
}

/// `{ notes, folders }`: the shape of the Node `GET /api/notes`, without `filePath`.
async fn list_notes(
    State(state): State<Shared>,
    UrlPath(vault_id): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    let (notes, folders) = vault(&state, &vault_id)?.list_notes().await?;
    Ok(Json(json!({ "notes": notes, "folders": folders })))
}

/// Vaults' changes as Server-Sent Events, one JSON `VaultEvent` per message: every vault's
/// for the bearer or one owner, only the vaults a team member can read (`delivery`; the
/// stream ends when their session does).
async fn events(
    State(state): State<Shared>,
    member: Option<Extension<Member>>,
    solo: Option<Extension<SoloSession>>,
) -> Sse<impl Stream<Item = Result<Event, axum::Error>>> {
    let member = member.map(|m| m.0);
    let solo = solo.map(|s| s.0);
    let stream = ticks(&state)
        .map(move |item| {
            let vault = match &item {
                Some(Ok(event)) => Some(event.vault.as_str()),
                _ => None,
            };
            match (
                delivery(&state, member.as_ref(), solo.as_ref(), vault),
                item,
            ) {
                (Delivery::End, _) => None,
                (Delivery::Send, Some(Ok(event))) => Some(Some(Event::default().json_data(event))),
                (_, Some(Err(BroadcastStreamRecvError::Lagged(missed)))) => Some(Some(
                    Event::default().json_data(json!({ "change": "lagged", "missed": missed })),
                )),
                _ => Some(None),
            }
        })
        .take_while(Option::is_some)
        .filter_map(|item| item.flatten());
    Sse::new(stream).keep_alive(KeepAlive::default())
}

/// `{ nodes, edges }`, as the Node `GET /api/graph`.
async fn graph(
    State(state): State<Shared>,
    UrlPath(vault_id): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    let graph = vault(&state, &vault_id)?.graph().await?;
    Ok(Json(json!(graph)))
}

/// `[{ id, title }]`, as the MCP `search_notes` tool and `GET /api/agent/notes/search`
/// (`limit` defaults to 20).
async fn search(
    State(state): State<Shared>,
    UrlPath(vault_id): UrlPath<String>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<Value>, ApiError> {
    let query = params.get("q").cloned().unwrap_or_default();
    let limit = params
        .get("limit")
        .and_then(|l| l.trim().parse().ok())
        .unwrap_or(20);
    let hits = vault(&state, &vault_id)?.search(query, limit).await?;
    Ok(Json(json!(hits)))
}

/// `{ note: { id, title, frontmatter, content }, links, backlinks }`: no HTML.
async fn get_note(
    State(state): State<Shared>,
    UrlPath((vault_id, id)): UrlPath<(String, String)>,
) -> Result<Json<Value>, ApiError> {
    let note = vault(&state, &vault_id)?.read_note(&id).await?;
    Ok(Json(json!(note)))
}

async fn put_note(
    State(state): State<Shared>,
    Extension(actor): Extension<Actor>,
    UrlPath((vault_id, id)): UrlPath<(String, String)>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let vault = vault(&state, &vault_id)?;
    let body = json_body(body)?;
    // Empty content is a valid note; only the type is checked.
    let Some(content) = body.get("content").and_then(Value::as_str) else {
        return Err(ApiError::bad_request(
            "Body must include string \"content\"",
        ));
    };
    // The hash of the file written (a BOM it had is kept).
    let (created, raw) = vault.write_note(&id, content, None, &actor).await?;
    let (status, change) = if created {
        (StatusCode::CREATED, "created")
    } else {
        (StatusCode::OK, "changed")
    };
    state.emit(&actor, &vault_id, change, Some(&id));
    Ok((
        status,
        Json(json!({
            "id": id,
            "contentHash": crate::vault::content_hash(&raw),
            "created": created,
        })),
    )
        .into_response())
}

async fn rename_note(
    State(state): State<Shared>,
    Extension(actor): Extension<Actor>,
    UrlPath((vault_id, id)): UrlPath<(String, String)>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let vault = vault(&state, &vault_id)?;
    let body = json_body(body)?;
    let new_id = required_str(&body, "newId")?.trim();
    let paths = (id.as_str(), new_id);
    let (new_id, links) =
        move_item(&state, (&vault_id, vault), paths, false, &actor, false).await?;
    Ok(Json(json!({ "id": new_id, "links": links.answer() })))
}

async fn delete_note(
    State(state): State<Shared>,
    Extension(actor): Extension<Actor>,
    UrlPath((vault_id, id)): UrlPath<(String, String)>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let permanent = permanent(body)?;
    let deleted = vault(&state, &vault_id)?
        .delete_note(&id, &actor, permanent)
        .await?;
    if deleted {
        state.pins_moved(&vault_id, &id, None, false);
        state.emit(&actor, &vault_id, "deleted", Some(&id));
        state.emit_trash(&vault_id);
    }
    Ok(Json(json!({ "id": id, "deleted": deleted })))
}

async fn create_folder(
    State(state): State<Shared>,
    Extension(actor): Extension<Actor>,
    UrlPath(vault_id): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let vault = vault(&state, &vault_id)?;
    let body = json_body(body)?;
    let path = required_str(&body, "path")?.trim();
    vault.create_folder(path).await?;
    state.emit_folder(&actor, &vault_id, path);
    Ok((StatusCode::CREATED, Json(json!({ "path": path }))).into_response())
}

async fn rename_folder(
    State(state): State<Shared>,
    Extension(actor): Extension<Actor>,
    UrlPath((vault_id, path)): UrlPath<(String, String)>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let vault = vault(&state, &vault_id)?;
    let body = json_body(body)?;
    let new_path = required_str(&body, "newPath")?.trim();
    let paths = (path.as_str(), new_path);
    let (new_path, links) =
        move_item(&state, (&vault_id, vault), paths, true, &actor, false).await?;
    Ok(Json(json!({ "path": new_path, "links": links.answer() })))
}

pub(crate) fn snapshotter(state: &AppState, id: &str) -> Result<Arc<Snapshotter>, ApiError> {
    state
        .vaults()
        .snapshots
        .get(id)
        .cloned()
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "Unknown vault".into(), None))
}

/// `{ mode, status, message? }`.
async fn snapshot_status(
    State(state): State<Shared>,
    UrlPath(vault_id): UrlPath<String>,
) -> Result<Json<Status>, ApiError> {
    Ok(Json(snapshotter(&state, &vault_id)?.status()))
}

/// "Snapshot now": runs at once and answers with the resulting status (200 even when it
/// is `diverged` or `error`: the snapshot ran, the status says how it went).
async fn snapshot_now(
    State(state): State<Shared>,
    UrlPath(vault_id): UrlPath<String>,
) -> Result<Json<Status>, ApiError> {
    Ok(Json(snapshotter(&state, &vault_id)?.run().await))
}

async fn delete_folder(
    State(state): State<Shared>,
    Extension(actor): Extension<Actor>,
    UrlPath((vault_id, path)): UrlPath<(String, String)>,
    Query(params): Query<HashMap<String, String>>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let recursive = params
        .get("recursive")
        .is_some_and(|v| v == "1" || v == "true");
    let permanent = permanent(body)?;
    vault(&state, &vault_id)?
        .delete_folder(&path, recursive, &actor, permanent)
        .await?;
    state.pins_moved(&vault_id, &path, None, true);
    state.emit_folder(&actor, &vault_id, &path);
    state.emit_trash(&vault_id);
    Ok(Json(json!({ "path": path, "deleted": true })))
}
