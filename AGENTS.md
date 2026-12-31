# Agent instructions — Fluffmind

Read this before touching code. It covers repo-wide conventions and gotchas that were
expensive to discover once already — don't rediscover them. Package-specific detail
lives in nested `AGENTS.md` files (`apps/web/AGENTS.md`, `packages/design-system/AGENTS.md`)
— read the closest one to whatever you're editing, in addition to this one.

See `foam/product/design-rationale.md` for *why* the architecture looks like this. This
file is about *how* to work in the repo day to day.

## UI work and the design system

The root `DESIGN.md` is the **design system** (tokens, type, components, accessibility,
responsive rules); `cda-design-loop`, `cda-design-md` and `cda-design-audit` read it there.

- UI work must follow the root `DESIGN.md`.
- Use tokens (the `--fm-*` CSS variables from the tokens file in `packages/design-system`,
  or the Uno classes that wrap them), never raw colours or sizes. A missing value means
  a new token in `DESIGN.md` first.
- Every UI string goes through i18n (English default, French shipped); no hard-coded text.
- Run `cda-design-loop` before marking a UI card done.
- **UI redesign parity** (`foam/board/epic-ui-redesign.md`): the prototype in `prototypes/ui-redesign/`
  is the definition of done, checked by the Playwright suite in `e2e/parity/` (`pnpm run test:parity`,
  CI job `parity-ui`). A UI card ticks a checklist item only when it sets the item `done: true` in
  `e2e/parity/status.json` and the item's parity test (named by the id on the checklist line) passes on
  the `app` target in the same PR (a done item that cannot run on the app instance fails, it never
  skips). A test that only runs against the binary guards itself with
  `test.skip(test.info().project.name !== 'app' || !bin, '…')`: a target guard, not a disabled test
  (maintainer, 2026-12-13). On mobile, primary controls go at the bottom (`DESIGN.md` § Responsive). **No silent deferral:** anything a UI card does not ship gets a new
  card linked from the epic's § Deferred work in the same PR, otherwise review blocks. Owner checkpoints
  (demo + OK) after UI-3 and after UI-6 gate the next cards.

## What this is

Fluffmind is a self-hostable, git-backed PKM app (an open-source alternative to
Obsidian). Full design rationale: `foam/product/design-rationale.md`. Roadmap:
[milestones](https://github.com/chatondearu/fluffmind/milestones) (P0 → P7). Execution
status: `foam/board/` (one card per item, source of truth). GitHub issues stay the
inbound/discussion surface.

**Direction (ADR-021, 2026-12-07):** one Rust binary, `fluffmind`, replaced the Node server,
Postgres and the daemon sidecar (`foam/prd/PRD-043-rust-core.md`, `foam/plans/PLAN-043-rust-core.md`,
epic `foam/board/epic-rust-core.md`; slice R8 deleted the Node server). There is no Node at
runtime: Node and pnpm only build the SPA. `crates/fluffmind-daemon` (mesh, iroh) is
**frozen**: don't develop it.

## Monorepo layout

pnpm workspaces + Turborepo for the UI, a Cargo workspace for the server.

- `apps/web` — the Nuxt **SPA source** (`ssr: false`; `build` = `nuxt generate` into
  `.output/public`, embedded by the binary). No `server/` directory: every API is the
  binary's. `nuxi dev` proxies `/api` to `FLUFFMIND_CORE_URL` (default
  `http://127.0.0.1:8788`, a running `fluffmind serve`). Since UI-9 every SPA screen calls
  the binary's routes (Settings replaced the last v1 screens).
- `packages/design-system` — Reka UI + UnoCSS + Material Design 3 tokens. Has real
  content.
- `crates/fluffmind-daemon` — the sync daemon in **Rust** (ADR-020), **frozen**: HTTP
  `GET /health`, `PUT|GET /v1/notes`, plus the mesh surface (`PUT /v1/vaults/:id`,
  `POST /v1/mesh/changed`, `GET /v1/events` SSE, ticket/enrol routes) over an **iroh** peer
  (`src/mesh/`). No Git. Not in the image or the releases since R8 (its Docker stages and
  relay config went); CI still builds, tests and smokes it (`rust` job). The Cargo
  workspace sits at the repo root, **outside** pnpm/Turborepo (`pnpm lint|test` do not
  cover it).
