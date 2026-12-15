---
title: "feat(server): agent API with content hashes, create from template, frontmatter patch, query and move"
status: in-review
priority: P1
updated: 2026-12-15
blocked_by: [note-frontmatter-patch-style]
pr: https://github.com/chatondearu/fluffmind/pull/351
---

Epic: [[epic-agent-vault-access]] · PRD [[../prd/PRD-052-agents-through-fluffmind|PRD-052]] § 1 ·
ADR [[../decisions/ADR-034-agents-through-fluffmind-single-git-writer|ADR-034]] § 3. Size **M**.
Built on [[note-frontmatter-patch-style]] (done, cd3e2b5): the strict patch below relies on it
keeping a changed key's comment and list style.

## Goal

An agent can do every foam-protocol step through `/api/agent/*` and MCP without overwriting a
change it did not read.

## Scope

Same name on REST and MCP for each new tool (R6 rule); same handlers.

- `read_note` / `GET /api/agent/notes/{*id}` adds `contentHash` (`vault::content_hash`).
- `write_note` / `PUT …` takes optional `expectedContentHash` (MCP `expected_content_hash`):
  mismatch `409 { error, reason: "conflict", contentHash }`, missing note with a hash `409 gone`.
  Answers `contentHash`. No hash = today's behaviour.
- `create_note` / `POST /api/agent/notes` `{ id, content?, frontmatter?, template? }`: create-only
  (`409 exists`). `template` = a path under the vault's templates folder (`VaultEntry::templates_folder`),
  rendered with the SPA's variables (`apps/web/app/utils/templates.ts`) ported to Rust, both run on
  one fixture table `apps/web/app/utils/fixtures/template-render.json` (`vitest` + `cargo test`).
- `patch_frontmatter` / `PATCH /api/agent/notes/{*id}/frontmatter` `{ set?, unset?, expectedContentHash }`:
  through a **strict** path: `patch_note_file` only, body bytes and untouched keys kept, answers
  `contentHash`. When `patch_note_file` cannot patch (it returns no file), the route answers
  `400 { reason: "frontmatter-style" }` and writes nothing. It never takes `save_note`'s fallback
  that renders the whole frontmatter anew (`vault.rs` `save_note`), which drops comments and
  styles: a new `Vault::patch_frontmatter` with no fallback, not a call to `save_note`.
- `query_notes` / `GET /api/agent/notes?folder=&where=key=value&keys=a,b&limit=`: notes under
  `folder` whose frontmatter `key` equals `value` (or a list holding it); `[{ id, title, contentHash,
  frontmatter: { <keys> } }]`, `truncated`; ≤ 1 000 rows, the 1 MiB answer cap kept.
- `move_note` / `POST /api/agent/notes/{*id}/move` `{ to }`: `server.rs::move_item` (ADR-028 job,
  links rewritten), same refusals; answers `{ id, links }`. Write scope.
- `create_task`: read and save under one vault lock (removes R6's `shortcut:` in `mcp.rs`).
- `/health` adds `agentApi: 2` so a CLI can tell an older server (the A3 CLI says "upgrade the server").

## Acceptance

- [x] Each tool above on REST and MCP; `read` scope refused on every write (403 / tool error).
- [x] Routes listed in `tests/solo_lock.rs` and `tests/team_mode.rs` (agent class, device 403).
- [x] `AGENTS.md` route paragraph and `apps/docs/guide/agents.md` / `mcp.md` updated.
- [x] `cargo fmt/clippy/test`, `pnpm test` (fixture table) green.

Built choices (within the PRD): `template` is a path relative to the templates folder (`.md`
optional), excludes `content` / `frontmatter` (patch after create), `{{title}}` is the id's last
segment, dates in the server's local time (UTC on Windows), English names; `foam_template` is
dropped as the SPA's `fromTemplate` does. `query_notes` without `keys` answers `frontmatter: {}`.
A note without a frontmatter block is `400 frontmatter-style` on a patch (strict path).

## Guard tests

- `tests/agent_api.rs`: stale hash → 409 `conflict` and file unchanged; hash on a moved note →
  409 `gone`, nothing created; create on an existing id → 409, file unchanged.
- Patch keeps body bytes, comments and untouched keys byte for byte; a patch that would not parse
  back → 400, file unchanged.
- A note `patch_note_file` cannot patch (e.g. a frontmatter it refuses to patch in place) →
  `400 frontmatter-style`, file bytes unchanged (the case where `save_note` would fall back and
  rewrite the block).
- Query: `where=status=ready` in `foam/board` returns only those cards; a `---js` frontmatter note
  is skipped; a path outside the content roots is never listed.
- Move: links rewritten as M1b; a move onto a taken id → 409 `exists`.
- Template: an absolute or `..` template path → 400; the fixture table passes in both languages.
- Team mode: a token whose issuer dropped to `read` cannot patch, move or create.
