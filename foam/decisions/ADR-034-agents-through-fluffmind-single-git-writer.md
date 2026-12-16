# ADR-034 — Agents access vaults through Fluffmind; Fluffmind is the single Git writer

- **Status**: proposed; every choice decided by the owner (2026-12-15: D1–D6, R1–R2, P1–P2 in [[../prd/PRD-052-agents-through-fluffmind|PRD-052]]); accepted after the pilot (A9) — § 10 amended 2026-12-16 (owner, option 3a: no ruleset, `mapped-folder` not required)
- **Date**: 2026-12-15
- **Tags**: #architecture #agents #cli #git #security
- **PRD**: [[../prd/PRD-052-agents-through-fluffmind|PRD-052]] · Board: [[../board/epic-agent-vault-access|epic-agent-vault-access]]
- **Amends**: [[ADR-011-agent-tokens-and-cli|ADR-011]] (the CLI moves into the Rust binary; `packages/cli` goes),
  [[ADR-002-server-side-git-sync|ADR-002]] (single writer per vault, now across processes and instances),
  [[ADR-024-github-vault-deploy-keys|ADR-024]] (a writer marker in the repository),
  and [[ADR-025-remote-servers-local-proxy|ADR-025]] § 3, § 8 (`api` 2) and § 9 (owner D5; amended in card A10's PR)
- **Unaffected**: [[ADR-021-rust-core-single-binary|ADR-021]] § 3–4 (save path, snapshots), [[ADR-028-link-rewrite-on-move|ADR-028]], [[ADR-031-modules-and-sync-engine|ADR-031]]

## Context

Project docs (PRDs, plans, ADRs, board cards) live in each repo's `foam/`. Agents edit them in git
worktrees and merge them through PRs; the owner edits them in Fluffmind. Two writers on one set of
files give merge conflicts. ADR-002 already said "one writer per workspace, clients are thin HTTP
callers"; ADR-021 kept that inside one process only (an in-process mutex per vault). Today:

- `fluffmind mcp --vault` writes the vault from its own process while `serve` may be running
  (`vault.rs` notes the race); there is no cross-process lock.
- Two Fluffmind instances may sync one GitHub branch: ADR-024 rebases each onto the other, so
  both write and neither knows.
- The agent API writes without a hash check and lacks frontmatter patch, query, move and create.
- The shell CLI is a separate Node package, not shipped with the app.
- Agent routes are per server (ADR-025 § 9); a desktop does not relay them.

The kit's worker sandboxes refuse every MCP tool call and pass shell commands through an allowlist
(ai-dev-kit ADR-019: Codex `mcp__*` refused, opencode and Antigravity `mcp(*)` denied, Grok Build
guarded by the same hook). Grok Build reads MCP servers from `.grok/config.toml`, opencode has MCP
config, Claude Code, Codex and Cursor support MCP: support exists, but guarded workers cannot use
it. (Grok Build and opencode support is read from the kit's ADR-019, not re-checked against their
vendor docs on 2026-12-15.)

## Decision

1. **Fluffmind is the only writer of a mapped project's docs.** Agents read and write them through
   a Fluffmind instance's agent API. They never edit the mapped folder in a worktree and never read
   it from the git copy (it lags the update interval). The boundary is a required CI check in each
   mapped repo that fails a PR whose net diff touches the mapped folder (judged on the base branch's
   mapping; an owner-added label is the only override); the kit guard only spares
   guarded agents a failed PR (Cursor's hook is no boundary, people and other CLIs are unguarded).
2. **The primary agent interface is the binary's own CLI** (`fluffmind note …`, `fluffmind agent …`,
   `fluffmind outbox …`), wrapped by a kit skill. MCP (`/api/mcp`, `fluffmind mcp`) stays for
   shell-less clients with the same tools. Both call the same handlers. Reasons: works in every
   agent CLI that has a shell, including guarded workers; visible to the kit's bash guard; callable
   from kit scripts (Ready listing, card moves); no Node. `packages/cli` is removed.
3. **Every agent write is conditional.** The CLI sends the `contentHash` it read
   (`expectedContentHash`); a 409 means re-read, re-apply, retry. A create is create-only.
4. **The instance is the one the user configured (D1).** Resolution: explicit flag or env, the
   user's client config, the repo's `.fluffmind.toml` hint (only for an origin the user holds a
   credential for), then the local agent service's loopback address stored for that vault (§ 9).
   No hard-coded instance. The
   committed mapping file holds `vault`, `folder` and an optional `server`, never a secret.
5. **Single writer is enforced, not assumed.**
   - One process per vault folder on a machine: an advisory lock keyed on the vault root's
     canonical path (case-folded where the file system folds case), in the user's state dir, taken
     by `serve`, `fluffmind mcp` (stdio) and the CLI's local fallback. Keyed on the folder, not the
     vault id or the data dir, so the same folder opened by id and by path, or from two data dirs,
     is excluded.
   - One instance per Git branch, by an explicit owner claim: a GitHub or Git-`sync` vault may keep
     `.fluffmind/writer.toml` (instance id per data dir) in the repository, written only when an
     owner claims the writer for the instance D1 names. No marker = today's behaviour. A fetch that
     finds another id stops pushing (`foreign-writer`) until someone claims again. Concurrent first
     claims end in ADR-024's `diverged` (add/add on the marker), never an overwrite.
6. **A remote vault through the desktop reuses the RS relay** (owner D5, 2026-12-15): the desktop
   relays `/api/agent/*` for `<server>~<vault>` with its device credential; the remote accepts a
   device credential on its agent routes only when that vault's agent access is on, capped at the
   member's role. This amends ADR-025 § 3 (allowlist) and § 9, in card A10's PR (done: § 3, § 8
   with `api` 2, § 9 rewritten there; the local token for `<server>~<vault>` comes from Settings →
   Agents' row of that vault, its calls carry the token's vault only).
7. **A write is never lost (D2).** A client-side outbox (user state dir, 0600, no credential)
   holds a write the instance did not take; retries with backoff; fallbacks (commit in the local
   checkout, or write the local vault folder in process) only on the user's command, each
   reconciled through Fluffmind with the base hash later. A git fallback commit lives on its own
   local branch and is deleted once reconciled, so it never reaches a PR; both fallbacks are
   offered when both exist (PRD-052 § 4, R1–R2, owner 2026-12-15).
8. **Credentials stay out of repos and agents never mint them.** Server: an agent token given once
   to `fluffmind agent login`. Desktop: the user turns a vault's switch on in app-wide Settings →
   Agents (or types `fluffmind agent login --desktop`), which issues a token and stores it; off
   revokes it. Stored in the user's config dir (0600), keyed by origin + vault, sent only to that
   origin. `fluffmind note …` never opens the data dir (`fluffmind.db`, deploy keys), which stays
   denied to sandboxed workers.
9. **Local installs serve agents from an opt-in agent service (owner D4).** App-wide Settings →
   Agents has an agent-service switch (local installs only, off by default) and one agent-access
   switch per vault (every vault off by default, ADR-010 `agent_vault`). The service is `fluffmind
   serve` registered the OS way (LaunchAgent, per-user logon task, systemd user unit) by the user's
   switch; the window reuses it (`desktop::reuse_running`), so the service alone holds § 5's lock.
   An existing Homebrew service counts as that service; never two (P1). Workers never start, stop
   or register Fluffmind; with the service or a vault's access off the CLI fails at once with a
   message naming Settings → Agents (a permission state, not queued; P2). P1 and P2: owner,
   2026-12-15.
10. **Protected default branch (owner D6, 2026-12-15).** A solo-owned repo (the pilot included)
    lets the vault's deploy key bypass its default branch's protection and skips CI for
    docs-only commits; a team repo keeps its project docs in a repository of its own. No bot-PR
    branch. **Amended 2026-12-16 (owner, option 3a; § Amendment below):** the pilot has no branch
    protection, so no ruleset and no bypass; `mapped-folder` runs on every PR but is not a
    required check.

## Alternatives considered

| Alternative | Why rejected |
| ----------- | ------------ |
| MCP only | Guarded kit workers deny MCP tools; kit scripts cannot call it; the bash guard cannot see it. Kept as a second surface. |
| Keep `foam/` in the repo, agents edit through PRs, Fluffmind reads the clone | Two writers: the conflicts this ADR removes. |
| Agents edit files; Fluffmind watches the worktree | Many worktrees, one vault: which copy wins is the same merge problem. |
| Keep the Node CLI (`packages/cli`) | Node at run time again (ADR-021 removed it), a second install, a name clash with the binary. |
| `fluffmind mcp` stdio for local agents | Opens the vault in a second process: a second writer. It now refuses when `serve` holds the vault. |
| Token in `.fluffmind.toml` or a repo `.env` | Committed or copied secrets; any clone would carry it. |
| Agents pick a fallback themselves when offline | A second writer chosen silently; D2 makes it the user's choice. |
| Server-side outbox | The outbox exists because the server is unreachable. |
| Detect two GitHub writers by commit authors | Authors are configurable and shared; an instance id in a file only Fluffmind writes is exact. |
| Writer marker written by the first push | First pusher wins, not the instance the user configured (D1); two first pushes race. An owner claim is explicit. |
| Lock file per data dir and vault id | The same folder opened by path (`mcp --vault <folder>`) or from a second data dir escapes it. |
| CLI mints its desktop token on an agent's first call | The agent's process would need the data dir, which also holds deploy keys; a user action keeps the data dir out of workers' sandboxes. |
| The CLI asks the OS to launch the app when it is down | Owner D4: workers never start Fluffmind; an opt-in service kept up by the OS replaces it. |
| A CLI-started background `serve` | Would run inside the worker's sandbox, which denies the data dir and its deploy keys. |
| Git fallback commits on the agent's branch | Puts a `foam/` change into that branch's PR: a conflict with Fluffmind's push and a failed PR check. |

## Consequences

- **Positive**: no merge conflicts on project docs; card moves are instant (no PR); the owner sees
  agent edits live; one binary is the app, the server and the CLI; the cross-process race of
  `fluffmind mcp` is closed.
- **Negative**: doc commits land on the default branch from Fluffmind, outside PR review (§ 10);
  agents need a reachable instance or the outbox; a fallback brings a second
  writer back for that one change; the user's config dir now holds agent tokens in plain.
- **Negative (§ 10, solo-owned repos)**: letting the vault's deploy key bypass the default
  branch's protection is per actor, not per path (GitHub rulesets): the key can then push any file
  to the default branch, so a copy of the instance's data dir (`<data dir>/keys/`) can rewrite the
  project's code, not only its docs. The owner accepted this for solo-owned repos (D6); team repos
  keep their docs in a repository of their own. Since the 2026-12-16 amendment the pilot has no
  protection to bypass: the deploy key (write access) can push any file to the default branch
  anyway, the same reach, and nothing but review stops a PR that fails `mapped-folder`.
- **Negative (§ 9, local service)**: the CLI's `/health` check does not authenticate the
  instance: once the app and its service are closed, another local process bound to the
  loopback port can answer `app: fluffmind` and receive the stored `cli@<hostname>` token
  (pre-existing since A5; same-user processes are in the trust boundary).
- **Constraint**: new agent routes need rows in `tests/solo_lock.rs` / `tests/team_mode.rs` and an
  MCP tool of the same name; the CLI's exit codes and JSON shapes are a contract for the kit; the
  template variables have one fixture table for the SPA and Rust.

## References

- `crates/fluffmind-server/src/{agent,mcp,vault,server,remote,templates}.rs`, `main.rs` (subcommands)
- `packages/cli/src/*` (to remove), `skills/fluffmind/SKILL.md`, `apps/docs/guide/agents.md`
- ai-dev-kit `foam/decisions/ADR-019-worker-permission-boundary.md` (MCP denied in workers)
- [[../board/agents-kit-brief|agents-kit-brief]] (kit-side changes)
- `scripts/check-mapped-folder.mjs`, `.github/workflows/mapped-folder.yml` (the PR check, A9)

## Amendment (2026-12-16) — no branch protection; `mapped-folder` advisory (owner, option 3a)

The owner's standing decision "no GitHub branch protection for now" holds for this repository, so
§ 10's setup changes for the pilot:

- **No ruleset, no deploy-key bypass.** With no protection on the default branch, Fluffmind's
  deploy key pushes there as any write-access key does.
- **`mapped-folder` runs on every PR but is not a required check.** It still fails a PR whose net
  diff touches the mapped folder (base branch's mapping, net diff from the merge base, only
  `.fluffmind.toml` exempt, label `docs-through-pr` honoured only when the owner added it last);
  the owner does not merge a red PR. Making it required needs branch protection, which comes back
  with a new decision.
- **Unchanged:** the CI workflows skip foam-only pushes, so Fluffmind's commits run nothing; PRs
  run every job. `docs.yml`: `paths-ignore: ['foam/**']`. `ci.yml`: `paths: ['**', '!foam/**',
  'foam/board/epic-ui-redesign.md']`, because the parity suite's `meta.spec.ts` reads that epic
  (a tick through Fluffmind still runs CI on the default branch).
- **Switch-on is the owner's.** `.fluffmind.toml` is committed only after the owner's setup (a
  GitHub vault of this repository, content root `foam`, writer claimed, agent service on, the
  vault's agent access on): from that commit on, the kit guard (`cda-fluffmind`) refuses worker
  edits under `foam/`. The steps are in `apps/docs/guide/agents.md` § Project docs through
  Fluffmind.
