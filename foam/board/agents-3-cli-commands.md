---
title: "feat(cli): fluffmind note and agent subcommands in the binary against an explicit server"
status: in-review
priority: P1
updated: 2026-12-15
blocked_by: [agents-2-api-gaps]
---

Epic: [[epic-agent-vault-access]] · PRD [[../prd/PRD-052-agents-through-fluffmind|PRD-052]] § 2 ·
ADR [[../decisions/ADR-034-agents-through-fluffmind-single-git-writer|ADR-034]] § 2, 3, 8. Size **M**.
PR: [#352](https://github.com/chatondearu/fluffmind/pull/352).
First half of the CLI; the app-wide Settings → Agents page that writes desktop credentials is
[[agents-4-settings-page]], the mapping file and vault resolution are [[agents-6-cli-resolution]].

## Goal

`fluffmind note …` reads and writes a vault of a named server from any shell, with no Node, and
every write carries the hash it read.

## Scope

- Subcommands (clap, `main.rs`): `note read|write|create|patch|query|search|move`,
  `agent login|status|logout`. Target: `--server <origin> --vault <id>`, or `FLUFFMIND_URL` +
  `FLUFFMIND_TOKEN` (both, or neither). JSON on stdout (`--pretty`), errors as `{ error, reason? }`
  on stderr. Exit codes: 0 ok, 1 business (404, 409 with the current hash), 2 config/auth,
  3 network, 4 queued (reserved for A7).
- `note write <id> (--file f | --stdin) (--expect <hash> | --create)`; `note patch <id> --set k=v
  --unset k --expect <hash>`; `note query --folder f --where k=v [--keys a,b]`; `note move <id> <to>`;
  `note create <id> [--template t] (--file | --stdin)`.
- Credentials: `<config dir>/fluffmind/credentials.toml` (`dirs` config dir; 0700 folder, 0600
  file), keyed by origin + vault. `agent login --server <origin> --vault <id>` reads the token from
  a prompt or stdin (never argv), checks it with `/api/agent/workspace`, stores it. `logout` removes
  it. The CLI never opens the data dir or `fluffmind.db`.
- Origins as ADR-025 § 6 (`https`, or `http` to a literal loopback IP); no redirect followed;
  reuse `remote.rs`'s client builder. `agentApi` older than A2's → exit 2 "upgrade the server".
- Remove `packages/cli`, `scripts/install-cli.sh`, the flake's `fluffmind-cli`; port
  `core.test.ts`'s cases to `tests/cli.rs`; CI job `parity` drops the CLI step.

## Acceptance

- [x] Every command above against a test server, with a token from `agent login` and from env.
- [x] `AGENTS.md` (Commands, R6 paragraph), `apps/docs/guide/agents.md` updated; Node CLI gone.
- [x] cargo checks and `pnpm lint typecheck test build` green.

## Notes (implementation)

- `crates/fluffmind-server/src/cli.rs`; tests `tests/cli.rs` (the binary against an in-process
  server, guards against logging fake servers). Every command checks `/health` `agentApi` first.
- The old Node commands `backlinks`, `graph` and `task` have no `note` subcommand (not in this
  card's scope); they stay on MCP and `/api/agent/*`. `--set` values are strings.
- `skills/fluffmind/SKILL.md` got the new commands (its install line pointed at the removed
  script); the full rewrite stays with [[agents-9-pilot-docs]].

## Guard tests

- `note write` without `--expect` or `--create` → exit 2, no request sent.
- 409 → exit 1 with the server's `contentHash` in the JSON.
- `FLUFFMIND_TOKEN` without `FLUFFMIND_URL` → exit 2, nothing sent.
- A credential stored for origin A is never sent to origin B (assert on the fake server's log).
- `agent login` refuses a token on argv; credentials file and folder created 0600 / 0700 (unix).
- Ids with `..`, absolute, backslash or a dot segment → exit 2 before any request.
- A 3xx from the server → exit 3, the redirect target never called.
