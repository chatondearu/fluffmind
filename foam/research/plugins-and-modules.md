# Plugins and modules — research (2026-12)

#architecture #product #sync #security

- **Status**: decided (owner, 2026-12-13: § Decisions). Step 1 is planned in
  [[../prd/PRD-050-sync-backends|PRD-050]] and [[../decisions/ADR-031-modules-and-sync-engine|ADR-031]];
  third-party plugin technology decided 2026-12-14 (A3a, WASM components:
  [[../decisions/ADR-032-plugin-runtime-wasm-components|ADR-032]], gated on demand).
- **Date**: 2026-12-13
- **Scope**: options, diagrams and limits only. No code change in this document's PR.
- **Request** (owner, 2026-12-13): "Could sync backends (and other features) be modules / plugins a user
  enables one by one, so nobody sees settings they don't need, each added independently? Maybe also a way for
  anyone to ask an agent to add a custom plugin to their FluffMind. I don't know how feasible that is."
- **Constraints read**: [[../decisions/ADR-021-rust-core-single-binary|ADR-021]] (one binary, SPA embedded,
  host `git` only), [[../decisions/ADR-024-github-vault-deploy-keys|ADR-024]] (GitHub vaults: `github.rs`,
  `snapshot.rs`), [[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]] (remote servers),
  [[../decisions/ADR-027-native-desktop-window|ADR-027]] (cargo feature `window`), R6 (MCP + agent tokens),
  [[../prd/PRD-043-rust-core|PRD-043]] ("mesh comes back as an optional module").

## TL;DR

1. "Plugin" covers six different levels, from a build flag to third-party code running inside the app. They
   differ by **who writes the code** (us or anyone) and **where it runs** (in the binary, in a sandbox, in
   another process, in the browser).
2. The owner's first need — "nobody sees settings they don't need, each feature added on its own" — does
   **not** need third-party code. It needs a **module registry inside the binary**: each module (Git snapshot,
   GitHub, WebDAV, S3, agents, remote servers…) declares an id, a settings schema and its routes; an instance
   or a vault turns it on; the SPA shows only the settings of enabled modules.
3. Third-party plugins are a second, much bigger step. The best fit for "one binary, every OS, musl static" is
   **WASM components** (wasmtime, WIT interfaces, capabilities granted per plugin). Out-of-process executables
   are simpler to host but hit notarisation, Windows SmartScreen and "a stranger's binary with your files".
4. **SPA plugins stay schema-only** (forms, commands, list views rendered by our components). Loading plugin
   JavaScript into the SPA gives it the user's session: that is the Obsidian model and cannot be made safe.
5. "Ask an agent to add a plugin" is feasible in two tiers: **recipes** (declarative TOML a user can read:
   a sync profile, an HTTP command, an importer mapping) are safe enough for anyone; **code plugins** written by
   an agent (WASM) need the capability host of point 3 and an install screen that shows what the plugin may do.
6. Recommended path: **step 1** module registry + per-vault enablement + schema-driven settings, with WebDAV and
   S3 as the first sync modules; **step 2** recipes (+ an MCP tool so an agent can write one); **step 3**, only
   on real demand, WASM code plugins.

## 1. What "plugin" can mean here

| Level | Who writes it | Where it runs | Added without a new release? | Example |
| ----- | ------------- | ------------- | ---------------------------- | ------- |
| (a) Cargo feature / build variant | us | in the binary, chosen at compile time | no | `window` (ADR-027) |
| (b) Built-in module, toggled | us | in the binary, chosen at run time | no (ships with a release) | Git snapshot, GitHub vault, remote servers |
| (c) Out-of-process plugin | anyone | separate executable, stdio / HTTP / MCP | yes | git credential helper, LSP server, rclone |
| (d) WASM plugin | anyone | in-process sandbox (wasmtime) | yes | Zed extensions, Extism |
| (e) Script plugin | anyone | embedded interpreter (Lua, Rhai, JS) | yes | Neovim Lua, Rhai scripts |
| (f) SPA UI contribution | us or anyone | the browser | depends on (b)–(e) | settings panel, command, view |

Levels (a)–(b) answer "hide what I don't use". Levels (c)–(e) answer "add what FluffMind doesn't ship".
Level (f) is how any of them shows up in the UI, and is the hardest to secure.

## 2. The levels in detail

### (a) Compile-time cargo features / build variants

