//! Fluffmind core (ADR-021, PLAN-043): one binary that will replace the Node server.
//! R1 serves vault note and folder files to the Node server; no Git on the save path.
//! R2a indexes the vaults and serves the note list and note reads.
//! R3 adds the optional per-vault Git snapshot, off the save path.
//! R4a makes it the front door of solo instances: the SPA and the UI's `/api/*`.
//! R4b adds the solo lock: a PIN (loopback only) or a master password, sessions in SQLite.
//! R5a adds team mode: users, teams, per-vault grants and invitation links.
//! R5b adds forward-auth: an identity header believed from trusted proxies only.
//! R5c adds per-user preferences (pinned notes) in SQLite.
//! R6 adds agents: per-vault tokens, the agent REST API and MCP (HTTP and stdio).
//! GitHub vaults: cloned over SSH with a per-vault deploy key, kept up to date.
//! Attachments (ADR-026): images and PDFs of a vault, listed and served behind the note gate.
//! One writer (ADR-034 § 5): a process lock per vault folder, an owner-claimed Git writer.
//! The agent CLI (ADR-034 § 2): `fluffmind note …` and `fluffmind agent …` against a server;
//! `fluffmind outbox …` keeps a change through an outage (ADR-034 § 7).
//! The agent service (ADR-034 § 9): `serve` registered the OS way from Settings → Agents.
//! The `fluffmind` command on `PATH` from Settings → Agents (PRD-052 § 6).

pub mod agent;
pub mod api;
pub mod appimage;
pub mod attachments;
pub mod auth;
pub mod cli;
pub mod cli_path;
pub mod config;
pub mod desktop;
pub mod forward;
pub mod fsio;
pub mod github;
mod history;
pub mod index;
pub mod mcp;
pub mod migrate;
pub mod modules;
mod page_links;
pub mod pages;
pub mod parser;
pub mod prefs;
pub mod relink;
pub mod remote;
pub mod server;
pub mod service;
mod session;
pub mod snapshot;
pub mod spa;
pub mod sync;
pub mod team;
pub mod templates;
pub mod transfer;
pub mod vault;
#[cfg(feature = "window")]
pub mod window;
pub mod writer;
