---
title: "feat(server, web): per-vault templates folder (default templates/) in fluffmind.toml and Settings → Vault"
status: ready
priority: P2
updated: 2026-12-11
---

Epic: [[epic-templates]] · PRD [[../../prd/PRD-049-templates|PRD-049]] § 6 (server) · Plan
[[../../plans/PLAN-049-templates|PLAN-049]] (T1).

## Goal

Each vault has a templates folder, `templates/` by default, that the owner can change, and the SPA
knows it for local and remote vaults.

## Scope

- `config.rs`: `VaultEntry.templates` (optional string), trailing `/` dropped, refused at start and
  on edit when absolute (a leading `/`, as in `/meta/templates`, is refused, not stripped; owner,
  2026-12-11), holding `..` or a dot segment, or outside the content roots; the resolved value
  (`templates`, or `<first root>/templates` with `content_roots`) used everywhere.
- `api.rs`: `GET /api/vaults` adds `templates` (the resolved folder) to each local vault;
  `PUT /api/admin/vaults/{id}` accepts `templates` (`toml_edit`, comments kept; empty = remove the
  field = default).
- Rights (owner, 2026-12-11): instance admins, the solo owner **and vault owners** can edit
  `templates`; anyone else gets 403. The other entry fields keep their rights.
- `remote.rs`: the stored vault list keeps a remote vault's `templates` from its probe (as `roots`),
  `/api/vaults` gives it (absent from an older remote → the SPA assumes `templates`).
- SPA: `VaultInfo.templates` (`utils/vault-types.ts`); Settings → Vault (`pages/settings/vault.vue`)
  gets a "Templates folder" text field for whoever may edit the entry (placeholder `templates`,
  help "Notes in this folder are offered by New note from template and /template"), i18n EN/FR;
  a remote vault shows it read-only: that page renders only `SettingsRemoteVault`
  (`components/settings/RemoteVault.vue`) there, so put the field next to it, not inside it
  (Settings → Agents uses it too).
- Root `AGENTS.md`: the vault entry field. `.env.example` / compose unchanged (no variable).

## Acceptance

- [ ] No `templates` in the entry: `/api/vaults` says `templates`; with `content_roots = ["docs"]`:
      `docs/templates`.
- [ ] Settings → Vault sets `meta/templates`: `fluffmind.toml` gets `templates = "meta/templates"`
      with its comments kept; `/api/vaults` gives it; `/meta/templates`, `../x`, `.obsidian/t` and a
      folder outside the roots are refused with a message.
- [ ] Team mode: a vault owner who is not an instance admin can set it; a `write` or `read` member
      gets 403.
- [ ] A remote vault's `templates` comes through `/api/vaults`.
- [ ] `cargo fmt`, `clippy -D warnings`, `cargo test`; `pnpm lint`, `typecheck`, `test` green.

## Guard tests

- `config.rs` unit tests (default, roots, refusals); `api.rs` / `tests/team_mode.rs` edit rows
  (admin and vault owner accepted, `write` member 403); `tests/remotes.rs` stored `templates`.
