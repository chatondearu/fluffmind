---
title: "feat(server): one writer per vault folder (process lock) and per Git branch (claimed writer marker)"
status: in-review
priority: P1
updated: 2026-12-15
---

Epic: [[epic-agent-vault-access]] · PRD [[../prd/PRD-052-agents-through-fluffmind|PRD-052]] § 3 ·
ADR [[../decisions/ADR-034-agents-through-fluffmind-single-git-writer|ADR-034]] § 5. Size **M**.
First slice: it needs no CLI and closes a race that exists today (`serve` + `fluffmind mcp`).
PR: https://github.com/chatondearu/fluffmind/pull/350

## Goal

Two processes on one machine, or two instances on one Git branch, cannot both write a vault
without someone deciding it.

## Scope

- **Process lock keyed on the vault folder, not on its id or data dir.** Key = SHA-256 of the
  vault root's canonical path as the file system stores it (`writer::stored_path`: `F_GETPATH` on
  macOS gives the on-disk case and Unicode form, Windows' canonical path has them; read without
  writing, so the lock comes before anything `Vault::open` writes). Lock file `<user state
  dir>/fluffmind/locks/<key>.lock` (0700 folder), the holder's URL in `<key>.holder`, exclusive
  advisory lock (`File::try_lock`: `flock` / `LockFileEx`), held while the vault is open by
  `serve`, `fluffmind mcp --vault <path|id>` and the CLI's `--local` fallback (A7). So `serve` by
  id and `mcp --vault <same folder>`, or two data dirs naming one folder, exclude each other.
  `fluffmind mcp` on a held vault exits non-zero with "Fluffmind is running on this vault: use
  `<url>/api/mcp`". A `serve` whose configured vaults include a held folder refuses to start
  (the same message), as it does for a missing folder; a vault added while running is refused
  alone (the admin edit fails). Closes the race noted in `vault.rs` ("a second process on the
  same vault"). State dir: `~/Library/Application Support` (macOS), `%LOCALAPPDATA%` (Windows),
  `$XDG_STATE_HOME` or `~/.local/state` (Linux only reads `XDG_STATE_HOME`: a desktop-launched
  client never has the shell's). Limits (documented): another OS user or a container on a shared
  volume uses another state dir and is not excluded; on Linux a case-insensitive folder (ext4
  casefold) is keyed by the case it is named in.
- **Writer marker, claimed by the owner only.** A GitHub vault or Git `sync` vault may carry
  `.fluffmind/writer.toml` at the vault root (`instance` = a random id stored once per data dir in
  `fluffmind.db`, `label` = hostname, `since`). Fluffmind never writes it by itself: an owner
  clicks **Claim writer** (Settings → Vault → GitHub repository; `POST
  /api/vaults/{vault}/git/claim`), which commits and pushes the marker. No marker = today's
  behaviour. With a marker naming another instance, a fetch stops this instance's pushes: state
  `foreign-writer` (`GET /api/vaults/{vault}/git`), commits stay local; the same Claim (with a
  confirm naming the current writer) takes over. Two first claims racing: the second push is
  rejected, its rebase hits an add/add conflict on the marker → the existing `diverged`, nothing
  overwritten.
- `.fluffmind/` is a dot folder: the index and the sync engine already skip it; the snapshot
  commits it.

## Acceptance

- [ ] Lock and marker as above; `…/git/claim` rows in `tests/solo_lock.rs` / `tests/team_mode.rs`.
- [ ] GitHub banner shows `foreign-writer` with Claim (i18n EN/FR).
- [ ] `AGENTS.md` (GitHub vaults paragraph, MCP stdio), `apps/docs/guide/mcp.md` and
      `sync-interop.md` mention the rule.
- [ ] cargo checks, `pnpm` checks, `e2e/parity/github.spec.ts` green.

## Guard tests

- `serve` opened by vault id, then `fluffmind mcp --vault <the same folder by path>` → refused;
  after `serve` stops it opens.
- Two data dirs whose `fluffmind.toml` name one folder → the second `serve` refuses to start,
  naming the folder and the first one's `/api/mcp`.
- The same folder through a symlink or (case-folding FS) another case → same key, refused.
- Fake GitHub (`tests/github_vault.rs`): no marker → pushes as today; A claims → B's fetch stops B
  pushing (`foreign-writer`, B's commit kept); B claims → A stops.
- A and B claim concurrently → one marker on the branch, the other instance `diverged`, no file
  overwritten.
- Claim is owner-only: a `read` member → 403; a `write` member who is not an owner → 403; a
  device credential → 403; an owner → 200.
