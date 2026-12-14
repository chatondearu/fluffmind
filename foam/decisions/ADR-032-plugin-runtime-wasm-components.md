# ADR-032 — Third-party plugins run as WASM components (wasmtime + our WIT world), plugged into the module registry

- **Status**: accepted for the direction (owner decisions T1a–T7a, 2026-12-14); open owner questions P1–P5
  (§ Open questions); implementation gated on demand: no code until a concrete third-party plugin is wanted
  ([[../board/plugins-0-host|plugins-0]]). It builds on [[ADR-031-modules-and-sync-engine|ADR-031]], still
  *proposed*: a change there is carried here.
- **Date**: 2026-12-14
- **Tags**: #architecture #security #plugins #modules
- **Amends**: [[ADR-031-modules-and-sync-engine|ADR-031]] § 1.1 (the registry is a `static` list with no dynamic
  loading → it also holds the modules of installed WASM components, § 5)
- **Research**: [[../research/plugin-tech-comparison|Plugin technology comparison]] (spike `spikes/plugins/`, § 8),
  [[../research/plugins-and-modules|Plugins and modules]] (A3a, A4b, A5c, A6, A7a)
- **Builds on**: [[ADR-021-rust-core-single-binary|ADR-021]] (one binary, config in `fluffmind.toml`, static musl
  build), [[ADR-031-modules-and-sync-engine|ADR-031]] (module registry, schema settings, sync engine, allowed
  origins), [[ADR-025-remote-servers-local-proxy|ADR-025]] (the `reqwest` client, credentials in `fluffmind.db`),
  [[ADR-026-vault-attachments|ADR-026]] (sandbox headers for served files), [[ADR-027-native-desktop-window|ADR-027]]
  (cargo feature pattern, notarised macOS / Windows builds)

Points marked *technical choice* are the writer's, open to review; the owner's decisions are T1a–T7a and the
research's A-decisions.

## Context

Built-in modules (ADR-031) answer "hide what I don't use". Third-party code plugins are the later, optional step
3 of the research: they add what FluffMind does not ship (a sync backend nobody upstream maintains, an importer).
The owner left the technology open (A3) until a spike measured the candidates. The spike built the same sync
backend plugin five ways and ran six escape probes (`fs`, `env`, `net-host`, `net-port`, `socket`, `loop`) in each.

| | WASM components | Extism | stdio / MCP | Rhai |
| - | - | - | - | - |
| Binary added | +17 MB (trimmed) | +22 MB | +0.1 MB | +3.4 MB |
| Escape probes held | **6 / 6** | 5 / 6 (port leak with the secret) | 3 / 6 (fs, net, socket escaped) | 6 / 6 |
| Call overhead | 0.15–0.5 µs | ~20 µs | 10–40 µs | 0.2–0.5 µs |
| First load | 40–230 ms, then 0.5 ms cached | 135–180 ms | 0.5 ms (Rust) / 30 ms+ (Node) | < 10 ms |
| Typed API | WIT, checked at load | bytes + convention | JSON + convention | function names |
| Plugin artefact | one `.wasm` (~0.2 MB, Rust) for every OS | one `.wasm` | one binary per OS × arch | text file |

Owner constraints kept from the research: sandboxed iframe UI (A4b), agent-written plugins are not a goal (A5c),
distribution local → curated list → store (A6), admins enable anything touching the network or the host (A7a).

## Decision

### 1. Runtime (T1a, T2a)

1. A third-party plugin is a **WebAssembly component** run by **wasmtime** (cranelift, component model, WASI 0.2),
   against a WIT world **we** publish (§ 4). Each world is narrow and task-shaped (Zed's lesson): the first is
   `fluffmind:plugin/sync-backend`. A new kind of plugin is a new world, never a wider one.
2. The runtime sits behind a cargo feature **`plugins`**, **on in every release build** (T2a): +17 MB measured with
   trimmed wasmtime features (`runtime`, `cranelift`, `component-model`, `std`; `wasmtime-wasi` `p2` only). Without
   the feature every plugin route is a 404 and `plugins` is absent from `/health`.
   **This breaks the size budgets in force**: PRD-043's success metrics (container image under 40 MB, measured
   39.0 MB; laptop binary under 30 MB, darwin-arm64 measured 15.9 MB → ~33 MB) and ADR-031's constraint (the image
   stays under 40 MB). Which budget applies once plugins ship is **open question P1**; plugins-0 does not start
   before it is answered.