- `crates/fluffmind-server` — the Rust core of ADR-021 (binary `fluffmind`), the whole
  server. Since R1:
  `fluffmind serve` reads vaults from `<data dir>/fluffmind.toml` (`--data-dir` /
  `FLUFFMIND_DATA_DIR`, default `~/.fluffmind`) or `--vault <path>` (vault `default`), and
  serves note/folder writes under `/core/v1/vaults/{vault}/…` with no Git call. Guards and
  atomic write are **copies** of the daemon's (the daemon stays frozen); no iroh here.
  `FLUFFMIND_CORE_TOKEN` (bearer for scripts on `/core/v1`) also lets an unlocked instance
  bind off-loopback. Since R2a it also indexes
  (`parser.rs`, `index.rs`: gray-matter/js-yaml 3 frontmatter rules, except that a plain YAML
  timestamp is answered as written (PRD-049 D15, decision A1.1a; `scripts/parity/README.md`
  difference 6), the title rule —
  frontmatter `title`, else a first-line `# ` heading, else the file name, mirrored by
  `apps/web/app/utils/note-title.ts` on one case table, `utils/fixtures/note-titles.json` —
  wikilinks (the parse keeps `#Heading` / `#^block`; `Resolver::resolve` and the SPA's
  `resolveWikilink` cut the target at its first `|` then its first `#`, never at a bare `^`;
  then the exact id, a `./` or `../` path from the linking note, a unique path suffix, else a
  unique bare name — the SPA also matches any case and a title; card `wikilink-path-forms`), `content_roots`, a
  `notify` watcher) and serves list + read. Since R2b it
  serves backlinks (on read), `…/graph`, `…/search` and an SSE stream `GET /core/v1/events`
  (one event per change made through its API). Since R3 a vault entry may set
  `git = "commit" | "sync"` (and `git_init = true`; `--git` with `--vault`): a
  snapshot (`snapshot.rs`, `GET|POST …/snapshot`) shells out to the host `git` if on
  `PATH`, never `git init`s by itself, and fails closed on a probe error. Snapshots are
  per author (ADR-035, `snapshot/`): every emit carries an `Actor` (author + via; a new write
  route must pass it), `commit.rs` commits one group per author after their 5 min pause (30 s
  after 1 h of writes) with literal pathspecs, a generated message (`message.rs`) and
  `Fluffmind-Vault:` / `Fluffmind-Via:` / `Co-authored-by:` trailers; paths nobody recorded are
  authored by the instance, which is also every commit's committer; an author is their
  `git_identity` profile row, else (solo) the repo's `user.name` / `user.email`, else a stored
  pseudonym, never the account email (`identity.rs`; a user sets the profile row at `GET|PUT
  /api/account/git-identity`, `Need::Signed`, no device credential, never relayed; Settings →
  Account). Timers and the periodic check commit idle
  authors only; Snapshot now, Check now, Apply and Claim commit all; shutdown commits all with no
  network. A vault opened with uncommitted or unpushed work runs at once (not on a vault edit);
  snapshot commits are never signed. A `sync` / GitHub vault pushes at once when the remote did not move; else it brings
  remote commits in only once nothing is pending, by an in-memory replay (`replay.rs`, Git ≥
  2.40, never `git rebase`, never a conflict marker) with a journaled checkout
  (`<git dir>/fluffmind-replay`, recovered before any commit). Every run emits SSE `snapshot`. `POST /api/sync/snapshot` runs at most once per 10 s per vault (`Snapshotter::manual_slot`, `Manual::Snapshot`, `Config::manual_gap`; else `429 { retryAfter }`); the sidebar's status row is then a Sync now button (`VaultSidebar.vue`, card git-attribution-3) while it shows Git's own state and the user can write, and refetches `sync-status` on vault events (≤ 1 per 2 s). Since R4a it is
  the front door: the Nuxt SPA (`ssr: false`, `nuxi generate` output
  embedded by `rust-embed` from `apps/web/.output/public`; debug builds read the folder)
  and the UI's `/api/*` (`api.rs`, Node's shapes, on the vault the call names with `?vault=`
  (UI-3, the page's `/v/<vault>/…`; the member's role on it in team mode) else the first
  configured one, SSE `/api/events` instead of `/ws/vault`; `GET /api/vaults` gives each
  vault's `name`, and `roots`, its content roots, when it has some (PRD-047 Q4: where the app's
  Move to… goes, the first being its "Vault root"; a remote's are kept from its probe), and
  `templates`, its templates folder (PRD-049 § 6: the entry's `templates`, else `templates`, or
  `<first root>/templates` with content roots, `VaultEntry::templates_folder`; refused at start
  and on every edit when absolute, a leading `/` included, holding `..` or a dot segment, or
  outside the content roots, `config::normalize_templates`; a remote's kept from its probe,
  absent from an older one = `templates`). Admins set it with the rest of the entry, the vault's
  owners alone with `PUT /api/vaults/{vault}/templates` `{ templates }` (empty = the default;
  answers the resolved folder; never relayed to a remote vault, 403 to a device credential.
  PRD-049 D12 (`templates.rs`): `GET /api/vaults/{vault}/templates/files` → `{ templates: [{ path,
  size }] }`, every `.md` under that folder, indexed or not (≤ 1 000, no symlink, no dot segment),
  and `…/templates/files/{*path}` → `{ path, text }` as written (≤ 1 MiB, opened `O_NOFOLLOW`);
  `read` role, and like the pins (`server.rs::path_vault`) open to a device credential and relayed
  to a remote vault); since UI-4 `GET /api/search?q=` is the palette's title, path and body search,
  `Index::find`; card `ui-redesign-inline-tags`: `GET /api/notes` gives each note `tags`, the
  `#tags` of its body in reading order, `parser.rs::extract_tags`, the editor chip rule outside code,
  headings, link text and wikilinks; the editor chips and the source view follow the same rule, on
  `apps/web/app/utils/fixtures/inline-tags.json`, run by `cargo test` and `vitest`; the SPA's
  `noteTags` puts them after the frontmatter `tags`; not
  in `/core/v1`, MCP, agent tools or search); any other `/api/*` is a 404 (403 for a non-admin in team mode; R8
  removed the `FLUFFMIND_LEGACY_URL` proxy). Auth mode `none`: no `FLUFFMIND_CORE_TOKEN` + non-loopback `--host` exits
  with the S0 message unless `FLUFFMIND_ALLOW_OPEN=1`; every write must be JSON (CSRF
  guard), so UI calls without a body send `body: {}`. Since R4b (`auth.rs`) a solo instance
  can be locked: `fluffmind set-pin` (6+ digits, loopback bind only) or `set-password` (8+
  characters; `FLUFFMIND_ADMIN_PASSWORD` sets it on a first start without a lock) write an
  argon2id hash to `[auth]` in `fluffmind.toml` and end every session. Sessions live in
  `<data dir>/fluffmind.db` (SQLite, `schema_version` migrations at start, token stored as
  SHA-256); cookie `fm_session` is `HttpOnly; SameSite=Strict`, plus `Secure` off loopback
  (so serve a LAN/VPS bind over HTTPS). Cookies ignore the port (ADR-037 §§ 13–18, card android-12):
  the shell and every document it frames send COEP `credentialless` (`spa::EMBEDDER_POLICY`; a new
  framed route needs it), a WebKit user agent also gets https-only `img-src` / `media-src`, and no
  image is bound to another loopback port (`editor-blocks` `loopback.ts`). `crossorigin` gets past
  that policy: HTML drawn from note content must drop it (`MermaidBlock.vue` `dompurifyConfig`).
  Every route except `/health`, `/login` and the PWA files needs a
  session or the bearer token; a page request gets the binary's own lock page (401), never
  the SPA (`lock.html`, the prototype's lock card since UI-8: 6 PIN digit fields, Show/Hide,
  "N attempts left" from a 401's `attemptsLeft`, a live countdown from `retryAfter` / a 429's
  `Retry-After`; also the sign-in, invitation, set-password and forward-auth refusal pages).
  5 failed logins lock out for 30 s, doubling to 1 h (PIN: one shared counter;
  password: per client address, IPv6 by /64); 20 failures a minute from all clients pause
  every login. Each login re-reads the hash (a new secret of the same kind applies at once).
  The data dir is 0700, `fluffmind.toml` and `fluffmind.db*` 0600 (tightened on start).
  A `pin` lock with a non-loopback `--host` refuses to start.
  `tests/solo_lock.rs` holds the route-table test: list every new route there. Since R5a
  (`team.rs`) `[auth] mode = "users"` is team mode: users, teams, per-vault grants
  (`read`/`write`/`owner`, highest wins; admins own every vault) and single-use invitation
  links (`/invite/<token>`, no email) in `fluffmind.db`. A first start with
  `FLUFFMIND_ADMIN_EMAIL` + `FLUFFMIND_ADMIN_PASSWORD` switches to it and creates the first
  admin; it may start with no vault. The gate gives every route a class (`server.rs::need`:
  vault read/write/owner, admin, any account) and answers 403 below it; a new route needs a
  class there and a row in `tests/team_mode.rs`. Admins edit `[[vaults]]` from
  `/api/admin/vaults` (`toml_edit`, comments kept, vaults open and close without a restart;
  entry fields stay admin-only; since UI-8 the solo owner too, for the onboarding: any mode
  but an open instance with `FLUFFMIND_ALLOW_OPEN=1`, which gets 403). Vault roots pass `config::check_roots` at start and on
  every edit: not `/`, the home folder or its parents, the data dir (or inside / above it), a
  system folder, or a parent/child of another vault. Event streams send a member only the vaults they can read
  and end with their session. Team logins are limited per account and per client; the
  global ceiling is 300 failures a minute (the solo 20 stays). Since R5b (`forward.rs`) a
  `[forward_auth]` table (`header`, `trusted_proxies` as exact IPs/CIDRs, never `/0`,
  `auto_create`) lets an SSO proxy sign people in, with a lock or `users` only (an open instance
  refuses it). The gate strips the header from every request and believes it only from a
  trusted TCP peer: team mode matches it to an account email (unknown → 403 unless
  `auto_create`, disabled → 403), a solo lock opens as the owner. A trusted proxy also names
  the client for the login limiter (`X-Forwarded-For` read from the right, never from an
  untrusted peer). Since R5c (`prefs.rs`) each user keeps per-vault preferences (pinned
  notes only) in table `pref` of `fluffmind.db` (a `NULL` user is the solo owner; an open
  instance opens `fluffmind.db` too): `GET|PUT /api/vaults/{vault}/prefs/pins`
  (`{ "pins": [...] }`), the read role is enough. A rename or delete through the API calls
  `AppState::pins_moved`; reads and writes drop ids that name no note. Since R6 (`agent.rs`,
  `mcp.rs`) agents use the binary: MCP at `/api/mcp` (`rmcp`, stateless) and over stdio
  (`fluffmind mcp --vault <path|id>`, write scope, no token; it opens that one vault and exits
  non-zero, "Fluffmind is running on this vault: use `<url>/api/mcp`", when another process
  holds its folder lock, card agents-1 below), and the agent REST API (`/api/agent/*`), the 7
  Node tools with the same names and schemas. Agent API 2
  (card agents-2-api-gaps, PRD-052 § 1; `/health` `agentApi` ≥ 2): `read_note` answers
  `contentHash`; `write_note` takes `expectedContentHash` (`Vault::write_note`: mismatch `409
  conflict` + `contentHash`, `VaultError::Stale`; missing note `409 gone`); `create_note`
  (`POST /api/agent/notes`, create-only `409 exists`, `template` under the templates folder
  rendered by `templates.rs::render`, the SPA's `expandTemplate` on one case table,
  `apps/web/app/utils/fixtures/template-render.json`, run by `cargo test` and `vitest`);
  `patch_frontmatter` (`PATCH …/notes/{*id}/frontmatter`, `Vault::patch_frontmatter`:
  `patch_note_file` only, never `save_note`'s fallback, else `400 frontmatter-style`);
  `query_notes` (`GET /api/agent/notes?folder=&where=&keys=&limit=`, ≤ 1 000);
  `move_note` (`POST …/notes/{*id}/move`, `server.rs::move_item`); `create_task` reads and saves
  under one lock (`Vault::append_task`). Both take
  an agent token only (`fm_agent_…`, never a session: `server::Need::Agent`), stored as
  SHA-256 in table `agent_token`, per vault, `read`/`write`; a vault owner turns agent access on
  and manages tokens at `/api/vaults/{vault}/agent[/tokens[/{id}]]` (Settings → Agents since UI-9) or
  with `fluffmind token create|list|revoke` on the machine. Team mode caps a token at its
  issuer's role on each request. App-wide Settings → Agents (card agents-4, PRD-052 § 5) lists
  `GET /api/agent/vaults` (`Need::Signed`, the one `/api/agent/*` route a session opens and a
  token never does: `{ desktop, vaults: [{ id, name, agentEnabled, role }] }`, the local vaults
  the caller owns) with a switch each, off by default. On a desktop (`AppState::cli_link`: solo,
  loopback, not open, no `[forward_auth]`, and `serve` outside a container without
  `FLUFFMIND_NO_OPEN`, which the parity instances set) the `PATCH …/agent` switch also issues
  `cli@<hostname>` (write) into the user's `credentials.toml` for the bound origin
  (`agent::CliLink`; a failed write leaves the vault off), and off revokes every `cli@<hostname>`
  token of the vault and removes the entry when it holds one (a token given to `agent login` by
  hand is never revoked); tests give `Config::cli_link` a
  temporary file (`tests/agent_settings.rs`); `fluffmind agent login --desktop --vault <id>` does
  the same from a terminal. The agent service (card agents-5, ADR-034 § 9, `service.rs`): on the
  same desktops (and not for `serve --vault`), `GET|PUT /api/system/agent-service` `{ on }` →
  `{ on, managedBy: "fluffmind"|"homebrew"|null, state: running|stopped|broken, binary,
  homebrew }` (`AppState::agent_service`, else an unknown route; `remote::local_only`); on
  writes `serve --agent-service --data-dir --host --port` of this binary as a LaunchAgent plist,
  a task XML (`schtasks`, UTF-16) or a systemd user unit (`service::render`, fixtures in
  `tests/fixtures/agent-service/`), then `service::supervise` (the process loop of `serve`)
  stops this server, closes its vaults (`server::Handle`), waits for their folder locks
  (`writer::holds_any`) and only then runs the OS start; the window then attaches and serves
  again once no fluffmind answers and ours is not registered (or silent past `GRACE`). Off
  unregisters (from the service: after it stopped serving, then it exits 0); a window that
  cannot bind or build while a service is registered waits and retries, never exits. A Homebrew
  plist / unit (`sh.brew.fluffmind` or `homebrew.mxcl.fluffmind` / `homebrew.fluffmind`, the
  user's folder or the system's, `service::homebrew_files`) is shown, never written (409
  `homebrew`); another process answering `/health` on the address (header
  `x-fluffmind-process`, `service::process_id`) is a 409 `running`. Windows asks `schtasks
  /Query` for the state, quotes `<Command>`, and the service frees its console; a Homebrew
  binary is registered by its `opt/` path (`stable_binary`); the macOS log is emptied at a
  service start once over 1 MiB. Credentials of this origin get
  `service = true|false`. OS commands go through `service::Runner`: tests use a fake, never a
  real `launchctl` / `schtasks` / `systemctl` (`tests/agent_service.rs`, whose handover test
  runs the real binary as the service). The command on `PATH` (card agents-8, PRD-052 § 6,
  `cli_path.rs`): on the same desktops (`AppState::cli_path`, else an unknown route), `GET|POST|DELETE
  /api/system/cli-path` (`Sec-Fetch-Site: same-origin` only, else 404; `remote::local_only`) →
  `{ installed, removable, taken, path, onPath, lines }`; POST links `~/.local/bin/fluffmind` (0755
  folder) to this binary, replacing only a dangling link to a file named `fluffmind` (a live one,
  Homebrew's included, or anything else: 409 `exists`; a binary under App Translocation,
  `/Volumes` or the temp dir: 409 `temporary`), or on Windows appends the exe's folder to
  `HKCU\Environment\Path` once (`cli_path::with_folder`, `%VAR%`s expanded to compare, 409
  `path-too-long` past 32 767) and broadcasts `WM_SETTINGCHANGE`; DELETE removes only that link
  (else 409 `not-ours`) or the folder's entries (`tests/cli_path.rs`; the registry calls have
  non-Windows stubs so they type-check here, and CI job `windows` checks the release build). Every tool goes through the vault guards; answers over 1 MiB
  are refused (MCP tool error, REST 422). The agent CLI is the binary (card agents-3, ADR-034
  § 2, `cli.rs`; `packages/cli` and `scripts/install-cli.sh` are gone): `fluffmind note
  read|write|create|patch|query|search|move` and `fluffmind agent login|status|logout` call
  `/api/agent/*` on `--server <origin> --vault <id>` with the token `agent login` stored (read from a
  prompt or stdin, never argv; checked on `…/workspace`) in `<config dir>/fluffmind/credentials.toml`
  (`dirs`; 0600 in 0700, `[[credential]]` origin + vault + token, sent only to that origin), or on
  `FLUFFMIND_URL` + `FLUFFMIND_TOKEN` (both or neither; never to a `--server`). It never opens the
  data dir. Resolution (card agents-6, D1, `cli::resolve`): `--vault` defaults to the `vault` of the
  repo's `.fluffmind.toml` (the first one from the working dir up to the folder holding `.git`,
  only inside a repository and never above the home folder; a regular file ≤ 64 KiB, no symlink,
  errors never quote it;
  `vault`, `folder`, `server`; a `token` key or an `fm_agent_` / `fm_device_` string anywhere → exit
  2; `<folder>/x.md` repo paths are ids `<folder>/x`); then `--server` (+ the stored token), else
  the env pair, else a token stored for the vault: the mapping's `server` only when it names one
  (no token for it → exit 2, never another origin's), else a server's (no `service` mark), else the
  local agent service's (`service` set by Settings → Agents). Permission states exit 2 at once with
  `reason` `no-credential`, `service-off` (a `service = false` entry that does not answer) or
  `agent-off` (the gate's 403 for a vault with agent access off, `agent::AGENT_OFF`); an unanswered
  `service = true` entry or server is exit 3. One `remote::Client` (ADR-025 § 6 origins, no redirect followed) checks `/health`
  `agentApi` ≥ `agent::AGENT_API` first (else exit 2 `upgrade-server`). `note write` needs
  `--expect <hash>` or `--create`, `note patch` `--expect`; ids with `..`, a leading `/`, a
  backslash, an empty or dot segment exit 2 before any request. JSON on stdout (`--pretty`),
  `{ error, reason? }` (the server's, a 409 with `contentHash`) on stderr; exit 0 ok, 1 business
  (other 4xx), 2 config or auth (401/403; a clap usage error is `reason: "usage"`, parsed with
  `try_parse_from` in `main.rs`, help and version unchanged), 3 network, retryable (offline,
  timeout, too large, a 3xx, a 429, 5xx), 4 queued. Outbox (card agents-7, ADR-034 § 7,
  `cli/outbox.rs`): a change (`write`, `create`, `patch`, `move`) that meets an outage (no answer
  but from a `service = false` entry, or a 502–504: `Server::request`'s outer `Err`) is retried
  after 1, 2, 4 s (5 s an attempt, 15 s in all; the note is read before a resend: landed =
  done), then kept as `<state dir>/fluffmind/outbox/<entry>.json` (0600, no token; ≤ 500
  entries, 256 MiB, 16 MiB each, else exit 2 `outbox-full`) and exits 4 `{ queued, path,
  fallbacks }`; every `note` command sends waiting entries first (oldest first, under the
  exclusive `outbox/.lock`, skipped when held; an origin still down skipped, another origin
  failed < 60 s ago too; 10 s an entry); one waiting change per note (vault + id NFC,
  case-folded: exit 4 `pending`, `kept: false`, the change not saved). `apply`, `drop` and
  `retry` wait for the lock.
  `fluffmind outbox list|retry [id]|drop <id>|apply <id> --git|--local [--yes]`: `--git` commits on
  a local branch `fluffmind-outbox/<entry>` with plumbing on a temporary index (never the user's
  branch, index or tree; never pushed), `--local` opens the data dir's vault with `Vault::open`
  under A1's lock (held → refused) and its guards; only changes carrying their text have them.
  Replay: text there → done, else the op with its base, a 409 → `<id>.conflict-agent-<stamp>`
  through the API; then the branch goes with `update-ref -d <branch> <commit>` (moved → kept,
  noticed). Tests: `tests/cli.rs` (the binary against an in-process server and logging fakes).
  Since R7 (`migrate.rs`) `fluffmind migrate-from-v1` moves a v1 install in once: it reads a
  plain `pg_dump` (COPY format, no Postgres client in the binary) and `VAULT_PATH` /
  `WORKSPACES_ROOT`, writes vault entries (id = org slug, absolute paths, remote without
  credentials), accounts with no password, one team per org and per-user grants, and flattens
  `writers/` drafts (never deletes; a differing canonical keeps the draft as
  `name.conflict-<kind>-<id>.md`). `plan` (`--dry-run`) and `apply` share one plan, so the
  report is what apply does and a second apply changes nothing; each new active account gets
  a single-use set-password link (`/password/{token}`, table `password_link`; a lost one:
  `fluffmind password-link --user <email>`). Draft moves never land on an existing path (a
  dangling link included), through a symlinked folder, or under `.git`; only the six v1
  `public.*` tables of the dump are read.
  Since UI-9 (Settings) the solo owner sets or changes the lock with `PUT /api/lock`
  (`{ mode, secret, current? }`: the current secret through the `/login` limiter, a PIN on
  loopback only, applies at once, ends the other sessions; removing a lock stays CLI-only;
  `[auth] pin_length` sizes the lock page's digit fields), and `GET /api/session` adds
  `loopback`, `lockEditable`, `pinLength`. Team mode adds a member's own `GET /api/sessions`,
  `DELETE /api/sessions/{id}` (a random `public_id`, never the stored key),
  `POST /api/sessions/revoke-all` and `POST /api/account/password` (`{ current, password }`,
  limited like `/login`), and for admins `GET|DELETE /api/admin/invitations[/{id}]` (pending
  only, no link: tokens stay hashed), `POST /api/admin/users/{id}/password-link` and
  `…/sign-out`. The lock, sign-in, invitation and set-password pages send
  `Referrer-Policy: no-referrer`.
  Since RS1 (ADR-025 § 3, the remote side of remote servers) `POST /login` with a `device` name
  (≤ 100 characters; same limiters) answers `{ token: "fm_device_…", api, version }` and no
  cookie: a `session` row of kind `device` (`label`; 90 days idle, renewed on use, 1 year at
  most). The gate takes it only as `Authorization: Bearer fm_device_…` and only on
  `server.rs::device_route` (`Need::Ui`, pins, `/api/vaults`, `/api/session`, `/logout`, and since
  A10 `/api/agent/*` of a vault with agent access on; 403 elsewhere, pages, MCP and token routes
  included, in both modes; next to `REMOTE_API`, 2 since A10); a cookie
  never opens a device row. Event streams remember their session (solo too) and end at the next
  revoke tick (`state.revoked`, or `session_recheck` for a `set-pin` from another process).
  `/health` adds `api` and `signIn`; team `GET /api/sessions` adds `kind` and `label`; the solo
  owner lists and ends devices with `GET|DELETE /api/devices[/{id}]` (Settings → Security). A
  new route needs a device row in `tests/solo_lock.rs` / `tests/team_mode.rs` too.
  Since RS2 (`remote.rs`, ADR-025 § 4–6, the local side) a solo instance bound to loopback,
  without `FLUFFMIND_ALLOW_OPEN=1` or `[forward_auth]` (`AppState::remotes_on`; elsewhere an
  unknown route), keeps remote servers at `GET|POST /api/remotes`, `PATCH|DELETE
  /api/remotes/{id}` and `POST /api/remotes/{id}/sign-in`, answered to a loopback `Host` without
  `Sec-Fetch-Site: cross-site`, `Forwarded` or `X-Forwarded-For` only, whatever the lock. A
  credential the remote answered but not kept (another `api`, a row raced) is logged out there. Add probes `<origin>/health` (FluffMind, same `api`, a
  lock) then signs in with `device = "FluffMind app on <hostname>"`; table `remote` of
  `fluffmind.db` holds the credential **in plain** (never answered, never logged; the secret is
  zeroized) and the last vault list (metadata). One `reqwest` client per origin: OS trust store
  (rustls ring provider, `rustls-platform-verifier`), no redirect, no proxy, `remote::LIMITS`.
  Origins: `https`, or `http` to a literal loopback IP; never `localhost`, a path or user info.
  `GET /api/remotes` probes each (`/health` + `/api/vaults`, 5 s): `online`, `offline`,
  `signed-out` (a 401 drops the credential), `incompatible`. Remote sign-in refusals (401
  `attemptsLeft`, 429 `retryAfter`) pass through, never retried. Tests: `tests/remotes.rs`.
  Since RS3 (`remote::proxy`, a layer after the gate, only where `remotes_on`) a UI call on vault
  `<server>~<vault>` (`?vault=`, or the `/api/vaults/{v}/prefs/pins` segment) never reaches the
  local handlers: `server.rs::proxied_route` (next to `REMOTE_API`: `Need::Ui` routes plus
  the `path_vault` ones, pins and templates) else 404; both halves pass `is_valid_id`, unknown server 404; the
  `local_only` rules (403) and a device credential of this instance 403; methods other than
  GET, HEAD, POST, PUT, PATCH, DELETE 405. It goes to `<origin><path>?…&vault=<vault>` (query
  keys that decode to `[A-Za-z_]+` only, any `vault` dropped) with the device bearer, the
  caller's `Content-Type`, `Accept` and `If-None-Match` and a fixed `User-Agent` only (a path
  the URL parser would change, `..` / `%2e`, is a 400); back come status, `Content-Type`,
  `Retry-After`, `Content-Disposition`, `ETag` (`remote::KEPT`), body, plus `nosniff` and a
  sandbox CSP, or for an attachment file (ADR-026 § 8) the local ones
  (`attachments::safe_headers`: CSP `sandbox` but for a PDF, CORP `same-origin`, `private,
  no-cache`); a file's 200 must `sniff` as its name's type (`Content-Type` set to it), else
  `502 bad-attachment`. Attachment writes (card `remote-servers-attachment-writes`, ADR-026 § 8)
  are relayed only to a remote whose last probe said `attachmentWrites: true` (its `/health`; table
  `remote` column `attachment_writes`; `/api/vaults` `server.attachmentWrites`), else 405 and the
  SPA hides them (`tree-menu.ts` `vaultRights().files`): `PATCH` / `DELETE` of a file as a JSON
  call, and `POST /api/attachments` (`name`, `folder`) **streamed** (`Client::upload`: octet-stream
  only, else 415; a `Content-Length` or a count over 25 MiB is a 413; the upstream body ends
  cleanly only once the app's whole body went in (`remote::upload_body`), else with an error (a
  cut, a timeout, the app gone), so the remote keeps nothing; no total deadline: `Limits::upload_idle` 30 s
  without a byte moving, a 408 when the app stalls, `502 timeout` when the remote does); the
  remote's statuses pass through.
  One deadline covers the wait for one of the 8 call slots
  and the call. Remote 401 → `502 { reason: "signed-out", server: { id, name } }` and the
  credential dropped; no connection or 502–504 → `502 offline` (stored); too slow, over 32 MiB
  or a 3xx but 304 → `502` `timeout` / `too-large` / `redirect`, status left alone (`remote::judge`);
  other statuses pass through. `GET /api/vaults` appends each remote's stored vaults (`{ id:
  "<server>~<vault>", name, role, server: { id, name, origin }, status }`), probing those checked ≥ 30 s ago (one
  probe at a time per remote: `checked_at` is claimed first) and waiting 2 s at most (not to
  a device credential). Since RS4 (`remote::stream`) `GET /api/events` on such a vault (GET
  only) opens one upstream `/api/events?vault=<vault>` per local subscriber, outside the 8
  call slots, ≤ 16 per remote (`503` past that), relayed by `remote::pump` with each event's
  `workspaceId` set to the local id (`remote::Blocks` cuts events in linear time); it closes on
  the upstream's end (a device revoked there), 90 s without a byte (keep-alives count), an
  event over 64 KiB, an app that stops reading for 90 s, the remote's removal
  (`Clients::forget`), or the local session's end. A stream the remote ends within 10 s makes
  the next one to it wait (`remote::Backoff`: 503 + `Retry-After`, 2 s doubling to 30 s). A
  non-stream answer maps as a plain call's (401 `signed-out`, …). The SPA's
  `useVaultInvalidate` (`vaultEvents`) reopens a closed `EventSource` with backoff (1 s → 30 s,
  back to 1 s on open) and asks for an `index` refresh once a stream opens again after an
  error, at most one per 10 s (a later one is deferred, never dropped). Tests:
  `tests/remote_proxy.rs`.
  Since RS5 (SPA) `GET /api/session` adds `remotes: true` where `remotes_on` holds: the SPA then
  shows Settings → Servers (`pages/settings/servers.vue`); the switcher and the palette group
  vaults as "This computer" then one group per server (`utils/remotes.ts`). A remote sign-in's
  `401` (wrong secret) is the remote's answer shown in the form, never the local lock; a relayed
  call's `502 { reason, server }` is the remote vault page (`ShellRemoteUnavailable`), never
  "note missing".
  Since RS6 (SPA) a note or board save the binary could not relay keeps the editor's text
  (`useNoteAutosave` / `useBoardAutosave` `remote`; banner `ShellRemoteUnsaved`, top bar "Offline —
  not saved"; `beforeunload` asks, no local copy). `useRemoteRetry` asks `GET /api/remotes` on
  window focus, every 30 s while `offline` and when the vault's stream reopens
  (`useVaultInvalidate` `reopened`), and saves again with the same `expectedContentHash` once the
  server is `online` (a change made there meanwhile is the usual 409); `signed-out` is never polled
  (Sign in again opens Settings → Servers in another tab). Create, rename, move and delete show
  `refusedMessage` (nothing changed). An undo back to the saved text clears the refusal; the
  split asks before it replaces or closes a right pane holding an unsaved edit
  (`leaveRightPane`). A timed-out save reads as offline, so its retry may 409 against its own
  text (kept, documented). User guide: `apps/docs/guide/remote-servers.md`. The e2e
  group "edits and live updates (RS6)" of `e2e/parity/remote.spec.ts` restarts the remote with
  `instances.mjs` `restart()`.
  Agents on a remote vault (card agents-10, ADR-034 § 6, ADR-025 § 3, 8, 9 amended): remote side,
  `agent::authenticate_device` takes `Bearer fm_device_…` on `/api/agent/*` with `?vault=` only
  while that vault's `agent_vault` is on (`403 agent-off`), as its account (solo owner: write;
  team: its role, capped at write; a gone device 401), never `/api/mcp` or token routes; agent
  writes (token or device) emit `VaultEvent.agent` (`/api/events` `agent: true`,
  `AppState::emit_agent`, `move_item`'s `agent`), device writes log a line. Local side (where
  `remotes_on`): an agent token may name `<server>~<vault>` in that server's stored list
  (`remote::listed`; `agent::known_vault` for the switch and token routes, `check_vault` for
  `token create` / `agent login --desktop`; `GET /api/agent/vaults` lists the stored remote
  vaults with `server`, the SPA's remote rows hide the MCP endpoint; `remote::remove` deletes the
  server's `<id>~*` `agent_vault` rows and revokes their tokens in its transaction, then
  `CliLink::disconnect`s them, so a server re-added under the same id revives nothing; a read
  token's scope is enforced on the desktop only). `remote::proxy` relays
  `/api/agent/*` for such a token (`AgentAuth`'s vault, never `?vault=`; a read token's write
  403 locally; MCP 404; `proxied_route`), the relayed `workspace` answers the local id
  (`local_workspace`). The CLI takes `<server>~<vault>` ids (`config::is_vault_ref`); a relay's
  502 is already an outage for the outbox. Tests: `tests/remote_proxy.rs` (the CLI against two
  instances), `tests/solo_lock.rs`, `tests/team_mode.rs`.
  GitHub vaults (`github.rs`, ADR-024): an entry with `remote` + `branch` (+ `update = "auto" |
  "notify"`, `update_interval` minutes; a `remote` alone is migrate-from-v1's note, ignored) is
  cloned by `POST /api/admin/vaults/{id}/clone` over SSH with a per-vault deploy key
  (`<data dir>/keys/<id>/id_ed25519`, one folder per vault, never answered; `GET|POST|DELETE …/key`, `POST …/branches`), GitHub's
  host keys pinned in the binary, `github.com` only. Every git call of such a vault adds
  https/ssh-only transports, no global config, no submodules (`snapshot::git_command`); its
  `Snapshotter` fetches every interval and replays (`auto`) or waits for `POST
  /api/vaults/{vault}/git/apply` (`notify`); a push refused for lack of write access falls back
  to commit. Tests run a fake GitHub `ssh` (`tests/github_vault.rs`; `FLUFFMIND_GIT_SSH` names
  the program for the binary).
  One writer (ADR-034 § 5, card agents-1, `writer.rs`): `serve` and `fluffmind mcp`
  (`Config::folder_locks`; tests leave it unset) lock each vault folder they open
  (`Vault::open`, first: nothing is written in the folder before) with `File::try_lock` on
  `<state dir>/fluffmind/locks/<sha256 of writer::stored_path(canonical root)>.lock` (the path as
  stored: `F_GETPATH` on macOS gives the on-disk case and Unicode form; state dir:
  `~/Library/Application Support` on macOS, `%LOCALAPPDATA%` on Windows, else `$XDG_STATE_HOME` or
  `~/.local/state`, only Linux reading `XDG_STATE_HOME`; 0700, files 0600, the holder's URL in
  `<key>.holder`); a second process on the folder (by id, path, symlink, case, another data dir)
  fails to open it (a `serve` then refuses to start), one in this process shares the lock; no
  lock file possible → a warning. Another OS user or a container on a shared volume is not
  excluded, nor a Linux casefold folder named in another case. A Git `sync` or GitHub vault
  may carry `.fluffmind/writer.toml` (`instance` = this data dir's random id, table `instance` of
  `fluffmind.db`; `label` = host name; `since`), written only by an owner's `POST
  /api/vaults/{vault}/git/claim` (`Snapshotter::claim`: commit + push, 409 when snapshots do not
  push; pending edits are committed first, then a `fluffmind: claim writer` commit holding the
  marker alone; a takeover replays on the writer's marker first, two first claims end
  `diverged`). Each fetch reads the marker from `origin/<branch>` (`ls-tree -l`: over
  `writer::MAX_MARKER_BYTES`, 4 KiB, it is never read; `label` and `since` cut to 100 characters,
  no control characters) into `snapshot.writer` (`{ instance, label, since, ours }`); one naming
  another instance (or unreadable) stops the push: status `foreign-writer`, commits stay local.
  No marker = every instance pushes. `GET /api/vaults/{vault}/git` of a Git `sync` vault without
  GitHub answers `{ remote: null, snapshot }`. The SPA's `ShellGithubBanner` shows it with Claim
  (a GitHub or Git `sync` vault), Settings → Vault the writer and "Claim writer…" (GitHub section,
  else under Git snapshots; `ShellClaimWriter`, helpers in `useGithubStatus`). Tests: `tests/single_writer.rs` (processes),
  `tests/github_vault.rs` (`a_claimed_writer_*`, `two_first_claims_*`).
  Version store (`history.rs`, ADR-036, card history-1): `<data dir>/history.db` (0600; tables
  `blob`, `vault`, `note`, `pending`, `version`, `trash`, `trash_file`) holds a version of each
  note an author wrote when their session ends. `session.rs` is the one per-author clock
  (ADR-035 § 4), held by the vault's `Snapshotter` for **every** vault: its end stores versions
  and, with Git, commits the group; shutdown ends every session. One thread owns the database,
  fed by a bounded channel (`try_send`: a save never waits; a full queue drops and logs). A
  note write method of `Vault` takes the `&Actor` and hands the bytes it replaced to the store
  (ADR-036 § 4: the last app writer's unversioned text is theirs, else `outside` /
  `sync <target>`); moves and deletes are sent too. A vault id on another folder starts a new
  history. Retention: `history_days` of the entry (`0` = all; absent = 30 with Git / GitHub,
  else all), `GET|PUT /api/vaults/{vault}/history/settings` (PUT owners; never relayed), pruned
  at start, on a vault edit and hourly, never a live note's latest version. Routes (card
  history-2, ADR-036 § 9; UI vault routes, `Need::Ui`, `?vault=`, device credentials and the
  remote relay follow): `GET /api/history?id=&before=&limit=` (newest first, ≤ 100 a page, `next`;
  a note never versioned is an empty list, an unknown one 404), `GET /api/history/{version}`
  (`text`; another vault's version 404), `POST /api/history/{version}/restore`
  `{ expectedContentHash }` (`history::restore`: `Vault::write_note` by the caller, so another
  author's unversioned text is kept first, then stored as the caller's version labelled `restored
  <version>`; 409 `conflict` + `contentHash` / `gone`; no Git call), `DELETE /api/history/{version}`
  and `DELETE /api/history?id=` (clear; owner role checked in the handler, `require_owner`, 403
  below it; blobs no longer named go in the same transaction). The functions (`history::list`,
  `read`, `restore`, `delete_version`, `clear`) run on the store's thread through `Op::Run`, in
  order with the writes before them; the agent tools reuse them. Tests: `tests/history.rs`,
  `tests/team_mode.rs`, `tests/remote_proxy.rs`, `history.rs` units.
  Recently deleted (`history/trash.rs`, ADR-036 § 6, 7, 9, card history-3): every delete (note,
  recursive folder, attachment, sync delete) stores its files' bytes as one entry before
  anything is removed (`Vault::to_trash`; a store failure refuses the delete, a store that did
  not open answers `503 no-trash`). Over `TRASH_CAP` (512 MiB summed, `Config::trash_cap`) →
  `413 too-large-for-trash`; a delete body `{ "permanent": true }` (writers) skips the trash. A
  new delete path must go through it. File kinds `note`, `attachment`, `marker`, `file`; origin
  `app` / `sync <target>`. UI vault routes (`Need::Ui`, relayed): `GET /api/trash?before=&limit=`,
  `GET /api/trash/{entry}`, `GET …/{entry}/files/{*path}` (`file` as a download), `POST
  …/{entry}/restore` `{}` → `{ path, renamed }` (the deleting path's guards; a taken path gets
  `name (restored).ext`, then `(restored 2)`; never overwrites; note versions follow; the entry
  goes), `DELETE …/{entry}`, `POST /api/trash/empty`. Retention prunes old entries with
  `history_days`. SSE `reason: "trash"`. `/health` `history: true`, kept per remote (table
  `remote`, column `history`) and given as `server.history`. Tests: `tests/history_trash/`
  (part of `--test history`), `tests/sync.rs`.
  Recently deleted in the SPA (card history-5, `pages/v/[vault]/trash.vue`, `utils/trash.ts`):
  sidebar footer entry and palette command "Open Recently deleted" (only where `hasHistory`: a
  remote vault whose `server.history` is not `true` has none, and its delete confirm says "cannot
  be undone"), the list live on `reason: "trash"`, Restore with no dialog (a toast with the path,
  "Restored as …" when `renamed`), Delete permanently and Empty for writers; the tree's delete
  confirm says where the item goes and a `413 too-large-for-trash` offers a second confirm that
  resends `{ "permanent": true }` (`NoteDialogs`). Browser check: `e2e/parity/trash.spec.ts` (app
  only, team instance). User guide `apps/docs/guide/history.md`.
  Agent tools (card history-6, ADR-036 § 10, agent API 3): `list_versions` / `restore_version`
  (MCP, `GET /api/agent/versions?id=&before=&limit=`, `POST
  /api/agent/versions/{version}/restore` `{ id, expectedContentHash }`, CLI `note history` /
  `note restore`); `history::restore` with `of` refuses a version of another note (404; `409
  gone` when `id` is no longer there). A restore queued in the outbox carries a version id and a
  base hash, no text: no fallback (`needs-server`), and a 409 on replay drops it.
  Attachments (`attachments.rs`, ADR-026, card A1a): the index also records png, jpg/jpeg, gif,
  webp, avif, svg and pdf files with their size (same walk, content roots and no-symlink rule as
  notes, plus no segment starting with `.`); `GET /api/attachments` lists them (`{ attachments:
  [{ path, size }], truncated }`, ≤ 20 000) and `GET|HEAD /api/attachments/{*path}` serves one,
  both `Need::Ui(Read)`. A served file must be in the index, its folder must resolve to itself,
  and it is opened once (`O_NOFOLLOW`, regular file) and sniffed and streamed from that handle:
  the first bytes must match the extension (else 415), `Content-Type` is the sniffed type, with
  `nosniff`, `Content-Disposition: inline`, CORP `same-origin`, `Cache-Control: private,
  no-cache`, an `ETag` (304) and a CSP (`… sandbox` for every type but PDF). A new route that
  answers vault files must go through `Vault::open_attachment` and `attachments::sniff`.
  Card A1b: `POST /api/attachments?name=` (`Need::Ui(Write)`) takes the raw file as
  `application/octet-stream`, the **only** non-JSON write the gate accepts (`server.rs::csrf_safe`,
  this route only; `Sec-Fetch-Site: cross-site` → 403). It opts out of `DefaultBodyLimit`, streams
  to a `fsio::temp_path` file in `attachments/` (inside the first content root when set; a
  symlinked folder → 409), capped at 25 MiB (`Content-Length` first, then counted: 413), 30 s idle
  → 408, sniffed (415); the temp file goes on any failure or dropped connection. Under the write lock
  the sanitized name (`attachments::sanitize_name`) or `name-1` … `name-999` is reserved with
  `create_new` (never overwrites; then 409) → `201 { path, name, size, type }`, event `attachment`.
  On a GitHub vault (`Snapshotter::tree_room`) `HEAD` plus the uploads since the last commit plus the
  new file must stay within `MAX_TREE_BYTES` / `MAX_TREE_FILES`, else `507 { reason: "tree-limit" }`
  (`Config::tree_caps` lowers them in tests). `DELETE /api/attachments/{*path}` (JSON `{}`, `write`)
  removes an indexed regular file, never a symlink. Card MR1 (ADR-029 § 1, 3): `&folder=<vault-relative
  folder>` puts an upload in `<folder>/attachments/` (only `attachments/` is created; a missing folder
  → 404, a dot segment → `400 hidden`, outside the content roots → the note-write 400, the folder or
  its `attachments/` symlinked → `409 symlink`; empty or absent = the target above, `Vault::attachment_folder`).
  `PATCH /api/attachments/{*path}` `{ newPath }` (JSON, `write`) moves or renames one indexed
  attachment (else 404) through ADR-028's job (`relink::Kind::File`; the journal's `file` flag): the
  new file name sanitized as an upload's, the same extension any case (else `400 extension`), a missing
  target folder created, refusals `hidden`, `symlink`, `exists`, `too-slow`, `move-failed` → `{ path,
  links }`; events `moved` (`folder: false`), `attachment` (new path), `changed` per rewritten note
  (`AppState::emit_file_moved`). Not relayed to a remote vault (405). Tests: `tests/move_links.rs`
  (`an_attachment_move_*`). The SPA's `/api/events` names an upload or a
  delete `reason: "attachment"` with its `path`; the SPA fetches its file list again on it (not the
  note tree) and on any event but `note-write` (`useVaultTree`). The SPA's upload entry points (paste,
  drop, "Attach file", slash `/image` and `/media`) and MR4's embed / link switch and `/embed` are
  in `apps/web/AGENTS.md` § Note page; the SPA
  shell sends `Referrer-Policy: same-origin` and images `referrerpolicy="no-referrer"`. Snapshots' `status` and `add` exclude
  `**/.fluffmind-*.tmp` (`snapshot::EXCLUDE_TEMP`). Files are stored byte for byte (photo metadata
  kept); no quota. Tests: `tests/attachment_upload.rs`; in a browser against the binary
  (upload, reload, a `read` member, size and type refusals, the SVG and fake-PNG smokes, A3–A4):
  `e2e/parity/attachments.spec.ts`. User guide: `apps/docs/guide/attachments.md`.
  HTML pages (`pages.rs`, ADR-033, card html-pages-view): the index also records `.html` / `.htm`
  files (any case) with their size as `pages`, under the attachment walk's rules; they are neither
  notes nor attachments. `GET /api/pages` → `{ pages: [{ path, size }], truncated }` and `GET|HEAD
  /api/pages/{*path}`, both `Need::Ui(Read)` (device credential too, relayed to a remote vault,
  writes 405 there; CORP is `cross-origin` for a frame of the app or of a page,
  `pages::framed_by_app`, card android-12: Firefox). A page runs its own script, so it is only answered with `pages::HEADERS`
  (ADR-033's CSP `sandbox allow-scripts allow-forms allow-downloads; …`, never
  `allow-same-origin`); `remote::proxy` sets the same ones itself, never the remote's. Over 25 MiB
  → 413 before any byte. Opened by `Vault::open_page` (indexed, `O_NOFOLLOW`). The attachment
  route does not serve them. Card html-pages-edit (ADR-030 amended, ADR-033 H7b): `GET` answers an
  `ETag` (sha-256 hex of the stored bytes), and `PUT /api/pages/{*path}` `{ text, expectedContentHash }`
  → `{ contentHash }` (`Need::Ui(Write)`, a device credential with the write role too, relayed to a
  remote vault with `pages::BODY_LIMIT` as its body bound: two times the cap for JSON escapes, plus
  1 MiB) saves through `Vault::write_page` under the vault's write lock: a content root and a
  non-symlink, non-dot indexed page only (else the note write's 400 / 404), a mismatch `409
  conflict` + `contentHash`, a missing page `409 gone` (never created), over 25 MiB `413 too-large`
  with nothing written, the BOM kept and never added, an atomic write, event `page` (`reason:
  "page"` + `path`; the SPA does not refetch notes for it), and on a GitHub vault `507 tree-limit`
  when the page grows past `Snapshotter::tree_room`. A recursive folder delete takes them with the folder, as notes and
  attachments (maintainer, 2026-12-17), and its confirm counts them among the files. Tests:
  `tests/pages.rs`, `tests/move_guards.rs`, `e2e/parity/html-pages.spec.ts`.
  Public links (`page_links.rs`, ADR-033 § Public link, card html-pages-share): the only public
  vault content. `need()` is `Public` for `GET|HEAD /s/<token>` and `/s/v/<view id>` only; the gate
  answers every other `/s/…` with its own 404, so none reaches the SPA or the relay. `/s/<token>`
  is a script-less wrapper (`page_link.html`) that mints a single-use view id (5 min, hashed,
  table `page_view`); `/s/v/<id>` consumes it and serves the file with `pages::HEADERS`. HEAD
  never mints or consumes. Per client (as the login limiter keys it): 30 views and 10 failed
  lookups a minute, then 429; never the login counters. Table `page_link` (token hashed, expiry
  default 7 days, max 30, or `never`); revoking deletes the row. Owner routes `GET|POST
  /api/vaults/{vault}/pages/links`, `DELETE …/links/{id}`: no device credential, never relayed,
  404 on an open instance. Team mode: a link answers 404 while its creator is not an active owner.
  A folder move or delete in the app revokes the links under it (`AppState::pins_moved`);
  removing a vault deletes its links. Tests: `tests/page_links.rs`, route tables. User guide:
  `apps/docs/guide/public-links.md`.
  Moves (ADR-028 § 6–7, card M1a; `/api` and `/core/v1` alike, `vault.rs`): `rename_note` /
  `rename_folder` refuse with `{ error, reason }` (`VaultError::Refused` → `ApiError`'s third
  field): a dot segment in the source or target `400 hidden`; a symlinked source, or a source or
  target under a symlinked folder, `409 symlink`; a folder into itself or a descendant (on
  segments) `400 into-itself`; a taken target `409 exists` (no overwrite, no auto-rename); a
  folder holding more than `vault::MOVE_CAP` (5 000) entries `413 too-large`. A target is taken
  when the file system finds an entry under its name that is not the source (dev + inode), and
  the rename itself never replaces (`fsio::rename_noreplace`: `renamex_np(RENAME_EXCL)` on macOS,
  `renameat2(RENAME_NOREPLACE)` on Linux, a check then a rename elsewhere, logged once per vault
  when its file system refuses the flag), so a file another program creates meanwhile is a 409
  too. The answer (and the `moved` event, the pins) names the target as the index does (its
  folders' case on disk). Each vault probes at open whether its file system
  folds case (`Config::folds_case` overrides it in tests, so Linux CI runs those cases): then
  paths compare case-folded and in NFC (`Vault::fold`: collision against the folder's listing,
  into-itself, a canonical path that comes back in its on-disk case), and a target naming the
  source itself (a case or Unicode variant) is renamed in one step where the file system takes
  it (APFS), else through a temp name with a journal (`<root>/.fluffmind-rename-<pid>.tmp`) that
  `Vault::open` finishes after a crash (`recover_renames`: back to its target when free, else
  left and logged). `PUT /api/notes/{id}` with
  `expectedContentHash` on a missing note is `409 gone` (an editor open on a moved note never
  recreates it); without a hash it still creates. Markdown mode's frontmatter (PRD-049 D17,
  `/api` only, never `/core/v1` or parity): `GET /api/notes/{id}` adds `note.frontmatterText`, the
  closed frontmatter as written, fences included, up to the body (`parser::frontmatter_text`; no
  byte order mark; `""` without one); `POST|PUT /api/notes` take `frontmatterText` instead of
  `frontmatter` (both → 400) and write `<text><content>` byte for byte (every note write keeps the
  file's BOM and never adds one: `vault.rs::keep_bom`), refused `400
  bad-frontmatter` (nothing written) unless the file reads back with that text as its block and
  the index's rules parse it to a mapping (`vault.rs::typed_note_file`); every save answers the
  written `frontmatterText` next to `contentHash`. `DELETE /api/folders/{path}?recursive=1`
  refuses a folder holding anything the app does not show (a file neither note, attachment,
  HTML page nor folder marker, a symlink, a dot entry; or the folder itself a symlink): `409
  unknown-files`; file-manager leftovers (`vault::OS_JUNK`: `.DS_Store`, `Thumbs.db`,
  `desktop.ini`, and an AppleDouble `._<name>`, magic `00 05 16 07`, next to a `<name>` the app
  shows) go with the folder (owner decision pending). A move emits `moved` (`id`, `to`, `folder`; `AppState::emit_moved`) before
  the `deleted` + `created` (note) or `tree` (folder) kept for today's listeners; `/api/events`
  gives it as `reason: "moved"`, `path`, `to`, `folder`, and RS4 relays it. Tests:
  `tests/move_guards.rs`.
  Link rewrite (ADR-028 § 2–5, card M1b; `relink.rs` pure, `vault.rs::Job` the I/O): a note or
  folder move rewrites every link to what moved, vault-wide, and the relative links inside what
  moved. Read where the parser reads wikilinks (`[[t]]`, `|alias`, `#H`, `#^id`, `![[t]]`) plus
  Markdown links, images and reference definitions with a relative `.md` or attachment
  destination; never code, inline code, HTML, URLs. The oracle: a link that resolved before must
  resolve after to the same item **the same way**, per resolver (the index's `Resolver`, and ports
  of the SPA's `resolveWikilink` (any case, titles; its first of several counts as unresolved) and
  `resolveAttachment`); an exact path must stay exact (the index finding `[[old/n]]` by its
  basename is not enough), a `./` or `../` link stays relative to the note that holds it, a path
  suffix stays a suffix while it still names exactly one note, a bare name stays while unique,
  else full path (the collateral case: a bare name or a suffix made ambiguous). The tables in
  `apps/web/app/utils/fixtures/` (`wikilink-resolution`, `attachment-resolution`,
  `link-encoding`, `markdown-note-links`) are run by `cargo test` and `vitest`: change a resolver,
  change its table. The SPA click on a relative Markdown `.md` link (`resolveMarkdownNote`) uses
  that note-link reading (folder, else vault root; percent-decoded; `?`/`#` cut; `<angle>`
  unwrapped; `.md` dropped). A miss creates nothing.
  New text keeps the author's form (`.md`, `!`, `#…`, `|alias`, spacing, `<angle>`, `./`,
  `?query`, `#fragment`, titles; a rewritten Markdown path is note-relative and
  `encodeLinkPath`-encoded; inside `<…>` raw but `%`, `?`, `#`, `<`, `>` encoded); only the
  target bytes change, every rewritten link must find its item again after the move (both
  resolvers), and each rewritten file must parse back the same (§ 4). Frontmatter properties (card
  M1c): string values at any depth, never keys, holding wikilinks or being a relative note or
  attachment path (kept a path, never encoded), go through the same oracle and are patched in the
  block as written: `parser.rs::yaml_strings` finds each value's path, style and first byte (marks:
  line + column in characters), `scalar_pieces` its text per style, and only the link bytes change,
  in the value's own style (plain only while it reads back the same, `'` doubled, `"` and `\`
  escaped, literal `|` raw); the re-parse must give the old frontmatter with only those strings
  changed (an anchored value an alias repeats fails it). Fixtures:
  `crates/fluffmind-server/tests/fixtures/frontmatter-links/` (`cases.json`, `<note>.md`,
  `<note>.after.md`). A note is left as it was and listed in the answer's `links: { notes, links,
  skipped: [{ id, reason }] }` (ids after the move; also logged) when it is not UTF-8
  (`not-utf8`), its frontmatter is refused (`bad-frontmatter`), a frontmatter link sits in a value
  its style cannot patch (a folded `>` block, a value over several lines, a plain value the new
  text would need quoting: `frontmatter-style`), a wikilink's new path would hold `# | [ ] ^`
  (`wikilink-chars`), a rewritten link would not find its item (`lost-item`), a link is written in
  a way the rewrite does not read (`unread-link`), two edits overlap (`overlap`), it would not read
  back the same (`read-back`), it is over 16 MB (`too-large`), a symlink (`symlink`) or unreadable
  (`unreadable`), or it changed on disk before its swap (`changed`). The SPA names each reason
  (`apps/web/app/utils/tree-menu.ts` `SKIP_REASONS`, i18n `tree.skipped.*`): a new one needs its
  sentence there. A move runs as its own task
  (`server.rs::move_item`: rename, pins, events) and its job owns the vault lock
  (`lock_owned`), so a caller going away (a closed tab, the relay's 30 s) never cuts it. Under the
  lock: plan and stage (`vault::MOVE_BUDGET` 15 s from the request → `503 too-slow`, nothing
  moved), temps next to each file (inside a moved folder they travel with it), journal
  `.fluffmind-move.journal.tmp` (synced), rename, journal `moved` (a failure to write it undoes the
  move), swap each temp in unless its file changed, then the journal goes; a swap failure restores
  every file and the item (`500 move-failed`). `Vault::open` rolls a move forward when its journal
  says `moved` or the disk does (source gone, target there: `recover_move`), discards an earlier
  one, keeps an unreadable one as `.fluffmind-move.journal.broken.tmp`, then removes
  `.fluffmind-*.tmp` files older than 1 h (`sweep_temps`). Events: `moved`, then `changed` per
  rewritten note; the snapshot (same lock) commits the move and the rewrites together. `/health`
  says `relink: true`; a remote's last probe keeps it (table `remote`, column `relink`) and
  `/api/vaults` gives `server.relink`. Tests: `tests/move_links.rs` (the 5 000-note timing is
  `--ignored`), `relink.rs` unit tests.
  Modules (ADR-031 § 1, card modules-0, `modules.rs`): features compiled into the binary that
  are off until an admin (the solo owner) allows them on the instance (`[modules] enabled` of
  `fluffmind.toml`, `PUT /api/admin/modules/{id}` `{ enabled }`), then switched per vault by its
  owners (the entry's `modules`, `PUT /api/vaults/{vault}/modules/{id}`, `Need::Vault(_, Owner)`;
  a `network` module too: the instance enable is the gate). `GET /api/modules` (`Need::Signed`;
  every module for an admin, only the allowed ones for others; `vaults` = the vaults the caller
  reads). Unknown or instance-disabled ids stay in the file, inactive; turning the instance
  switch off keeps every vault switch. **Off means absent:** a module route calls
  `modules::require` first, 404 while `AppState::module_on(id, vault)` is false. No device
  credential, never relayed to a remote vault. The shipped registry (`modules::BUILTIN`) holds
  the sync modules `webdav` and `s3` only (Git, GitHub, agents and remote servers stay always on,
  PRD-050 Q8a); tests use `Config::test_module` (`tests/modules.rs`, `tests/team_mode.rs`).
  Sync engine (ADR-031 § 2–3, card sync-1, `sync/`): a vault entry's `[[vaults.sync]]` targets
  (`id`, `kind` = a sync module, `mode = "backup" | "sync"`, `interval` minutes, default 5, the
  module's schema fields, `encrypt`) run through one engine over a
  `SyncBackend` (`sync/mod.rs`; `sync::BACKENDS`: `sync/webdav.rs` (card sync-2: PROPFIND `Depth: infinity`
  else a `Depth: 1` walk, `If-None-Match: *` / `If-Match`, `MKCOL` on a missing parent (409, or
  Apache's 403 / 500, or sabre/dav's 404 to a `PUT`), `MOVE` with `Overwrite: F`; `tests/webdav.rs` runs an in-process fake and,
  with `FLUFFMIND_TEST_WEBDAV_URL`, CI's Apache container) and `sync/s3.rs`; the `folder` test backend,
  `sync/folder.rs`, only with `Config::test_module`). A vault has one two-way source (Git `sync`, its
  GitHub repository, or one `mode = "sync"` target; `config::check_two_way`, at start and on every
  edit), any number of backups. `sync/plan.rs` is the pure planner (PRD-050's table; backup never
  pulls but mirrors local deletes; local moves paired by hash only under ADR-031 § 2.4);
  `sync/engine.rs` runs it: a failed or partial remote listing aborts with no action, a first run
  into a non-empty vault answers `dry-run` and a run deleting > 50 % or > 500 files `paused` until
  `POST …/confirm` `{ plan }` (the `summary.planId` shown, ≤ 1 h old, else 409; a run that now
  plans otherwise stops again, `planChanged`), pulls and pushes over 25 MiB are skipped and listed
  (hashing is streamed; a local file over the cap is never read), a local file that cannot be read
  or vanishes mid-run keeps its path out of the run's plan (never a delete), every upload is
  `Put::Create` (create-only) or `Put::Over(tag)` (a failed precondition is skipped,
  `changed-remotely`, or `name-taken` for a case twin on a case-insensitive store; a move's
  fallback deletes the old path only once the upload landed), a conflict keeps ours at the path and
  theirs as `name.conflict-<target>-<YYYYMMDD-HHMMSS>.<ext>` on both sides. Network calls never hold
  the vault lock; each local write takes it (waiting for a move job) and goes through
  `Vault::sync_write` / `sync_delete` (containment, no symlink, no dot segment or `OS_JUNK`, content
  roots do not apply). Engine writes emit their events through `AppState::emit_from_sync` (never
  re-arming the 2 min debounce). State lives in `fluffmind.db` (`sync_state`, `sync_run`,
  `sync_credential`); a change of a schema field marked `location` drops the target's state (next
  run is a first run); secrets are stored with the origin of the target's first `url` field and
  never given to another. `sync/schedule.rs`: on start, every interval, 2 min after the last app
  write, Sync now ≤ 1 per 10 s (429), one run per target, backoff doubling to 6 h, `signed-out` /
  `forbidden` stop until the target changes; only `serve` turns the scheduler on
  (`Config::sync_scheduler`). Routes (`sync/api.rs`; owners configure, writers `GET` and
  `POST …/run|confirm`; an admin validates a target's origin only by setting its URL; device 403, never relayed, 404 while the module is off): `GET|POST
  /api/vaults/{vault}/sync/targets`, `PATCH|DELETE …/targets/{id}`, `POST
  …/targets/{id}/run|probe|confirm`, `GET …/targets/{id}/conflicts`, `POST
  /api/vaults/{vault}/sync/probe` `{ kind, settings, secrets?, target? }` (card sync-4: Test
  connection before a save, owners; the typed secrets plus a saved `target`'s of the same origin,
  nothing stored or answered); secrets write-only (`"set": true`); SSE `reason: "sync"` with
  `target`. Encryption (ADR-031 § 4, card sync-5, `sync/crypt.rs`, crate `age` with `legacy` for
  X25519): `encrypt = true` wraps the target's backend in `Sealed`, so remote names are
  `<path>.age` and contents `age` ciphertext while the planner is unchanged (part of the location
  fingerprint: a hand toggle is a first run). One identity per vault in table `sync_key`
  (plain, like credentials; kept when a target goes, O1a): `GET /api/vaults/{vault}/sync/key`
  (writers: `{ set, recipient? }`), `POST` `{ identity? }` (owners: generates and answers the
  secret once, or imports one; never replaced, 409 `key-exists`), `DELETE` (owners, only while
  no target encrypts, 409 `key-in-use`). A target is created with `encrypt` only once the vault
  has a key (409 `no-key`, also for a `PATCH` turning it on). A `PATCH` changing `encrypt` (T1a)
  stages the synced files' old-form names and tags in table `sync_reform`, keyed by the target's
  new location (every run drops another location's rows, `Store::keep_reform_at`; undone before
  any run, only that staging is dropped and the copies left before it stay left; once a run
  started it, 409 `reform-pending` while copies remain to delete): runs keep them out of the
  plan, count them as remote deletes under the mass-delete guard (so the next run pauses for a
  confirm), then delete each through the unwrapped backend `If-Match` once its file is synced in
  the new form; one changed there is left and skipped as `old-form-changed` on every run, one no
  longer in the run's remote listing is settled without a call. `SyncBackend::get` takes a
  size cap (`BackendError::TooLarge`, never a cut body); `Sealed` passes `crypt::sealed_size`. A
  run without the key stops; a first run whose smallest remote file does not open
  stops before any write; a file that does not decrypt is listed, never written; on a `sync`
  target a remote file without `.age` is left and listed (O2a), a backup ignores it. Tests:
  `tests/sync.rs`, `tests/webdav.rs`, `tests/sync_s3.rs`, `sync/*` unit tests; in a browser
  (card sync-6, app only, CI job `parity-ui` with its WebDAV and S3 containers): `e2e/parity/sync.spec.ts`
  (the form, Sync now, conflicts, encryption, two instances on one folder, a delete, a `read`
  member, an S3 backup). User guide: `apps/docs/guide/sync.md`; Syncthing and rclone next to it
  (one two-way sync per vault): `apps/docs/guide/sync-interop.md`.
  Export and import (card android-3, PRD-055 O6–O8, `transfer.rs`): `GET
  /api/vaults/{vault}/export` (`Need::Vault(Read)`) answers the vault's files as
  `<vault name>.zip` (empty folders kept; no dot entry, OS junk, symlink or anything outside the
  content roots; history and trash live in the data dir), built into an unlinked file of the data
  dir under the vault's write lock; `?check=1` answers `{ files }` or the refusal only. `POST
  …/import` (`Vault(Write)`; `application/octet-stream`, `Sec-Fetch-Site: cross-site` → 403)
  never overwrites: the same bytes are `identical`, other bytes at a taken path become `name
  (imported).ext`, then `(imported 2)`; entries are refused one by one (`{ path, reason }`), the
  answer is `{ added, identical, renamed, refused }`, one `tree` event. `transfer::Limits`
  (`Config::transfer_limits` lowers them in tests: 100 MiB a file, 2 GiB unpacked, 2 GiB zipped,
  20 000 entries) bind both directions. Neither route is a device route or relayed to a remote vault. The
  desktop window saves the export itself (`desktop::keeps_download`); the Android app saves a
  download with the system's "Save to…" and answers file inputs with its picker
  (`MainActivity.kt`). Settings → Vault: `VaultTransfer.vue`. Tests: `tests/transfer.rs`,
  `e2e/parity/export-import.spec.ts`, `android/e2e/smoke.mjs`.
  Since R8 the binary is the only server: one image (`Dockerfile`: SPA → static musl
  build → Alpine `runner` with `git`, volumes `/data` and `/vaults`) and one binary per OS
  (`release-portable.yml`, SPA embedded, smoked by `scripts/portable-smoke.mjs`).
  **A parser or index change must keep `pnpm run parity` clean** (`scripts/parity/`, CI job
  `parity`): the binary is diffed with `expected.json`, the Node server's answers recorded
  before R8 deleted it. Add a fixture note for a new case (its expected answer comes from
  `node scripts/parity/run.mjs --update`, reviewed by hand), or list a known difference with
  its reason in `scripts/parity/README.md`.
- `android/` — the Android app (ADR-037, PRD-055, epic `foam/board/epic-android.md`): a Kotlin
  activity (WebView) and `android/rust`, the only JNI code, its **own** Cargo workspace over
  `fluffmind-server` (its `Cargo.lock` is separate and built `--locked`: refresh it when the
  server's dependencies change, and with each version, `RELEASING.md`). Reusable behaviour goes into the
  server, not Kotlin; a server change must still build for `*-linux-android`. Host tests:
  `cargo test --locked --manifest-path android/rust/Cargo.toml`; APKs, the 16 KB check and the
  emulator tests run in `.github/workflows/android.yml` only, on the `minified` build (R8, debuggable): a
  class Java code never names (reached from Rust) needs a keep rule in `app/proguard-rules.pro`. HTTPS
  uses `rustls-platform-verifier`, initialised in `Native.start`; its AAR version follows `android/rust/Cargo.lock`
  and its hashes are in `android/gradle/verification-metadata.xml` (card android-5). The app turns the
  sync scheduler on and allows `webdav` / `s3` once (`config::ensure_default_modules`). Every target also runs on
  open and on leave (card android-6): `Native.foreground` / `Native.leave` → `Handle::sync_all` (a stopped
  target is skipped, one in a failure's backoff runs, and failing then leaves the schedule as it was); leaving saves the page first (`__fluffmindClose.save()` / `saved()`), inside
  `SyncService` (`shortService`, 170 s at most). See `android/README.md`.
- `packages/editor-blocks` — the block editor; `packages/kanban` — board parsing. The agent
  CLI is the binary's (`fluffmind note …`, `cli.rs`).

## Toolchain

Prefer **host / Mise** (`mise.toml` pins Node 22 + pnpm) for day-to-day `node`/`pnpm`.
Fall back to `nix develop` (or `nix develop -c …`) when Mise binaries fail (e.g. NixOS
without nix-ld). Keep `.envrc` `use flake` as the hermetic shell; do not remove the flake.

Playwright (`e2e/parity`, `cda-design-loop`) on the NixOS dev host needs the host's
`browser-qa.nix` (ai-dev-kit): nix-ld with the browser libraries, and `/etc/set-environment`
exporting `PLAYWRIGHT_SKIP_VALIDATE_HOST_REQUIREMENTS=1` and
`PLAYWRIGHT_HOST_PLATFORM_OVERRIDE=ubuntu24.04-x64`. Only a login shell started after the module
has them: check with `printenv PLAYWRIGHT_HOST_PLATFORM_OVERRIDE` (empty → open a new login
shell; `libglib-2.0.so.0` not found is the same cause). Then `pnpm run test:parity:install` once.
Mise cannot provide the libraries, and the flake has no browser on purpose. Screenshot tests may
differ there (fonts): CI's `parity-ui` is the reference; never re-render baselines from the host.

## Commands

From the repo root (Turborepo fans these out to every package):

```sh
pnpm install
pnpm build       # turbo run build (the SPA: nuxt generate)
pnpm lint        # turbo run lint
pnpm typecheck   # turbo run typecheck
pnpm test        # turbo run test
pnpm run parity  # the binary vs the recorded Node answers (after cargo build -p fluffmind-server)
```

The server (Rust pinned in `mise.toml` / flake): `mise exec -- cargo fmt --check`,
`mise exec -- cargo clippy --all-targets -- -D warnings`, `mise exec -- cargo test`.
Run it: `mise exec -- cargo run -p fluffmind-server -- serve --vault "$VAULT_PATH"` (a debug
build serves the SPA from `apps/web/.output/public`: `pnpm build` first), or
`pnpm run web:dev` next to it for HMR on :3000 (`/api` proxied to :8788). Lock it (R4b):
`mise exec -- cargo run -p fluffmind-server -- set-pin` (or `set-password`; `--data-dir` as
for `serve`), then restart `serve`. Team mode (R5a): a first `serve` with
`FLUFFMIND_ADMIN_EMAIL` and `FLUFFMIND_ADMIN_PASSWORD` set and a blank data dir, sign in at
`/login`, add vaults with `PUT /api/admin/vaults/<id>` `{ "path": … }` (a folder outside the
data dir). Agents (R6): `mise exec -- cargo run -p fluffmind-server -- token create --vault
default --scope write` (team mode: `--user <owner email>`; `token list`, `token revoke <id>`),
then point MCP at `http://127.0.0.1:8788/api/mcp` with `Authorization: Bearer fm_agent_…`;
local stdio: `mise exec -- cargo run -p fluffmind-server -- mcp --vault "$VAULT_PATH"`. The
agent CLI (agents-3): `mise exec -- cargo run -p fluffmind-server -- agent login --server
http://127.0.0.1:8788 --vault default` (paste the token), then `… -- note read <id> --server
http://127.0.0.1:8788 --vault default` (or `FLUFFMIND_URL` + `FLUFFMIND_TOKEN` instead of the
flags). From v1 (R7): `pg_dump --data-only` the v1
database to a file, then `mise exec -- cargo run -p fluffmind-server -- migrate-from-v1 --dump
v1.sql --dry-run` (with `VAULT_PATH` / `WORKSPACES_ROOT` set as in v1, `--url` the new
address), read the report, run it again without `--dry-run`.

The frozen daemon: `mise exec -- cargo run -p fluffmind-daemon -- --self-check` (CI `rust`
job); iroh stays pinned to an exact version in `crates/fluffmind-daemon/Cargo.toml`.

Packaging: `docker compose up --build` (`.env.example`: `FLUFFMIND_ADMIN_PASSWORD`, plus
`FLUFFMIND_ADMIN_EMAIL` for team mode), smoked by `scripts/image-smoke.mjs` in CI job
`image`; a release binary is smoked by `node scripts/portable-smoke.mjs <binary>` and packed
by `node scripts/package-portable.mjs --target <os-arch> --bin <binary>`. Releases
(`RELEASING.md`): the version lives in `crates/fluffmind-server/Cargo.toml` (+ `Cargo.lock`)
and the root `package.json`, a `v*` tag must match both and have a `CHANGELOG.md` section,
and it publishes the binaries, the GHCR image and the GitHub Release.

Env secrets: **dotenvx**, local encrypted profiles `.env` (solo), `.env.host` (team mode),
`.env.motoko` (Motoko); `pnpm env:dev` / `env:dev:host`. Never commit them or `.env.keys`
(all gitignored). Mise loads only the plaintext `.env.local`. See
`apps/docs/contribute/dev-setup.md` § Environment files (dotenvx).

Environment (all optional; `.env.example` lists them): `FLUFFMIND_DATA_DIR`,
`FLUFFMIND_ADMIN_PASSWORD` / `FLUFFMIND_ADMIN_EMAIL` (first start only),
`FLUFFMIND_DEFAULT_VAULT` (folder of vault `notes`, which `serve` without `--vault` creates on
a data dir that never had a vault, then writes `[setup] default_vault = false`; unset:
`/vaults/notes` when `/vaults` exists (the image), else `~/Documents/FluffMind/notes`, and a
failure there only warns (starts with no vault); a set folder that fails stops the start;
empty = off; `config::ensure_default_vault`),
`FLUFFMIND_CORE_TOKEN`, `FLUFFMIND_ALLOW_OPEN` (exactly `1`), `FLUFFMIND_NO_OPEN` (any value
but empty or `0`; the image sets it; also marks a server: an agent switch writes no
`credentials.toml`), and `FLUFFMIND_CORE_URL` for `nuxi dev`'s proxy.

Desktop light mode (`desktop.rs`): `fluffmind` with no command is `serve` with its options
plus opening the default browser (`open`, `xdg-open`, ShellExecute) once listening; never off
loopback, in a container, without a display (Linux) or with `--no-open`. When a fluffmind
already answers `/health` (`"app": "fluffmind"`) on the port, it opens that one and exits 0.
Tests inject the opener (`reuse_running`): never launch a real browser from a test.
Native window (ADR-027, `window.rs`): cargo feature `window` (wry + tao, muda on macOS). With
it, the no-command run opens a system WebView window instead of the browser (`--browser` keeps
the browser; `desktop::Launch::show`). It is on in the macOS and Windows release builds and in
the glibc `linux-x64-desktop` archive; never in the musl build, the image or the Homebrew
formula (WebKitGTK is a dynamic library). Linux (ADR-027 § 5, amended 2026-12-13): built on
`ubuntu-22.04`, needs WebKitGTK 4.1 (2.38+) at run time, archive laid out as `bin/` + `share/`
with `share/applications/io.github.chatondearu.fluffmind.desktop` (the window's GApplication id,
which must contain a dot; `package-portable.mjs` checks it against `window.rs`), smoked with a
real window under Xvfb (`scripts/window-smoke.mjs`). GTK failing to start (tao panics) falls
back to the browser (`window::build_loop`). NixOS: `packages.x86_64-linux.fluffmind-desktop`
(`nix/fluffmind-desktop.{nix,json}`, bumped by `scripts/bump-formula.sh`); build the feature
there in `nix develop .#window`. Closing it asks the page first
(`window.__fluffmindClose`, `apps/web/app/utils/window-close.ts`: an editor registers
`onWindowClose({ flush, unsaved })`; edits still unsaved after the flush ask "Close anyway /
Stay" in `WindowCloseDialog`; the window's side is `desktop::CloseFlow`, Ctrl+C included), then
the server drains and the process ends. Only the
app origin loads; top-frame link clicks off it go to the browser (`desktop::LINKS_JS`,
`desktop::route`; the script is `src/links.js`, on `window` in the bubble phase so a click the app
took with `preventDefault` stays in the app, tested by `apps/web/app/utils/desktop-links.test.ts`).
On Linux, Wayland with the NVIDIA module, the no-command run sets `__NV_DISABLE_EXPLICIT_SYNC=1`
unless set (`desktop::needs_explicit_sync_off`, before the runtime and GTK). Never open a real
window from a test.
`package-portable.mjs` adds `Fluffmind.app` (the binary hard-linked) to the darwin archives.
Linux packages (ADR-027 § 7): `scripts/linux-packages.mjs` packs the desktop build as `.deb`,
`.rpm` and an AppImage carrying WebKitGTK, smoked on clean images by
`linux-package-smoke.sh`. From an AppImage (`appimage.rs`), `/api/system/menu-entry` offers the
menu entry (desktop only, `session.menuEntry`), and anything that must start Fluffmind later
uses `service::own_binary()`, never `current_exe` (a mount that goes with the process). The SPA
is installable by its manifest alone (`apps/web/public/manifest.webmanifest`, icons from
`node scripts/pwa-icons.mjs`), no service worker; the manifest and icons are public like
`/health` (`server.rs::PWA_FILES`: static, no data), every other build file keeps the lock. Every v1 variable (`AUTH_DISABLED`, `BETTER_AUTH_*`, `GITHUB_*`,
`DATABASE_URL`, `WORKSPACES_ROOT`, `VAULT_READONLY`, `SYNC_MODE`, `FLUFFMIND_DAEMON_*`, …) is
gone; `migrate-from-v1` still reads `VAULT_PATH`, `WORKSPACES_ROOT` and `SYNC_MODE`.

## Cross-cutting gotchas

- **pnpm blocks native build scripts by default.** If a new dependency needs one,
  you'll hit `ERR_PNPM_IGNORED_BUILDS`. Approve it deliberately in
  `pnpm-workspace.yaml`'s `allowBuilds` — don't blanket-allow everything.
- **TypeScript import-extension convention differs by context, and this bit us
  twice:**
  - `packages/*` (except within `apps/web`) run standalone via raw
    `node --experimental-strip-types` for their own scripts (e.g.
    `design-system`'s `generate:css`), which needs the *exact* file extension in
    import specifiers. That's why `tsconfig.base.json` sets
    `allowImportingTsExtensions: true` and why these packages import siblings with
    explicit `.ts` (e.g. `./md3.ts`).
  - `apps/web` is bundled by Vite/Nuxt and uses **its own generated tsconfig**, not
    `tsconfig.base.json` — it does *not* have `allowImportingTsExtensions`. Imports
    there must be extensionless (`./vault-tree`, not `./vault-tree.ts`), or `nuxt typecheck`
    fails with `TS5097`.
  - When in doubt, match the sibling files in the same directory.
- **`turbo prune` doesn't carry shared root config referenced by relative path** from a
  package's own config (e.g. `packages/design-system/tsconfig.json` extends
  `../../tsconfig.base.json`). The Dockerfile's `spa` stage copies it in explicitly after
  pruning — if you add another such shared root file, do the same there.
- Don't reach for a full rich-text/CRDT/ProseMirror-style editor engine for
  `editor-blocks` — the PRD deliberately scopes rich text down
  to contenteditable + markdown-as-you-type to contain that risk. Check
  `foam/product/design-rationale.md` § Editor before expanding scope.
- **Snapshots shell out to the host `git`** (`snapshot.rs`): the image's `runner` installs
  it; the binary sets a commit identity when the repo has none and never `git init`s by
  itself (only an entry with `git_init = true`).
- **Compose parity.** Keep `.env.example`, `docker-compose.yml`, `docker-compose.coolify.yml`,
  `docker-compose.coolify-image.yml` (the same with the published GHCR image instead of a
  build) and `docker-compose.coolify-from-v1.yml` (the same plus the v1 note volumes under
  `/vaults`) aligned when a variable or a volume changes: one `fluffmind` service, volumes `/data` (data
  dir) and `/vaults` (a vault may not sit inside the data dir). Base images in the
  `Dockerfile` are pinned by digest: bump tag and digest together.
- **Dockerfile: `runner` must stay the last stage.** A plain `docker build .` (Coolify has no
  `target:`) builds the last stage. The binary embeds the SPA at compile time (`rust-embed`
  reads `apps/web/.output/public`), so the `build` stage needs the `spa` stage's output; it
  also copies every file a `include_str!` reads outside `crates/` (today
  `prototypes/ui-redesign/tokens.css`, for the lock page — move it before deleting the
  prototype).

## Project memory

Structured memory under **`foam/`** at the repo root — read before product or
architecture decisions:

| Path | Purpose |
| ---- | ------- |
| `foam/index.md` | Map of Content (start here) |
| `foam/board/` | Kanban cards (execution status, source of truth) |
| `foam/decisions/` | Architecture Decision Records (ADRs) |
| `foam/prd/` | Product Requirements Documents |
| `foam/plans/` | Implementation plans |

**Protocol** (see `.cursor/rules/product-memory.mdc` and skill `foam-project-memory`):

1. Search `foam/decisions/` for related ADRs before changing architecture or
   cross-cutting behavior.
2. For non-trivial features, use or draft a PRD under `foam/prd/`.
3. If the user requests something that **contradicts an accepted ADR**, cite the
   ADR and ask whether to supersede it (new ADR required).
4. After a new technical choice, add or update an ADR (template:
   `foam/decisions/ADR-template.md`).

**Kanban:** `foam/board/` is the execution source of truth (ai-dev-kit foam-first
kanban; format in `foam/board/README.md`) — change a card's `status` there, not on the
GitHub Project. GitHub issues stay the inbound/discussion surface (linked via
`github_issue` in card frontmatter).

**Through Fluffmind (PRD-052 § 8, ADR-034):** once `.fluffmind.toml` is on the default branch,
cards and docs under `foam/` move through Fluffmind (`fluffmind note …`; skill
`skills/fluffmind/SKILL.md`, kit skill `cda-fluffmind`), never in a PR: read them through the CLI
too (the checkout lags Fluffmind's pushes). The PR check `mapped-folder`
(`scripts/check-mapped-folder.mjs`, its own workflow; advisory, not required) fails a PR whose net
diff touches the folder the base branch maps; the label `docs-through-pr` lets one through only
when the repository owner added it. Until that file lands, edit `foam/` in PRs as before. Owner
setup and switch-on: `apps/docs/guide/agents.md` § Project docs through Fluffmind. Caveat:
`e2e/parity/meta.spec.ts` reads `foam/board/epic-ui-redesign.md`, so a UI card's checklist tick
(Fluffmind) and its `status.json` change (PR) can no longer land in one commit (`ci.yml`'s `push`
filter keeps that epic in, so a tick still runs CI on `main`).
