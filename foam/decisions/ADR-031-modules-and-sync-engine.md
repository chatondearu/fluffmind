# ADR-031 — Built-in modules (registry, enablement, schema settings) and one sync engine for WebDAV and S3

- **Status**: accepted 2026-12-14 (owner decisions 2026-12-13: [[../prd/PRD-050-sync-backends|PRD-050]] § Decisions; sub-questions Q1–Q11 answered the same day, all option a, O1–O2 on 2026-12-14; shipped with PRs #325–#342; the points marked *technical choice* are the planner's, open to review; § 1.1 amended by [[ADR-032-plugin-runtime-wasm-components|ADR-032]])
- **Date**: 2026-12-13
- **Tags**: #architecture #modules #sync #storage #security
- **PRD**: [[../prd/PRD-050-sync-backends|PRD-050]] · Plan: [[../plans/PLAN-050-sync-backends|PLAN-050]] · Board: [[../board/epic-sync-modules|epic-sync-modules]] · Research: [[../research/plugins-and-modules|plugins and modules]]
- **Builds on**: [[ADR-021-rust-core-single-binary|ADR-021]] (one binary, config in `fluffmind.toml`), [[ADR-024-github-vault-deploy-keys|ADR-024]] (secrets never answered, backoff), [[ADR-025-remote-servers-local-proxy|ADR-025]] (credentials in `fluffmind.db`, one `reqwest` client with the OS trust store), [[ADR-028-link-rewrite-on-move|ADR-028]] (vault lock, moves)
- **Amended by**: [[ADR-032-plugin-runtime-wasm-components|ADR-032]] (§ 1.1: the registry also holds installed WASM components, once a plugin host is built); [[ADR-037-android-library-over-jni|ADR-037]] (§ 1.2: in the Android app `webdav` and `s3` are allowed for the instance on a fresh install, maintainer 2026-12-30)
- **Unaffected**: [[ADR-001-markdown-git-source-of-truth|ADR-001]] (Markdown files in a local folder stay the truth; a sync target is a copy), [[ADR-020-rust-daemon-iroh-transport|ADR-020]] (frozen mesh)

## Context

The owner wants each feature that not everyone uses to be turned on one by one, so nobody sees
settings they do not need, and wants vaults backed up to or synced with WebDAV and S3 stores
(2026-12-13). Today every feature is always on: Git snapshots and GitHub vaults are fields of the
vault entry, remote servers turn on by bind mode (`AppState::remotes_on`), agents by a per-vault
switch. There is no generic place to declare a feature's settings.

Sync today is Git only (`snapshot.rs`, `github.rs`): commits and a rebase. WebDAV and S3 have no
history and no merge: a file-level engine must detect changes on both sides and never lose an edit.

## Decision

### 1. Built-in modules (A1a, A2a, A7a)

1. **Registry.** A *module* is a feature compiled into the binary that can be turned on per
   instance and per vault. *Technical choice:* a `static` list in a new `modules.rs`, each entry a
   `ModuleSpec { id, scope, network, schema, i18n_prefix }`: `scope` is `instance` or `vault`,
   `network` marks a module that reaches the network or the host (A7a), `schema` is the settings
   schema (fields: `name`, `type` (`string`, `url`, `int`, `enum`, `bool`, `secret`), `required`,
   `default`, label and help i18n keys). No dynamic loading, no third-party code (A3 is undecided;
   any later plugin host plugs into this registry). *Amended by ADR-032 (2026-12-14, A3a):* once a plugin
   host is built, the registry also holds the modules of installed WASM components, beside the static list.
2. **Enablement lives in `fluffmind.toml`** (operator-editable, `toml_edit` keeps comments):
   ```toml
   [modules]
   enabled = ["webdav", "s3"]        # instance allowlist (admin; the solo owner)

   [[vaults]]
   id = "notes"
   modules = ["webdav"]              # per-vault switch, a subset of [modules].enabled
   ```
   A vault switch naming a module the instance does not allow is kept and inactive (an admin can
   turn the instance switch back on without losing it). A new module is **off** for the instance
   until an admin (the solo owner) enables it, in solo and team mode alike (Q9a, 2026-12-13).
   *Amended (2026-12-30, maintainer, PRD-055 O3):* the Android app is the one exception: a fresh install writes
   `webdav` and `s3` into the instance allowlist once; the vault switches stay off.
3. **Who.** Instance switch: admins (the solo owner): `PUT /api/admin/modules/{id}`. Vault switch:
   the vault's owners (`PUT /api/vaults/{vault}/modules/{id}`, `Need::Vault(vault, Role::Owner)`,
   the default under `/api/vaults/`: the role is checked on the vault in the path. Never
   `Need::Ui`, which checks the `?vault=` vault and which device credentials pass), `network`
   modules included: the admin's instance enable is the network gate, then the owner switches the
   module on per vault (Q10a, 2026-12-13). Device credentials: 403 (not in `device_route`); never
   relayed to a remote vault (a remote's modules are configured there).
4. **Off means absent.** A module that is off for the instance, or for the vault a route names,
   registers no setting in `GET /api/modules`' active list and answers its routes with 404 (the
   `remotes_on` pattern); its scheduler tasks stop at the next tick; its stored settings and
   credentials are kept (turning it on again restores them).