3. *Technical choice:* wasmtime is pinned to an exact version and bumped deliberately (a major ships every month;
   host code follows API changes in the bump's PR).

### 2. Capability model

No ambient authority. A plugin reaches the world only through the host imports its world declares.

- **WASI is linked with an empty `WasiCtx`**: no preopened folder, no environment, no arguments, no sockets, no
  name lookup (Rust's `std` needs the WASI p2 interfaces linked; every file, env and socket call fails, measured).
  Clocks and random stay.
- **`http-fetch`** (T3a) is our own import, not `wasi:http`. The host checks every request against the plugin's
  **grants: exact origins** (scheme + host + port, no wildcard, no "same host, any port") and sends it through the
  binary's `reqwest` client (OS trust store, no redirect, no proxy, `remote::LIMITS`-style size and time limits).
  ADR-031 § 3's allowed-origins rules apply on top (`https`, `http` to a literal loopback IP in solo; in team mode
  a non-admin owner's origin may not resolve to a loopback, private or link-local address, checked on the address
  connected to). A refused request is an `http-error` the plugin can handle, never a trap. **Where a grant comes
  from** (origins the manifest declares at install, the origin of the URL the user types per target, or both) is
  **open question P2**.
- **Secrets** are handed by the host per grant: `secret(name)` answers only the secret fields the plugin's schema
  declares, for the target being run; a secret is bound to the origin it was typed for (ADR-031 § 3), so a changed
  origin needs the secret again. Values stay in `fluffmind.db`, never answered or logged by the host.
- **`config`** gives the target's non-secret settings; **`log`** writes to the binary's log with the plugin id
  (*technical choice:* rate-limited, each line capped at 4 KiB).
- **No vault file access** in `sync-backend`: the host's sync engine reads and writes files (§ 5). If a later world
  needs vault content, it gets module-like host calls (list notes, read a note, write a note) that go through the
  vault guards and the enabling user's role, never a path into the file system or a preopen.
- **Limits** (*technical choice*, values tuned in plugins-0): memory cap per store (`StoreLimits`, 64 MiB to
  start); an epoch deadline on guest time per call (1 s), while time spent inside `http-fetch` is bounded by the
  client's own per-request timeout and the whole call by a wall-clock cap (5 min for a sync call). A trapped
  instance is dropped and a fresh one made (62–95 µs measured); the call reports an error.
- **What it cannot prevent**: a plugin with an origin grant can send what the host hands it (file bytes on `put`,
  its secret) to that origin. The install screen says so in plain words; the grant list is the review a
  non-developer can do, so it stays short.

### 3. Install, compile, cache (T4a)

1. **Package** (*technical choice*): a zip holding `plugin.wasm`, `fluffmind-plugin.toml` (id, version, world with
   its version, module spec of § 5, origins if P2 keeps them in the manifest, secret names), optional
   `i18n/{en,fr}.json` and, later, `ui/` (§ 6).
2. **Install** (admins; the solo owner, A7a): the package's SHA-256 is pinned. The host validates the manifest,
   checks that the component's imports and exports match a world it supports (instantiation type-checks against
   the WIT), then shows the install screen: name, version, hash, world, origins, secrets. Nothing runs before the
   admin confirms. Whether a package may also be fetched from a URL is part of **P5**.
3. **Compile at install**, store the compiled form in the data dir (T4a). *Technical choice* for the layout:
   `<data dir>/plugins/<id>/<sha256>/plugin.wasm` plus `plugin.<engine key>.cwasm` (0600, data dir 0700), the
   engine key being wasmtime's precompile compatibility hash plus the target triple. At start the host loads the
   `.cwasm` (0.5 ms measured); on a missing file, a key mismatch (wasmtime bump, other CPU) or a load error it
   recompiles from `plugin.wasm` (40–230 ms) and rewrites it. The `.cwasm` is native code: only files the host
   wrote are ever loaded, from the data dir only (a writer of the data dir is already trusted: it holds the
   credentials).
