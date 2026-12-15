# ADR-034 — Agents access vaults through Fluffmind; Fluffmind is the single Git writer

- **Status**: proposed (owner D1–D3 2026-12-15 in [[../prd/PRD-052-agents-through-fluffmind|PRD-052]]; § 6 waits on Q2)
- **Date**: 2026-12-15
- **Tags**: #architecture #agents #cli #git #security
- **PRD**: [[../prd/PRD-052-agents-through-fluffmind|PRD-052]] · Board: [[../board/epic-agent-vault-access|epic-agent-vault-access]]
- **Amends**: [[ADR-011-agent-tokens-and-cli|ADR-011]] (the CLI moves into the Rust binary; `packages/cli` goes),
  [[ADR-002-server-side-git-sync|ADR-002]] (single writer per vault, now across processes and instances),
  [[ADR-024-github-vault-deploy-keys|ADR-024]] (a writer marker in the repository),
  and, if Q2 (a) is chosen, [[ADR-025-remote-servers-local-proxy|ADR-025]] § 3 and § 9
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
   a Fluffmind instance's agent API. They never edit the mapped folder in a worktree (a kit guard)
   and never read it from the git copy (it lags the update interval).
2. **The primary agent interface is the binary's own CLI** (`fluffmind note …`, `fluffmind agent …`,
   `fluffmind outbox …`), wrapped by a kit skill. MCP (`/api/mcp`, `fluffmind mcp`) stays for
   shell-less clients with the same tools. Both call the same handlers. Reasons: works in every
   agent CLI that has a shell, including guarded workers; visible to the kit's bash guard; callable
   from kit scripts (Ready listing, card moves); no Node. `packages/cli` is removed.
3. **Every agent write is conditional.** The CLI sends the `contentHash` it read
   (`expectedContentHash`); a 409 means re-read, re-apply, retry. A create is create-only.
4. **The instance is the one the user configured (D1).** Resolution: explicit flag or env, the
   user's client config, the repo's `.fluffmind.toml` hint (only for an origin the user holds a
   credential for), then a desktop on loopback that lists the vault. No hard-coded instance. The
   committed mapping file holds `vault`, `folder` and an optional `server`, never a secret.
5. **Single writer is enforced, not assumed.**
   - One process per vault on a machine: an advisory lock `<data dir>/locks/<vault>.lock` taken by
     `serve`, `fluffmind mcp` (stdio) and the CLI's local fallback.
   - One instance per Git branch: a GitHub or Git-`sync` vault keeps `.fluffmind/writer.toml`
     (instance id per data dir) in the repository; a fetch that finds another id stops pushing
     (`foreign-writer`) until someone takes over.
6. **A remote vault through the desktop reuses the RS relay** (Q2 (a)): the desktop relays
   `/api/agent/*` for `<server>~<vault>` with its device credential; the remote accepts a device
   credential on its agent routes only when that vault's agent access is on, capped at the
   member's role. This amends ADR-025 § 3 (allowlist) and § 9. With Q2 (b) the step is dropped and
   a remote vault needs an agent token of that server.
7. **A write is never lost (D2).** A client-side outbox (user state dir, 0600, no credential)
   holds a write the instance did not take; retries with backoff; fallbacks (commit in the local
   checkout, or write the local vault folder in process) only on the user's choice, each
   reconciled through Fluffmind with the base hash later (PRD-052 § 4).
8. **Credentials stay out of repos.** Server: an agent token given once to `fluffmind agent login`.
   Desktop: the CLI issues its own token on the machine (as `fluffmind token create`) once the
   vault's agent access is on. Stored in the user's config dir (0600), keyed by origin + vault,
   sent only to that origin.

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

## Consequences

- **Positive**: no merge conflicts on project docs; card moves are instant (no PR); the owner sees
  agent edits live; one binary is the app, the server and the CLI; the cross-process race of
  `fluffmind mcp` is closed.
- **Negative**: doc commits land on the default branch from Fluffmind, outside PR review (Q3:
  branch protection); agents need a reachable instance or the outbox; a fallback brings a second
  writer back for that one change; the user's config dir now holds agent tokens in plain.
- **Constraint**: new agent routes need rows in `tests/solo_lock.rs` / `tests/team_mode.rs` and an
  MCP tool of the same name; the CLI's exit codes and JSON shapes are a contract for the kit; the
  template variables have one fixture table for the SPA and Rust.

## References

- `crates/fluffmind-server/src/{agent,mcp,vault,server,remote,templates}.rs`, `main.rs` (subcommands)
- `packages/cli/src/*` (to remove), `skills/fluffmind/SKILL.md`, `apps/docs/guide/agents.md`
- ai-dev-kit `foam/decisions/ADR-019-worker-permission-boundary.md` (MCP denied in workers)
- [[../board/agents-kit-brief|agents-kit-brief]] (kit-side changes)
