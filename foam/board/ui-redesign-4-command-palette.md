---
title: "feat(web): command palette, quick switcher and [[ link picker"
status: in-review
priority: P1
updated: 2026-12-08
blocked_by: [rust-core-r4a-spa-front-door, ui-redesign-0-parity-suite, ui-redesign-3-app-shell]
---

Slice UI-4 of [[../../prd/PRD-044-ui-redesign|PRD-044]] (size **M**). Epic: [[epic-ui-redesign]].

PR: https://github.com/chatondearu/fluffmind/pull/189

## Goal

`⌘K` searches notes (title and content, via the Rust search API), tags and commands; `⌘O` jumps to a note; the same component picks `[[` link targets in the editor.

## Prototype reference

Match the prototype palette (`⌘K` empty, with a query such as "onbo", with `>`), quick switcher (`⌘O` with an unknown title), "Switch vault…", the link picker (slash menu → Link to note) and the tag view `#/v/handbook/tag/process`, and the palette at 375px (bottom sheet). Parity items: [[epic-ui-redesign]] § Command palette, quick switcher, tag view. The `cda-design-loop` pass compares each of these states with the app at 375/768/1440.

## Acceptance

- [x] Modes: all (`⌘K`; empty = recent notes + common commands; `>` = commands only), notes (`⌘O`, "Create note …" when nothing matches), link (inserts `[[id]]`), vaults. — `components/shell/CommandPalette.vue`, `composables/usePalette.ts`, pure list in `utils/palette.ts` (tests). Body matches come from the new `GET /api/search?q=` (`api.rs`, `Index::find`: title/id hits, then body hits with a snippet; gate class `Ui(Read)`, rows in `solo_lock.rs` / `team_mode.rs`); title and path matches show before the server answers, and Enter waits for the answer to what was typed.
- [x] Commands: new note, today's note, toggle Markdown, open graph, switch vault, split right, toggle right rail, toggle theme, snapshot now, lock (when a lock is set), invite (team admins), settings. — Plus "Add vault…" (solo owner, admins). New note is hidden on a read-only vault. "Add vault…" and "Invite people…" open `/onboarding` and `/settings/team`, the screens of UI-8 and UI-9. `⌘⇧M` toggles Markdown / Rendered.
- [x] `⌘↵` opens the result to the right; results show path or a content snippet.
- [ ] Mobile (< 768px), owner 2026-12-07 "mobile tout en bas": the palette and the quick switcher open as a full-width **bottom sheet**, the input at the bottom under the results, no keyboard-hint footer. Parity: `palette.mobile`. **Keyboard rule** (UI-3): with the on-screen keyboard open, the sheet and its input stay above the keyboard (`interactive-widget=resizes-content` on Android; on iOS the sheet is lifted by `innerHeight − visualViewport.height − visualViewport.offsetTop`, as the prototype's `fitPalette` does) and the sheet pads by `env(safe-area-inset-bottom)`. Checked on an iPhone (Safari) and an Android phone (Chrome). — Shipped (`shell.css`: bottom sheet at `bottom: var(--keyboard-inset)`, the variable UI-3's layout keeps from `visualViewport`; safe-area padding); `palette.mobile` passes on the app at 375px in Chromium. **Not yet checked on real phones** (no device in the worker): owner check at the UI-6 demo (checkpoint 2).
- [x] Tag view `/v/<vault>/tag/<tag>` (opened from tag chips, the sidebar Tags section and palette tag results): breadcrumb, `#tag` title, chip + note count, rows with path and tags, in UI-3's shared page container, left-aligned like a note (not centred).
- [x] Typing `[[` in the editor opens the link picker; the prompt-dialog link flow and the `<datalist>` in `NoteLinkBlock` are removed. — `matchLinkTrigger` / `insertWikilinkAt` (`inline-marks.ts`, tests); the editor's wikilink prompt (`[[`, toolbar, note link block) goes to the palette's link mode through `ShellInlinePrompt`, which keeps a dialog only for web-link URLs. `⌘K` in the editor is now the palette (web links: toolbar button). Checked on the app: `[[`, "release", Enter writes `[[guides/release-process]]` and typing goes on after it; Esc leaves `[[` and returns the focus to the text.
- [x] A11y: `combobox` + `listbox` + `aria-activedescendant`; focus trapped while open and restored on close; works with a screen reader (results count announced). — Reka dialog (trap, Esc, focus back to the opener), result count in a polite live region.
- [x] Search latency: results under 100 ms on a 5 000-note vault (measured, written here). — `index::tests::search_latency_on_5000_notes` (ignored test; 5 000 notes of ~2.4 KB, release build, Apple silicon, 2026-12-08): a title hit 1.5 ms, a word in every body ("process", 20 of 5 000) 8.7 ms, no hit 1.1 ms. The HTTP hop on loopback adds about 1 ms.
- [x] `cda-design-loop` at 375/768/1440 with the palette open (empty, query, commands): PASS or PASS_WITH_NITS. — **PASS_WITH_NITS** (app vs prototype, light and dark; screenshots in the PR): snippets are cut 30 characters before the match (prototype 20); the note page under the scrim is UI-5's.
- [x] Starts only after owner checkpoint 1 ([[epic-ui-redesign]] § Owner checkpoints). — Owner OK 2026-12-08 ("démo UI-3 ok").
- [x] **Parity tests**: this card's items and the `tag` and `palette` screens in `e2e/parity/status.json` set `done: true` and pass on the `app` target (`pnpm run test:parity --grep @ui-redesign-4-command-palette`); each ticked epic checklist line names its passing test id. `palette.commands` opens a solo (PIN) page and a team page in one test, which no single app instance runs (`e2e/parity/README.md` § Targets): split it into a solo part and a team part under the same item id, each running on its own instance (owner decision 2026-12-08, as `shell.vault-menu` / `settings.vault` were split admin/member in #186). The meta check "every status.json item has exactly one test" then allows one test per shape. No change to the prototype. — Items done and green on `app` / `app-team` / `app-mutates` (local run, whole suite: 128 passed): `palette.open`, `.commands-prefix`, `.commands` (`part: 'solo'` on the unlocked solo instance: no Lock now; `part: 'team'` as Ada: Invite people…; `item(…, { part })` + meta check with its own guard test), `.quick-switcher` (now `@mutates`: it creates a note), `.keyboard`, `.tag-view`, `.mobile`. `palette.modes` moved to UI-5 (orchestrator, 2026-12-08). Screens: `tag` is `done` (CI `parity-ui` on #189: no diff at 375/768/1440). `palette` differs at every width because the screenshot is the palette over the note page, which is UI-5's: the screen moved to UI-5 in `status.json` (the palette itself matches the prototype in the design-loop screenshots).
- [x] **No silent deferral**: anything in this card's prototype reference that is not shipped has a new card linked from [[epic-ui-redesign]] § Deferred work; review blocks otherwise.

Also folded in (UI-3 review follow-ups): a vault whose note list cannot load shows "Couldn't load this vault" with "Try again" instead of the empty-vault page (`useVaultNotes().error`); `useVaultNotes` fetches again when its vault getter changes without a remount (Rename… / Delete… dialogs); the sidebar's Search row opens the palette (no more tree filter). Tests: `composables/useVaultTree.test.ts`.