4. **Update** = a new package with a new hash: the same review; grants that grow are highlighted. *Technical
   choice:* the previous hash is kept until the new one is enabled. **Remove**: whether the plugin's settings and
   secrets go with it, or are kept like a module turned off (ADR-031 § 1.4), is **open question P4**.

### 4. WIT world and versioning

1. The WIT package `fluffmind:plugin` is semver-versioned and is the contract; each world carries the version
   (`fluffmind:plugin/sync-backend@0.1.0`).
2. Compatibility rule: from 1.0, a change that only adds something a plugin may ignore (a new import, a new
   variant case the host never sends to an older plugin) is a minor bump; anything else is a major. Before 1.0,
   every `0.x` minor is treated as a major (`0.1` and `0.2` are incompatible), and only a patch is compatible.
3. **How many versions the host supports side by side** (the linker can bind several, one adapter per version)
   is **open question P3**. Whatever the window, a plugin built for a version outside it is refused at install,
   and after a binary upgrade it stays installed but disabled with a message naming the version it needs.

Draft world (no code yet; reviewed against the concrete plugin when plugins-0 starts):

```wit
package fluffmind:plugin@0.1.0;

interface types {
  /// One remote file. `tag` is opaque (ETag, or Last-Modified + size): the host only compares it for equality.
  record entry { path: string, size: u64, tag: string }

  variant backend-error {
    not-found,
    /// `if-match` did not hold, or the destination exists.
    conflict,
    /// 401: the host stops the target as `signed-out` until its credentials change (ADR-031 § 2.8).
    unauthorized,
    /// 403: the host stops the target as `forbidden` until its credentials change (ADR-031 § 2.8).
    forbidden,
    too-large,
    other(string),
  }
}

interface host {
  record http-request {
    method: string,
    url: string,
    headers: list<tuple<string, string>>,
    body: list<u8>,
  }
  record http-response {
    status: u16,
    headers: list<tuple<string, string>>,
    body: list<u8>,
  }
  variant http-error {
    /// The origin is not granted, or the allowed-origins rules refuse it.
    denied(string),
    timeout,
    too-large,
    failed(string),
  }
  /// Exact-origin grants checked by the host; sent through the binary's HTTP client; no redirect followed.
  http-fetch: func(request: http-request) -> result<http-response, http-error>;

  /// A non-secret setting of the target being run (schema field name).
  config: func(key: string) -> option<string>;
  /// A secret field the plugin's schema declares, for the target being run, bound to its origin.
  secret: func(name: string) -> option<string>;

  enum level { debug, info, warn, error }
  log: func(level: level, message: string);
}

/// Transport only: the host's sync engine (ADR-031 § 2) plans, keeps state, writes conflict copies and guards deletes.
interface backend {
  use types.{entry, backend-error};

  /// Reachability and credentials check, no change on the remote (ADR-031's `probe`: Test connection, first run).
  probe: func() -> result<_, backend-error>;
  /// Every file under `prefix`. A cut listing must be an error, never a partial list.
  %list: func(prefix: string) -> result<list<entry>, backend-error>;
  stat: func(path: string) -> result<option<entry>, backend-error>;
  get: func(path: string) -> result<list<u8>, backend-error>;
  /// Returns the new tag. `if-match` = the tag the host expects on the remote (none: create or replace).
  put: func(path: string, bytes: list<u8>, if-match: option<string>) -> result<string, backend-error>;
  delete: func(path: string) -> result<_, backend-error>;
}

world sync-backend {
  import host;
  export backend;
}
```

How the adapter maps this world onto ADR-031's `SyncBackend` (*technical choice*):

| `SyncBackend` | World |
| ------------- | ----- |
| `list`, `get`, `put` (with `If-Match`), `delete` | the export of the same name |
| `probe` | `probe` |
| `rename` | always `Unsupported`: the engine falls back to delete + create (ADR-031 § 2.4) |
| `caps` | fixed by the adapter: conditional `put`, no `rename` |
| 401 / 403 handling | `unauthorized` → `signed-out`, `forbidden` → `forbidden` (ADR-031 § 2.8) |