```
 cargo build --features "window webdav s3"
 ┌──────────────── fluffmind (one binary) ────────────────┐
 │ core │ #[cfg(feature="webdav")] │ #[cfg(feature="s3")] │
 └────────────────────────────────────────────────────────┘
 release matrix: musl-lite · desktop-full · image · nix …
```

- **Can do**: anything; zero cost when off (smaller binary, fewer dependencies, smaller attack surface).
- **Install story**: pick the right download. Each extra variant multiplies the release matrix
  (`release-portable.yml`, Homebrew formula, Nix package, image).
- **API stability**: none needed (same crate).
- **Security**: best (code reviewed by us, off = absent).
- **Effort**: host S (already used: `window`); per feature S.
- **Cross-platform**: the right tool for platform-bound code (WebKitGTK is why `window` is off on musl).
- **Limit**: the user cannot turn it on; the owner's "enable one by one" is not served by this alone.
- **Fit with ADR-021**: perfect, but use it only for **heavy or platform-bound** dependencies, not for
  "settings I don't want to see" (that is level b).

### (b) Built-in modules toggled per instance / vault

```
                     fluffmind.toml
  [modules] enabled = ["git", "webdav"]          ← instance allowlist (admin)
  [[vaults]] id = "notes"  modules.webdav = { url = "…", interval = 10 }
                                │
 ┌──────────────────────────────▼──────────────────────────────┐
 │ ModuleRegistry (static, compiled in)                         │
 │  ┌───────┐ ┌────────┐ ┌────────┐ ┌──────┐ ┌───────────────┐  │
 │  │ git   │ │ github │ │ webdav │ │ s3   │ │ remote-servers│  │
 │  └───┬───┘ └───┬────┘ └───┬────┘ └──┬───┘ └──────┬────────┘  │
 │      └─────────┴──── trait Module ──┴────────────┘           │
 │  id · settings JSON Schema · routes() · on_vault_open()      │
 │  · sync hooks (if SyncBackend) · MCP tools · i18n keys       │
 └──────────────────────────────┬──────────────────────────────┘
          GET /api/modules  → [{ id, enabled, schema, scope }]
                                │
 SPA Settings: renders one panel per *enabled* module from its schema
```

- **Can do**: sync backends (Git, GitHub, WebDAV, S3, the frozen mesh later), importers (Obsidian vault,
  Notion export), exporters (static site, PDF), agent access, remote servers, team mode features. Anything we
  are willing to maintain.
- **Shape**: a Rust trait plus a `static` list, no dynamic loading. Sync backends get a narrower trait
  (`SyncBackend`: `push`, `pull`, `status`, conflict policy "never overwrite", the rule `snapshot.rs` already
  follows). A module that is off registers no route (404, as `remotes_on` already does for RS2) and no
  setting.
- **Enablement**: instance allowlist (admin) + per-vault switch (vault owner), stored in `fluffmind.toml`
  next to the vault entry (operator-editable, `toml_edit` keeps comments).
- **Settings UI**: each module ships a JSON Schema (+ i18n keys); the SPA renders it with design-system
  components (see level f). Hand-written panels stay possible for complex modules (Servers, Agents).
- **Install story**: nothing to install; the release ships every module. Desktop, Docker, Homebrew and Nix
  are unchanged.
- **Versioning**: internal API, free to change; config keys must stay backward compatible (as today).
- **Security**: same as today's code. Secrets stay server-side (SQLite, 0600, never answered — the pattern
  of `remote` and the deploy keys).
- **Performance**: nil when off.
- **Effort**: host M (registry, `/api/modules`, generic settings renderer, moving 2–3 existing features
  behind it); one module S–L depending on the feature (WebDAV sync with a sound conflict model is M–L).
- **Fit with ADR-021**: perfect — still one binary. This is exactly what PRD-043 meant by "mesh returns as an
  optional module".

**Sync backends as modules, two ways to build them**

| | Built in Rust (e.g. Apache OpenDAL crate) | Shell out to host `rclone` (like host `git`, ADR-003) |
| - | - | - |
| Backends | WebDAV, S3, and ~40 more behind one crate | 70+ (WebDAV, S3, Drive, Dropbox, SFTP…) |
| Conflict model | ours (same "never overwrite" as snapshot) | `rclone bisync` (its rules, its state files) |
| Ships in binary | yes (musl OK, + a few MB) | no: user installs rclone; the image adds it |
| Credentials | our SQLite | rclone config (or env passed per call) |
| Effort | M–L per backend family | S–M once, then every backend is config |

