---
title: "feat(core): default data dir in the OS app-data folder"
status: backlog
priority: P2
updated: 2026-12-08
blocked_by: [rust-core-r8-drop-node]
---

Follow-up of [[rust-core-r8-drop-node]] (size **S**). Epic: [[epic-rust-core]].

## Goal

A laptop install keeps `fluffmind.toml` and `fluffmind.db` where PRD-043 § Deployment shapes says ("Data dir in the OS app-data folder"), not in `~/.fluffmind` (the `shortcut:` in `crates/fluffmind-server/src/main.rs::data_dir`, left there by R8: not in its Acceptance).

## Acceptance

- [ ] Default data dir: macOS `~/Library/Application Support/fluffmind`, Linux `$XDG_DATA_HOME/fluffmind` (else `~/.local/share/fluffmind`), Windows `%APPDATA%\fluffmind`; `--data-dir` / `FLUFFMIND_DATA_DIR` still win.
- [ ] An existing `~/.fluffmind` keeps being used (no silent loss of a lock, accounts or tokens), with a one-line notice (test).
- [ ] README, `apps/docs` and AGENTS.md name the new default.