Whole files cross the boundary as `list<u8>` (a 64 KB copy is ~50 µs, measured); ADR-031 caps pulled files at
25 MiB. Streaming waits for a later version (WASI 0.3 streams).

### 5. A plugin is a module (ADR-031, amended)

- ADR-031 § 1.1's registry is a `static` list with no dynamic loading. **This ADR amends it**: once a plugin host
  is built, the registry also holds the modules of installed components. A plugin registers one **module**: a
  `ModuleSpec` whose implementation is a component, with `scope`, `network = true` whenever it may reach an origin,
  and its settings **schema** from the manifest (same field types, i18n keys from the package).
- Same enablement: `[modules] enabled` (admin; the solo owner) then the per-vault switch (vault owners), same
  **Modules** pages, same schema-rendered forms, same "off means absent" (404, no settings, tasks stop, settings
  and secrets kept).
- A `sync-backend` plugin becomes a sync target kind: `[[vaults.sync]] kind = "<plugin id>"`. The engine calls it
  through the § 4 adapter, so the planner, `sync_state`, conflict copies, the mass-delete guard, the
  one-two-way-source rule and the sync write path stay host code: a plugin cannot lose an edit by itself.
- Install and the instance switch are admin actions (A7a); device credentials get 403; plugin routes are never
  relayed to a remote vault (a remote's plugins are its own). Each new route gets a `server.rs::need` class and
  rows in `tests/solo_lock.rs` and `tests/team_mode.rs`.

### 6. UI (T6a)

1. **First**: schema-driven forms only, rendered by the SPA with design-system components and the plugin's i18n
   strings (EN + FR). No plugin code in the SPA, ever (research level f3 rejected).
2. **Then**: sandboxed iframe views as sketched in the comparison's § 5: `/plugins/<id>/ui/*` served with a CSP
   `sandbox allow-scripts` and `connect-src 'none'` (the attachments header family), a `bridge.js` whose every
   message the SPA checks against the manifest, `tokens.css`, a visible "Plugin: <name>" label, messages accepted
   only from the frame's own `source`. Before shipping it: a browser test in Chromium, WebKit (WKWebView,
   WebKitGTK) and WebView2, and a rule for frame navigations in the native window (ADR-027).

### 7. Languages (T5a)

Rust first: `wasm32-wasip2` target and `wit-bindgen` (verified in the spike, ~0.2 MB plugins), with a template
and a guide in `apps/docs`. JS / TS once a `jco componentize` build is tested against the world (expected 5–8 MB
per plugin, unverified). No promise for Python or Go.

### 8. Distribution (A6)

The owner's order (A6 a, b, c), each phase gated on the previous one being used:

1. **Local install**, pinned by SHA-256 (plugins-0 ships only this).
2. **Curated list**.
3. **In-app store**: needs a trust and takedown process first.

The details (install from a URL as well as a file; the curated list as a GitHub repository of entries added by
reviewed PRs) are **open question P5**.

## Open questions (owner)

None of these is decided; the options are listed for the owner, in no order of preference.

