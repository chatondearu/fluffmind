---
title: "feat(desktop): one click puts the fluffmind command on PATH (macOS, Windows)"
status: in-review
priority: P2
updated: 2026-12-15
blocked_by: [agents-3-cli-commands]
---

Epic: [[epic-agent-vault-access]] · PRD [[../prd/PRD-052-agents-through-fluffmind|PRD-052]] § 6
(owner D3, minimal now; installers later on [[desktop-installers]]). Size **S–M**.
PR: [#357](https://github.com/chatondearu/fluffmind/pull/357).

## Goal

A desktop user who installed the app (archive `Fluffmind.app`, Windows zip) gets the `fluffmind`
command in a new terminal with one click; Homebrew and the Linux desktop archive already do.

## Scope

- `POST /api/system/cli-path` (solo owner, loopback bind, not in a container, not
  `FLUFFMIND_ALLOW_OPEN`, `Sec-Fetch-Site: same-origin`; else 404) and `GET` (status: installed,
  path, on `PATH` or the line to add).
- macOS / Linux: symlink `~/.local/bin/fluffmind` → `std::env::current_exe()` (create the folder
  0755); never replace a file that is not a symlink to a Fluffmind binary (409 `exists`).
- Windows: add the exe's folder to `HKCU\Environment\Path` (no admin), broadcast
  `WM_SETTINGCHANGE`; never duplicate the entry.
- Settings → Agents: "Install the `fluffmind` command" button + status line (i18n EN/FR,
  `DESIGN.md` tokens). Hidden on server instances.

## Acceptance

- [ ] Button works on macOS (archive app) and Windows (zip) by hand (owner check on a release
      build); status line shows the shell line when `~/.local/bin` is not on `PATH` (done,
      `tests/cli_path.rs`).
- [x] Route rows in `tests/solo_lock.rs` / `tests/team_mode.rs` (404 off loopback, team, open).
- [x] `apps/docs/guide/agents.md` § Install the command; README desktop paragraph.

## Guard tests

- Unix: an existing regular file at the target → 409, untouched; an old Fluffmind symlink →
  replaced; a run as a team or non-loopback instance → 404.
- Windows unit: the PATH edit is idempotent and appends only the exe's folder.
