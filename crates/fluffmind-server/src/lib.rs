//! Fluffmind core (ADR-021, PLAN-043): one binary that will replace the Node server.
//! R1 serves vault note and folder files to the Node server; no Git on the save path.

pub mod config;
pub mod fsio;
pub mod server;
pub mod vault;
