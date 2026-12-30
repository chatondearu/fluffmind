# Project memory

Map of Content (MOC). Start here before product or architecture decisions.

## How to use

1. **New feature** → `foam/prd/template.md` → `foam/prd/PRD-NNN-slug.md`, link ADRs.
2. **Implementation** → `foam/plans/template.md` → `foam/plans/PLAN-NNN-slug.md`.
3. **Technical choice** → `foam/decisions/ADR-NNN-slug.md`.
4. **Kanban** → [[board/README|foam/board]]: one card per item, source of truth for status (ai-dev-kit foam-first kanban). GitHub issues stay the inbound/discussion surface.
5. **Issue catalog** (optional, read-only) → `./scripts/import-kanban.sh` refreshes [[features/shipped|shipped]] / [[features/backlog|backlog]] from GitHub issues.

## Product

- [[product/vision|Vision & positioning]]
- [[product/design-rationale|Design rationale]] (why the architecture looks like this)
- [[architecture/roadmap|Roadmap P0–P7]]

## Features

- [[features/index|Feature catalog]]
- [[features/shipped|Shipped]] (auto-generated from GitHub)
- [[features/backlog|Backlog]] (auto-generated from GitHub)

## Architecture

- [[architecture/monorepo|Monorepo layout]]
- [[architecture/vault-engine|Vault engine & Git sync]]
- [[architecture/sync-architecture|Sync architecture — portable vs hosted]] — **resume map** (diagrams, liaisons, gaps)
- [[architecture/dotenvx-env|Dotenvx env profiles]] — solo / team local / Motoko
- [[architecture/rethink-sync|Rethink: simplify sync (Rust + mesh)]] — PLAN-042 T1–T10 shipped; ADR-016…019; map [#141](https://github.com/chatondearu/fluffmind/issues/141)
- [[architecture/refactor-direction-2026-12|Refactor direction 2026-12]] — setup-cost audit + options A/B/C; owner chose **B (Rust core)** on [[board/refactor-direction|board card]] → [[decisions/ADR-021-rust-core-single-binary|ADR-021]]
- [[research/plugins-and-modules|Plugins and modules (research 2026-12)]] — decided 2026-12-13 (A1a built-in modules … A7a); plugin technology A3 decided 2026-12-14 (WASM components, [[decisions/ADR-032-plugin-runtime-wasm-components|ADR-032]])
- [[research/plugin-tech-comparison|Plugin technology comparison (spike 2026-12)]] — WASM components vs Extism vs stdio vs Rhai, measured; iframe UI bridge; decided 2026-12-14 (T1a–T7a) → [[decisions/ADR-032-plugin-runtime-wasm-components|ADR-032]] (P1–P5 decided the same day), host gated on demand ([[board/plugins-0-host|plugins-0]])
- [[research/html-pages-and-sharing|HTML pages and sharing (research 2026-12)]] — decided 2026-12-14 (H1a–H14a) and 2026-12-15 (H15b), § Decisions → [[prd/PRD-051-html-pages-and-sharing|PRD-051]], [[decisions/ADR-033-html-pages-sandbox|ADR-033]] (accepted), cards on [[board/epic-html-pages|epic-html-pages]]
- [[research/android-app|Android app (prototype 2026-12)]] — the server as a JNI library in the app, the SPA in a WebView, notes on the phone; Git is the gap, WebDAV / S3 recommended for sync; card [[board/android-prototype|android-prototype]]; 2026-12-30: publish on Google Play → [[prd/PRD-055-android-app|PRD-055]]
- Design system for UI work: root `DESIGN.md` (link, do not duplicate); the architecture rationale that used to live there is [[product/design-rationale|Design rationale]]

## Decisions (ADRs)

Index: [[decisions/index|All ADRs]]

## PRDs & plans

| PRD | Plan | Status |
| --- | ---- | ------ |
| [[prd/PRD-023-p2-auth-workspaces|PRD-023 P2 auth]] | [[plans/PLAN-023-p2-auth-workspaces|PLAN-023]] | shipped |
| [[prd/PRD-024-p3-block-editor|PRD-024 P3 editor]] | _(plan TBD)_ | shipped |
| [[prd/PRD-028-mvp-ship|PRD-028 MVP]] | _(inline in PRD)_ | shipped |
| [[prd/PRD-029-vault-sidebar-navigation|PRD-029 sidebar]] | [[plans/PLAN-029-vault-sidebar-navigation|PLAN-029]] | shipped |
| [[prd/PRD-030-editor-vault-v2|PRD-030 editor v2]] | [[plans/PLAN-030-editor-vault-v2|PLAN-030]] | shipped |
| [[prd/PRD-031-p7-distributed-workspace-lock|PRD-031 P7a lock]] | [[plans/PLAN-031-p7-distributed-workspace-lock|PLAN-031]] | shipped |
| [[prd/PRD-032-portable-solo-package|PRD-032 portable solo]] | [[plans/PLAN-032-portable-solo-package|PLAN-032]] | shipped |
| [[prd/PRD-033-github-app-installations|PRD-033 GitHub App]] | [[plans/PLAN-033-github-app-installations|PLAN-033]] | shipped |
| [[prd/PRD-034-github-repo-on-workspace-create|PRD-034 create GitHub repo]] | [[plans/PLAN-034-github-repo-on-workspace-create|PLAN-034]] | in progress |
| [[prd/PRD-042-sync-rethink|PRD-042 sync rethink]] | [[archive/plans/PLAN-042-sync-rethink|PLAN-042]] | frozen (ADR-021, owner D4) |
| [[prd/PRD-043-rust-core|PRD-043 Rust core]] | [[plans/PLAN-043-rust-core|PLAN-043]] | approved; slices R0–R8 on [[board/epic-rust-core|epic card]] |
| [[prd/PRD-044-ui-redesign|PRD-044 UI redesign]] | _(slices on the epic card)_ | draft (proposal + prototype); UI-1…UI-10 on [[board/epic-ui-redesign|epic card]], after R4a |
| [[prd/PRD-045-remote-servers|PRD-045 Remote servers]] | _(slices on the epic card)_ | approved (owner 2026-12-08); RS1…RS6 on [[board/epic-remote-servers|epic card]] |
| [[prd/PRD-046-attachments|PRD-046 Images and PDFs]] | _(slices on the epic card)_ | approved (owner 2026-12-08); A1…A4 on [[board/epic-attachments|epic card]] |
| [[prd/PRD-047-tree-move|PRD-047 Reorganise the file tree]] | _(slices on the epic card)_ | approved (owner D1a–D5a and Q1–Q5, 2026-12-09); M1a, M1b, M2, M3 on [[board/epic-tree-move|epic card]]; ADR-028 accepted |
| [[prd/PRD-048-media-rework|PRD-048 Media rework]] | [[plans/PLAN-048-media-rework|PLAN-048]] | approved (owner 2026-12-10); MR0…MR4 on [[board/epic-media|epic card]]; ADR-029 accepted |
| [[prd/PRD-049-templates|PRD-049 Note templates]] | [[plans/PLAN-049-templates|PLAN-049]] | approved (owner 2026-12-10); T1…T3 on [[board/epic-templates|epic card]] |
| [[prd/PRD-050-sync-backends|PRD-050 Sync backends (WebDAV, S3)]] | [[plans/PLAN-050-sync-backends|PLAN-050]] | shipped 2026-12-14 (PRs #325–#342); modules-0, sync-0…sync-6 `done` on [[board/epic-sync-modules|epic card]]; ADR-031 accepted |
| [[prd/PRD-051-html-pages-and-sharing|PRD-051 HTML pages and sharing]] | [[plans/PLAN-051-html-pages|PLAN-051]] | approved (maintainer 2026-12-14); viewer (Ready, #376), edit, share, bridge, storage (#377–#380) on [[board/epic-html-pages|epic card]]; [[decisions/ADR-033-html-pages-sandbox|ADR-033]] accepted 2026-12-17 |
| [[prd/PRD-052-agents-through-fluffmind|PRD-052 Agents through Fluffmind]] | _(slices on the epic card)_ | approved (owner 2026-12-15: D1–D6, R1–R2, P1–P2; no open question); A1…A10 on [[board/epic-agent-vault-access|epic card]]; [[decisions/ADR-034-agents-through-fluffmind-single-git-writer|ADR-034]] proposed |
| [[prd/PRD-053-git-snapshot-attribution|PRD-053 Git snapshot attribution]] | [[plans/PLAN-053-git-snapshot-attribution|PLAN-053]] | approved (maintainer 2026-12-16); snap-1…3 on [[board/epic-git-attribution|epic card]] (#363); [[decisions/ADR-035-snapshot-attribution|ADR-035]] proposed |
| [[prd/PRD-054-note-history-and-trash|PRD-054 Note history, restore and Recently deleted]] | [[plans/PLAN-054-note-history-and-trash|PLAN-054]] | approved (maintainer 2026-12-16: QH1–QH5; 2026-12-17: H1–H8; no open question); hist-1…6 on [[board/epic-note-history|epic card]] (#368); [[decisions/ADR-036-version-store|ADR-036]] proposed |
| [[prd/PRD-055-android-app|PRD-055 Android app on Google Play]] | [[plans/PLAN-055-android-app|PLAN-055]] | review (O1–O32 decided 2026-12-30; approval pending); android-0…11 on [[board/epic-android|epic card]]; [[decisions/ADR-037-android-library-over-jni|ADR-037]], [[decisions/ADR-038-android-release-signing|ADR-038]] proposed |

**Next / resume (2026-12-07):** direction B decided — [[board/epic-rust-core|epic Rust core]], first slice [[board/rust-core-r0-no-nested-git-init|R0]] is ready. Mesh (daemon + iroh) is frozen.

**Previous resume (before ADR-021):** [[architecture/sync-architecture|Sync architecture]] — Rust daemon + iroh decided ([[decisions/ADR-020-rust-daemon-iroh-transport|ADR-020]]); shipped [#150](https://github.com/chatondearu/fluffmind/issues/150) → [#151](https://github.com/chatondearu/fluffmind/issues/151) → [#152](https://github.com/chatondearu/fluffmind/issues/152) (packaging: portable sidecar + `sync`/`relay` compose services). PRD-034 still in progress; stretch [#28](https://github.com/chatondearu/fluffmind/issues/28). Map [#141](https://github.com/chatondearu/fluffmind/issues/141) (done). Execution status: [[board/README|foam/board]].

- PRD template: `foam/prd/template.md`
- Plan template: `foam/plans/template.md`
- Superpowers archive: `docs/superpowers/README.md`

## External

- [GitHub Project #3 — Fluffmind](https://github.com/users/chatondearu/projects/3) (legacy; status lives in `foam/board/`)
- [Milestones](https://github.com/chatondearu/fluffmind/milestones)

## Tags

`#product` `#architecture` `#deployment` `#data` `#auth`
