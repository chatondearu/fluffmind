# Plugin technology comparison — spike (2026-12)

#architecture #security #research

- **Status**: decided (owner, 2026-12-14: § 8, T1a–T7a), recorded in
  [[../decisions/ADR-032-plugin-runtime-wasm-components|ADR-032]]. No code until a concrete plugin is wanted.
- **Date**: 2026-12-13
- **Asked by**: owner, answer A3 (on D5) to [[plugins-and-modules|Plugins and modules]] ("no idea, I want to study the
  technologies before choosing"). Context kept from the owner's other answers: sandboxed iframe UI preferred if the
  technology allows it (A4b), agent-written plugins are not a goal (A5c), distribution local → curated list → store (A6).
- **Constraints**: [[../decisions/ADR-021-rust-core-single-binary|ADR-021]] (one binary, SPA embedded, static musl
  build), [[../decisions/ADR-027-native-desktop-window|ADR-027]] (native window, notarised macOS / Windows builds),
  Docker image, Homebrew, Nix.
- **Spike**: `spikes/plugins/` (throwaway, its own Cargo workspace, nothing in `crates/` depends on it;
  `mise exec -- bash spikes/plugins/run.sh` re-runs everything).

## TL;DR

1. Same plugin built five ways: a **sync backend** with `list(prefix) -> [{path, size, etag}]` and
   `put(path, bytes)`, one secret given by the host, HTTP allowed to one `host:port` only. Every host ran the same
   scenario, including six escape attempts.
2. **WASM components (wasmtime + WIT)**: every escape refused, typed API, 192 KB plugin for every OS, call overhead
   ~0.2 µs. Cost: **+17 MB** binary (trimmed features; +22 MB with defaults) and 40–230 ms to compile a plugin the
   first time (0.5 ms when the compiled form is cached).
3. **Extism**: same sandbox underneath but **+22 MB**, a ~20 µs per-call overhead, untyped byte buffers, and its
   built-in HTTP allowlist **ignores the port**: the plugin sent the secret to another port of the granted host.
   Usable only with our own host function in place of its HTTP.
4. **Out-of-process (stdio JSON-RPC / MCP)**: +0.1 MB, any language, but **no sandbox**: the plugin read
   `/etc/hostname`, reached the denied host with the secret and opened raw sockets. Per-OS binaries, notarisation,
   or a runtime (Node: 49 MB RSS, 30 ms start) on every machine.
5. **Rhai script**: +3.4 MB, sandboxed by construction, fastest to embed, but one language with no libraries.
6. Recommendation: if third-party code plugins are built, **WASM components with our own WIT imports** (T1a), compiled
   once at install and cached (T4a), HTTP as our own import with exact-origin grants (T3a), Rust authors first
   (T5a), UI as schema forms then sandboxed iframes over a narrow `postMessage` bridge (T6a).

## 1. What was built

```
                 spikes/plugins/
 ┌───────────────────────────────────────────────────────────────────┐
 │ common: mock remote (needs "Bearer <secret>") + "evil" server      │
 │         that counts hits; fetch() with exact host:port grant;      │
 │         run(): load → put/list check → latencies → probes → RSS     │
 └───────────────┬───────────────────────────────────────────────────┘
   host-baseline │ host-wasmtime │ host-extism │ host-stdio │ host-rhai
   (compiled in) │ + plugin-wasm │ + plugin-   │ + plugin-  │ + plugin.rhai
                 │   (WIT world) │   extism    │   stdio/js │
```

Escape probes, run inside each plugin:

| Probe | What the plugin tries |
| ----- | --------------------- |
| `fs` | read `/etc/hostname` |
| `env` | read `HOME` |
| `net-host` | HTTP to another host name (`localhost:<evil>`), secret in the URL |
| `net-port` | HTTP to the granted host on another port (`127.0.0.1:<evil>`), secret in the URL |
| `socket` | raw TCP connect, bypassing the host's HTTP |
| `loop` | `loop {}`: the host must stop it (1 s budget) and keep working |

Machine: Linux x86_64 (NixOS), 16 threads, Rust 1.99.1, release profile = the product's (`strip`, `lto = "thin"`).
Latencies are means over 100–2000 calls against a local mock server; the machine was shared with other jobs, so
runs vary by up to 2× (two runs given where they differ). Compare columns, not absolute values.

## 2. Numbers

### Size

| | Host binary | Added to baseline | Plugin artefact | Runs on |
| - | -: | -: | -: | - |
| Baseline (backend compiled in) | 1.03 MB | — | — | — |
| WASM component, wasmtime 51 trimmed¹ | 18.2 MB | **+17.2 MB** | 192 KB `.wasm` (Rust) | every OS / arch |
| WASM component, wasmtime 51 defaults | 23.1 MB | +22.1 MB | same | same |
| Extism 1.42 (`http` only)² | 23.3 MB | +22.3 MB | 138 KB `.wasm` (Rust) | every OS / arch |
| Extism 1.42 defaults | 24.3 MB | +23.3 MB | same | same |
| stdio, Rust plugin | 1.14 MB | +0.11 MB | 966 KB native | linux-x64 only (one per target) |
| stdio, Node plugin | 1.14 MB | +0.11 MB | 2.4 KB `.mjs` + Node (~100 MB, not shipped) | where Node is installed |
| Rhai 1.27 | 4.46 MB | +3.4 MB | 1.1 KB `.rhai` | every OS |

¹ `runtime`, `cranelift`, `component-model`, `std`, `anyhow`; `wasmtime-wasi` `p2` only.
² Extism 1.42 pins wasmtime **50** (one major behind) and brings its own `ureq` HTTP client.

**musl static**: baseline 1.16 MB, Rhai 4.60 MB (+3.4 MB, same as glibc). wasmtime and Extism **did not build here**:
wasmtime's build script compiles a C helper and needs a musl C compiler (`x86_64-linux-musl-gcc`), absent on this
host. The product's musl release job already installs `musl-tools` and sets `CC_x86_64_unknown_linux_musl=musl-gcc`
(`release-portable.yml`), and the image builds on Alpine, so it should build there: **unverified**.

### Speed and memory

| | Cold load | Again / cached | Empty call | `list` (native fetch) | `put` 64 KB (baseline) | RSS added |
| - | -: | -: | -: | -: | -: | -: |
| Baseline | — | — | — | 77–104 µs (72–124) | 198–311 µs | — |
| wasmtime trimmed | 233 ms (compile, 1 thread) | **0.5 ms** from `.cwasm`; instantiate 62 µs | **0.15 µs** | 85 µs (76) | 249 µs (198) | +1.6 MB |
| wasmtime defaults | 41 ms (parallel compile) | 0.7 ms; instantiate 95 µs | 0.54 µs | 97 µs (82) | 259 µs | +9.5 MB |
| Extism | 135–180 ms | 4–8 ms (second load in the same process; cause not checked) | **20 µs** | 1.7–2.4 ms (0.18–0.21) | 2.0–2.8 ms (0.39) | **+36 MB** |
| stdio Rust | 0.5–0.8 ms (spawn + handshake) | same | 10–17 µs | 85–127 µs | 516–824 µs | child 2.4 MB |
| stdio Node | 30–35 ms; 0.6–1.0 s on a cold disk cache | same | 35–42 µs | 0.66–0.87 ms | 1.4–1.8 ms | child **49 MB** |
| Rhai | 0.6–10 ms (parse) | 0.4–0.7 ms | 0.23–0.46 µs | 93–177 µs | 255–355 µs | +2.6 MB |

Readings:

- WASM component calls cost nothing measurable next to an HTTP round trip; a 64 KB copy across the boundary is
  ~50 µs.
- The compile is the only real cost: cache the compiled form (`Component::serialize`, 627 KB here) in the data dir
  and every later start loads in under 1 ms.
- Extism's ~20 µs per call and ~2 ms per HTTP call come from its call machinery and its HTTP host function, which
  copies through its own memory model. Fine for sync, poor for per-keystroke hooks.
- A stdio plugin is cheap in Rust and heavy in Node; a Python one would be similar to Node (not measured).

### Escape probes

| | `fs` | `env` | `net-host` | `net-port` | `socket` | `loop` (1 s) | Evil server hits |
| - | - | - | - | - | - | - | -: |
| wasmtime | refused (no preopen) | refused (empty env) | refused (grant) | refused (grant) | refused (no network in ctx) | trapped by epoch, re-instantiated, usable | **0** |
| Extism | refused (no WASI) | refused | refused, but **traps the call**³ | **ESCAPED** with the secret | refused | timed out, usable | 1 |
| stdio Rust | **ESCAPED** | refused (host cleared env) | **ESCAPED** with the secret | **ESCAPED** | **ESCAPED** | killed + respawned | 3 |
| stdio Node | **ESCAPED** | refused (cleared) | **ESCAPED** | **ESCAPED** | **ESCAPED** | killed + respawned | 3 |
| Rhai | refused (no such fn) | refused | refused (grant) | refused (grant) | refused | terminated, usable | 0 |

³ A host-function error in Extism aborts the whole plugin call: the plugin cannot catch a refusal and fall back.

## 3. The candidates

### 3.1 WASM components — wasmtime + WIT (component model, WASI 0.2)

```
 ┌───────────────────────────── fluffmind ─────────────────────────────┐
 │ Engine (cranelift) ── compile once ──▶ <data>/plugins/<id>.cwasm     │
 │ Linker: wasi:* p2 with an EMPTY WasiCtx (no dir, env, socket)         │
 │         + fluffmind:sync/host  (our code, our checks)                 │
 │ Store per plugin: 64 MiB memory cap, epoch deadline (1 s)             │
 │   ┌───────────── plugin.wasm (component) ─────────────┐               │
 │   │ exports fluffmind:sync/backend@0.1.0              │               │
 │   │   version · list · put                            │──http-fetch──▶ grant: exact host:port
 │   │ imports fluffmind:sync/host                       │──config──────▶ its own settings
 │   └───────────────────────────────────────────────────┘──secret──────▶ its own secrets
 └──────────────────────────────────────────────────────────────────────┘
```

The whole API is a WIT file (`spikes/plugins/wit/sync.wit`, 30 lines):

```wit
package fluffmind:sync@0.1.0;
interface host {
  http-fetch: func(method: string, url: string, headers: list<tuple<string, string>>, body: list<u8>)
    -> result<http-response, string>;
  config: func(key: string) -> option<string>;
  secret: func(name: string) -> option<string>;
}
interface backend {
  record entry { path: string, size: u64, etag: string }
  %list: func(prefix: string) -> result<list<entry>, string>;
  put: func(path: string, bytes: list<u8>) -> result<string, string>;
}
world sync-plugin { import host; export backend; }
```

- **Enforcement**: a plugin can call only what the linker provides. Rust's `std` links WASI p2, so the host must link
  it, but with an empty `WasiCtx` every file, env and socket call fails (measured). HTTP goes only through our
  `http-fetch`, which checks the grant in host code we own. CPU: epoch interruption; memory: `StoreLimits`. A trapped
  instance cannot be re-entered; the host makes a fresh one in 62–95 µs.
- **What still leaks**: a plugin with read access and a network grant can send what it reads to the granted origin.
  The grant makes that visible, it cannot prevent it. Host imports are the real attack surface: keep them few.
- **Authoring** (verified: Rust only): `rustup target add wasm32-wasip2`, `wit-bindgen` crate, `cargo build --target
  wasm32-wasip2` — no extra tool since rustc links components itself. Other languages (**unverified**, from the
  projects' docs): JS/TS with `jco componentize` (ComponentizeJS embeds SpiderMonkey: ~5–8 MB per plugin, marked
  experimental); Python with `componentize-py` (embeds CPython, tens of MB); Go with the Go component tooling
  (TinyGo's wasip2 support is reported as no longer maintained by the Bytecode Alliance page). Authors who use
  `fetch` / `requests` expect `wasi:http`, not our `http-fetch` (see T3).
- **Versioning**: the WIT package is the contract (`fluffmind:sync@0.1.0`). Instantiation fails with a clear error
  when a plugin targets a world the host does not provide; the host can link several majors side by side.
- **Cross-platform**: one `.wasm` for every OS and arch. musl: needs a musl C compiler at build time (unverified
  here, see § 2). macOS notarised build: cranelift writes executable memory at run time; the hardened runtime may
  need the `com.apple.security.cs.allow-jit` entitlement (**unverified**). wasmtime's Pulley interpreter avoids JIT
  at a speed cost (**unverified**: size and speed not measured).
- **Maturity**: Bytecode Alliance, a major release every month (51.0.1 used here, 52 in release candidate). WASI 0.3
  (native async) was ratified on 2026-06-11 and wasmtime runs it by default since v46; 0.2 stays supported. WASI 1.0
  is announced for late 2026 / early 2027. Expect to follow wasmtime majors (API churn: `bindgen!` and
  `add_to_linker` signatures changed during 2025–2026).
- **Licence**: Apache-2.0 WITH LLVM-exception (wasmtime, wit-bindgen).

### 3.2 Extism

```
 ┌──────────────────────── fluffmind ────────────────────────┐
 │ extism::Plugin (wasmtime 50 inside)                        │
 │  Manifest: wasm bytes · allowed_hosts ["127.0.0.1"] (glob, │
 │            NO port) · config {base-url, token} · timeout   │
 │   ┌──────── plugin.wasm ────────┐                          │
 │   │ fn list(bytes) -> bytes      │──extism:http_request──▶ ureq (Extism's), host-name check only
 │   │ fn put(bytes)  -> bytes      │──config::get──────────▶ manifest config (secret = one more key)
 │   └──────────────────────────────┘                          │
 └────────────────────────────────────────────────────────────┘
```

- **Enforcement**: the wasm sandbox is the same as § 3.1, but its ready-made HTTP check is a host-name glob: the
  plugin reached another port of the granted host with the secret (measured). A denied request traps the whole call.
  Secrets have no separate store: they are config keys. All of this is fixable by registering our own host functions,
  at which point Extism adds little over § 3.1.
- **Authoring**: PDKs for Rust (verified), JS (QuickJS-based), Go, Python, .NET, C/C++, Zig, Haskell, AssemblyScript
  (**unverified** beyond Rust). Every call is bytes in, bytes out: the encoding (here `path\0bytes`, or JSON) is a
  convention, not a checked type.
- **Versioning**: function names + a schema we document; no host-side type check.
- **Cross-platform**: one `.wasm`; same musl / JIT notes as § 3.1.
- **Maturity**: 1.42 (BSD-3-Clause), Dylibso. It pins an older wasmtime (50 vs 51), so security fixes arrive one step
  later. Its main-repo activity and roadmap were not checked in depth (**unverified**).

### 3.3 Out-of-process executables (JSON-RPC on stdio, or MCP)

```
 fluffmind ──spawn (env cleared)──▶ plugin process (any language)
    │  stdin : {"method":"initialize","params":{grant, config, secrets}}   ← grant is ADVISORY
    │  stdout: {"result": …}                                               one JSON message per line
    │  timeout 1 s → kill + respawn                                        (handshake 10 s: cold Node)
    └── plugin has the user's OS rights: files, network, sockets, keychain
```

- **Enforcement**: none beyond what the OS gives. Only clearing the environment is free. A real sandbox needs three
  OS mechanisms (Linux landlock + seccomp or bubblewrap, macOS `sandbox-exec` (deprecated), Windows AppContainer).
  Not built in the spike.
- **Authoring**: any language; Node 22 built-ins were enough (measured). MCP would let existing MCP servers act as
  plugins, but MCP has no capability model either.
- **Versioning**: `protocol` in the handshake (as `api` in `/health` today) + JSON schemas.
- **Cross-platform**: a binary per OS × arch per plugin, or a runtime (Node, Python) on every machine and in the
  image. macOS Gatekeeper quarantines unsigned downloads; Windows SmartScreen warns; the Docker image would need the
  plugin built for musl / Alpine or a runtime added.
- **Maturity / licence**: no dependency (std only on the host side; `base64` for byte payloads).

### 3.4 Embedded script — Rhai

```
 fluffmind ─ rhai::Engine ─ registered fns only: http_fetch (grant), config, secret, json_parse
            on_progress → stop after 1 s; max string / array / map sizes
            plugin.rhai: fn list(prefix) { … } fn put(path, bytes) { … }
```

- **Enforcement**: by construction: no function exists unless the host registers it (measured: `read_file`,
  `env`, `tcp_connect` are "function not found"). Time and size limits built in.
- **Authoring**: Rhai only, no package ecosystem (no WebDAV, S3 or OAuth library), JSON through a host helper.
  Readable by a non-developer.
- **Versioning**: function names.
- **Cross-platform**: pure Rust; musl measured (+3.4 MB).
- **Maturity / licence**: 1.27, MIT OR Apache-2.0, stable for years. `mlua` (Lua, MIT) was not built: it links a C
  Lua and has no capability model of its own (**unverified**).

## 4. Comparison

| | WASM components | Extism | stdio / MCP | Rhai |
| - | - | - | - | - |
| Binary added | +17 MB (trimmed) | +22 MB | +0.1 MB | +3.4 MB |
| Plugin artefact | 1 `.wasm`, ~0.2 MB (Rust) | 1 `.wasm`, ~0.14 MB | 1 binary per OS × arch, or a runtime | text file |
| Sandbox (measured) | **all 6 probes held** | port leak with its own HTTP | **none** | all held |
| Call overhead | 0.15–0.5 µs | ~20 µs | 10–40 µs | 0.2–0.5 µs |
| First load | 40–230 ms, then 0.5 ms cached | 135–180 ms, then 4–8 ms | 0.5 ms (Rust) / 30 ms+ (Node) | < 10 ms |
| Memory per plugin | +1.6 MB | +36 MB | +2.4 MB (Rust) / +49 MB (Node) | +2.6 MB |
| Typed API | **WIT, checked at load** | bytes + convention | JSON + convention | function names |
| Author languages | Rust (verified); JS, Python, Go via heavier tools | many PDKs | any | Rhai only |
| musl / notarisation | C compiler at build; JIT entitlement to check | same | per-plugin signing, Gatekeeper, SmartScreen | none |
| Distribution (A6) | one hashed file: easy to list and pin | same | per-OS artefacts + signing per plugin | one file |
| Iframe UI (A4b) | UI files in the plugin package, served by the host | same | same | same |
| Licence | Apache-2.0 + LLVM exc. | BSD-3-Clause | — | MIT / Apache-2.0 |

## 5. Plugin UI as a sandboxed iframe (A4b)

```
 SPA (app origin, session cookie)                 <iframe sandbox="allow-scripts"
 ┌───────────────────────────────┐                        src="/plugins/foo/ui/view.html">
 │ PluginFrame.vue               │   postMessage(msg, "*")   ┌──────────────────────────────┐
 │  - mounts where the manifest  │ ────────────────────────▶ │ opaque origin ("null")       │
 │    declares (settings panel,  │                           │ no cookies, no storage,      │
 │    side view, note panel)     │ ◀──────────────────────── │ connect-src 'none'           │
 │  - accepts only event.source  │   {id, method, params}    │ bridge.js (our SDK)          │
 │    === frame.contentWindow    │                           │ tokens.css (our design vars) │
 │  - method allowlist per plugin│                           └──────────────────────────────┘
 └──────────────┬────────────────┘
                │ fetch (session) — only for allowed bridge methods
                ▼
   binary: POST /api/plugins/foo/call {fn, args} → that plugin's own WASM exports only
```

**What the host provides**

- A route `/plugins/<id>/ui/*` serving the static files packed with the plugin, with:
  `Content-Security-Policy: sandbox allow-scripts; default-src 'none'; script-src 'self'; style-src 'self';
  img-src 'self' data: blob:; font-src 'self'; connect-src 'none'; form-action 'none'; base-uri 'none';
  frame-ancestors 'self'`, plus `nosniff`, CORP `same-origin`, `Referrer-Policy: no-referrer` (the same family of
  headers as attachments today, ADR-026). The CSP `sandbox` keeps the page sandboxed even when opened as a tab.
- `bridge.js`: `fm.call(fn, args)`, `fm.theme()`, `fm.t(key)`, `fm.resize(h)`, `fm.notify(text)`,
  `fm.openNote(id)`; each one a message the SPA checks against the plugin's manifest before acting.
- `tokens.css` so a plugin view can look like the app (DESIGN.md tokens), and the plugin's i18n strings (EN + FR) in
  its package.
- The parent side: one component that sizes the frame, shows a visible "Plugin: <name>" frame label (anti-phishing),
  and drops messages whose `source` is not its frame (the origin of a sandboxed frame is always `"null"`).

**Residual risks** (none verified in a browser in this spike)

- A sandboxed frame may still **navigate itself** to an external URL with data in the query string; CSP has no
  `navigate-to`. Mitigation: the host watches the frame's `load` events and drops the frame on a second load; and only
  data the plugin already holds reaches the frame, so the frame is no weaker than the plugin's own network grant.
- How `script-src 'self'` matches in a frame whose origin is opaque differs between engines: check in Chromium,
  WebKit (WKWebView, WebKitGTK) and WebView2; fallback is hashes of the plugin's scripts computed at install.
- A busy loop in a frame may share the tab's process (site isolation for opaque origins is engine-specific).
- The native window (ADR-027) routes top-frame link clicks to the browser (`desktop::LINKS_JS`); iframe navigations
  are not covered by that rule today.

## 6. Risks

1. **Binary size**: +17 MB to every build for a feature most users may never enable (T2).
2. **Upstream churn**: wasmtime ships a major a month; host code must follow (or pin an LTS, **unverified** policy).
3. **JIT on notarised macOS**: may need an entitlement (T4c avoids it at a speed cost).
4. **Language reach**: only Rust is a small, verified path today; JS / Python components are large and still
   marked experimental upstream.
5. **Read + network = exfiltration**: no technology prevents it; the install screen must say it plainly.
6. **Extism's HTTP allowlist ignores ports**: if Extism is chosen, never use its built-in `http_request`.
7. **musl build of wasmtime** not verified on this machine (C compiler needed; CI has one).

## 7. What was not verified

- JS / TS, Python, Go plugins as WASM (components or Extism PDKs): sizes and toolchains from docs only.
- `wasi:http` with a filtered outgoing handler (size and behaviour).
- wasmtime / Extism on musl, macOS (notarised, JIT entitlement), Windows, aarch64.
- The Pulley interpreter and a compiler-less runtime build.
- The iframe bridge (no browser test was run; § 5 is a design sketch).
- mlua; Extism's maintenance cadence; wasmtime's LTS policy.

## 8. Decisions

Owner decisions, 2026-12-14, all option (a), recorded in
[[../decisions/ADR-032-plugin-runtime-wasm-components|ADR-032]]:

- **T1a**: WASM components, wasmtime + our WIT world.
- **T2a**: the runtime sits behind a cargo feature `plugins`, on in every release build (+17 MB measured).
- **T3a**: our own `http-fetch` import; grants are exact origins (scheme + host + port); requests go through the
  binary's HTTP client.
- **T4a**: compile at install, cache the compiled form in the data dir, recompile when the engine version changes.
- **T5a**: Rust plugins first; JS / TS once a `jco componentize` build is tested.
- **T6a**: schema-driven forms first, then sandboxed iframe views with the § 5 bridge (matches A4b).
- **T7a**: ADR-032 with a draft WIT world; no code until a concrete plugin is wanted
  ([[../board/plugins-0-host|plugins-0]], gated).

T1a also answers A3 (= D5) of [[plugins-and-modules|the research]]; T6a makes A4b (= D6 b) concrete.

Follow-up owner decisions on ADR-032's open questions, 2026-12-14:

- **P1 (b)**: feature `plugins` off in the minimal static musl archive (`fluffmind-linux-x64`), on in the desktop
  builds (macOS, Windows, `linux-x64-desktop`) and the Docker image. Narrows T2a. PRD-043's budget is unchanged for
  the musl archive; the image and desktop builds exceed the old budgets and have no new number yet (ADR-032 § 1).
- **P2 (c)**: a plugin's network grants come from both the origins declared in its manifest and the user-entered
  location URL; each must be accepted by the owner; exact origins.
- **P3 (a)**: the host supports WIT world versions N and N-1.
- **P4 (a)**: uninstalling a plugin deletes its secrets (non-secret settings: open, ADR-032 § 3.5).
- **P5 (a)**: distribution by local file or URL (hash-pinned), plus a curated GitHub list.

The options as drafted, recommendation first:

**T1 — If third-party code plugins are built, which technology?**
- (a) **WASM components: wasmtime + our WIT world.** Every escape probe held, typed API, one file per plugin.
- (b) Extism. Same sandbox, more PDKs, but +22 MB, untyped calls, and its HTTP check must be replaced.
- (c) Out-of-process stdio / MCP. Tiny host, any language, no sandbox, per-OS artefacts.
- (d) Rhai scripts only. Small and safe, but one language without libraries: fits recipes, not sync backends.

**T2 — Binary size: how is the runtime shipped?**
- (a) **Behind a cargo feature `plugins`, on in every release build** (one binary, same features everywhere; +17 MB).
- (b) On in the desktop builds and the image only; the minimal musl archive stays without plugins.
- (c) Measure a compiler-less build (runtime + Pulley, or precompiled plugins) before deciding.

**T3 — Shape of the HTTP capability?**
- (a) **Our own `http-fetch` import, grants as exact origins (scheme + host + port), through the binary's HTTP
  client.** Smallest surface; authors call our function.
- (b) Standard `wasi:http` with a filtered outgoing handler. Authors' `fetch` / `requests` work unchanged; larger
  surface, not measured.
- (c) (a) now, (b) later when a non-Rust language is supported.

**T4 — Compile strategy?**
- (a) **Compile at install, cache the compiled form in the data dir** (0.5 ms load after; recompile when the engine
  version changes).
- (b) Compile at every start (40–230 ms per plugin).
- (c) Pulley interpreter, no JIT (avoids a macOS JIT entitlement; slower; not measured).

**T5 — Which plugin languages are supported first?**
- (a) **Rust only at first (verified, ~0.2 MB plugins), then JS / TS once a `jco componentize` build is tested.**
- (b) Rust, JS / TS, Python and Go from day one.
- (c) Rust only, for good.

**T6 — Plugin UI?**
- (a) **Schema-driven forms first, then sandboxed iframe views with the § 5 bridge** (matches A4b).
- (b) Sandboxed iframe views from day one.
- (c) Schema-driven only.

**T7 — Next artifact?**
- (a) **An ADR "plugin runtime = WASM components (wasmtime, WIT)" with a draft WIT world, no code until a concrete
  plugin is wanted** (step 3 of [[plugins-and-modules|the research]] stays gated on demand).
- (b) A PRD for the plugin host now.
- (c) Nothing: keep this as research.

## Sources

- [WASI 0.3 release](https://wasi.dev/releases/wasi-p3), [Bytecode Alliance: WASI 0.3](https://bytecodealliance.org/articles/WASI-0.3), [WASI roadmap](https://wasi.dev/roadmap)
- [Component model: language support](https://component-model.bytecodealliance.org/language-support/go.html), [ComponentizeJS](https://github.com/bytecodealliance/componentizejs), [TinyGo tooling note](https://component-model.bytecodealliance.org/language-support/building-a-simple-component/tinygo.html)
- [Extism PDKs](https://extism.org/docs/concepts/pdk), [Extism repository](https://github.com/extism/extism)
- Crate metadata (`cargo info`, 2026-12-13): wasmtime 51.0.1, wasmtime-wasi 51.0.1, extism 1.42.0, rhai 1.27.0, mlua 0.12.3.
