//! Fluffmind core (ADR-021, PLAN-043): one binary that will replace the Node server.
//! R1 serves vault note and folder files to the Node server; no Git on the save path.
//! R2a indexes the vaults and serves the note list and note reads.
//! R3 adds the optional per-vault Git snapshot, off the save path.

pub mod config;
pub mod fsio;
pub mod index;
pub mod parser;
pub mod server;
pub mod snapshot;
pub mod vault;
