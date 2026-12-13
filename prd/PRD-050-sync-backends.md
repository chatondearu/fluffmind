# PRD-050 — Sync backends beyond GitHub (WebDAV, S3, more later)

- **Status**: draft (research 2026-12-13; every product question is open in § Decisions for the owner)
- **GitHub**: none yet
- **Date**: 2026-12-13
- **Tags**: #product #architecture #sync #storage #settings
- **ADR**: none yet. ADR-031 ("sync engine and backends") is written once decisions D1–D6 are made; see § ADR.
- **Related**: [[../foam/decisions/ADR-021-rust-core-single-binary|ADR-021]], [[../foam/decisions/ADR-024-github-vault-deploy-keys|ADR-024]], [[../foam/decisions/ADR-025-remote-servers-local-proxy|ADR-025]], [[../foam/decisions/ADR-026-vault-attachments|ADR-026]], [[../foam/decisions/ADR-028-link-rewrite-on-move|ADR-028]], [[../foam/decisions/ADR-029-attachments-next-to-notes|ADR-029]], [[PRD-043-rust-core|PRD-043]], [[PRD-045-remote-servers|PRD-045]]; parallel research `foam/research/plugins-and-modules.md` (plugin / module system, not merged yet)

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
      types, which are secret), so a backend can become a module later
      (`foam/research/plugins-and-modules.md`) without this PRD depending on that decision.
- [ ] **No silent data loss**: a file changed on both sides is never overwritten; a delete never
      wins over an edit; every conflict is listed in the UI.
- [ ] Credentials are stored like deploy keys: in the data dir, 0600, never answered by a route,
      never logged.
- [ ] The existing Git and GitHub settings move into the same tab, unchanged in behaviour.
- [ ] Stays one static binary: no host program needed (unlike Git snapshots), no C dependency
      (the release targets build with rustls + ring today, Cargo.toml).

## Non-goals

- A vault that **lives** only on WebDAV / S3 (no local folder, every read over the network).
  FluffMind indexes, watches and writes a local folder; the remote is a copy.
- Real-time collaboration, CRDT, merging the *content* of two edits (PRD-043 non-goal stays).
- Replacing remote servers (ADR-025) or the frozen iroh mesh (ADR-020).
- Syncing the data dir (`fluffmind.toml`, `fluffmind.db`, keys): vault files only.
- Google Drive, Dropbox, OneDrive in the first slices (evaluated in § Other backends).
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
| **backup** (one-way push) | Local → remote. Changed files uploaded, local deletes mirrored (or kept, D1 sub-option). Remote is never read except to compare. | Overwritten by the next push. | Lowest: the local folder is the only truth. |
| **sync** (two-way) | Three-way compare per file against the last synced state; pull and push. | Pulled into the vault (index, SSE, links follow). | Conflicts, deletes, loops with another two-way source. |
| **mirror-in** (one-way pull) | Remote → local, read-only vault feeding. | Applied locally. | Edits in the app are lost or refused. Listed for completeness; **not recommended**. |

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

Per file, with *L* = local now vs `local_hash`, *R* = remote now vs `remote_tag`:

| L | R | Action |
| - | - | ------ |
| same | same | nothing |
| changed | same | push (upload, store new tag) |
| same | changed | pull (download, atomic write through the vault's write path) |
| changed | changed | if the new bytes are equal: record; else **conflict** (D2) |
| deleted | same | delete remote (sync) / keep or delete (backup, D1) |
| same | deleted | delete local (sync only) |
| deleted | changed | **edit wins**: pull it back, never lose the edit |
| changed | deleted | **edit wins**: push it back |
| new | new | conflict unless bytes are equal |

Notes:
- **ETags are not content hashes.** S3 multipart ETags and most WebDAV ETags are opaque; only
  equality with the last seen tag is used. Nothing compares an ETag with a SHA-256.
- **Listing cost.** One recursive listing per run: S3 `ListObjectsV2` (1 000 keys a page),
  WebDAV `PROPFIND Depth: infinity` (often disabled, e.g. on Apache `mod_dav` by default and on
  some Nextcloud setups — **unverified, check at pickup**), else `Depth: 1` per folder. A
  5 000-note vault in 200 folders is 200 PROPFINDs: fine every few minutes, not every second.
- **Writes are conditional where the store allows it**: WebDAV `If-Match: <etag>` on PUT/DELETE;
  S3 `If-Match` / `If-None-Match` conditional writes (AWS since 2024; support on B2, R2, MinIO,
  Garage varies — **unverified, check per provider at pickup**). Without them a write can race
  another device between list and put; the next run sees the tag change and turns it into a
  conflict copy, so the race loses no bytes but can produce a spurious conflict.
- **Pulled files go through the vault's guards** (no symlink, no dot segment, content roots,
  `fsio` atomic write, index update, SSE event, snapshot debounce), never a raw write.