### (c) Out-of-process plugins

```
 fluffmind ──spawn──▶ fluffmind-plugin-foo  (stdio: JSON-RPC / MCP)
     │                       │
     │◀──── requests ────────┘   capabilities = what we answer, not what the OS allows
     │
     └── or: an external program that is a *client* of the existing API
         (agent token + /api/agent/* + SSE /api/events) — exists today
```

- **Can do**: anything a program can do: sync daemons, importers, converters (pandoc), AI pipelines.
- **Protocol options**: JSON-RPC over stdio (LSP, git credential helpers, HashiCorp go-plugin), MCP (we
  already speak it, in both directions), or plain HTTP.
- **Install story**: a binary per OS/arch per plugin. macOS: an unsigned downloaded binary is quarantined by
  Gatekeeper (the user must clear it, or the author must notarise). Windows: SmartScreen warns. Docker: the
  plugin must be in the image or a mounted volume, built for musl/Alpine. Nix/Homebrew: one package each.
- **Versioning**: a protocol version in the handshake (like `api` in `/health` today).
- **Security**: **none by default** — the process has the user's OS rights: every file, the network, the
  keychain. A sandbox needs OS tools (macOS sandbox-exec is deprecated, Linux landlock/seccomp, Windows
  AppContainer): three different jobs. Realistically: full trust.
- **Performance**: process start + IPC; fine for sync, slow for per-keystroke hooks.
- **Effort**: host S–M (spawn, handshake, lifecycle, logs); plugin S in any language.
- **Fit with ADR-021**: keeps the binary single but the *install* is no longer one file.
- **Note**: the "client of our API" variant needs **no host work at all**: anyone can already write a
  WebDAV sync tool that reads `/api/events` and calls `/api/agent/*` with a token. It is the cheapest
  "plugin" and worth documenting as such.

### (d) WASM plugins in-process

```
 ┌──────────────────────────── fluffmind ────────────────────────────┐
 │  plugin host (wasmtime, component model)                          │
 │   ┌──────────────┐  imports (WIT)       granted per plugin:       │
 │   │ foo.wasm     │──── vault.read  ───▶ [x] read notes            │
 │   │ (Rust, Go,   │──── vault.write ───▶ [ ] write notes           │
 │   │  JS, Python) │──── http.fetch  ───▶ [x] only dav.example.com  │
 │   └──────────────┘──── secrets.get ───▶ [x] its own secrets only  │
 │   fuel / memory limits, no file system, no sockets unless granted │
 └───────────────────────────────────────────────────────────────────┘
```

- **Can do**: sync backends (through a `http.fetch` import), importers/exporters, Markdown transforms,
  commands, computed views, link resolvers. Not UI code (see f).
- **Tooling**: wasmtime + the component model (WIT files define our API; WASI 0.2 for the basics). Extism is a
  simpler layer (bytes in, bytes out, host functions) with PDKs for many languages.
- **Install story**: one `.wasm` file for every OS and arch, in the data dir. No notarisation, no musl issue
  (wasmtime builds on musl). Docker: drop it in `/data/plugins`.
- **Versioning**: the WIT package is the API (`fluffmind:plugin@1.0.0`); semver on it; the host can serve
  several major versions side by side.
- **Security**: the strongest of the third-party options — a plugin can only call what we import, and only
  if granted. Limits: a granted `http.fetch` + `vault.read` can still exfiltrate notes to that host; CPU and
  memory must be capped (fuel, epoch interruption); host-side bugs in the imports are the real attack surface.
- **Performance**: near-native compute; each call copies data across the boundary; cold start ms.
- **Effort**: host L (WIT design, capability grants, install screen, update flow, + ~10–20 MB of binary);
  plugin M (needs `cargo component` or a PDK; not something a non-developer does by hand).
- **Fit with ADR-021**: good — still one binary, plugins are data files.

### (e) Script plugins (embedded interpreter)

```
 fluffmind ─ embeds Rhai | Lua (mlua) | JS (rquickjs/Boa) ─ scripts in <vault>/.fluffmind/scripts/*.rhai
```

- **Can do**: small automations (on save, on a command, a template helper), formatters.
- **Install**: a text file; readable by the user and by an agent.
- **Security**: Rhai is sandboxed by design (no I/O unless we register it); Lua and JS sandboxes leak more
  easily and have no capability model of their own. Resource limits exist (Rhai op counter).
