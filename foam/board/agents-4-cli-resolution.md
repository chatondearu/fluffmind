---
title: "feat(cli, desktop): repo mapping file, vault resolution (D1) and Connect CLI on the desktop"
status: backlog
priority: P1
updated: 2026-12-15
blocked_by: [agents-3-cli-commands, agents-1-single-writer]
---

Epic: [[epic-agent-vault-access]] · PRD [[../prd/PRD-052-agents-through-fluffmind|PRD-052]] § 2
(owner D1) · ADR [[../decisions/ADR-034-agents-through-fluffmind-single-git-writer|ADR-034]] § 4, 8.
Size **M**. Waits on PRD-052 Q1 (desktop not running) for the background-start step.

## Goal

In a repo with `.fluffmind.toml`, `fluffmind note …` finds the instance the user configured, and a
desktop user connects the CLI with one click, without a sandboxed agent ever touching the data dir.

## Scope

- Mapping file parser: `vault`, `folder`, `server`; unknown keys warned; a `token` key or an
  `fm_agent_` / `fm_device_` string → exit 2. `folder` maps repo paths to note ids.
- Resolution (PRD-052 § 2): flag/env → the user's stored credentials for that vault id → the
  mapping file's `server` (only if a credential exists for that exact origin) → loopback desktop
  (`/health` `app: fluffmind`, vault listed, a credential stored for it) → exit 2 naming the step.
- **Connect CLI, a user action.** The token for a desktop is minted only by the user, never on an
  agent's first call:
  - Settings → Agents → **Connect the command line** (desktop light mode only: solo, loopback, not
    in a container, not `FLUFFMIND_ALLOW_OPEN`, `Sec-Fetch-Site: same-origin`; else 404): issues
    `cli@<hostname>` (`agent::issue`, write scope; turns agent access on with the same confirm as
    Settings → Agents) and writes it to the user's `credentials.toml` for origin
    `http://127.0.0.1:<port>`;
  - or `fluffmind agent login --desktop [--vault <id>]`, typed by the user in a terminal (opens the
    data dir as `fluffmind token create` does).
  So `fluffmind note …` itself only reads `credentials.toml`; workers need no access to the data
  dir (`fluffmind.db`, deploy keys `<data dir>/keys/`).
- Q1 (a), if chosen: when the vault's stored credential is a loopback origin (the user connected
  the CLI to a desktop) and nothing answers there, the CLI asks the OS to start the installed app
  **outside the sandbox** (macOS `open -a Fluffmind`, or `launchctl kickstart
  gui/<uid>/homebrew.mxcl.fluffmind` when that Homebrew service exists; Windows the Start-menu
  entry via `ShellExecute`; Linux `gtk-launch io.github.chatondearu.fluffmind`), waits up to 15 s
  for `/health`, then writes through it. Never a child `serve`, never the data dir. Not installed
  or not up in time → exit 3 in this card, the outbox once A5 lands (A5 wires it). The kit's
  sandbox must allow exactly that launcher call (K5).

## Acceptance

- [ ] Resolution order tested end to end against a server and a loopback desktop.
- [ ] Connect button and `agent login --desktop`; route rows in `tests/solo_lock.rs` /
      `tests/team_mode.rs` (404 off loopback, team, open instance).
- [ ] `apps/docs/guide/agents.md` § Connect the command line; i18n EN/FR for the button.

## Guard tests

- A `.fluffmind.toml` naming `server = "https://other.test"` with no credential for it → exit 2;
  the stored credential of another origin is never sent (fake server log).
- `FLUFFMIND_TOKEN` is never paired with a mapping file's `server`.
- Mapping file with `token = …` or an `fm_agent_` string → exit 2.
- `fluffmind note read` with a desktop running and no stored credential → exit 2 naming "Connect the
  command line"; `fluffmind.db` mtime unchanged (no token issued by the agent's call).
- The Connect route on a team or non-loopback instance → 404; cross-site → 403.
- Q1 (a): with a test launcher injected (as `desktop::reuse_running` injects its opener; never a
  real app from a test), the CLI calls the launcher once and never spawns `fluffmind serve`; the
  data dir is never opened (no file under it read or written by the CLI process); launcher fails or
  `/health` silent for 15 s → exit 3 (exit 4 and an outbox entry after A5).
