# PRD-050 — Sync backends beyond GitHub (WebDAV, S3, more later)

- **Status**: shipped 2026-12-14 (PRs #325–#342: modules-0 #327, sync-0 #326/#328, sync-1 #329/#330, sync-2 #331/#334, sync-3 #332/#333, sync-4 #335, sync-5 #336/#340/#342, sync-6 #341, owner follow-ups #337/#339; owner decisions 2026-12-13, sub-questions Q1–Q11 included, O1–O2 on 2026-12-14: § Decisions)
- **GitHub**: none yet
- **Date**: 2026-12-13
- **Tags**: #product #architecture #sync #storage #settings #modules
- **ADR**: [[../decisions/ADR-031-modules-and-sync-engine|ADR-031]] (accepted 2026-12-14): module registry and enablement, sync engine and state table, credentials in `fluffmind.db`, `age` encryption
- **Plan**: [[../plans/PLAN-050-sync-backends|PLAN-050]] · Board: [[../board/epic-sync-modules|epic-sync-modules]]
- **Related**: [[../decisions/ADR-021-rust-core-single-binary|ADR-021]], [[../decisions/ADR-024-github-vault-deploy-keys|ADR-024]], [[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]], [[../decisions/ADR-026-vault-attachments|ADR-026]], [[../decisions/ADR-028-link-rewrite-on-move|ADR-028]], [[../decisions/ADR-029-attachments-next-to-notes|ADR-029]], [[PRD-043-rust-core|PRD-043]], [[PRD-045-remote-servers|PRD-045]]; research [[../research/plugins-and-modules|plugins and modules]] (decided the same day: § Decisions there)

## Problem

Today a vault can leave its machine in two ways only:

1. **Git** (`git = "commit" | "sync"`, R3) and **GitHub vaults** (ADR-024: per-vault deploy key,
   `update = "auto" | "notify"`). That needs a Git host, `github.com` only for `sync` over SSH,
   and a mental model (commits, rebase, `diverged`) many note-takers do not have.
2. **Remote servers** (ADR-025): a local app that *talks to* another FluffMind server. That is
   live access to a vault that lives elsewhere, not a copy of the files: offline, edits are
   refused (RS6 keeps the text in the editor, nothing more).

Many people already pay for or run storage that is neither: a Nextcloud or ownCloud, a NAS with
WebDAV (Synology, QNAP), a Fastmail / Koofr / pCloud WebDAV drive, an S3 bucket (AWS, Backblaze
B2, Cloudflare R2, Wasabi, MinIO, Garage, Hetzner). They want their notes **backed up** there,
or **synced** between a laptop and that store (and from there to another machine), without Git
and without running a second FluffMind. The maintainer asked (2026-12-13) for WebDAV and S3
first, Google Drive and others to evaluate, and a **Synchronisation** tab in a vault's settings
with one sub-section per technology.

## Goals

- [ ] A vault can be synced with, or backed up to, a **WebDAV** folder and an **S3** bucket
      prefix, configured from Settings → Vault → Synchronisation.
- [ ] One **sync engine** (change detection, conflict policy, state, scheduling, status) shared by
      every backend; a backend only knows how to list, read, write, delete (and maybe move) files
      on its store.
- [ ] Backends sit behind a **trait and a registry**, each with a **settings schema** (fields,
      types, which are secret). WebDAV and S3 are **built-in modules** (A1a): an admin enables them
      for the instance in Settings → Modules, a vault owner for a vault in Settings → Vault →
      Modules; nobody sees the settings of a module that is off.
- [ ] **No silent data loss** (two-way sync): a file changed on both sides is never overwritten; a
      delete never wins over an edit; every conflict is listed in the UI. (A backup is a one-way
      copy of the local vault: § Change detection.)
- [ ] Credentials are stored like remote-server credentials (B7b): in `fluffmind.db` (file 0600),
      never answered by a route, never logged, write-only in the UI.
- [ ] Optional client-side encryption (`age`, B8c) for backup **and** sync targets.
- [ ] The existing Git and GitHub settings move into the same tab, unchanged in behaviour.
- [ ] Stays one static binary: no host program needed (unlike Git snapshots), no C dependency
      (the release targets build with rustls + ring today, Cargo.toml).

## Non-goals

- A vault that **lives** only on WebDAV / S3 (no local folder, every read over the network).
  FluffMind indexes, watches and writes a local folder; the remote is a copy.
- Real-time collaboration, CRDT, merging the *content* of two edits (PRD-043 non-goal stays).
- Replacing remote servers (ADR-025) or the frozen iroh mesh (ADR-020).
- Syncing the data dir (`fluffmind.toml`, `fluffmind.db`, keys): vault files only.
- Google Drive, Dropbox, OneDrive, SFTP (evaluated in § Other backends). After WebDAV and S3 the
  plan only documents Syncthing / rclone interop (B10d).
- Third-party code plugins: WASM components (A3a, 2026-12-14,
  [[../research/plugin-tech-comparison|plugin technology comparison]],
  [[../decisions/ADR-032-plugin-runtime-wasm-components|ADR-032]]), gated on demand; modules here are built in,
  compiled into the binary.
- Mirror-in (one-way pull) mode.
- Version history / point-in-time restore on the remote (S3 versioning can be turned on by the
  user on the bucket; FluffMind does not read it in v1).

## Users & scenarios

| Persona | Scenario |
| ------- | -------- |
| Solo, desktop | Runs the native window app. Adds their Nextcloud as a WebDAV target in two-way mode; edits on the train (offline), the app syncs when the network is back. On a second laptop, a second FluffMind syncs with the same folder. |
| Solo, desktop, cautious | Keeps Git `commit` for history and adds a nightly **backup** to Backblaze B2 (S3 API), optionally encrypted. |
| Self-hosted VPS | The admin configures an S3 backup for every vault (one bucket, one prefix per vault) so the VPS disk is not the only copy. |
| Team, VPS | A vault owner wants the "handbook" vault mirrored to the company Nextcloud so non-FluffMind colleagues can read the Markdown. Credentials are company secrets: who may type and see them matters (D7). |
| Mixed | A GitHub vault (`update = auto`) that is also backed up to S3. |

## Sync model

### Modes (D1)

| Mode | What happens | Remote deletes / edits made elsewhere | Risk |
| ---- | ------------ | -------------------------------------- | ---- |
| **backup** (one-way push) | Local → remote. Changed files uploaded, local deletes mirrored under the mass-delete guard (Q1a). Remote is never read except to compare. | Overwritten by the next push. | Lowest: the local folder is the only truth. |
| **sync** (two-way) | Three-way compare per file against the last synced state; pull and push. | Pulled into the vault (index, SSE, links follow). | Conflicts, deletes, loops with another two-way source. |
| **mirror-in** (one-way pull) | Remote → local, read-only vault feeding. | Applied locally. | Edits in the app are lost or refused. Listed for completeness; **not recommended**. |

**Decided (B1a, 2026-12-13):** v1 ships **backup** and **sync**; no mirror-in. A local delete in
backup mode deletes the remote copy too (Q1a), under the mass-delete guard (Q2a, § Deletes and
moves).

### Change detection

A local state table records, per (vault, target, path), what both sides looked like at the last
successful sync. Proposed table `sync_state` in `fluffmind.db` (the same file as sessions, pins,
remotes; `schema_version` migration):

| Column | Meaning |
| ------ | ------- |
| `vault`, `target`, `path` | key (`path` vault-relative, NFC; case-folded compare where the vault folds case, as `Vault::fold`) |
| `local_hash` | SHA-256 of the bytes last synced (the index already hashes notes: `contentHash`) |
| `local_size`, `local_mtime` | cheap pre-check: a file whose size and mtime match is not re-hashed |
| `remote_tag` | ETag (WebDAV `getetag`, S3 `ETag`), else `Last-Modified` + size when the server gives no ETag |
| `synced_at` | when |

Per file, with *L* = local now vs `local_hash`, *R* = remote now vs `remote_tag` (`—`: the file is
not there and has no state). In backup mode the local folder is the only truth (B1a, Q1a): nothing
is read from the remote's files and nothing is written locally.

| L | R | sync (two-way) | backup |
| - | - | -------------- | ------ |
| same | same | nothing | nothing |
| changed | same | push (upload, store new tag) | push |
| same | changed | pull (download, sync write path) | push: the local file overwrites the remote edit |
| changed | changed | if the new bytes are equal: record; else **conflict** (D2) | push, no conflict copy |
| deleted | same | delete remote (mass-delete guard) | delete remote (mass-delete guard) |
| same | deleted | delete local (mass-delete guard) | push it again |
| deleted | changed | **edit wins**: pull it back, never lose the edit | delete remote (Q1a, mass-delete guard) |
| changed | deleted | **edit wins**: push it back | push |
| deleted | deleted | drop the state row | drop the state row |
| new | — | push | push |
| — | new | pull | nothing: left on the remote, never read or deleted |
| new | new | conflict unless bytes are equal | push |

**A change of location resets the state.** When a target's location (WebDAV `url`, `folder`,
`user`; S3 `endpoint`, `bucket`, `prefix`) changes, through the UI or by hand in `fluffmind.toml`,
its `sync_state` rows are dropped before any run and the first-run dry run is repeated. A file
missing from the new location is therefore never read as "deleted on the remote".

