---
title: "feat(design-system): restyle primitives and add menu, toast, segmented control"
status: in-review
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r4a-spa-front-door, ui-redesign-0-parity-suite, ui-redesign-1-tokens]
---

Slice UI-2 of [[../../prd/PRD-044-ui-redesign|PRD-044]] (size **M**). Epic: [[epic-ui-redesign]]. PR: [#184](https://github.com/chatondearu/fluffmind/pull/184).

## Goal

One set of components (in `components.ts`, never `index.ts` — ADR-005) that every screen and `packages/editor-blocks` use: no more one-off buttons, inputs, dialogs or feedback text.

## Prototype reference

Match the prototype's buttons, fields, segmented control, tabs, menus (vault and `⋯` menus), dialogs (Rename, Delete, Invite people, Create agent token) and toasts. Parity items: [[epic-ui-redesign]] § Foundations (UI-2 lines). The `cda-design-loop` pass compares the components demo route with those prototype dialogs and menus.

## Acceptance

- [x] Button variants primary / secondary / ghost / danger (+ danger-fill inside confirm dialogs); `IconButton` requires a label and shows a tooltip. — `Button.vue` (+ `as-child` for links), `IconButton.vue` (`label` required, Reka tooltip).
- [x] Field, Select, Checkbox, Radio group with label, help and error text (`aria-describedby`, `aria-invalid`). — `Field.vue` behind `TextField` / `TextArea` / `Select`; `Checkbox.vue`; new `RadioGroup.vue` (native radios). Settings → Appearance uses `RadioGroup`.
- [x] New: `Menu` (Reka `DropdownMenu`, keyboard), `Toast` (`role="status"` / `alert`), `SegmentedControl` (`aria-pressed`), `Tabs` (underline, ARIA tabs). — Plus `MenuItem` / `MenuLabel` / `MenuSeparator`, `Toaster` + `useToast()` (`show`, `copy`), `SecretBox`. The Menu is not modal (an outside click closes it and reaches its target, as `found.menus` needs) and focuses its first item on open.
- [x] One `Dialog` + one `ConfirmDialog` (optional type-to-confirm) replace `ConfirmDialog`, `ConfirmActionDialog`, `PromptDialog`, `FolderCreateDialog`. — The four app components are deleted; their callers (sidebar, note pages, admin) use the design-system ones. The Dialog body is a form (Enter submits) and focus returns to the opener, or to the menu trigger when opened from a menu item.
- [x] `packages/editor-blocks` buttons/inputs (`BlockToolbar`, `TableBlock`, `CalloutBlock`, `ImageBlock`) use the components. — Table cells stay borderless native inputs (a grid editor, not form fields) with a visible focus outline; the `BlockToolbar` type popup keeps its own list (it must not take the editor's focus) with `FluffmindButton` rows, replaced by UI-5's "Turn into" menu (noted in [[ui-redesign-5-note-page]]).
- [x] A11y: no link wrapping a button anywhere (11 today); every focusable element has a visible `:focus-visible` ring (4 `outline-none` cases today); Escape closes menus/dialogs and returns focus to the trigger. — 12 links found and turned into `as-child` buttons; `outline-none` removed from the sidebar menu items (now `FluffmindMenu`), Callout / Image / Table / Divider blocks and the `md3-field` / `md3-nav-item` shortcuts (the app's global `:focus-visible` outline applies). Checked in a browser: Tab walk through the demo, Esc on menus and dialogs.
- [x] `cda-design-loop` at 375/768/1440 on a components demo route (dev only) and one settings page: PASS or PASS_WITH_NITS. — **PASS_WITH_NITS** on `/dev/components` (removed from builds in `nuxt.config.ts`) and `/settings/appearance`, light and dark (screenshots in the PR). Nit: menu items without an icon do not reserve the icon column (UI-3 decides with the vault menu).
- [ ] **Parity tests**: this card's items in `e2e/parity/status.json` set `done: true` and pass on the `app` target (`pnpm run test:parity --grep @ui-redesign-2-components`); each ticked epic checklist line names its passing test id. — **Moved, not flipped** (orchestrator decision on the UI-2 scope ask, 2026-12-07): the seven `found.*` tests drive screens owned by later cards (vault and row menus, Rename dialog, note `⋯` Copy link, Editor mode, Linked notes tabs, onboarding form, graph filters, Settings → Agents / Vault; `found.buttons` and `found.secret` also need R6 tokens). Each item now belongs to the card that ships its screen, in `status.json` and the epic: menus, dialog, toasts → [[ui-redesign-3-app-shell]]; segmented-tabs → [[ui-redesign-5-note-page]]; fields → [[ui-redesign-8-lock-onboarding]]; buttons, secret → [[ui-redesign-9-settings-team]]. The same behaviours were checked on the demo route with a Playwright script (colours, names, focus, flip above, toast position, copy).
- [x] **No silent deferral**: anything in this card's prototype reference that is not shipped has a new card linked from [[epic-ui-redesign]] § Deferred work; review blocks otherwise. — Nothing dropped: the prototype dialogs and menus are screens of UI-3 / UI-9, whose cards now name the UI-2 components to build them from and own the moved parity items; the toast offset above the mobile bottom bar is in [[ui-redesign-3-app-shell]].

## Also in this PR (UI-1 review nits)

- Inter's SIL OFL licence next to `apps/web/app/assets/css/fonts.css` (`Inter-OFL.txt`).
- `no-raw-tokens` also checks bound `:style` values and raw colours in scripts, and covers `packages/design-system` `.vue` files.
- "Sans titre", "Save failed." and the frontmatter errors in `note-title.ts`, `note-document.ts`, `useNoteAutosave.ts`, `note-source.ts` come from i18n.
- `notePath` encodes each note id segment (`#`, `?`, `%`, spaces).
- Uno preset: full-opacity colours are the bare token var (browsers compute `color-mix()` as `color(srgb …)`, which the parity suite would not match).