- **Performance**: slow next to WASM, fine for small hooks.
- **Effort**: host M; script S.
- **Limit**: a third API surface next to WASM and modules; no ecosystem of libraries (no WebDAV client in
  Rhai). Mostly overlaps with recipes (§ 4) on the simple end and WASM on the hard end.

### (f) SPA-side UI contributions

The SPA is compiled by Nuxt and embedded in the binary; it cannot `import` code it did not build.

```
 Option f1 — schema-driven (recommended)        Option f2 — sandboxed iframe          Option f3 — remote JS
 server: { settings: JSONSchema,                 <iframe sandbox="allow-scripts"       <script src="plugin.js">
           commands: [{id,label,args}],            src="/plugins/foo/view.html">         full DOM, same origin,
           views: [{type:"list",source}] }         postMessage ⇄ narrow bridge           the user's session
 SPA renders with design-system components      opaque origin, no cookies              = full trust
```

| | f1 schema-driven | f2 sandboxed iframe | f3 remote JS |
| - | - | - | - |
| Settings panels | yes | yes | yes |
| Commands (palette) | yes (server runs them) | yes | yes |
| Custom views | fixed kinds (list, table, form, Markdown) | anything | anything |
| Editor blocks | no | read-only render | yes |
| Looks like the app | yes (tokens, i18n) | only if it copies the tokens | no guarantee |
| Session / data access | only via the server's grants | only via the bridge | everything |
| CSP | unchanged | `frame-src 'self'` + sandbox | must allow plugin origins |

- **Security**: f3 is how Obsidian, Logseq and VS Code webviews-without-sandbox work: the plugin *is* the
  user. With team mode, one bad plugin acts as an admin. f2 is the browser's own sandbox (what we already do
  for attachments: CSP `sandbox`).
- **i18n**: f1 needs plugin-provided strings (EN + FR keys) — the rule "every UI string goes through i18n"
  holds if the schema carries translation keys.

## 3. Comparison

| | (a) features | (b) modules | (c) external | (d) WASM | (e) scripts | (f1) schema UI |
| - | - | - | - | - | - | - |
| Hides unused settings | no | **yes** | yes | yes | yes | — |
| Third parties can add | no | no | yes | yes | yes | via (c)–(e) |
| Still "one file" install | yes | yes | no | yes (+.wasm) | yes (+script) | yes |
| Sandbox | n/a | n/a | none (OS) | **strong** | medium | strong |
| Cross-platform pain | release matrix | none | notarise, SmartScreen, musl | none | none | none |
| Host effort | S (exists) | **M** | S–M | L | M | M |
| Plugin effort | S (ours) | S–L (ours) | S | M | S | — |
| API to keep stable | no | config keys | protocol | WIT | script API | schema format |

## 4. Prior art