Notes:
- **ETags are not content hashes.** S3 multipart ETags and most WebDAV ETags are opaque; only
  equality with the last seen tag is used. Nothing compares an ETag with a SHA-256.
- **Listing cost.** One recursive listing per run: S3 `ListObjectsV2` (1 000 keys a page),
  WebDAV `PROPFIND Depth: infinity` (often disabled, e.g. on Apache `mod_dav` by default and on
  some Nextcloud setups — **unverified, check at pickup**), else `Depth: 1` per folder. A
  5 000-note vault in 200 folders is 200 PROPFINDs: fine every few minutes, not every second.
- **A run plans only from a whole listing.** One failed or cut `PROPFIND` (any folder of a
  `Depth: 1` walk) or S3 page aborts the run before any action, as a failed run (backoff); a
  missing part of the listing is never read as remote deletes (ADR-031 § 2.4).
- **Every upload is conditional** (`SyncBackend::put`, sync-1): `Put::Over(tag)` replaces only the
  version the listing showed (WebDAV / S3 `If-Match: <etag>`), `Put::Create` writes only where
  nothing is (WebDAV / S3 `If-None-Match: *`); deletes send `If-Match` too. A failed precondition is
  skipped (`changed-remotely`) and the next run plans the file again (a conflict when both sides
  differ). **`Put::Create` never degrades to a plain PUT**: without it another device's new file,
  or a case-insensitive name twin (`Note.md` / `note.md`), is overwritten and then pulled over
  every copy, so bytes are lost. A backend whose server ignores or lacks `If-None-Match: *` must
  detect it (e.g. probe: a create-only PUT onto an existing scratch file must fail) and refuse the
  target, never fall back. Support varies (S3: AWS since 2024; B2, R2, MinIO, Garage; WebDAV:
  Nextcloud, Apache `mod_dav`, IIS) — **unverified, check per server / provider at pickup
  (sync-2, sync-3)**.
- **Pulled files go through a sync write path of their own**, never a raw write. The note write
  path cannot do it: it writes notes and refuses anything outside the content roots, while B5a
  syncs the whole vault folder. The sync path (writes, deletes, moves) keeps these guards: inside
  the vault root, no symlink (file or parent folder), no dot segment, the fixed exclusions, `fsio`
  atomic write, the vault lock, index update, SSE event, snapshot debounce. **Content roots do not
  apply** to it (they still limit what the index shows and what the UI and agents write).

### Conflicts (D2)

