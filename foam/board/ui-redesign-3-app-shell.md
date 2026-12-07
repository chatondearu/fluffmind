---
title: "feat(web): app shell with vault switcher, file explorer, tabs and breadcrumb"
status: backlog
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r4a-spa-front-door, ui-redesign-0-parity-suite, ui-redesign-2-components, rust-core-user-prefs]
---

Slice UI-3 of [[../../prd/PRD-044-ui-redesign|PRD-044]] (size **L**). Epic: [[epic-ui-redesign]].

## Goal

The shell from wireframe 1 and the prototype: sidebar (vault switcher, Search, New note, Today's note, Graph, Pinned, file explorer, Tags, footer), top bar with tabs, pane header with breadcrumb, one vertical split, mobile drawer.

## Prototype reference

Match the prototype shell: `#/v/handbook/n/guides/onboarding` (sidebar, tabs, breadcrumb, footer), the vault menu (click the vault name), a row `⋯` menu, split view (`Alt`-click a note), `#/v/archive/n/index` in team mode (read-only badge), a missing note (`#/v/handbook/n/nope`), and the same note at 375px (bottom bar, drawer with its rows at the bottom). Parity items: [[epic-ui-redesign]] § App shell. The `cda-design-loop` pass puts these prototype screens and the app side by side at 375/768/1440.

## Acceptance

- [ ] **Owns the thin surfaces UI-1 added for its parity tests** (restyle them, no second implementation): the note route `pages/v/[vault]/n/[...slug].vue` (with `/notes/…` redirecting to it, `useVaultRoute.ts`), the `nav` landmark "Vault" on `VaultSidebar.vue` and its Light/Dark theme toggle + Settings link (`shell.footer`), the note title as the view's `h1`.
- [ ] A `layouts/default.vue` holds the shell; auth/lock/onboarding pages use a bare layout (no top bar).
- [ ] Vault switcher menu lists the session's vaults (PRD-043 URL `/v/<vault>/…`), shows read-only badges, "Add vault…" and "Vault settings"; single-vault mode shows name + settings only. Last note per vault remembered.
- [ ] File explorer: folder rows are buttons with `aria-expanded`; note rows are links with `aria-current="page"`; row `…` menu reachable by keyboard (not hover-only); expanded state per vault kept.
- [ ] Pinned section: pins are **per user** (PRD-044 decision 4), per vault, not written to `fluffmind.toml` or the notes. Read and written through the per-user preferences API of [[rust-core-user-prefs]] (R5c); no localStorage stand-in.
- [ ] Tabs (PRD-044 decision 5: localStorage for now): `⌘`/`Ctrl`-click opens a new tab, close buttons labelled, kept per vault in localStorage; split right (`Alt`-click, menu, button) with a closable second pane; no tabs/split below 768px.
- [ ] Sidebar collapses with `⌘\`; on mobile a drawer with focus moved in, `Esc` and scrim close it, focus returns to ☰ (`aria-expanded`).
- [ ] Mobile (< 768px), owner 2026-12-07 "mobile tout en bas": ☰, the view switch and the note `⋯` sit in a **bottom bar**; the top keeps only the title (and the pane header's breadcrumb). In the drawer, Search / New note / Today's note / Graph and the vault switcher sit at the **bottom**, under the scrolling tree; menus opened from the bar open upwards. Rendered in that order in the DOM, so the focus order matches what you see (the prototype only reorders with CSS). Parity: `shell.mobile`.
- [ ] Real phones: the shell is `100dvh` high (`100vh` fallback) so the bottom bar never sits behind the iOS Safari toolbar; the viewport meta has `viewport-fit=cover, interactive-widget=resizes-content`; the bottom bar and the drawer foot pad by `env(safe-area-inset-bottom)`, the title and drawer top by `env(safe-area-inset-top)`. **Keyboard rule**: a control pinned to the bottom stays above the on-screen keyboard (`interactive-widget=resizes-content` on Android, a `visualViewport` resize/scroll offset on iOS). Checked on an iPhone (Safari) and an Android phone (Chrome), screenshots in the PR.
- [ ] A11y: skip link, landmarks (`nav`, `main`, `aside`), one `h1` per view, route changes announced; keyboard-only walk-through: open vault → folder → note → new tab → split → close.
- [ ] One shared page container (brief § Page containers) used by the note, tag view and missing-note pages, with a pane header and left-aligned content; the board uses it without a max width. No page sets its own width or centres its content.
- [ ] `/` opens the vault's last note (or an empty state) — the static welcome page and its missing "+" button are gone.
- [ ] `cda-design-loop` at 375/768/1440 on a note, a folder-deep note and the empty state: PASS or PASS_WITH_NITS.
- [ ] **Parity tests**: this card's items and the `missing` screen in `e2e/parity/status.json` set `done: true` and pass on the `app` target (`pnpm run test:parity --grep @ui-redesign-3-app-shell`); each ticked epic checklist line names its passing test id. Includes `found.menus`, `found.dialog` and `found.toasts`, moved here from UI-2 (their tests use the vault menu, the row `⋯` menu and Rename dialog, and the note `⋯` → Copy link toast): build them from the UI-2 `Menu`, `Dialog` and `useToast`. With the mobile bottom bar, lift `FluffmindToaster` above it (DESIGN.md § toast; UI-2 puts it at the bottom centre).
- [ ] **No silent deferral**: anything in this card's prototype reference that is not shipped has a new card linked from [[epic-ui-redesign]] § Deferred work; review blocks otherwise.
- [ ] **Owner checkpoint 1**: demo of the shell next to the prototype, owner "OK" recorded in [[epic-ui-redesign]] § Owner checkpoints. UI-4…UI-9 do not start before it.