| Project | Model | Copy | Avoid |
| ------- | ----- | ---- | ----- |
| [Obsidian](https://docs.obsidian.md/Plugins/Getting+started/Build+a+plugin) ([security](https://help.obsidian.md/Extending+Obsidian/Plugin+security)) | JS in the app, full trust, community list reviewed once | the "restricted mode" switch; per-vault enable list in `.obsidian/` | full trust: a plugin reads every file, the network, the OS; review happens once, updates are not reviewed |
| [Logseq](https://plugins-doc.logseq.com/) | JS in an iframe + an RPC bridge | the iframe isolation idea | the bridge exposes most of the app anyway |
| [VS Code](https://code.visualstudio.com/api/advanced-topics/extension-host) ([workspace trust](https://code.visualstudio.com/docs/editor/workspace-trust)) | Node extension host process, contribution points in `package.json` | **declarative contribution points** (settings schema, commands, menus declared in a manifest, UI built by the host) | extensions run with full Node rights; marketplace malware incidents |
| [Zed](https://zed.dev/docs/extensions/developing-extensions) | WASM components (wasmtime, WIT), Rust authors | WIT as the versioned API; one `.wasm` for every OS | its API is narrow on purpose (languages, themes, slash commands): plan narrow too |
| [rclone](https://rclone.org/overview/) | backends compiled in; remotes = config | **"a remote is config"** — users add a backend instance without code; `rclone rcd` as an API | — |
| [Syncthing](https://docs.syncthing.net/) | no plugins; external program, REST API | stay a good *peer*: our API + SSE already let external sync tools work | — |
| [Nextcloud apps](https://apps.nextcloud.com/) ([code signing](https://docs.nextcloud.com/server/latest/developer_manual/app_publishing_maintenance/code_signing.html)) | PHP apps in-process, signed, per-instance enable | admin enables apps instance-wide; signed packages | in-process full trust; apps break on every major version |
| [Extism](https://extism.org/docs/overview) | WASM, bytes in/out, host functions, PDKs | fastest way to a WASM host; many languages | less typed than the component model |
| [Wasmtime component model](https://component-model.bytecodealliance.org/) | WIT interfaces, WASI 0.2 capabilities | typed, versioned, capability-based imports | tooling still moving (WASI 0.3 async) |
| [Tauri plugins](https://v2.tauri.app/develop/plugins/) ([capabilities](https://v2.tauri.app/security/capabilities/)) | Rust plugins compiled in + **capability files** naming what each window may call | per-plugin permission lists, deny by default | compiled in: same as our level (b) |
| [git credential helpers](https://git-scm.com/docs/gitcredentials), [LSP](https://microsoft.github.io/language-server-protocol/), [go-plugin](https://github.com/hashicorp/go-plugin) | out-of-process, stdio protocol | tiny, language-agnostic protocol with a handshake | process = full trust |

Lessons: (1) **declare, then let the host render** (VS Code contribution points, Tauri capabilities);
(2) **config before code** (rclone remotes); (3) **in-process JS with full trust is where every malware
story comes from** (Obsidian, VS Code); (4) **WASM is where the native-app world is going** (Zed, Extism,
Tauri's direction), and keep the API narrow.

## 5. "Ask an agent to add a custom plugin"

### Tier 1 — recipes (declarative, no code)

A recipe is a small TOML file a human can read in one screen. The host only knows a few recipe *kinds*,
each one backed by a built-in module.

```toml
# <data dir>/recipes/nextcloud-sync.toml
kind     = "sync-profile"         # backed by the webdav (or rclone) module
name     = "Nextcloud"
backend  = "webdav"
url      = "https://cloud.example.com/remote.php/dav/files/me/notes"
secret   = "nextcloud-app-password"   # name of a secret entered in the UI, never the value
interval = 10

# <data dir>/recipes/post-to-webhook.toml
kind    = "command"               # shows in the palette
label   = "Send note to my webhook"
method  = "POST"
url     = "https://hooks.example.com/notes"   # host must be listed in the grant
body    = { title = "{{note.title}}", text = "{{note.body}}" }

# kind = "importer"  → field mapping from a CSV / JSON export to frontmatter
# kind = "template"  → already exists (PRD-049)
```

```
 user ──"add my Nextcloud"──▶ agent (MCP: fluffmind_recipe_kinds, fluffmind_recipe_propose)
                                   │  writes a *proposal*, never enables it
                                   ▼
               SPA: "Agent proposes: sync to cloud.example.com every 10 min. [Review] [Enable]"
                                   │  owner enters the secret, clicks Enable
                                   ▼
                     module runs it (our code, our checks)
```

- **Safe enough for anyone**: the agent cannot add behaviour, only fill a form we already validate. The
  install screen lists the hosts it talks to and the vaults it touches.
- **Limit**: only the kinds we built. "A plugin that does X" for a new X is a feature request, not a recipe.

### Tier 2 — code plugins written by an agent

Needs level (d) (WASM) or (c) (external) to exist first.

```
 agent + skill "fluffmind-plugin" (on the user's dev machine, with a toolchain)
   1. scaffold from template (WIT + manifest with requested capabilities)
   2. build (cargo component / Extism PDK)  3. test against a sample vault
   4. MCP: fluffmind_plugin_install(wasm, manifest)  → pending, not enabled
                                   │
 SPA install screen: name, hash, author = "agent on <machine>", capabilities diff:
   [x] read notes in vault "notes"   [x] http to api.example.com   [ ] write notes
                                   │  owner approves → enabled; an update = new review
```

- **Feasible**, but the build step needs a toolchain where the agent runs — not inside the image or a
  locked laptop. The MCP install tool must require an owner-scoped token, and enabling stays a human click.
- **What cannot be made safe**:
  - any code plugin with **read + network**: it can send your notes to the host it was allowed to reach —
    the grant makes that visible, not impossible;
  - **native executables** (level c) and **SPA JavaScript** (level f3): full trust, whoever wrote them;
  - **review by people who cannot read code**: "the agent wrote it" is not a review. The capability list is
    the only review a non-developer can do, so it must be short and plain;
  - prompt injection: a note an agent reads may tell it to write a plugin that exfiltrates. Keep install
    behind the human click.

## 6. Recommended path

```mermaid
flowchart LR
  S1["Step 1 — module registry<br/>per-vault enablement<br/>schema-driven settings<br/>WebDAV + S3 as modules"] --> S2["Step 2 — recipes<br/>sync profiles, HTTP commands, importers<br/>MCP tools to propose one"]
  S2 --> S3["Step 3 (on demand) — WASM plugins<br/>WIT API, capability grants<br/>agent skill to scaffold"]
  S1 -.->|"docs only, today"| X["External tools as API clients<br/>(agent token + SSE)"]
```

| Step | Delivers | Size | Gate to start the next |
| ---- | -------- | ---- | ---------------------- |
| 1 | `trait Module` + registry, `GET /api/modules`, instance allowlist + per-vault switch, generic settings renderer (f1), Git/GitHub/agents/remote servers moved behind it, first sync module(s) | host M + WebDAV/S3 M–L | used by the owner on two vaults |
| 2 | recipe kinds `sync-profile`, `command`, `importer`; MCP `recipe_propose`; review screen | M | users ask for things no recipe kind covers |
| 3 | wasmtime host, WIT `fluffmind:plugin@1`, grants, install/update screen, `fluffmind-plugin` skill | L | a concrete plugin nobody will maintain upstream |

Each step is useful on its own; step 3 may never be needed.

## Decisions

Owner decisions, 2026-12-13, recorded as given. A1 = D1, A2 = D2, A3 = D5, A4 = D6, A5 = D7,
A6 = D8, A7 = D9 of § 7. D3 (how WebDAV / S3 are built) and D4 (module secrets) are answered by
[[../prd/PRD-050-sync-backends|PRD-050]]'s B4a (hand-rolled on reqwest, not rclone) and B7b
(`fluffmind.db`); D10 (next artifact) is PRD-050 + [[../decisions/ADR-031-modules-and-sync-engine|ADR-031]].

- **A1a**: built-in module registry + per-vault enablement + schema-driven settings.
- **A2a**: instance allowlist `[modules]` (admin) + per-vault switch in the vault entry of
  fluffmind.toml; PLUS a "Modules" page in the admin settings (instance-wide enable) and a
  "Modules" page in each vault's settings (per-vault enable).
- **A3a** (owner, 2026-12-14, after the spike [[plugin-tech-comparison|Plugin technology comparison]] § 8,
  T1a–T7a; recorded in [[../decisions/ADR-032-plugin-runtime-wasm-components|ADR-032]]): WASM components,
  wasmtime + our WIT world (T1a), our own `http-fetch` import with exact-origin grants (T3a), compiled at install
  and cached (T4a), Rust authors first (T5a). Step 3 stays gated on demand: no code until a concrete third-party
  plugin is wanted (T7a). (2026-12-13: undecided, a comparison study runs.)
- **A4b** (owner, 2026-12-14, T6a): schema-driven forms first, then sandboxed iframe views over the
  comparison's § 5 `postMessage` bridge. (2026-12-13: "probably", depending on A3.)
- **A5c**: agent-written plugins are not a goal.
- **A6 a, b and c**: local install (file/URL, hash-pinned), then a curated GitHub list, then an
  in-app store (phased).
- **A7a**: vault owner enables per-vault modules; admin for instance-wide ones and anything
  touching the network or host.

Sync (PRD-050 § Decisions, same day): B1a backup + two-way sync; B2a conflict copies; B3a one
two-way source per vault + backups; B4a hand-rolled on reqwest, OpenDAL re-evaluated at the 3rd
backend; B5a whole vault folder minus fixed exclusions; B6a after edits + every 5 min + Sync now;
B7b credentials in `fluffmind.db`; B8c optional `age` encryption for backup and sync; B9a a
Synchronisation tab in Settings → Vault; B10d then document Syncthing / rclone only. WebDAV and S3
are built-in modules (A1a), enabled through the Modules pages.

Consequences for this research: recipes (§ 5 tier 1, step 2) and agent-written code plugins
(tier 2) are not planned (A5c); step 3's technology is WASM components (A3a, ADR-032), gated on demand. The sub-questions were answered
the same day (PRD-050 § Decisions): only WebDAV and S3 go behind the registry (Q8a), a new module is
off until an admin enables it (Q9a), and that instance enable is the network gate before a vault
owner switches it per vault (Q10a).

## 7. Decisions for the owner (options as drafted)

The options the owner chose from (§ Decisions).

**D1 — What to build first?**
- (a) **Built-in module registry + per-vault enablement + schema-driven settings** (step 1). Answers "hide what
  I don't use" with no new trust model.
- (b) Add WebDAV/S3 as plain settings, no registry. Smallest now; Settings keep growing for everyone.
- (c) Go straight to third-party plugins. Months of host work before the first sync backend.

**D2 — Where does enablement live?**
- (a) **Instance allowlist `[modules]` (admin) + per-vault switch in the vault entry of `fluffmind.toml` (vault
  owner).** Operator-editable, diffable, same file as today.
- (b) Instance only. Simpler; every vault sees every enabled module.
- (c) SQLite. Not hand-editable; breaks "config is what an operator edits" (ADR-021 § 6).

**D3 — How are WebDAV / S3 sync built?**
- (a) **Shell out to host `rclone` (`bisync`), like host `git` (ADR-003/021).** Smallest; 70+ backends become
  config (fits recipes); needs rclone installed (image adds it), conflict rules are rclone's.
- (b) In Rust with a storage crate (e.g. OpenDAL), our own "never overwrite" conflict model. Ships in the
  binary; M–L per backend family.
- (c) Both: (a) now, (b) for the one or two backends that matter most later.

**D4 — Where do module secrets (WebDAV password, S3 keys) live?**
- (a) **SQLite, plain, file 0600, never answered or logged** — same as `remote` credentials (RS2) and deploy
  keys. Consistent; a stolen data dir leaks them.
- (b) OS keychain on desktop, SQLite on servers. Safer on laptops; two code paths, headless Linux has none.
- (c) Environment variables only. Nothing at rest; awkward for the UI.

**D5 — If third-party code plugins come, which technology?**
- (a) **WASM components (wasmtime, WIT, capability grants).** One file for every OS, real sandbox; host L.
- (b) Out-of-process executables over stdio/MCP. Host S–M; full trust; notarisation and musl per plugin.
- (c) Extism. Faster host than (a), less typed API.
- (d) Never: modules + recipes only, plus documented external API clients.

**D6 — How may anything other than our SPA code show UI?**
- (a) **Schema-driven only (f1)**: forms, commands, fixed view kinds, rendered with our components and i18n.
- (b) (a) + sandboxed iframe views (f2) for custom renderers.
- (c) Plugin JavaScript in the SPA (f3). Full trust; rejected by this research.

**D7 — "Ask an agent to add a plugin": what scope?**
- (a) **Recipes only first (tier 1)**, with MCP tools that *propose* and a human click to enable.
- (b) Recipes + a `fluffmind-plugin` skill for WASM code plugins (needs D5 = a or c).
- (c) Not a goal.

**D8 — How do third-party plugins or recipes get distributed?**
- (a) **Local install only (file or URL), pinned by hash, no registry.** No moderation work for us.
- (b) A curated list in a GitHub repo, reviewed PRs (Obsidian / Zed style). Discovery; review load on us.
- (c) An in-app store. Largest; trust and takedown process needed.

**D9 — Who may turn a module on for a vault (team mode)?**
- (a) **Vault owner for per-vault modules, admin for instance-wide ones and for anything touching the network
  or the host.**
- (b) Admin only. Tighter; owners depend on the admin for every switch.

**D10 — Next artifact?**
- (a) **PRD-050 "Modules and first sync backend"** (registry, enablement, settings renderer, one backend), then
  an ADR for the module trait.
- (b) An ADR on the plugin strategy first (D5/D6), then PRDs.
- (c) Nothing yet: keep this as research.

## Limits of this research

- No prototype or benchmark (binary size with wasmtime, rclone bisync behaviour on a vault) was run. The plugin
  technologies (D5) were since measured in a spike: [[plugin-tech-comparison|Plugin technology comparison]].
- Prior-art links are the projects' own docs as known on 2026-12-13; their models change (Zed and WASI move fast).
- Conflict handling for file-level sync backends (WebDAV/S3) deserves its own analysis before D3 is final:
  two devices editing the same note is the case Git's `sync` mode handles with `diverged`.