**P1 — Size budget with the plugin runtime** (+17 MB in every release build, T2a, breaks PRD-043's image < 40 MB
and binary < 30 MB, and ADR-031's image < 40 MB)
- (a) Raise the budgets (new numbers to set: e.g. image and binary goals that include the runtime).
- (b) Feature `plugins` off in the minimal musl archive (and so the image, built from it), on in the desktop builds:
  the budgets hold where they were measured.
- (c) Measure a compiler-less build first (wasmtime runtime + Pulley, or plugins precompiled elsewhere), then decide.

**P2 — Where does a plugin's origin grant come from?**
- (a) Origins the manifest declares, shown at install; a target URL outside them is refused.
- (b) The origin of the URL the user types per target (the schema field marked `location`, ADR-031 § 2.3), shown
  when the target is saved; the manifest declares none (fits a generic WebDAV / S3 plugin).
- (c) Both: the manifest declares allowed origins or patterns, and the user's URL must fall inside them.

**P3 — Which WIT world versions does the host support side by side?**
- (a) The current major and the one before (N and N-1).
- (b) The current one only (every plugin rebuilds on a major).
- (c) Every major since 1.0.

**P4 — What does removing a plugin do with its settings and secrets?**
- (a) Delete them with the plugin.
- (b) Keep them, like a module turned off (ADR-031 § 1.4), until the plugin's targets are removed.

**P5 — Distribution details**
- (a) Phase 1: a file or a URL; phase 2: a GitHub repository of entries (id, version, URL, hash, origins) added by
  reviewed PRs.
- (b) Phase 1: a file only; phase 2 decided when it starts.

## Alternatives considered

| Alternative | Why rejected |
| ----------- | ------------ |
| Extism (T1b) | +22 MB, ~20 µs per call, untyped byte buffers; its built-in HTTP allowlist ignores the port: in the spike the plugin sent the secret to another port of the granted host; a refused host call traps the whole plugin call; pins an older wasmtime. With our own host functions it adds little over components. |
| Out-of-process stdio / MCP (T1c) | No sandbox: the spike's plugin read `/etc/hostname`, reached the denied host with the secret and opened raw sockets (3 escapes). Per-OS binaries, notarisation, Gatekeeper and SmartScreen per plugin, or a runtime on every machine (Node: 49 MB RSS). |
| Rhai scripts (T1d) | Sandboxed and small (+3.4 MB), but one language with no library ecosystem (no WebDAV, S3 or OAuth client): fits recipes, not sync backends. |
| Standard `wasi:http` with a filtered handler (T3b) | Larger surface, not measured; authors' `fetch` would work unchanged, but our import is smaller and keeps the check in our code. May come later with non-Rust languages. |
| Compile at every start (T4b) / Pulley interpreter (T4c) | 40–230 ms per plugin per start; Pulley not measured (kept as the fallback if the macOS JIT entitlement is refused, and as option P1 c). |
| Runtime only in desktop builds and the image (T2b) | Owner T2a: one feature set everywhere. (P1 b reopens a narrower variant because of the size budgets.) |
| Iframe views from day one (T6b) | The bridge is unverified in any browser; forms cover settings first. |
| A PRD for the plugin host now (T7b) | No concrete plugin is wanted yet; ADR-031's built-in modules come first. |
| Plugin JavaScript in the SPA | Full trust with the user's session (the Obsidian model); rejected by the research. |

## Consequences

- **Positive**: one `.wasm` per plugin for every OS and arch; a typed, versioned contract checked at load; every
  escape probe held in the spike; plugins reuse the module registry, the settings forms and the sync engine, so
  safety rules (no lost edit, mass-delete guard) stay host code.
- **Negative**: every release binary grows by ~17 MB for a feature most users may not use, past PRD-043's and
  ADR-031's size budgets (P1); wasmtime's monthly majors mean bump work; JS / TS plugins are heavy and unverified; a
  granted origin can still receive what the plugin is handed (exfiltration is visible, not prevented).
- **Constraint**: musl static build — wasmtime's build script needs a musl C compiler (`release-portable.yml`
  already sets `CC_x86_64_unknown_linux_musl=musl-gcc`; the image builds on Alpine): verify in plugins-0. macOS
  notarised builds — cranelift writes executable memory; the hardened runtime may need the
  `com.apple.security.cs.allow-jit` entitlement: verify in plugins-0, else Pulley. Windows and aarch64 unverified.
  Host imports are the attack surface: each new import needs its own review and tests that refuse misuse.

## References

- Spike: `spikes/plugins/` (`wit/sync.wit`, `host-wasmtime`, `run.sh`)
- [[../research/plugin-tech-comparison|Plugin technology comparison]] § 2 (numbers), § 3.1, § 5 (iframe bridge), § 8
- [[../research/plugins-and-modules|Plugins and modules]] § 2 (d), (f), § 5, § Decisions
- [[ADR-031-modules-and-sync-engine|ADR-031]] § 1 (registry), § 2 (sync engine), § 3 (credentials, origins)
- [[../prd/PRD-043-rust-core|PRD-043]] success metrics (size budgets)
- Board: [[../board/plugins-0-host|plugins-0 — plugin host (gated)]]