5. **UI.** `GET /api/modules` → `[{ id, scope, network, schema, instance: bool, vaults: { <id>: bool } }]`
   (vaults filtered to what the caller can read). Settings gains a **Modules** page (instance-wide,
   admins; always in the section list for admins and the solo owner, with an empty state when no
   module is available: owner decision Modules1b, 2026-12-14) and Settings → Vault a **Modules** tab (per vault, owners). Forms are rendered from the
   schema with design-system components and i18n keys (research level f1); a `secret` field shows
   `(set)` and a Change button, never a value. Hand-written panels stay allowed for complex modules.
6. **First modules:** only `webdav` and `s3` (both `scope = vault`, `network = true`) go behind the
   registry. Existing features (Git, GitHub, agents, remote servers) stay always on until moved one
   by one (Q8a, 2026-12-13).

### 2. Sync engine (B1a–B6a, B10d)

1. **Trait.** `trait SyncBackend` (`list`, `get`, `put` with optional `If-Match`, `delete`,
   `rename` or `Unsupported`, `probe`, `caps`) in `sync/mod.rs`; one implementation per module
   (`sync/webdav.rs`, `sync/s3.rs`) plus a `folder` backend compiled for tests only. `rename(from,
   to)` never replaces: it fails when `to` exists (WebDAV `MOVE` with `Overwrite: F`, 412 on an
   existing destination); a backend that cannot refuse an existing destination atomically answers
   `Unsupported`. *Technical choice:* S3 has no rename; its `rename` is a server-side copy then a
   delete only where the provider takes a conditional copy that refuses an existing key (**unverified,
   check per provider at pickup**), else `Unsupported`. A target is a
   `[[vaults.sync]]` entry (`id`, `kind`, `mode = "backup" | "sync"`, `interval` minutes,
   `encrypt`, plus the schema's non-secret fields) in the vault entry.
2. **Libraries (B4a).** Hand-rolled on the existing `reqwest` client (rustls ring, OS trust store,
   no redirect, no proxy, `remote::LIMITS`-style limits): WebDAV `PROPFIND`/`GET`/`PUT`/`DELETE`/
   `MOVE`/`MKCOL` with an XML parser (*technical choice:* `quick-xml`); S3 SigV4 with `sha2` + an
   HMAC crate, `ListObjectsV2`, multipart above 16 MiB. No C dependency. OpenDAL is re-evaluated
   when a third backend is chosen (after B10d: none planned).
3. **State.** Table `sync_state` in `fluffmind.db` (`schema_version` migration): `vault`, `target`,
   `path` (key; NFC, case-folded where the vault folds case), `local_hash` (SHA-256), `local_size`,
   `local_mtime`, `remote_tag` (ETag, else `Last-Modified` + size; opaque, only compared for
   equality), `synced_at`. Plus `sync_run` (last run per target: status, counts, error, next run)
   for the status UI. **State is valid for one location only.** *Technical choice:* schema fields
   carry a `location` flag (WebDAV `url`, `folder`, `user`; S3 `endpoint`, `bucket`, `prefix`); the
   engine stores a fingerprint of them with the state and compares it before each run, so a hand
   edit of `fluffmind.toml` is caught too. A different fingerprint drops the target's `sync_state`
   rows and repeats the first-run dry run: nothing is read as "deleted on the remote".
4. **Planner.** A pure function from (local listing, remote listing, `sync_state`) to a list of
   actions, by PRD-050's three-way table, one column per mode. In `sync`: an edit always wins over
   a delete; both sides changed with different bytes → **conflict copy** (B2a)
   `name.conflict-<target>-<YYYYMMDD-HHMMSS>.<ext>` written next to the file, both pushed, listed.
   `mode = "backup"` never reads remote content and never writes locally: a remote edit or delete
   of a synced file is overwritten by a push, a local delete deletes the remote copy even if that
   copy was edited (Q1a, 2026-12-13; mass-delete guard), and a file that exists only on the remote
   is left alone.

   **Listings must be whole.** A run plans only from a complete remote listing: a failed or cut
   `PROPFIND` (any folder of a `Depth: 1` walk) or S3 page aborts the run before any action, as a
   failed run (backoff, § 2.8). A missing listing is never read as remote deletes.

   **Local moves** are detected by hash only, with no hint from the `moved` event (Q3a,
   2026-12-13), and sent as one remote `rename` only when **all** of these hold in the same run
   (*technical choice:* the conditions; the size floor is open to review):
   1. exactly one path that `sync_state` lists is missing locally, and exactly one local path that
      `sync_state` does not list, share that `local_hash` (several candidates on either side: no
      pairing);
   2. the file is at least 1 KiB (an empty or tiny file, often a duplicate, is never paired);
   3. the source is unchanged on the remote: its tag in this run's listing equals `sync_state`'s
      `remote_tag` (an edit made there by another device is pulled or conflicts, never carried
      under the new name and recorded as synced);
   4. the destination is absent from this run's remote listing, and the `rename` itself refuses an
      existing destination (§ 2.1).

   Otherwise, and whenever `rename` answers `Unsupported` or fails, the pair falls back to the table
   rows: a delete of the old path and a create of the new one, each with its own checks (an edit
   wins over a delete; a taken destination is a conflict). Remote moves are seen as a delete plus a
   create. Table-driven tests cover every row and each move condition.
5. **Scope (B5a).** The whole vault folder minus fixed exclusions: `.git/`, `.fluffmind-*.tmp`,
   the move/rename journals, dot entries, `vault::OS_JUNK`.
6. **Writes.** Pulled files, and remote deletes and moves applied locally, go through a **sync
   write path** in `vault.rs`, separate from the note and attachment writes: those refuse anything
   outside the content roots (`Vault::writable`) and cannot write every file type B5a syncs.
   *Technical choice:* it keeps containment in the vault root, no symlink (file or parent folder),
   no dot segment, the fixed exclusions, `fsio` atomic write, index update, SSE event and snapshot
   debounce; **content roots do not apply**. The engine records the new hash in `sync_state` in the
   same batch so the watcher does not see it as an edit. The vault lock is held per local batch,
   never across a network call; a move job (ADR-028) holding it makes the batch wait.
7. **Safety.** The mass-delete guard pauses a target before a run that would delete more than 50 %
   of the synced files or more than 500 files (whichever comes first), in either direction, until
   someone confirms (Q2a, 2026-12-13). The first run of a non-empty remote into
   a non-empty vault is a dry run that needs a confirm. Pulled files over 25 MiB are skipped and
   listed.
8. **Scheduling (B6a).** One task per enabled target: after local writes (debounced 2 min), every
   `interval` minutes (default 5), on start, and on Sync now (at most once per 10 s). One run at a
   time per target. Failures back off doubling to 6 h; 401/403 stops the target as `signed-out` /
   `forbidden` until its credentials change (never retried in a loop).
9. **One two-way source (B3a).** A vault has at most one two-way source: Git `sync` / a GitHub
   vault, or one target with `mode = "sync"`; any number of `backup` targets. Checked at start and
   on every edit of the entry (`config.rs`, like `check_roots`): a second two-way source is refused
   with a message naming the first.

### 3. Credentials (B7b)

Secret schema fields are stored in a table `sync_credential` (`vault`, `target`, `field`, `value`)
of `fluffmind.db`, **in plain**, like table `remote` (ADR-025): the file is 0600 and the data dir
0700; values are never answered (`"set": true` only), never logged, zeroized after use where the
crate allows, write-only in the UI. Non-secret settings stay in `fluffmind.toml`. Removing a target
deletes its credentials and its `sync_state` rows (not the vault's `age` identity, § 4). In team mode the vault's owners configure
targets (A7a); writers and up see status and conflicts (Q6a, 2026-12-13).

**Origins.** *Technical choice:* `sync_credential` also records the origin (scheme, host, port of
`url` / `endpoint`) the secret was typed for. A secret is never sent to another origin (run or
`probe`, after an API edit or a hand edit): changing the origin needs the secret again. So another
owner or admin cannot point a stored password at their own host.

**Allowed origins, by mode** (Q11a, 2026-12-13). A non-admin vault owner in team mode chooses the
URL, so the server could be pointed at its own loopback or internal services; the remote-server rule
of ADR-025 is not enough there (remote servers exist on a solo loopback instance only).

- Solo: `https` to any host (a LAN NAS included), `http` to a literal loopback IP only.
- Team, non-admin owner: `https` only, and the host must not resolve to a loopback, private or
  link-local address, checked on the address actually connected to (not on an earlier lookup). An
  admin may list allowed internal origins in `fluffmind.toml`. *Technical choice:* the refused set
  also covers the unspecified addresses (`0.0.0.0`, `::`), shared address space `100.64.0.0/10`
  (carrier-grade NAT, Tailscale), benchmarking `198.18.0.0/15`, reserved `240.0.0.0/4`
  (broadcast included), unique-local IPv6 `fc00::/7`, local-use NAT64 `64:ff9b:1::/48`, and the
  IPv4-mapped, IPv4-compatible, NAT64 (`64:ff9b::/96`) and 6to4 (`2002::/16`) IPv6 forms of every
  refused IPv4 range.

*Technical choices:* an admin in team mode follows the solo rule; a listed origin lifts the address
check, not the `https` requirement; the rule of the account that last saved the origin applies, and
is recorded with it (none recorded, after a hand edit: the non-admin rule in team mode). The rule
covers every request, `probe` included.

**Admin validation** (owner decision Sync2a, 2026-12-14). An admin's save marks the origin
admin-validated only when it changes a `url` / `endpoint` field itself (another path on the same
origin included). An admin saving other fields (interval, mode, a secret) leaves the recorded rule
as it was: a URL a non-admin set keeps the non-admin rule until an admin sets the URL.

**Run and confirm** (owner decision Sync1b, 2026-12-14). Writers and up run a target (Sync now) and
confirm a first-run dry run or a paused mass delete (§ 2.7); owners configure and test it.

### 4. Encryption (B8c)

A target may set `encrypt = true` (backup and sync modes). Each file is encrypted with `age`
(crate `age`, pure Rust, MIT/Apache) before upload and decrypted after download; the three-way
compare keeps using the local plain hash and the remote's opaque tag, so the planner is unchanged.
Names stay in clear and contents are encrypted, with a `.age` suffix (`note.md.age`; Q4a,
2026-12-13). The key is an X25519 identity generated by the binary and kept in `fluffmind.db` like a
credential, shown once to export and pasted on a second device (Q5a, 2026-12-13).
**One identity per vault** (O1a, 2026-12-14): it is keyed by vault, not by target, so removing a
target (which deletes the target's credentials, § 3) keeps it, and a target added again, or a second
target of the vault, reads the existing remote copy with it.
Turning encryption on or off on an existing target re-uploads everything (confirmed in the UI).
Losing the identity loses the remote copy, never the local vault.

**Plain remote files** (O2a, 2026-12-14): on an encrypted `sync` target, a remote file without the
`.age` suffix is left in place on the remote, never pulled, and listed as an error in the target's
sync status.

*Technical choices (card sync-5):* crate `age` 0.13 with its `legacy` feature, which keeps X25519
identities (0.13 deprecates generating them in favour of its post-quantum hybrid); the engine wraps
the backend (`sync/crypt.rs` `Sealed`), the backends never see a key. `encrypt` is part of the
location fingerprint, so a toggle made by hand in `fluffmind.toml` reads as a new location (a first
run), never as remote deletes. A first run on a remote copy opens its smallest file first: another
key stops the run before any write. A toggle through the API (owner T1a, 2026-12-14) stages the
synced files' old-form names and tags in table `sync_reform`: the runs keep them out of the plan,
count them under the mass-delete guard and in the plan id, and delete each through the unwrapped
backend (`If-Match`) once its file is synced in the new form or gone from the vault; a refused
precondition leaves it, listed. The key is created or imported once, never replaced, removable
only while no target encrypts (T2a).

## Alternatives considered

| Alternative | Why rejected |
| ----------- | ------------ |
| WebDAV / S3 as plain settings, no registry (research D1 b) | Owner A1a: settings grow for everyone. |
| Enablement in SQLite (research D2 c) | Not operator-editable; ADR-021 keeps config in `fluffmind.toml`. |
| Shell out to host `rclone bisync` (research D3 a) | Owner B4a; a host program and rclone's conflict rules; documented as interop only (B10d). |
| OpenDAL now / `reqwest_dav` + `rust-s3` / `aws-sdk-s3` | Owner B4a: a second reqwest build, pre-1.0 churn, or a C crypto build; re-evaluated at the third backend. |
| Credentials in a 0600 file per target, or the OS keychain | Owner B7b: one place, like remote credentials; no second code path. |
| Last writer wins, or ask per file | Owner B2a: the first loses edits silently, the second stalls a sync. |
| Several two-way sources per vault | Owner B3a: ping-pong between sources. |
| No encryption, or backup-only encryption | Owner B8c. |
| Admin-only URLs, an allowlist for every origin, or trusted vault owners (team mode) | Owner Q11a: by mode. |
| Third-party plugins first | Owner A3: technology undecided, study runs; built-in modules first. (Since decided, A3a: WASM components, ADR-032, gated on demand.) |
| Any hash match is a move (no conditions) | Carries a remote edit under the new name as already synced, and an overwriting `MOVE` / copy loses the file at the destination. |

## Consequences

- **Positive**: one binary still; features hidden until enabled; WebDAV and S3 share one engine,
  one status UI and one conflict model; the registry is where later modules (and any plugin host)
  plug in.
- **Negative**: we own SigV4, PROPFIND parsing and provider quirks; credentials sit in plain in
  `fluffmind.db` (a stolen data dir leaks them, as remote credentials today); encrypted targets are
  unreadable by other tools and lost with the key; file-level sync produces conflict copies the user
  merges by hand; a move that fails a condition re-uploads the file under its new name.
- **Constraint**: every new route gets a `server.rs::need` class, rows in `tests/solo_lock.rs` and
  `tests/team_mode.rs` (device 403), and is not in `proxied_route`; a module's routes answer 404
  when it is off; pulled files never bypass the vault's guards; every module string goes through
  i18n (EN + FR); `fluffmind.toml` keys stay backward compatible; the release binary grows by less
  than 2 MB (measured in sync-2 and sync-3) and the image stays under 40 MB. (Once a plugin runtime
  ships in the image, that image budget no longer holds: ADR-032 § 1, owner P1, 2026-12-14.)

## References

- `crates/fluffmind-server/src/config.rs` (vault entries, `check_roots`), `server.rs` (`need`,
  `device_route`, `proxied_route`), `remote.rs` (`remote` table, `reqwest` client, `LIMITS`),
  `snapshot.rs` (debounce, backoff), `vault.rs` (write path, lock, `OS_JUNK`), `fsio.rs`
- `apps/web/app/pages/settings/vault.vue`, `components/settings/VaultGithub.vue`
- [[../research/plugins-and-modules|plugins and modules]], [[../research/plugin-tech-comparison|plugin technology comparison]] (A3a), [[ADR-032-plugin-runtime-wasm-components|ADR-032]]
