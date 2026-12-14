---
title: "feat(server,web): built-in module registry, [modules] allowlist, per-vault switch and Modules pages"
status: in-progress
priority: P1
updated: 2026-12-14
blocked_by: [sync-0-settings-tab]
---

Epic: [[epic-sync-modules]] · PRD [[../prd/PRD-050-sync-backends|PRD-050]] (A1a, A2a, A7a) ·
ADR [[../decisions/ADR-031-modules-and-sync-engine|ADR-031]] § 1 · Plan
[[../plans/PLAN-050-sync-backends|PLAN-050]] (modules-0). Size M. PRD-050 Q8a–Q10a (2026-12-13):
only WebDAV and S3 behind the registry, a new module off by default, the admin's instance enable is
the network gate.

## Goal

Features compiled into the binary can be turned on for the instance by an admin and for a vault by
its owner, and the SPA renders their settings from a schema.

## Scope

- Server `modules.rs`: `ModuleSpec { id, scope, network, schema, i18n_prefix }`, a static list (a
  test-only module until sync-2/3 add `webdav` / `s3`); `AppState::module_on(id, vault)`.
- `config.rs`: `[modules] enabled = [...]`, vault entry `modules = [...]`; `toml_edit` keeps
  comments; unknown or instance-disabled ids kept and inactive.
- Routes (each with a `server.rs::need` class, rows in `tests/solo_lock.rs` and
  `tests/team_mode.rs`, device credential 403, not in `proxied_route`): `GET /api/modules`,
  `PUT /api/admin/modules/{id}` (admins / solo owner), `PUT /api/vaults/{vault}/modules/{id}`
  (vault owner, `network` modules included, once the instance allows them). Classes: `GET` is
  `Need::Signed` (an unlisted `/api` route would be admin only); the vault switch is
  `Need::Vault(vault, Role::Owner)`, never `Need::Ui` (it checks the `?vault=` vault, not the one in
  the path, and device credentials pass it).
- SPA: `pages/settings/modules.vue` (instance-wide, admins and the solo owner; hidden for others),
  a Modules tab in Settings → Vault (owners: switch; others: read only), `components/settings/
  SchemaForm.vue` rendering a schema with design-system components (`string`, `url`, `int`, `enum`,
  `bool`, `secret` as `(set)` + Change), every label through i18n (EN/FR).
- `DESIGN.md` first for the module row and the schema form if no existing component fits.
- Root `AGENTS.md`: a short "Modules" paragraph (where enablement lives, the 404 rule).

## Acceptance

- [ ] With `[modules] enabled = []` the test module's settings and routes are absent (404); an admin
      enables it through `PUT /api/admin/modules/{id}`, `fluffmind.toml` gains it with comments
      kept; a vault owner switches it on through `PUT /api/vaults/{vault}/modules/{id}` and the vault
      entry gains `modules = ["…"]` (server tests, the test module).
- [ ] A new module is off for the instance until an admin (the solo owner) enables it, in solo and
      team mode (Q9a).
- [ ] For a `network` module the admin's instance enable is the gate; the vault owner then switches
      it on per vault without an admin (Q10a).
- [ ] Only WebDAV and S3 go behind the registry: Git, GitHub, agents and remote servers stay always
      on (Q8a).
- [ ] A writer, a reader and a device credential cannot switch anything (403); a non-admin owner
      cannot change the instance list.
- [ ] An owner of vault A cannot switch a module on vault B, `?vault=A` included (403).
- [ ] Turning the instance switch off hides the module for every vault without deleting the vault
      switches; turning it on restores them.
- [ ] `SchemaForm` never shows a secret value, only `(set)` (Vitest, with a schema fixture).
- [ ] The two Modules pages render their empty state in the shipped binary (no module yet).
- [ ] `cargo test`, `cargo clippy -D warnings`, `pnpm lint`, `typecheck`, `test` green.

## Guard tests

- `cargo test`: config parse and edit (comments kept), `module_on`, routes per role and mode,
  404 when off, route tables.
- Vitest: `SchemaForm` per field type, secret handling, i18n keys present in EN and FR.
- No e2e and no `cda-design-loop` here: the test module is not in the shipped binary, so the pages
  would show only their empty state. The design loop on the Modules pages and the schema form runs
  in sync-2 (first shipped module, `webdav`); the browser test in sync-6.
