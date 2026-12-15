---
title: "feat(cli): repo mapping file and vault resolution (D1): server, else the local agent service"
status: backlog
priority: P1
updated: 2026-12-15
blocked_by: [agents-3-cli-commands, agents-5-desktop-service]
---

Epic: [[epic-agent-vault-access]] · PRD [[../prd/PRD-052-agents-through-fluffmind|PRD-052]] § 2
(owner D1, D4) · ADR [[../decisions/ADR-034-agents-through-fluffmind-single-git-writer|ADR-034]] § 4, 8, 9.
Size **M**.

## Goal

In a repo with `.fluffmind.toml`, `fluffmind note …` finds the instance the user configured, and
tells a permission state (service or vault access off) from an outage at once.

## Scope

- Mapping file parser: `vault`, `folder`, `server`; unknown keys warned; a `token` key or an
  `fm_agent_` / `fm_device_` string → exit 2. `folder` maps repo paths to note ids.
- Resolution (PRD-052 § 2): flag/env → the user's stored credentials for that vault id → the
  mapping file's `server` (only if a credential exists for that exact origin) → the local agent
  service: the loopback origin of the vault's `credentials.toml` entry, written by Settings →
  Agents (A4) → exit 2 naming the step.
- The CLI only reads `credentials.toml` and talks HTTP; it never opens the data dir and never
  starts Fluffmind (D4: the service's lifecycle is the user's).
- **Permission state, not an outage** (proposal P2 in PRD-052, recommended): exit 2 at once, no
  retry, no outbox, with the place to fix it:
  - no credential for the vault → "Settings → Agents: turn on agent access for `<vault>`";
  - the loopback entry says `service = false` and nothing answers → "Settings → Agents: turn on the
    agent service, or open Fluffmind";
  - `403` agent access off → "Settings → Agents: turn on agent access for `<vault>`".
  An entry with `service = true` (or a server origin) that does not answer is an outage: retry
  (A3's network rules), then the outbox once A7 lands (exit 3 before).

## Acceptance

- [ ] Resolution order tested end to end against a server and a loopback service.
- [ ] The three permission messages, each naming Settings → Agents.
- [ ] `apps/docs/guide/agents.md` § How the CLI finds Fluffmind.

## Guard tests

- A `.fluffmind.toml` naming `server = "https://other.test"` with no credential for it → exit 2;
  the stored credential of another origin is never sent (fake server log).
- `FLUFFMIND_TOKEN` is never paired with a mapping file's `server`.
- Mapping file with `token = …` or an `fm_agent_` string → exit 2.
- `service = false` and nothing on the port → exit 2 within 1 s, no outbox file, no process spawned.
- `service = true` and nothing on the port → retried (then exit 3, or 4 after A7).
- A 403 for agent access off → exit 2 at once, no outbox file.
- The CLI process opens no file under the data dir (checked with a data dir made unreadable).
