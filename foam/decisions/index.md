# Architecture Decision Records

#architecture

| ADR | Title | Status |
| --- | ----- | ------ |
| [[ADR-001-markdown-git-source-of-truth|ADR-001]] | Markdown + Git as note source of truth | accepted (amended by ADR-021) |
| [[ADR-002-server-side-git-sync|ADR-002]] | Server-side Git sync (single writer) | accepted (amended by ADR-021) |
| [[ADR-003-simple-git-binary|ADR-003]] | simple-git + host `git` binary | accepted (amended by ADR-021) |
| [[ADR-004-vault-engine-colocated|ADR-004]] | Vault engine in `apps/web` (for now) | superseded by ADR-021 |
| [[ADR-005-design-system-dual-entry|ADR-005]] | design-system dual entry points | accepted (visual context amended by ADR-022) |
| [[ADR-006-better-auth-workspaces|ADR-006]] | Better Auth + hybrid GitHub sync | superseded by ADR-021 |
| [[ADR-007-distributed-workspace-lock|ADR-007]] | Distributed workspace lock (PG advisory + flock) | superseded by ADR-021 |
| [[ADR-008-inline-rich-contenteditable|ADR-008]] | Contenteditable inline marks (markdown-as-you-type) | accepted |
| [[ADR-009-github-app-installations|ADR-009]] | GitHub App installations for repo access (self-host) | superseded by ADR-021 |
| [[ADR-010-mcp-workspace-tokens|ADR-010]] | MCP workspace Bearer tokens (hash-only) | accepted (amended by ADR-021) |
| [[ADR-011-agent-tokens-and-cli|ADR-011]] | Agent tokens, REST surface & CLI | accepted (amended by ADR-021) |
| [[ADR-012-workspace-content-roots|ADR-012]] | Workspace content roots (logical vault subset) | accepted (amended by ADR-021) |
| [[ADR-013-admin-dangerous-workspace-ops|ADR-013]] | Instance-admin dangerous workspace operations | superseded by ADR-021 |
| [[ADR-014-admin-github-panel|ADR-014]] | Instance-admin GitHub App panel | superseded by ADR-021 |
| [[ADR-015-instance-admin-workspace-authority|ADR-015]] | Instance-admin authority over any workspace | superseded by ADR-021 |
| [[ADR-016-live-sync-transport|ADR-016]] | Live sync transport (mesh peers, not Git) | accepted, frozen (ADR-021) |
| [[ADR-017-path-ownership-layout|ADR-017]] | Path ownership layout (writers + canonical root) | accepted, frozen (ADR-021) |
| [[ADR-018-sync-transition-dual-mode|ADR-018]] | Sync transition: dual-mode then supersede live Git | accepted, frozen (ADR-021) |
| [[ADR-019-hosted-multi-browser-coherence|ADR-019]] | Hosted multi-browser vault coherence | accepted, frozen (ADR-021) |
| [[ADR-020-rust-daemon-iroh-transport|ADR-020]] | Rust sync daemon + iroh transport (amends ADR-016) | accepted, frozen (ADR-021) |
| [[ADR-021-rust-core-single-binary|ADR-021]] | Rust core: one native binary, files-first vaults, Git as optional snapshot | accepted |
| [[ADR-022-static-design-tokens|ADR-022]] | Static Notion-derived tokens replace the MD3 seed generator (+ token lint, i18n) | accepted |
| [[ADR-023-plain-svg-graph|ADR-023]] | The graph is a plain SVG with the prototype's layout (no v-network-graph) | accepted |
| [[ADR-024-github-vault-deploy-keys|ADR-024]] | GitHub vaults: per-vault SSH deploy keys, pinned host keys | accepted |
| [[ADR-025-remote-servers-local-proxy|ADR-025]] | Remote servers through the local binary (proxy + per-device credential) | accepted |
| [[ADR-026-vault-attachments|ADR-026]] | Vault attachments: `attachments/` folder, relative Markdown links, served behind the note gate | accepted (amended by ADR-028; § 1 superseded by ADR-029) |
| [[ADR-027-native-desktop-window|ADR-027]] | Desktop mode opens a native window (system WebView in the same binary, feature `window`) | accepted |
| [[ADR-028-link-rewrite-on-move|ADR-028]] | A move or rename rewrites the links that pointed to it, vault-wide, losslessly, under one lock | accepted (amended by ADR-029) |
| [[ADR-029-attachments-next-to-notes|ADR-029]] | Attachments next to their notes (`<folder>/attachments/`), shown and movable in the tree, embed or link | accepted |
| [[ADR-030-codemirror-markdown-source-view|ADR-030]] | CodeMirror 6 for the Markdown source view only (lazy chunk, never in editor-blocks) | accepted |
| [[ADR-031-modules-and-sync-engine|ADR-031]] | Built-in modules (registry, enablement, schema settings) and one sync engine for WebDAV and S3 | accepted 2026-12-14 (§ 1.1 amended by ADR-032) |
| [[ADR-032-plugin-runtime-wasm-components|ADR-032]] | Third-party plugins run as WASM components (wasmtime + our WIT world), plugged into the module registry | accepted (T1a–T7a, P1–P5); implementation gated on demand |
| [[ADR-033-html-pages-sandbox|ADR-033]] | Vault HTML runs in an app-origin iframe sandboxed without `allow-same-origin`, with the same sandbox on the response CSP. A public page runs at a single-use view id, not on the long-lived token | accepted 2026-12-17 (H1a–H14a 2026-12-14, H15b 2026-12-15) |
| [[ADR-034-agents-through-fluffmind-single-git-writer|ADR-034]] | Agents read and write project docs through Fluffmind (the binary's CLI first, MCP kept); Fluffmind is the single Git writer: process lock per vault folder, owner-claimed writer marker per branch, conditional writes, client outbox, PR check on the mapped folder, opt-in local agent service | proposed (all choices decided by the owner 2026-12-15, PRD-052 D1–D6; accepted after the pilot) |
| [[ADR-035-snapshot-attribution|ADR-035]] | Snapshots commit one group per author (instance as committer, `Co-authored-by` for shared paths) after that author's 5 min pause, with a generated message and `Fluffmind-Vault` / `Fluffmind-Via` trailers; amends ADR-021 § 4 | proposed (maintainer 2026-12-16, PRD-053) |
| [[ADR-036-version-store|ADR-036]] | Note versions (one per author editing session, the ADR-035 clock shared) and the trash live in a per-instance `<data dir>/history.db`, content-addressed; trash before every delete; restores are conditional writes; retention per vault; agent tools `list_versions` / `restore_version`; amends ADR-021 § 6 | proposed (maintainer 2026-12-16/17, PRD-054) |
| [[ADR-037-android-library-over-jni|ADR-037]] | Android: the Rust server as a library in the app process (small hand-written JNI), the SPA in a WebView on an always-locked loopback server, no Git on the phone; several local vaults and remote servers (online only); permissions `INTERNET` + `FOREGROUND_SERVICE`; unsaved remote text kept on the phone; amends ADR-031 § 1.2 and ADR-025 § 7 (Android only) | proposed (PRD-055) |
| [[ADR-038-android-release-signing|ADR-038]] | Android signing: the maintainer's app signing key (sops / age, in a private repository, to Play through PEPK) signs the APK on their machine only; CI signs the Play bundle with a separate upload key in an approved, protected job | proposed (PRD-055 O17–O20 and O29–O31 decided) |

"Superseded" ADRs describe the v1 code that [[../plans/PLAN-043-rust-core|PLAN-043]] slice R8 deleted (kept for history). "Frozen" ADRs describe code kept in the tree but not developed (owner D4).

Template: [[ADR-template|ADR-template]]

Distilled from `DESIGN.md`, P0–P2 implementation, P7a lock design, and `docs/superpowers/` specs.
