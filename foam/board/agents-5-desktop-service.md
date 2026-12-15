---
title: "feat(desktop): opt-in always-on agent service, registered the OS way from Settings → Agents"
status: in-review
priority: P1
updated: 2026-12-15
blocked_by: [agents-1-single-writer, agents-4-settings-page]
---

Epic: [[epic-agent-vault-access]] · PRD [[../prd/PRD-052-agents-through-fluffmind|PRD-052]] § 5
(owner D4, 2026-12-15) · ADR [[../decisions/ADR-034-agents-through-fluffmind-single-git-writer|ADR-034]] § 5, 9.
Size **M–L** (three OS back-ends). PR: [#354](https://github.com/chatondearu/fluffmind/pull/354).

## Goal

On a desktop install, the user turns on one switch and a background Fluffmind keeps serving agent
calls (CLI and local MCP) after the window closes; the window reuses it, so it is the only writer.

## Scope

- **Switch** "Agent service" at the top of app-wide Settings → Agents, desktop installs only
  (solo, loopback, not in a container, not `FLUFFMIND_ALLOW_OPEN`; hidden and 404 elsewhere).
  Off by default. `GET|PUT /api/system/agent-service` `{ on }` → `{ on, managedBy: "fluffmind" |
  "homebrew" | null, state: "running" | "stopped" | "broken", binary }`.
- **On** registers `fluffmind serve` (the running binary's path, default data dir and port) the OS
  way, with whatever permission prompt the OS shows then:
  - macOS: a LaunchAgent `~/Library/LaunchAgents/io.github.chatondearu.fluffmind.agent.plist`
    (`RunAtLoad`, `KeepAlive { SuccessfulExit = false }`), `launchctl bootstrap gui/<uid>`; no
    signing needed (an `SMAppService` login item needs a signed app: [[release-macos-signing]]);
  - Windows: a per-user scheduled task at logon with restart on failure (`schtasks`, no admin);
  - Linux: a systemd user unit `~/.config/systemd/user/fluffmind-agent.service`
    (`Restart=on-failure`), `systemctl --user enable --now`.
  Then the window's own in-process server drains and stops, the service starts, and the window
  reattaches to it (`desktop::reuse_running`): A1's lock passes to the service, never two writers.
- **Off** stops and removes the registration; the window starts its own server again. Vault
  switches are kept.
- **Homebrew coexistence** (PRD-052 P1, owner 2026-12-15): a `brew services` registration
  (`homebrew.mxcl.fluffmind` launchd label, `homebrew.fluffmind` systemd unit; formula `service do
  run [opt_bin/"fluffmind", "serve"]`) already is an always-on `serve`. The switch detects it
  (its plist or unit file, and `/health` on the port) and shows **On, managed by Homebrew**: it
  never registers a second service. Off then says "run `brew services stop fluffmind`" (the app
  never edits Homebrew's files). If both get registered anyway (brew started after the switch),
  the second `serve` fails on the port and on A1's lock, logs why, and the page shows `broken`
  with both names: one writer, never two.
- **CLI flag**: while the switch is on, the app marks its loopback entries in `credentials.toml`
  `service = true` (off: `false`). A6 uses it: no answer from a `service = true` origin is an
  outage (retry, then outbox); from a `service = false` one, a permission state (exit 2 at once).
- The service's binary moved or deleted (an archive app moved after the switch): state `broken`,
  the page offers Turn off and on again.

## Acceptance

- [ ] macOS, Windows, Linux by hand: switch on → window closed → `fluffmind note read` answers;
      reboot / re-login → answers again; switch off → nothing left registered. **Owner, by hand**
      (a worker never registers a real service on its host).
- [x] With `brew services start fluffmind` running, the page shows Homebrew and registers nothing
      (`tests/agent_service.rs` `a_homebrew_service_is_shown_and_never_doubled`; by hand: owner).
- [x] Route rows in `tests/solo_lock.rs` / `tests/team_mode.rs` (404 off desktop installs).
- [x] `apps/docs/guide/agents.md` § Agent service (per OS, Homebrew), README desktop paragraph.

Shipped: `service.rs` (files, OS steps, `Runner`, routes, `supervise`, the process loop `serve`
now runs), `server::Handle` / `router_with_handle`, `writer::holds_any`, `credentials.toml`
`service`, `serve --agent-service` (hidden). The page asks the status every second after a
handover and reloads once the other server answers. Not for `serve --vault` (the service serves
the data dir). Known limits, for the hand checks: Windows runs the console binary from the logon
task (a console window may show; untested on Windows); a LaunchAgent's `PATH` is the
registering process's (`git`, `ssh` for GitHub vaults); the macOS log is `agent-service.log` in
the data dir.

## Guard tests

- Registration writers are pure functions of (binary path, data dir, port) tested per OS on fixture
  files (plist, task XML, unit), with the OS calls injected (never a real `launchctl` / `schtasks` /
  `systemctl` from a test, as `desktop.rs` injects its opener).
- On → the window's server stops before the service starts (A1's lock handed over, never held twice);
  a second `serve` on the same vault folder refuses.
- An existing Homebrew plist / unit → `managedBy: "homebrew"`, no file written.
- Off → plist / task / unit removed, `credentials.toml` entries `service = false`.
- Route on a team, non-loopback or open instance → 404; cross-site → 403.