| Option | Behaviour |
| ------ | --------- |
| **a. Conflict copy** (recommended) | Keep the local file at its path, write the remote version next to it as `name.conflict-<target>-<YYYYMMDD-HHMMSS>.md` (same shape as migrate-from-v1's `name.conflict-<kind>-<id>.md`), list it in Synchronisation → Conflicts, push both. The user merges by hand and deletes the copy. |
| b. Last writer wins | By remote `Last-Modified` vs local mtime. Simple; clocks lie and an edit is lost silently. |
| c. Ask | Block the file until the user picks a side in the UI. Nothing lost, but a sync with 30 conflicts stalls until someone answers. |

**Decided (B2a, 2026-12-13):** conflict copy `name.conflict-<target>-<date>.md` + a Conflicts list.

A conflict copy is a real note: indexed, searchable, shows in the tree (a later option: a
"conflicts" filter or badge). Attachments get the same suffix before the extension
(`photo.conflict-nas-20261213-101500.png`).

### Deletes and moves

- WebDAV has `MOVE`; S3 has no rename (copy + delete, per object).
- A move in the app (ADR-028) renames the item **and rewrites links in many notes**. To the
  engine it is N deletes + N creates + M edits. **Decided (Q3a, 2026-12-13):** hash-based move
  detection only: a new path whose `local_hash` matches a deleted one is a move, sent as one
  `MOVE` (WebDAV) or a server-side copy + delete (S3) instead of a re-upload. No hint from the
  app's `moved` event, so moves made outside the app count too. The rewritten notes upload as
  edits.
- **Safety conditions** (review, 2026-12-14; *technical*, ADR-031 § 2.4): a hash match becomes a
  remote move only when, in the same run, exactly one deleted path and one new path share the hash,
  the file is at least 1 KiB (never an empty or tiny file, often a duplicate), the source is
  unchanged on the remote (its tag equals the stored one), and the destination is absent there; the
  remote move never replaces a file (WebDAV `MOVE` with `Overwrite: F`; S3 only with a conditional
  copy, else no server-side move). Otherwise the pair is handled as a delete plus a create, row by
  row of the table above, so a remote edit of the source is pulled back (edit wins) and a file at
  the destination conflicts instead of being overwritten.
- A folder move on the *remote* side (by another device) shows up as deletes + creates: the
  engine applies them as such and **does not** re-run the link rewrite (the other device already
  did, and its rewritten notes arrive as edits).
- **Decided (Q2a, 2026-12-13):** a run that would delete more than 50 % of the synced files or
  more than 500 files (whichever comes first) pauses the target until someone confirms in the UI,
  in both directions and in both modes: the classic "the remote folder came back empty" accident.

### Scope of what is synced (D5)

- Always excluded: `.git/`, `.fluffmind-*.tmp`, the move/rename journals, dot entries,
  `vault::OS_JUNK` (`.DS_Store`, `Thumbs.db`, `desktop.ini`, `._*`).
- **Decided (B5a, 2026-12-13):** the whole vault folder minus the fixed exclusions above (a
  faithful copy: canvas files, PDFs outside roots, other tools' files included). No ignore file
  in v1.

### Attachments and size limits

- Same caps as uploads unless decided otherwise: 25 MiB a file pulled; bigger remote files are
  skipped and listed ("too large"), never truncated.
- Push of large local files: S3 multipart above ~16 MiB; WebDAV a streamed PUT (some servers cap
  the body: Nextcloud chunked upload v2 is a later improvement).
- A GitHub vault keeps its tree limits (`MAX_TREE_BYTES` / `MAX_TREE_FILES`, `Snapshotter::tree_room`):
  a pull that would exceed them stops with `507 tree-limit` semantics and is listed.

### Scheduling, offline, backoff

- **Decided (B6a, 2026-12-13):** after edits (debounced 2 min) + every 5 min + Sync now; the
  interval is configurable per target.
- **On change**: debounced after local writes (same idea as the 2 min snapshot debounce).
- **Interval** poll for remote changes (default 5 min, like `update_interval`).
- **Sync now** button (at most once per 10 s per target, as "Check now").
- **On start** and when the network returns (desktop).
- Failures back off doubling up to 6 h (ADR-024 § 3); a 401/403 stops the target with
  `signed-out` / `forbidden` until the user fixes the credentials (never retried in a loop, as
  remote servers' `signed-out`).
- One run at a time per target; runs take the vault lock only for the local writes of a batch
  (never across network calls), so editing stays responsive.

### Encryption at rest (D8)

**Decided (B8c, 2026-12-13):** optional client-side encryption with `age`, for backup **and**
sync targets (off by default, per target). What it costs, from the option table below: the remote
copy is unreadable by other tools and ETag comparisons stay opaque (the engine already treats tags
as opaque). Names stay clear and contents are encrypted, `note.md.age` (Q4a). The key is an X25519
identity generated by the binary, kept in `fluffmind.db` like a credential, shown once to export
and pasted on a second device (Q5a). Losing the key loses the remote copy (the local vault stays
plain). The identity is per vault and survives a target's removal (O1a); a remote file without
`.age` on an encrypted `sync` target is left in place, not pulled, and listed as an error (O2a).
Encryption can be turned on or off on a saved target: after a confirm the next run re-uploads in
the new form, then deletes the old copies it had synced (T1a); the key is created or imported
once and never replaced (T2a).

| Option | Notes |
| ------ | ----- |
| a. None in v1 (was recommended) | TLS in transit; at rest is the provider's. Ships first; a remote copy stays readable by other tools (a Nextcloud user can open the Markdown). |
| b. Client-side, backup mode only | `age` (crates `age` / `rage`, MIT/Apache, pure Rust) per file with a passphrase or an X25519 key in the data dir. Names stay clear (or hashed: then listing needs a manifest). Losing the key = losing the backup. |
| **c. Client-side for sync too** (chosen) | Needs encrypted names or a manifest, makes ETag comparisons opaque, no other tool can read the copy. Large. |

### Credentials (D7)

**Decided (B7b, 2026-12-13):** in `fluffmind.db`, like remote-server credentials: plain, file
0600, never answered or logged, write-only in the UI. Non-secret settings (URL, bucket, mode,
interval) stay in the vault entry of `fluffmind.toml`. Team mode: vault owners configure (A7a).

| Option | Notes |
| ------ | ----- |
| a. A file per target in the data dir (was recommended) | `<data dir>/sync/<vault>/<target>.toml`, 0600, one folder per vault (as `keys/<vault>/`), written and read by the binary only. `fluffmind.toml` keeps the non-secret settings (URL, bucket, mode, interval), reviewable by hand. |
| **b. In `fluffmind.db` (like `remote` credentials)** (chosen) | One place, backup with the DB; in plain like RS2's remote credentials. |
| c. OS keychain | Best on desktop, absent on a VPS / in the image; a second code path. |

In every option: secret fields are write-only in the API (answered as `"set": true`), never
logged, zeroized after use where the crate allows, and the settings schema marks them `secret`.

**A secret is bound to the origin it was typed for** (scheme, host, port of `url` / `endpoint`).
Changing the origin needs the secret again; a stored secret is never sent to another origin, "Test
connection" included. Which origins a target may name depends on the mode: § Decisions, Q11a.

### Several backends on one vault (D3)

**Decided (B3a, 2026-12-13):** at most one two-way source per vault (Git `sync` / GitHub, or one
WebDAV/S3 sync) + any number of backups. The matrix below is the rule; "or yes with a warning"
is dropped.

Two-way sources of truth multiply conflicts and can ping-pong a file (A pulls from S3, pushes
to WebDAV, WebDAV's other client changes it, …). Proposed matrix:

| Combination | Allowed? | Why |
| ----------- | -------- | --- |
| Git `commit` + anything | yes | local history only, no second truth |
| Git `sync` / GitHub + **backup** to WebDAV or S3 | yes | the backup only pushes |
| Any number of **backup** targets | yes | all one-way |
| One **sync** target (WebDAV or S3) + backups | yes | one two-way truth |
| Git `sync` / GitHub + WebDAV/S3 **sync** | **no** | two two-way truths; a GitHub rebase becomes local edits pushed to WebDAV and back |
| Two **sync** targets | **no** | same reason |
| A remote-server vault (`<server>~<vault>`) | nothing | configured on that server (as Settings → Vault today) |

### Interplay

- **Git snapshots**: a pulled file is a local change like any other: the snapshot debounce
  commits it. Sync never touches `.git`.
- **Remote servers**: a vault reached through a remote server is configured there; a FluffMind
  server that syncs to S3 does it for its own vaults, and the local app just sees the files.
- **Moves (ADR-028)**: the engine must never pull into a vault while a move job owns the vault
  lock; it waits for the lock per batch. A move journal left by a crash is recovered by
  `Vault::open` before any sync run.
- **Watcher**: files the engine writes must not be re-detected as user edits (record the new
  hash in `sync_state` in the same batch, before the watcher's event is processed).

### Team mode (D7)

| Question | Options |
| -------- | ------- |
| Who configures a target | **Decided: vault owners** (B7b + A7a, 2026-12-13), once an admin enabled the module for the instance |
| Who sees status and conflicts | **Decided (Q6a, 2026-12-13): writers and up** (they resolve conflicts) |
| Who sees credentials | nobody, ever (write-only) |
| Device credentials (RS1) | no access to sync routes (403), like every non-UI route |

## Backend abstraction

A Rust trait inside the server crate, and a registry keyed by `kind`. Each backend is a built-in
module (A1a): the module registry (ADR-031) lists it, its schema renders its form, and it only
appears where the module is enabled (instance `[modules]` + the vault's switch).

```rust
// Sketch, not an API commitment.
#[async_trait]
pub trait SyncBackend: Send + Sync {
    fn kind(&self) -> &'static str;                 // "webdav", "s3"
    fn caps(&self) -> Caps;                         // server_move, conditional_write, etag, max_object
    async fn list(&self) -> Result<Vec<RemoteEntry>>;          // path, size, tag, modified; Err if any part fails
    async fn get(&self, path: &str) -> Result<ByteStream>;
    async fn put(&self, path: &str, body: ByteStream, if_match: Option<&Tag>) -> Result<Tag>;
    async fn delete(&self, path: &str, if_match: Option<&Tag>) -> Result<()>;
    async fn rename(&self, from: &str, to: &str) -> Result<Tag>; // never replaces `to`; Unsupported → delete + create
    async fn probe(&self) -> Result<Probe>;          // reachability + auth, for "Test connection"
}

pub struct BackendSpec {                             // the registry entry
    pub kind: &'static str,
    pub schema: &'static [Field],                    // name, type, required, secret, help i18n key
    pub build: fn(&Settings, &Secrets) -> Result<Box<dyn SyncBackend>>,
}
```

- The UI renders each sub-section **from the module's schema** (`GET /api/modules`, ADR-031
  § 1), so a new backend needs no SPA change for its form; status, conflicts and Sync now are
  shared.
- A test backend over a local folder (`kind = "folder"`, tests only) drives the engine tests
  without a network. It is never shipped, so browser runs (sync-4, sync-6) use the WebDAV module.
- If third-party plugins come later (A3a: WASM components, ADR-032 § 5), the same trait is what a plugin backend
  implements, through an adapter over the `fluffmind:plugin/sync-backend` world.

## Library choice (D4)

Claims below come from crates' docs as of 2026-12; **sizes are unmeasured — measure the static
musl release binary at pickup** (`cargo bloat`, the R8 table: 15.9 MB darwin-arm64, image
39.0 MB with < 1 MB margin under the 40 MB goal).

| Option | Licence | Fits our stack | Pros | Cons |
| ------ | ------- | -------------- | ---- | ---- |
| **a. Hand-rolled on our `reqwest`** (recommended for WebDAV and S3) | ours (MIT) | reqwest 0.13 + rustls/ring already linked | Smallest binary delta; only the 6 calls we need (PROPFIND, GET, PUT, DELETE, MOVE, MKCOL; S3 List/Get/Put/Delete/Copy/multipart); SigV4 is ~200 lines with `sha2` + an HMAC crate; same OS trust store client as remote servers | We own SigV4 and PROPFIND XML parsing (needs an XML crate, e.g. `quick-xml`); provider quirks are ours |
| b. **Apache OpenDAL** (`opendal`, feature per service) | Apache-2.0 | its own reqwest (version may differ from ours → two reqwest builds), rustls option | One API for s3, webdav, gdrive, onedrive, dropbox, sftp, azblob, …; retries, multipart; Apache project, active (0.5x releases through 2026, packaged in Debian) | Pre-1.0, breaking minor releases; services like gdrive/onedrive/dropbox need OAuth tokens we must still obtain; sftp service spawns `ssh` (**unverified**); dependency weight |
| c. `reqwest_dav` (WebDAV) + `rust-s3` (S3) | MIT | reqwest_dav 0.3 on reqwest 0.12 (≠ our 0.13: duplicate); rust-s3 has rustls features | Small, focused | Two small single-maintainer crates; version skew with our reqwest |
| d. `aws-sdk-s3` | Apache-2.0 | default TLS/crypto is aws-lc-rs (a C build on every target — what Cargo.toml's reqwest comment avoids) | Official, complete | Heavy compile and binary; C toolchain unless configured with ring (**check at pickup**) |

**Decided (B4a, 2026-12-13):** hand-rolled on our `reqwest` (WebDAV + S3 SigV4), "probably to
revisit": OpenDAL is re-evaluated when a third backend is picked.

OpenDAL deserves a closer look because it would also carry the "later" backends: the trait above
can wrap an `opendal::Operator` per target, so starting hand-rolled (a) does not block moving a
backend, or adding gdrive, through OpenDAL later (b). Recommendation: **a** for WebDAV and S3,
OpenDAL evaluated when a third backend is picked (measure its size then).

## Other backends worth evaluating

| Backend | Effort | Limits / notes |
| ------- | ------ | -------------- |
| **Nextcloud / ownCloud** | none beyond WebDAV | `remote.php/dav/files/<user>/`; app passwords; `X-OC-Mtime` keeps mtimes; chunked upload v2 for big files later |
| **SFTP** | M | `russh` (pure Rust) + SFTP subsystem; host key pinning (TOFU vs pinned, same debate as ADR-024); no ETag → size + mtime |
| **Syncthing** | S (docs) | Already works: it syncs the folder, our `notify` watcher reindexes. Document it; optionally recognise `*.sync-conflict-*` files in the conflicts list |
| **rclone as an external engine** | S–M | `rclone bisync` covers 70+ providers incl. Drive/Dropbox/OneDrive; needs rclone on the host (breaks "one binary, no host program"), config and secrets in rclone's file. A "custom command" escape hatch rather than a backend |
| **Google Drive** | L | OAuth: FluffMind would need a registered Google app; the full `drive` scope is restricted (security assessment), `drive.file` only sees files the app created. Or "bring your own client id". Change feed (`changes.list`) is good |
| **Dropbox** | M–L | OAuth PKCE app registration (easier than Google), content hash per file (helps detection), `list_folder/continue` cursor |
| **OneDrive / SharePoint** | L | Azure app registration, Graph API delta queries; WebDAV on OneDrive is not supported |
| **Azure Blob / GCS** | S each with OpenDAL, M hand-rolled | S3-like; GCS has an S3-compatible XML API (HMAC keys) that option a may already cover |

## UI sketch — Settings → Vault → Synchronisation

**Decided (B9a, 2026-12-13):** a "Synchronisation" tab in Settings → Vault; Git and GitHub move
there unchanged. The tab strip also gets a **Modules** tab (A2a). It does not absorb the vault's
Agents block, which stays on the Vault page as today (Q7a): the strip is General · Synchronisation ·
Modules. Settings also gains an instance-wide **Modules** page (admins; the solo owner), next to
Servers / Security.

### Desktop (≥ 768 px)

```
Settings                          Vault "Notes"
┌──────────────┐   ┌──────────────────────────────────────────────────────────────┐
│ Appearance   │   │ [ General ] [ Synchronisation ] [ Modules ]                   │
│ Vault      ◀ │   │──────────────────────────────────────────────────────────────│
│ Agents       │   │ Overview                                                     │
│ Servers      │   │  ● Git (GitHub)     sync · up to date · 2 min ago            │
│ Security     │   │  ● Nextcloud        sync · 3 conflicts           [Sync now]  │
│ Team         │   │  ○ B2 backup        backup · paused (credentials) [Fix]      │
└──────────────┘   │                                       [+ Add a target ▾]     │
                   │──────────────────────────────────────────────────────────────│
                   │ ▸ Git                                                        │
                   │   Snapshots  (•) Off  ( ) Commit  ( ) Sync                    │
                   │   ● Clean · last snapshot 10:41          [Snapshot now]       │
                   │   GitHub: chatondearu/notes · main · updates: auto            │
                   │   Deploy key  ssh-ed25519 AAAA…  [Copy]   [Check now]         │
                   │──────────────────────────────────────────────────────────────│
                   │ ▾ WebDAV — Nextcloud                         [On ◉]          │
                   │   URL        https://cloud.example/remote.php/dav/files/me/   │
                   │   Folder     Notes/                                          │
                   │   User       me                                              │
                   │   Password   ••••••••  (set)               [Change]          │
                   │   Mode       (•) Sync both ways  ( ) Back up only            │
                   │   Every      [5 min ▾]   also after edits                    │
                   │   [Test connection]                                          │
                   │   Status  ▲ 3 conflicts · last run 10:52 · 2 312 files        │
                   │   Conflicts                                                  │
                   │    ideas.md  ↔ ideas.conflict-nextcloud-20261213-1052.md [Open]│
                   │    …                                                         │
                   │   Recent errors   (none)                                     │
                   │   [Remove target…]                                            │
                   │──────────────────────────────────────────────────────────────│
                   │ ▸ S3 — B2 backup                             [On ◉]          │
                   └──────────────────────────────────────────────────────────────┘
```

- "+ Add a target" lists the kinds of the modules enabled for this vault (WebDAV, S3); a module
  that is off for the vault is not listed (the Modules tab turns it on); disabled kinds show why
  (D3 matrix: "This vault already syncs two ways with GitHub").
- Each target is a collapsible sub-section titled `<kind> — <label>`; the form is rendered from
  the backend's schema; secret fields show `(set)` and a Change button, never the value.
- "Test connection" = `probe()`; nothing is saved until it passes (or the user saves anyway).
- The first sync of a non-empty remote into a non-empty vault shows a dry-run summary first
  ("will download 120, upload 40, 6 conflicts") and needs a confirm.
- The shell's top bar / footer status dot (today Git's) summarises all targets; a conflict
  shows a banner on the note that has a conflict copy (later card).

### Mobile (< 768 px)

```
┌───────────────────────────────┐
│ Vault "Notes"                 │
│ General | Sync | Modules ◀ ▶  │   tabs scroll horizontally
│ ● Git        up to date       │
│ ▲ Nextcloud  3 conflicts      │
│ ○ B2 backup  paused           │
│ ▸ Git                         │
│ ▾ WebDAV — Nextcloud     [On] │
│   … fields stacked …          │
│   Conflicts (3)           ▸   │
│                               │
├───────────────────────────────┤
│ [ Sync now ]  [ + Add target ]│   primary controls at the bottom (DESIGN.md § Responsive)
└───────────────────────────────┘
```

### What moves

- `vault.vue`'s "Git snapshots" block (radio, status, Snapshot now) and `SettingsVaultGithub`
  move unchanged into the Git sub-section; the General tab keeps name, folder, content roots,
  templates, special folders, remove. Routes (`/api/sync-status`, `/api/sync/snapshot`,
  `/api/vaults/{vault}/git…`, `/api/admin/vaults/{id}/clone|key|branches`) do not change.
- New routes (sketch; kinds and schemas come from `GET /api/modules`): `GET|POST
  /api/vaults/{vault}/sync/targets`, `PATCH|DELETE …/targets/{id}`, `POST …/targets/{id}/run`,
  `POST …/targets/{id}/probe`, `GET …/targets/{id}/conflicts`. Each needs a class in
  `server.rs::need`, rows in `tests/solo_lock.rs` / `tests/team_mode.rs` (device: 403), and is
  never relayed to a remote vault. A target route of a module that is off (instance or vault)
  is a 404, as `remotes_on` does for RS2.
- Modules routes (sketch, ADR-031): `GET /api/modules` (every module, its scope, schema, instance
  and vault state), `PUT /api/admin/modules/{id}` `{ enabled }` (admins; solo owner),
  `PUT /api/vaults/{vault}/modules/{id}` `{ enabled }` (vault owner, `network` modules included,
  once the instance allows them: A7a, Q10a).
- The parity epic's prototype has no sync tab: this is app-only UI (like the GitHub onboarding),
  covered by an app-only e2e spec, not a checklist item; it still follows DESIGN.md and runs
  `cda-design-loop`.

## Decisions

Owner decisions, 2026-12-13, recorded as given. "A" answers the module questions of
[[../research/plugins-and-modules|plugins and modules]] § 7 (A1 = D1, A2 = D2, A3 = D5,
A4 = D6, A5 = D7, A6 = D8, A7 = D9); "B" answers this PRD's D1–D10 below (B1 = D1 … B10 = D10).
D11 (modules) is answered by A1a: WebDAV and S3 are built-in modules, enabled through the Modules
pages.

**Modules**

- **A1a**: built-in module registry + per-vault enablement + schema-driven settings.
- **A2a**: instance allowlist `[modules]` (admin) + per-vault switch in the vault entry of
  fluffmind.toml; PLUS a "Modules" page in the admin settings (instance-wide enable) and a
  "Modules" page in each vault's settings (per-vault enable).
- **A3**: technology for third-party code plugins undecided — a comparison study runs
  (foam/research/plugin-tech-comparison.md). Decided 2026-12-14: **A3a**, WASM components (T1a–T7a,
  [[../decisions/ADR-032-plugin-runtime-wasm-components|ADR-032]], gated on demand).
- **A4b** probably (schema-driven + sandboxed iframe views), depends on A3. Made concrete 2026-12-14 (T6a): forms
  first, then sandboxed iframe views.
- **A5c**: agent-written plugins are not a goal.
- **A6 a, b and c**: local install (file/URL, hash-pinned), then a curated GitHub list, then an
  in-app store (phased).
- **A7a**: vault owner enables per-vault modules; admin for instance-wide ones and anything
  touching the network or host.

**Sync**

- **B1a** backup + two-way sync (mass-delete guard: Q2a below).
- **B2a** conflict copies `name.conflict-<target>-<date>.md` + Conflicts list.
- **B3a** at most one two-way source per vault (Git sync/GitHub or one WebDAV/S3 sync) + any
  number of backups.
- **B4a** hand-rolled on reqwest (WebDAV + S3 SigV4), "probably to revisit" (OpenDAL re-evaluated
  at the 3rd backend).
- **B5a** whole vault folder minus fixed exclusions.
- **B6a** after edits (debounced 2 min) + every 5 min + Sync now.
- **B7b** credentials in fluffmind.db (like remote credentials: plain, file 0600, never answered or
  logged, write-only in the UI); team: vault owners configure (A7a).
- **B8c** optional client-side encryption (age) for backup AND sync targets.
- **B9a** a "Synchronisation" tab in Settings → Vault; Git + GitHub move there unchanged.
- **B10d** after WebDAV/S3: document Syncthing/rclone interop only.

WebDAV and S3 are built-in modules (A1a), enabled through the Modules pages.

**Sub-questions** (owner, 2026-12-13: all **a**; the rejected options are kept in brackets)

- **Q1a — Backup mode, local delete**: mirrored: the remote copy is deleted too, under the
  mass-delete guard. (b: never delete, the backup only grows.)
- **Q2a — Mass-delete guard**: a run that would delete more than 50 % of the synced files or more
  than 500 files (whichever comes first) pauses the target until someone confirms in the UI, both
  directions. (b: a fixed count only; c: thresholds per target.)
- **Q3a — Move detection**: hash-based only: a new path whose `local_hash` matches a deleted one is
  a move; no extra state, works for moves made outside the app. (b: a hint from the app's `moved`
  event, hash as fallback.) Paired under the safety conditions of § Deletes and moves (technical,
  ADR-031 § 2.4).
- **Q4a — Encrypted file names**: names in clear, contents encrypted (`note.md.age`): listing and
  three-way compare unchanged, folder structure and names visible to the provider. (b: encrypted
  names + a manifest object.)
- **Q5a — Encryption key**: an X25519 identity generated by the binary, kept in `fluffmind.db`
  like credentials, shown once to export ("save this key") and pasted on a second device. (b: a
  passphrase per target, about a second of scrypt per file; c: both.)
- **Q6a — Status and conflicts in team mode**: writers and up see them; they resolve conflicts.
  (b: vault owners only.)
- **Q7a — Agents in the vault tab strip**: no: the Vault page keeps its Agents block as today, the
  strip is General · Synchronisation · Modules. (b: an Agents tab.)
- **Q8a — Modules in modules-0**: only the new WebDAV and S3 modules go behind the registry; Git,
  GitHub, agents and remote servers stay always on and move later, one card each. (b: Git and
  GitHub now too.)
- **Q9a — A new module's default**: off for the instance until an admin (the solo owner) enables it
  on Settings → Modules. (b: on for a solo instance.)
- **Q10a — Network modules and vault owners**: the admin's instance enable is the network gate; a
  vault owner then switches the module on for their vault and configures targets. (b: an admin for
  the per-vault switch too.)

**Raised in review** (owner, 2026-12-13, second round)

- **Q11a — Which URL / endpoint a target may name, by mode**: a solo instance allows `https`
  anywhere (a LAN NAS included) and `http` to a literal loopback IP (so no plain `http` to a LAN
  address). In team mode, for a non-admin owner: `https` only, and the host must not resolve to a
  loopback, private or link-local address (checked on the address actually connected to); an admin
  may list allowed internal origins in `fluffmind.toml`. (b: only admins set `url` / `endpoint` in
  team mode; c: every origin on an admin allowlist; d: vault owners trusted, the remote-server rule
  in every mode.)
- **Backup mode semantics accepted as written** (§ Change detection): backup never reads remote
  content; a remote edit or delete of a synced file is overwritten by the next push; a local delete
  deletes the remote copy even if it was edited there (Q1a, under the mass-delete guard); a
  remote-only file is left alone.
- **Accepted**: a secret is bound to the origin it was typed for (changing the origin asks for it
  again); changing a target's location resets its sync state.

**Raised in review** (owner, 2026-12-14)

- **O1a — Scope of the `age` identity**: one identity per vault, kept in `fluffmind.db` like a
  credential but not keyed by target: removing a target keeps it, and a target added again (or a
  second target of the vault) reads the existing remote copy with it.
- **O2a — A remote file without the `.age` suffix on an encrypted `sync` target** (another tool
  wrote it, or it predates encryption): left in place on the remote, never pulled, listed as an
  error in the target's sync status.
- **Modules1b — The Modules settings section** (2026-12-14): Settings always lists "Modules" for
  admins and the solo owner, not only when a module exists; with no module available the page
  shows a centred empty state saying so. The prototype's settings nav lists it too. (a: listed only
  when a module exists.)
- **Sync1b — Who runs Sync now and who confirms** (2026-12-14, was O3, raised by sync-1): writers
  and up both run a target (`POST …/targets/{id}/run`) and confirm a first-run dry run or a paused
  mass delete (`POST …/confirm`); owners keep configuration and Test connection. (a: confirm =
  owners, shipped by sync-1 until then; c: both owners.)
- **Sync2a — When an origin is admin-validated** (2026-12-14): an admin's save records the target's
  origin as admin-validated (the open rule, ADR-031 § 3) only when it changes a `url` / `endpoint`
  field itself (another path on the same origin included); an admin saving other fields (interval,
  mode, a secret) leaves the recorded rule as it was. (b: every admin save validates the origin, as
  sync-1 shipped.)
- **T1a — Turning encryption on or off on an existing target** (2026-12-14, raised by sync-5):
  allowed, both ways. After the owner confirms the next run (the old-form deletes count under the
  mass-delete guard), it uploads every synced file in the new form, then deletes the old-form copy
  it had synced, `If-Match` the tag it was synced with; a copy edited there meanwhile is left and
  listed (`old-form-changed`) on every run. (Options were: b) old copies left; c) toggle refused.)
- **T2a — The vault key's lifecycle** (2026-12-14, raised by sync-5): generated or imported once,
  never replaced (409 `key-exists`), removable only while no target of the vault encrypts (409
  `key-in-use`), so a second device that generated a key by mistake can import the right one.

## Open questions

Q1–Q11 were answered on 2026-12-13, O1–O2, Modules1, Sync1 (was O3), Sync2 and T1–T2 on
2026-12-14 (§ Decisions).

Technical choices made by the planner or in review, open to the owner's review, none blocking a
card (ADR-031 marks each *technical choice*):

- the move pairing conditions and the 1 KiB floor (§ Deletes and moves, ADR-031 § 2.4);
- an S3 server-side move only where the provider refuses a copy onto an existing key, else a
  re-upload (ADR-031 § 2.1);
- in team mode the refused address set also covers `0.0.0.0` / `::`, `100.64.0.0/10` (carrier-grade
  NAT, Tailscale), `198.18.0.0/15`, `240.0.0.0/4`, `fc00::/7`, `64:ff9b:1::/48` and the
  IPv4-mapped, NAT64 and 6to4 forms (ADR-031 § 3): a non-admin owner reaches a
  Tailscale NAS only through an origin an admin lists;
- an admin in team mode follows the solo origin rule; a listed origin lifts the address check, not
  the `https` requirement; the rule of the account that last set the URL applies (Sync2a; after a
  hand edit: the non-admin rule in team mode).

## Previous options (for the record)

The options the owner chose from, as drafted on 2026-12-13.

1. **D1 — Modes in v1.**
   a. backup + sync (two-way) — covers both asks; sync is most of the work.
   b. backup only first, sync in a later slice — ships value in about half the time; no conflicts yet.
   c. sync only.
   Sub-question: in backup, does a local delete delete the remote copy? (a. yes, mirrored, with the
   mass-delete guard; b. never: the backup only grows.)
2. **D2 — Conflict policy.** a. conflict copy `name.conflict-<target>-<date>.md` + Conflicts list;
   b. last writer wins; c. ask per file. (a loses nothing and never blocks; c blocks; b loses edits.)
3. **D3 — Several targets on one vault.** a. one two-way source at most (Git sync/GitHub or one
   WebDAV/S3 sync) + any number of backups; b. anything allowed with a warning; c. one target per
   vault. (a avoids ping-pong; c is simplest but blocks "GitHub + S3 backup".)
4. **D4 — Libraries.** a. hand-rolled on our reqwest (WebDAV + S3), OpenDAL re-evaluated at the
   third backend; b. OpenDAL now for both; c. `reqwest_dav` + `rust-s3`; d. `aws-sdk-s3`.
   (a: smallest binary, most code to own; b: least code, biggest and pre-1.0 dependency.)
   Sub-question: move hint from the app's `moved` event (a) or hash-based move detection only (b).
5. **D5 — What is synced.** a. the whole vault folder minus the fixed exclusions (`.git`, temps,
   journals, dot entries, OS junk); b. only indexed notes and attachments; c. a and an ignore file
   (`.fluffmindignore`).
6. **D6 — When it runs.** a. after edits (debounced 2 min) + every 5 min + Sync now; b. interval +
   Sync now only; c. Sync now only (manual). Interval configurable per target in a and b.
7. **D7 — Credentials and roles.** Storage: a. a 0600 file per target under `<data dir>/sync/<vault>/`;
   b. `fluffmind.db`; c. OS keychain. Who configures in team mode: a. vault owners; b. admins only.
8. **D8 — Encryption at rest.** a. none in v1; b. optional `age` encryption for backup mode;
   c. for sync too.
9. **D9 — Where the UI lives.** a. a "Synchronisation" tab inside Settings → Vault (Git and GitHub
   move there); b. a new "Sync" settings section. Also: does the "General / Synchronisation /
   Agents" tab strip absorb the vault's Agents block (today on the Vault page *and* in Settings →
   Agents)?
10. **D10 — Next backends.** After WebDAV and S3: a. SFTP; b. Dropbox; c. Google Drive (needs an
    OAuth app decision: FluffMind-registered vs bring-your-own); d. document Syncthing / rclone
    and stop there.
11. **D11 — Modules.** a. keep backends in the server crate behind the trait + registry now, move
    them when `foam/research/plugins-and-modules.md` is decided; b. wait for the plugin decision
    before starting sync-2.

## Cards

On the epic [[../board/epic-sync-modules|epic-sync-modules]]; detail in
[[../plans/PLAN-050-sync-backends|PLAN-050]]. Sizes: S ≤ 1 day, M 2–5 days, L 1–2 weeks.

| Card | Content | Size | Blocked by |
| ---- | ------- | ---- | ---------- |
| [[../board/sync-0-settings-tab|sync-0]] | Settings → Vault tab strip; Git snapshots + `SettingsVaultGithub` moved unchanged into Synchronisation | S | — |
| [[../board/modules-0-registry|modules-0]] | module registry, `[modules]` + vault switch in `fluffmind.toml`, `/api/modules`, Settings → Modules, Settings → Vault → Modules, schema renderer | M | sync-0 |
| [[../board/sync-1-engine|sync-1]] | `SyncBackend` trait, `sync_state` + `sync_credential` tables, three-way planner, conflict copies, mass-delete guard, scheduler, one-source rule, `folder` test backend, routes | L | modules-0 |
| [[../board/sync-2-webdav|sync-2]] | WebDAV module; design loop of the Modules pages (first shipped module) | M | sync-1 |
| [[../board/sync-3-s3|sync-3]] | S3 module (SigV4) | M | sync-1 |
| [[../board/sync-4-ui|sync-4]] | Synchronisation overview, target forms, status, Conflicts, Sync now, first-run confirm | M | sync-0, sync-1, sync-2 |
| [[../board/sync-5-age-encryption|sync-5]] | optional `age` encryption for backup and sync targets | M | sync-1, sync-4 |
| [[../board/sync-6-e2e-docs|sync-6]] | e2e against WebDAV + S3 containers, user guide, Syncthing/rclone page, AGENTS.md | M | sync-2, sync-3, sync-4, sync-5 |

## ADR

[[../decisions/ADR-031-modules-and-sync-engine|ADR-031]] (accepted 2026-12-14) records the technical
choices: the module registry and its enablement, the sync trait and engine with the `sync_state`
table and the one-source rule, credentials in `fluffmind.db`, `age` encryption. It references
ADR-024 (credential handling pattern), ADR-025 (remote credentials) and ADR-028 (moves).

## Success metrics

- A 5 000-note vault's first WebDAV sync to a LAN Nextcloud completes; an idle run (nothing
  changed) takes under 10 s and makes no write.
  - sync-6 (2026-12-14, `scripts/sync-bench.mjs`, CI job `parity-ui` run 49262094570): 5 000
    notes in 200 folders, first sync 25.9 s (25 855 ms), idle run 0.79 s (790 ms), 0 pushed,
    0 pulled. Measured against the Apache `mod_dav` container (bytemark/webdav 2.4), **not**
    Nextcloud, with a debug build on a GitHub `ubuntu-24.04` runner. The job asserts the idle
    run on every push.
