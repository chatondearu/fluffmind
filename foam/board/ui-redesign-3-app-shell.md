---
title: "feat(web): app shell with vault switcher, file explorer, tabs and breadcrumb"
status: backlog
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r4a-spa-front-door, ui-redesign-2-components]
---

Slice UI-3 of [[../../prd/PRD-044-ui-redesign|PRD-044]] (size **L**). Epic: [[epic-ui-redesign]].

## Goal

The shell from wireframe 1 and the prototype: sidebar (vault switcher, Search, New note, Today's note, Graph, Pinned, file explorer, Tags, footer), top bar with tabs, pane header with breadcrumb, one vertical split, mobile drawer.

## Prototype reference

Match the prototype shell: `#/v/handbook/n/guides/onboarding` (sidebar, tabs, breadcrumb, footer), the vault menu (click the vault name), a row `⋯` menu, split view (`Alt`-click a note), `#/v/archive/n/index` in team mode (read-only badge), a missing note (`#/v/handbook/n/nope`), and the same note at 375px (drawer). Parity items: [[epic-ui-redesign]] § App shell. The `cda-design-loop` pass puts these prototype screens and the app side by side at 375/768/1440.

## Acceptance

- [ ] A `layouts/default.vue` holds the shell; auth/lock/onboarding pages use a bare layout (no top bar).
- [ ] Vault switcher menu lists the session's vaults (PRD-043 URL `/v/<vault>/…`), shows read-only badges, "Add vault…" and "Vault settings"; single-vault mode shows name + settings only. Last note per vault remembered.
- [ ] File explorer: folder rows are buttons with `aria-expanded`; note rows are links with `aria-current="page"`; row `…` menu reachable by keyboard (not hover-only); expanded state per vault kept.
- [ ] Pinned section: pins are **per user** (PRD-044 decision 4), per vault, not written to `fluffmind.toml` or the notes. Needs a per-user store in the Rust core: before starting, check the Rust-core epic has it, else ask the owner to add it there (no localStorage stand-in).
- [ ] Tabs (PRD-044 decision 5: localStorage for now): `⌘`/`Ctrl`-click opens a new tab, close buttons labelled, kept per vault in localStorage; split right (`Alt`-click, menu, button) with a closable second pane; no tabs/split below 768px.
- [ ] Sidebar collapses with `⌘\`; on mobile a drawer with focus moved in, `Esc` and scrim close it, focus returns to ☰ (`aria-expanded`).
- [ ] A11y: skip link, landmarks (`nav`, `main`, `aside`), one `h1` per view, route changes announced; keyboard-only walk-through: open vault → folder → note → new tab → split → close.
- [ ] One shared page container (brief § Page containers) used by the note, tag view and missing-note pages, with a pane header and left-aligned content; the board uses it without a max width. No page sets its own width or centres its content.
- [ ] `/` opens the vault's last note (or an empty state) — the static welcome page and its missing "+" button are gone.
- [ ] `cda-design-loop` at 375/768/1440 on a note, a folder-deep note and the empty state: PASS or PASS_WITH_NITS.
