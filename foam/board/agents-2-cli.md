---
title: "feat(cli): fluffmind note and agent subcommands in the binary, vault resolution, tokens"
status: backlog
priority: P1
updated: 2026-12-15
blocked_by: [agents-1-api-gaps]
---

Epic: [[epic-agent-vault-access]] · PRD [[../prd/PRD-052-agents-through-fluffmind|PRD-052]] § 2 ·
ADR [[../decisions/ADR-034-agents-through-fluffmind-single-git-writer|ADR-034]] § 2, 4, 8. Size **M–L**.
Waits on PRD-052 Q1 (desktop not running) for resolution step 4.

## Goal

`fluffmind note …` works from any shell, finds the instance the user configured (D1) and never
needs a token pasted for a local desktop.

## Scope

- Subcommands (clap, `main.rs`): `note read|write|create|patch|query|search|move`,
  `agent login|status|logout`. JSON on stdout (`--pretty`), errors as `{ error, reason? }` on
  stderr. Exit codes: 0 ok, 1 business (404, 409 with the current hash), 2 config/auth, 3 network,
  4 queued (reserved for A4).
- `note write <id> (--file f | --stdin) (--expect <hash> | --create)`; `note patch <id> --set k=v
  --unset k --expect <hash>`; `note query --folder f --where k=v [--keys a,b]`; `note move <id> <to>`;
  `note create <id> [--template t] (--file | --stdin)`.
- Resolution (PRD-052 § 2): flag/env → user config → `.fluffmind.toml` hint → loopback desktop
  (`/health` `app: fluffmind`, vault listed) → exit 2 naming what to set. `--vault` else the
  mapping file's `vault`; `folder` maps repo paths to note ids.
- Mapping file parser: `vault`, `folder`, `server`; unknown keys warned; a `token` key or an
  `fm_agent_` / `fm_device_` string → exit 2.
- Credentials: `<config dir>/fluffmind/credentials.toml` (`dirs` config dir; 0700 folder, 0600 file),
  keyed by origin + vault. `agent login --server <origin> --vault <id>` reads the token from a
  prompt or stdin (never argv), checks it with `/api/agent/workspace`. Desktop: first use issues
  `cli@<hostname>` (`agent::issue`, write scope) on the machine's data dir only when the vault's
  agent access is on, else exit 2 with the Settings → Agents step.
- Origins as ADR-025 § 6 (`https`, or `http` to a literal loopback IP); no redirect followed;
  reuse `remote.rs`'s client builder.
- Remove `packages/cli`, `scripts/install-cli.sh`, the flake's `fluffmind-cli`; port
  `core.test.ts`'s cases to `tests/cli.rs`; CI job `parity` drops the CLI step.

## Acceptance

- [ ] Every command above against a test server and against a "desktop" (`serve` on loopback with
      a data dir) with no token pasted.
- [ ] `agentApi` older than A1's → exit 2 "upgrade the server".
- [ ] `AGENTS.md` (Commands, R6 paragraph), `apps/docs/guide/agents.md` updated; Node CLI gone.
- [ ] cargo checks and `pnpm lint typecheck test build` green.

## Guard tests

- `note write` without `--expect` or `--create` → exit 2, no request sent.
- 409 → exit 1 with the server's `contentHash` in the JSON.
- A `.fluffmind.toml` naming `server = "https://other.test"` with no credential for it → exit 2,
  the stored credential of another origin is never sent (assert on the fake server's log).
- `FLUFFMIND_TOKEN` without `FLUFFMIND_URL` is not sent to a mapping file's server.
- Mapping file with `token = …` → exit 2.
- Desktop auto-issue refused while agent access is off; issued once, reused on the second call.
- Credentials file and folder created 0600 / 0700 (unix test).
- Ids with `..`, absolute, backslash or a dot segment → exit 2 before any request.