### Conflicts (D2)

| Option | Behaviour |
| ------ | --------- |
| **a. Conflict copy** (recommended) | Keep the local file at its path, write the remote version next to it as `name.conflict-<target>-<YYYYMMDD-HHMMSS>.md` (same shape as migrate-from-v1's `name.conflict-<kind>-<id>.md`), list it in Synchronisation → Conflicts, push both. The user merges by hand and deletes the copy. |
| b. Last writer wins | By remote `Last-Modified` vs local mtime. Simple; clocks lie and an edit is lost silently. |
| c. Ask | Block the file until the user picks a side in the UI. Nothing lost, but a sync with 30 conflicts stalls until someone answers. |

A conflict copy is a real note: indexed, searchable, shows in the tree (a later option: a
"conflicts" filter or badge). Attachments get the same suffix before the extension
(`photo.conflict-nas-20261213-101500.png`).

### Deletes and moves

- WebDAV has `MOVE`; S3 has no rename (copy + delete, per object).
- A move in the app (ADR-028) renames the item **and rewrites links in many notes**. To the
  engine it is N deletes + N creates + M edits. Option (D4): a **move journal hint** — the
  app's `moved` event is recorded so the next run sends one `MOVE` (WebDAV) or server-side
  copies (S3) instead of a re-upload; otherwise detect a move by a matching `local_hash` on a
  new path. Either way the rewritten notes upload as edits.
- A folder move on the *remote* side (by another device) shows up as deletes + creates: the
  engine applies them as such and **does not** re-run the link rewrite (the other device already
  did, and its rewritten notes arrive as edits).
- Sync never deletes more than a safety ratio in one run (e.g. > 50 % of the files, or > 500)
  without a confirmation in the UI: the classic "the remote folder came back empty" accident.

### Scope of what is synced (D5)

- Always excluded: `.git/`, `.fluffmind-*.tmp`, the move/rename journals, dot entries,
  `vault::OS_JUNK` (`.DS_Store`, `Thumbs.db`, `desktop.ini`, `._*`).
- Open: all files under the vault folder, or only what the index shows (notes + attachments in
  content roots)? The first keeps a vault a faithful copy (canvas files, PDFs outside roots,
  config folders of other tools); the second never ships files the app cannot show or guard.

### Attachments and size limits

- Same caps as uploads unless decided otherwise: 25 MiB a file pulled; bigger remote files are
  skipped and listed ("too large"), never truncated.
- Push of large local files: S3 multipart above ~16 MiB; WebDAV a streamed PUT (some servers cap
  the body: Nextcloud chunked upload v2 is a later improvement).
- A GitHub vault keeps its tree limits (`MAX_TREE_BYTES` / `MAX_TREE_FILES`, `Snapshotter::tree_room`):
  a pull that would exceed them stops with `507 tree-limit` semantics and is listed.

### Scheduling, offline, backoff

- **On change**: debounced after local writes (same idea as the 2 min snapshot debounce; D6).
- **Interval** poll for remote changes (default 5 min, like `update_interval`).
- **Sync now** button (at most once per 10 s per target, as "Check now").
- **On start** and when the network returns (desktop).
- Failures back off doubling up to 6 h (ADR-024 § 3); a 401/403 stops the target with
  `signed-out` / `forbidden` until the user fixes the credentials (never retried in a loop, as
  remote servers' `signed-out`).
- One run at a time per target; runs take the vault lock only for the local writes of a batch
  (never across network calls), so editing stays responsive.

### Encryption at rest (D8)

| Option | Notes |
| ------ | ----- |
| **a. None in v1** (recommended) | TLS in transit; at rest is the provider's. Ships first; a remote copy stays readable by other tools (a Nextcloud user can open the Markdown). |
| b. Client-side, backup mode only | `age` (crates `age` / `rage`, MIT/Apache, pure Rust) per file with a passphrase or an X25519 key in the data dir. Names stay clear (or hashed: then listing needs a manifest). Losing the key = losing the backup. |
| c. Client-side for sync too | Needs encrypted names or a manifest, makes ETag comparisons opaque, no other tool can read the copy. Large. |

### Credentials (D7)

| Option | Notes |
| ------ | ----- |
| **a. A file per target in the data dir** (recommended) | `<data dir>/sync/<vault>/<target>.toml`, 0600, one folder per vault (as `keys/<vault>/`), written and read by the binary only. `fluffmind.toml` keeps the non-secret settings (URL, bucket, mode, interval), reviewable by hand. |
| b. In `fluffmind.db` (like `remote` credentials) | One place, backup with the DB; in plain like RS2's remote credentials. |
| c. OS keychain | Best on desktop, absent on a VPS / in the image; a second code path. |

In every option: secret fields are write-only in the API (answered as `"set": true`), never
logged, zeroized after use where the crate allows, and the settings schema marks them `secret`.

### Several backends on one vault (D3)

Two-way sources of truth multiply conflicts and can ping-pong a file (A pulls from S3, pushes
to WebDAV, WebDAV's other client changes it, …). Proposed matrix:

| Combination | Allowed? | Why |
| ----------- | -------- | --- |
| Git `commit` + anything | yes | local history only, no second truth |
| Git `sync` / GitHub + **backup** to WebDAV or S3 | yes | the backup only pushes |
| Any number of **backup** targets | yes | all one-way |
| One **sync** target (WebDAV or S3) + backups | yes | one two-way truth |
| Git `sync` / GitHub + WebDAV/S3 **sync** | **no** (recommended) / or yes with a warning | two two-way truths; a GitHub rebase becomes local edits pushed to WebDAV and back |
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
| Who configures a target | **a. Vault owners** (recommended: like templates, agents) / b. admins only (like entry fields, GitHub clone) |
| Who sees status and conflicts | **writers and up** (they resolve conflicts) / owners only |
| Who sees credentials | nobody, ever (write-only) |
| Device credentials (RS1) | no access to sync routes (403), like every non-UI route |

## Backend abstraction

Independent of the plugin decision: a Rust trait inside the server crate, and a registry keyed
by `kind`.

```rust
// Sketch, not an API commitment.
#[async_trait]
pub trait SyncBackend: Send + Sync {
    fn kind(&self) -> &'static str;                 // "webdav", "s3"
    fn caps(&self) -> Caps;                         // server_move, conditional_write, etag, max_object
    async fn list(&self) -> Result<Vec<RemoteEntry>>;          // path, size, tag, modified
    async fn get(&self, path: &str) -> Result<ByteStream>;
    async fn put(&self, path: &str, body: ByteStream, if_match: Option<&Tag>) -> Result<Tag>;
    async fn delete(&self, path: &str, if_match: Option<&Tag>) -> Result<()>;
    async fn rename(&self, from: &str, to: &str) -> Result<Tag>; // Unsupported → engine copies
    async fn probe(&self) -> Result<Probe>;          // reachability + auth, for "Test connection"
}

pub struct BackendSpec {                             // the registry entry
    pub kind: &'static str,
    pub schema: &'static [Field],                    // name, type, required, secret, help i18n key
    pub build: fn(&Settings, &Secrets) -> Result<Box<dyn SyncBackend>>,
}
```

- The UI renders each sub-section **from the schema** (`GET /api/sync/backends`), so a new
  backend needs no SPA change for its form; status, conflicts and Sync now are shared.
- A test backend over a local folder (`kind = "folder"`, tests only) drives the engine tests
  without a network.
- If the plugin research picks out-of-process modules, the same trait becomes the module's
  protocol; if it picks compile-time features, each backend is a cargo feature. Either fits.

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

Where (D9): **a.** a tab strip inside the Vault section (General · Synchronisation · Agents),
like Team's tabs (recommended: the request says "a tab in a vault's settings"); b. a new
section in the settings list ("Sync"), next to Vault.

### Desktop (≥ 768 px)

```
Settings                          Vault "Notes"
┌──────────────┐   ┌──────────────────────────────────────────────────────────────┐
│ Appearance   │   │ [ General ] [ Synchronisation ] [ Agents ]                    │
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

- "+ Add a target" lists the registry's kinds (WebDAV, S3, later more); disabled kinds show why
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
│ General | Sync | Agents   ◀ ▶ │   tabs scroll horizontally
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
- New routes (sketch): `GET /api/sync/backends` (kinds + schemas), `GET|POST
  /api/vaults/{vault}/sync/targets`, `PATCH|DELETE …/targets/{id}`, `POST …/targets/{id}/run`,
  `POST …/targets/{id}/probe`, `GET …/targets/{id}/conflicts`. Each needs a class in
  `server.rs::need`, rows in `tests/solo_lock.rs` / `tests/team_mode.rs` (device: 403), and is
  never relayed to a remote vault.
- The parity epic's prototype has no sync tab: this is app-only UI (like the GitHub onboarding),
  covered by an app-only e2e spec, not a checklist item; it still follows DESIGN.md and runs
  `cda-design-loop`.

## Decisions for the owner

Recommendation first in each; nothing here is decided.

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

## Proposed cards (after the decisions)

| Card | Content | Size | Depends on |
| ---- | ------- | ---- | ---------- |
| **sync-0** settings tab | Vault page tabs (General · Synchronisation · Agents per D9); Git snapshots + `SettingsVaultGithub` moved unchanged; mobile order; e2e `github.spec.ts` updated | S (½–1 day) | D9 |
| **sync-1** engine | `SyncBackend` trait, registry + schema, `sync_state` table + migration, three-way planner (pure, table-driven tests), conflict copies, mass-delete guard, scheduler/backoff, status + SSE event, test `folder` backend, routes + route-table rows | L (4–6 days) | D1–D3, D5–D7 |
| **sync-2** WebDAV | backend (PROPFIND/GET/PUT/DELETE/MOVE/MKCOL, If-Match), schema, credentials file, Nextcloud + Apache `mod_dav` in CI (container), "Test connection" | M (2–3 days) | sync-1, D4 |
| **sync-3** S3 | backend (SigV4, ListObjectsV2, multipart, conditional writes when the provider has them), schema, MinIO in CI | M (2–3 days) | sync-1, D4 |
| **sync-4** UI | Synchronisation overview, schema-rendered forms, Sync now, conflicts list, first-run dry-run confirm, shell status dot; i18n EN/FR; `cda-design-loop` | M (2–3 days) | sync-0, sync-1 |
| **sync-5** e2e + docs | app-only Playwright spec against a WebDAV container; `apps/docs/guide/sync.md`; AGENTS.md section | S (1 day) | sync-2..4 |
| sync-6 encryption | `age` for backup mode (D8 b) | M | D8 |
| sync-7 next backend | per D10 (SFTP / Dropbox / Drive via OpenDAL?) — starts with a size measurement | M–L | D10, D11 |

Without sync two-way (D1 b), sync-1 drops to M (no three-way planner, no conflicts) and sync-4 to S.

## ADR

Not written yet: the clearly-needed technical choices (library, credential storage, the state
table and the combination matrix) are exactly D3, D4 and D7. Once answered, ADR-031 "Sync engine
and backends" records them (status proposed → accepted), referencing ADR-024 (credential handling
pattern) and ADR-028 (moves).

## Success metrics

- A 5 000-note vault's first WebDAV sync to a LAN Nextcloud completes; an idle run (nothing
  changed) takes under 10 s and makes no write.
- Zero lost edits in the engine's conflict matrix tests and in a two-device e2e (edit the same
  note offline on both, sync both: one original + one conflict copy).
- Release binary grows by less than 2 MB (measured, D4) and the image stays under 40 MB.

## Sources (web research 2026-12-13)

- OpenDAL: [docs.rs opendal](https://docs.rs/crate/opendal/latest), [Rust core docs](https://opendal.apache.org/docs/core/), [Debian tracker](https://tracker.debian.org/pkg/rust-opendal)
- reqwest_dav: [docs.rs reqwest_dav 0.3.3](https://docs.rs/crate/reqwest_dav/0.3.3)
- S3 crates: [aws-sdk-s3](https://docs.rs/crate/aws-sdk-s3/latest), [rust-s3 0.37](https://docs.rs/crate/rust-s3/0.37.2/source/Cargo.toml), [r/rust thread on minimal S3 crates](https://redlib.hbubli.cc/r/rust/comments/1j4cd0d/are_there_any_minimal_dependencies_s3_crates_out)