- Two-device e2e (sync-6, `e2e/parity/sync.spec.ts`): passes in CI (one original + one
  conflict copy on both disks, a delete following).
- Zero lost edits in the engine's conflict matrix tests and in a two-device e2e (edit the same
  note offline on both, sync both: one original + one conflict copy).
- Release binary grows by less than 2 MB (measured, D4) and the image stays under 40 MB.
  - sync-2 (`webdav`, 2026-12-14): +119 808 bytes (18 372 816 → 18 492 624, `cargo build
    --release -p fluffmind-server`, linux-x64 glibc, no SPA embedded); `quick-xml` and
    `percent-encoding` were already in the lock file.
  - sync-3 (`s3`, PR #332): +225 792 bytes, same kind of build. Both modules: ≈ +345 600 bytes
    (≈ 337 KiB), within the 2 MB budget. musl not measured (no musl toolchain on the dev host).
  - Image size: not measured in sync-6 (no Docker build on the worker host).

## Sources (web research 2026-12-13)

- OpenDAL: [docs.rs opendal](https://docs.rs/crate/opendal/latest), [Rust core docs](https://opendal.apache.org/docs/core/), [Debian tracker](https://tracker.debian.org/pkg/rust-opendal)
- reqwest_dav: [docs.rs reqwest_dav 0.3.3](https://docs.rs/crate/reqwest_dav/0.3.3)
- S3 crates: [aws-sdk-s3](https://docs.rs/crate/aws-sdk-s3/latest), [rust-s3 0.37](https://docs.rs/crate/rust-s3/0.37.2/source/Cargo.toml), [r/rust thread on minimal S3 crates](https://redlib.hbubli.cc/r/rust/comments/1j4cd0d/are_there_any_minimal_dependencies_s3_crates_out)
