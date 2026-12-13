# PRD-044 — UI/UX redesign: a Notion-like shell for Markdown vaults

- **Status**: draft (proposal; open questions answered 2026-12-07, see § Decisions; implementation starts after Rust-core slice R4a)
- **GitHub**: none yet (execution status: [[../foam/board/epic-ui-redesign|epic card]])
- **Date**: 2026-12-07
- **Tags**: #product #ux #design
- **Sibling epic**: [[../foam/board/epic-rust-core|Rust core]] ([[PRD-043-rust-core|PRD-043]], [[../foam/decisions/ADR-021-rust-core-single-binary|ADR-021]])
- **Design system (visual brief)**: root [`DESIGN.md`](../DESIGN.md) (decision 2; product/architecture rationale: [[../foam/product/design-rationale|design rationale]])

## Problem

FluffMind's UI grew phase by phase (P1 textarea → P3 block editor → PRD-029 sidebar →
PRD-030 editor v2 → P2 orgs/GitHub/admin). It works, but:

- It looks like a Material Design 3 demo (seed-colour tonal palette, pill nav rows,
  16px-radius cards, Roboto Flex), not like a calm writing tool.
- Much of the visible surface is account, org and GitHub administration that PRD-043
  removes (Better Auth orgs, GitHub App/PAT, instance-admin repair tools).
- Foam strengths (raw Markdown, graph, links, keywords) are present but scattered.
- Accessibility and mobile behaviour were never audited as a whole (see § Audit).

The owner wants FluffMind to feel like Notion for opening, editing and browsing
Markdown memory (project Foam vaults, or agent memory such as neomind), while keeping
what makes it Foam: plain files, raw Markdown always one click away, graph, links and
keywords. It must work the same for a solo laptop (no account, optional PIN/password)
and a VPS with teams.

## Timing

Implementation starts **after R4a** (the UI becomes an SPA served by the Rust binary).
Redesigning the Nuxt SSR app first would redo the auth middleware, the session
composable, the WebSocket and the server-rendered note HTML twice. Until R4a the only
work is this proposal. Slices that touch auth screens also wait for the Rust slice
that ships the behaviour (R4b lock, R5a team, R6 tokens).

## Goals

- [ ] One visual system from the Notion-derived brief (tokens, type, radius, shadows,
  light + dark), implemented in `packages/design-system` and used by every screen.
- [ ] A Notion + Obsidian shell: sidebar with vault switcher, file explorer and tags,
  tabs and one split, a calm note page, a right rail for backlinks/outgoing/outline,
  a command palette and a quick switcher, daily notes (see § Notion and Obsidian).
- [ ] Foam strengths first-class: Rendered ⇄ Markdown toggle on every note,
  frontmatter as properties, tags/keywords as coloured chips, local and global graph.
- [ ] Screens for the Rust-core modes: vault switcher (URL carries the vault id),
  solo lock (PIN / password), first-vault onboarding, team settings (users, teams,
  grants, invitation links), agent tokens per vault.
- [ ] WCAG 2.2 AA on every redesigned screen; usable at 375px.
- [ ] The UI in **English and French** through i18n from the first slice (English
  default, French shipped, locale switch in Settings → Appearance).

## Non-goals

- A new editor engine. ADR-008 stays: contenteditable + markdown-as-you-type. The
  redesign restyles the editor and adds the Markdown mode toggle; it does not replace it.
- Real-time collaboration, comments, presence avatars.
- Notion databases (tables/galleries over properties). Boards stay as today (`packages/kanban`).
- Marketing site or landing page.
- Theming beyond Light/Dark/System (no per-vault accent colour in this epic).
- New server behaviour. Every slice uses the API the Rust core already exposes. One
  known exception: per-user pinned notes (decision 4) need a per-user store in the
  Rust core, shipped by Rust-core slice R5c ([[../foam/board/rust-core-user-prefs|card]],
  PRD-043 amendment); UI-3 waits for it.

## Users & scenarios

| Persona | Scenario |
| ------- | -------- |
| Solo, laptop | Runs `fluffmind serve --vault ~/notes`; lands in the last note; `⌘K` to jump; toggles Markdown to fix frontmatter; checks the local graph. |
| Solo, locked | Opens the browser → lock screen → enters a 6-digit PIN → lands where they left. |
| Agent-memory reader | Opens a neomind vault an agent writes to; sees notes change live (SSE); filters by tag `#decision`; reads backlinks. |
| VPS admin | First run → sets up the first vault (path or Git clone) → invites two people by link → gives team "core" `write` on "handbook". |
| Team member | Opens an invitation link, sets a name and password, sees only the vaults granted, switches between them from the sidebar. |

## Requirements

### Functional

- [ ] **Shell**: sidebar (vault switcher, search, new note, today's note, graph,
  pinned, file tree, tags, footer with settings/theme/lock/snapshot status), top bar
  (tabs, save state, Rendered/Markdown toggle, split, right-rail toggle, note menu),
  pane header with breadcrumb, right rail. Mobile drawer. Sidebar collapses (`⌘\`).
- [ ] **Command palette** (`⌘K`/`Ctrl+K`): notes by title and content, tags, commands
  (new note, today's note, toggle theme, toggle Markdown, open graph, switch vault,
  split right, snapshot now, lock, invite), recent notes when empty, `>` for commands
  only. **Quick switcher** (`⌘O`): notes only, "Create note" fallback. The same
  component in "link" mode is the `[[` picker.
- [ ] **Tabs and split**: one row of tabs (`⌘`-click opens a new tab), one vertical split;
  open tabs kept per vault in the browser's localStorage (decision 5).
- [ ] **Pinned notes**: per user (decision 4), not shared through the vault config.
- [ ] **Daily note**: command and sidebar row open today's note, created the Foam way
  (decision 7): Foam's `.foam/templates/daily-note.md` template when the vault has one,
  else `journal/YYYY-MM-DD.md` from a built-in template.
- [ ] **Note page**: title as `h1` (renames the file through the existing rename
  flow), properties block from frontmatter, editor in Rendered or Markdown mode
  (choice remembered per user per vault), Obsidian-style live preview in Rendered mode
  (the focused block shows its raw Markdown; decision 3), backlinks/outgoing/outline in the right rail,
  unresolved wikilinks styled and creatable.
- [ ] **Graph**: global view and a local view (current note, depth 1–2) in the right
  rail; filter by tag and folder; colour by tag; keyboard alternative list.
- [ ] **Vault switcher**: lists the vaults the session can see (one in `--vault`
  mode: the switcher shows the name and settings only); switching changes
  `/v/<vault>/…` and keeps the last note per vault.
- [ ] **Lock screen** (`pin`/`password` modes): PIN boxes or password field, lockout
  message with remaining delay, no other UI rendered before unlock.
- [ ] **Onboarding** (first run without vaults, or `users` mode with a new admin):
  add a vault (existing folder path, or empty folder, or Git remote for `sync`), pick
  Git snapshot mode, done → open the vault's index note or an empty-state.
- [ ] **Settings** (one page, left section nav): Appearance (theme, language, note
  mode, note width); Vault (name, path,
  content roots, Git snapshot); Agents (MCP endpoint, per-vault tokens); Security (solo: PIN/password; team:
  sessions); Team (admins: users, teams, grants, invitations). Sections hidden when
  the mode does not have them.
- [ ] Screens removed with PRD-043 are deleted, not restyled (see § Audit).

### Non-functional

- [ ] Accessibility: the rules in the visual brief § Accessibility; every slice card
  lists its a11y checks.
- [ ] Visual pass: `cda-design-loop` at 375 / 768 / 1440 on the slice's routes against
  the root `DESIGN.md` (its default path), exit PASS or PASS_WITH_NITS.
- [ ] Tokens only: a lint rule (stylelint or an ESLint plugin, added in UI-1) fails on raw
  hex/`rgb()` colours and raw `px` spacing outside the tokens file.
- [ ] i18n: every UI string in the EN and FR message files; no hard-coded text in
  components (checked by a lint rule from UI-1).
- [ ] No new runtime dependency except the self-hosted Inter font and the i18n library
  (`@nuxtjs/i18n` / `vue-i18n`, decision 1).
- [ ] SPA bundle: no regression over 10% in gzip size vs the R4a build (measured in UI-1 and UI-10).

## Audit of the current UI

From a code read of `apps/web/app`, `packages/editor-blocks` and `packages/design-system`
on 2026-12-07 (no running instance; counts from grep, may miss multi-line tags).

### Screens today and what happens to them

| Route | File | Today | With PRD-043 + this redesign |
| ----- | ---- | ----- | ---------------------------- |
| `/` | `pages/index.vue` | Static welcome text; mentions a **+** button that does not exist | **Replaced**: open the last note of the vault, or the onboarding empty-state |
| `/login` | `pages/login.vue` | Email/password + GitHub OAuth card | **Rewritten** as lock (`pin`/`password`) or sign-in (`users`); no GitHub (R4b/R5a) |
| `/signup` | `pages/signup.vue` | Public signup or invite redirect | **Removed** (invite-only, PRD-043) |
| `/accept-invitation/[id]` | `pages/accept-invitation/[id].vue` | Auto-accepts, goes to workspace settings | **Rewritten** for link invitations: set name + password (R5a) |
| `/notes/new`, `/notes/[...slug]` | `pages/notes/*.vue` | Block editor, Markdown/Blocs toggle, Properties modal, backlinks at the bottom | **Redesigned** under `/v/<vault>/notes/…` (UI-5) |
| `/boards/[...slug]` | `pages/boards/[...slug].vue` | Kanban, manual Save, English | **Restyled**, autosave like notes, Board ⇄ Markdown toggle (UI-7) |
| `/graph` | `pages/graph.vue` | `v-network-graph`, no filters, mouse only | **Redesigned**: filters, colour by tag, local graph, keyboard list (UI-6) |
| `/settings` | `pages/settings/index.vue` | Deployment info, GitHub App checklist, links | **Replaced** by one settings page with sections (UI-9) |
| `/settings/workspace` | `pages/settings/workspace.vue` + 4 sections | Members (GitHub invites), Agents, Sync mode, GitHub (815 lines) | Agents **kept** (per vault); Members → **Team**; Sync mode and GitHub **removed** (git snapshot moves to Vault) |
| `/settings/admin` | `pages/settings/admin.vue` | Instance admin: users, workspace danger zone, GitHub App. Link visible to **every** user | **Shrinks** to Team (users, teams, grants, invitations) + vault entries; repair tools and GitHub panels **removed** |
| `/settings/admin/workspaces/[id]` | `pages/settings/admin/workspaces/[id].vue` | Per-workspace admin console | **Removed** (vault settings cover it) |
| (dialog) | `WorkspaceCreateDialog` from `app.vue` | Auto-opens when the user has no org | **Replaced** by the onboarding screen |

New screens: vault switcher menu, command palette / quick switcher, lock screen,
onboarding, tag view, daily note command, Team settings section.

### App shell

- No `layouts/`: the whole shell is `app.vue`. The top bar still shows on auth pages.
- Workspace = Better Auth `activeOrganizationId`, switched with a `FluffmindSelect`
  shown only with 2+ workspaces → becomes the **vault id in the URL** (PRD-043) and
  a sidebar vault switcher.
- Sidebar (`VaultSidebar.vue`, 288px): title, ⋯ menu, title/tag filter, tree, Graph
  button, login/logout. No visible "New note"; creating goes through hover-only ⋯ menus.
  Cannot be collapsed on desktop.
- Mobile drawer: no `Esc`, no focus move, no `aria-expanded` on ☰.

### Editor (keep the engine, restyle the surface — ADR-008)

- Already Notion-like: contenteditable blocks, slash menu (16 commands), selection
  bubble (B/I/code/link/wikilink), `⌘B/I/E/K`, Markdown/Blocs toggle with a raw textarea.
- Gaps: frontmatter only in a modal; backlinks at the bottom only; no outline; no
  inline `[[` autocomplete (link targets typed in a prompt dialog); save state is text
  without `aria-live`; drag handles and block toolbar are hover-only.

### Search, graph, boards

- **No `⌘K`, no quick switcher, no content search** in the UI (sidebar filter matches
  title/id/tags only).
- Graph: click focus, double-click open, fixed 70vh, no filters/legend/keyboard.
- Boards: HTML5 drag only; manual Save; **bug**: the board's "Markdown view" links to
  `/notes/<id>`, which redirects kanban notes back to `/boards/` — the Markdown view
  of a board can never open.

### Visual system

- MD3 tonal palette from seed `#6750A4`, Roboto Flex from Google Fonts (breaks offline
  laptop use), radii all over (`rounded-full` buttons and nav rows, `xl` fields,
  `2xl` cards), Unicode glyphs as icons (☰ ⋯ ▸ ▾ 📄 × ↻ ✓ ○ ⋮⋮).
- `md3-body-sm` is used **35 times** but defined nowhere (silently unstyled text).
- No danger button (`ConfirmDialog.vue:33` is `destructive ? 'filled' : 'filled'`);
  two confirm dialogs and two prompt dialogs that duplicate each other; no toast
  system (success colour varies between `text-tertiary` and `text-primary`).
- `packages/editor-blocks` builds its own buttons/inputs instead of the design system.
- **Mixed languages**: boards, kanban and sync status in English; the rest in French,
  all hard-coded (no i18n) → EN + FR through i18n (decision 1).
- Two save models: autosave (notes) and manual Save (boards).

### Accessibility (WCAG 2.2 AA, Web Interface Guidelines)

| Issue | Count | Examples |
| ----- | ----- | -------- |
| Link wrapping a button (nested interactive) | 11 | `app.vue:290,316`, `VaultSidebar.vue:256`, `boards/[...slug].vue:93`, `settings/index.vue:347` |
| Click handler on a non-button | 2 | tag chip `span` `NoteFrontmatterPanel.vue:139`, backdrop `div` `app.vue:269` |
| Icon control with `title` only | 3 | block drag handle `BlockEditor.vue:433`, kanban drag spans `KanbanBoard.vue:201,235`, "?" button `notes/[...slug].vue:174` |
| Input labelled only by placeholder or not at all | ~10 | sidebar search `VaultSidebar.vue:219`, source textarea `notes/[...slug].vue:227`, frontmatter fields, kanban fields |
| `outline-none` without a focus replacement | 4 | `DividerBlock.vue:53`, `CalloutBlock.vue:79`, `EditableSurface.vue:157`, `InlineRichSurface.vue:330` |
| Hover-only controls (keyboard/touch can't reach) | 3 | ⋯ tree menu `VaultContextMenu.vue:35`, block toolbar, drag handles |
| No ARIA state at all | — | zero `aria-live`, `aria-expanded`, `aria-current`, tree/listbox/menu roles; slash menu without listbox semantics |
| No skip link, no `prefers-reduced-motion` | — | `NuxtRouteAnnouncer` is present |
| Destructive action without confirmation | 2 | token revoke (`WorkspaceAgentSection.vue`), "Délier la synchronisation" (`WorkspaceGitHubSection.vue:559`) — the latter is removed anyway |
| Status by colour/glyph only | — | ✓/○ checklist `settings/index.vue:198-240`, graph labels at 35% opacity |
| Autofocus on mount | 2 | `WorkspaceCreateDialog.vue:285`, `BlockEditor` focuses block 0 |

### Mobile

Only the `md:` breakpoint is used; header wraps with no overflow menu; graph has a
fixed height; hover-only controls are unreachable on touch; auth pages assume a
4rem header.

### What Notion-style changes

Calm neutral chrome with one accent; the note title as the page's `h1`; properties
under the title instead of a modal; a sidebar with sections and a visible "New note";
`⌘K` everywhere; menus (vault, note, block) as real menus reachable by keyboard; one
dialog component, one toast component, one danger style; rectangles (8px) instead of
MD3 pills.

## Notion and Obsidian: what we keep, adapt or skip

Owner direction (2026-12-07): take strong inspiration from **both** Notion and
Obsidian, menus and features included, not only visuals.

| Feature | From | Decision | Why |
| ------- | ---- | -------- | --- |
| File explorer (folders = folders on disk) | Obsidian | **Keep** | Vaults are folders; the tree must mirror the disk. Context menu per row reachable by keyboard. |
| Quick switcher (`⌘O`) | Obsidian | **Keep** | Fastest way to open a note by name; same component as the palette, notes only, "Create note" fallback. |
| Command palette (`⌘K`, `>` for commands) | Obsidian + Notion | **Keep** | One entry point for search and every action; replaces scattered buttons. |
| Tabs | Obsidian | **Adapt** | Simple tab strip in the top bar (one row, close buttons, `⌘`-click opens a tab). No tab groups, no pinned tabs, no stacked tabs. Hidden on mobile. |
| Split panes | Obsidian | **Adapt** | One vertical split only (note beside note). No arbitrary layouts, no drag-to-dock: that is Obsidian's most complex code for a rare need. |
| Backlinks / outgoing links panel | Obsidian | **Keep** | Core Foam strength; right rail tabs with context snippets. |
| Outline | Obsidian | **Keep** | Cheap (headings of the note), helps long notes. Right-rail tab. |
| Tags pane | Obsidian | **Adapt** | A "Tags" sidebar section with counts and a tag view, not a separate pane. Tags = frontmatter `tags` + inline `#tag`. |
| Graph view, global + local | Obsidian | **Keep** | Owner requirement. Global page with filters; local graph in the right rail. Keyboard list alternative. |
| Daily notes | Obsidian + Foam | **Adapt** | One command + sidebar row "Today's note", created the Foam way (decision 7): `.foam/templates/daily-note.md` when present (Foam template variables, `foam_template` filepath), else `journal/YYYY-MM-DD.md` from a built-in template. No calendar plugin. |
| Settings layout (section list + pane) | Obsidian | **Keep** | Scales from solo (4 sections) to team (5) without nested pages. |
| Live preview (Markdown shown on the focused line) | Obsidian | **Keep** (decision 3) | The block editor shows a block's raw Markdown while it is focused (what the prototype does), on the ADR-008 engine (no new editor). UI-5 starts with a spike to fit it into the editor. |
| Plugins / community themes | Obsidian | **Skip** | Out of scope; agents use MCP instead. |
| Canvas | Obsidian | **Skip** | Not requested; large feature. |
| Block editor + slash menu | Notion | **Keep** | Already shipped (P3); restyle + listbox semantics. |
| Page header: icon | Notion | **Keep** | `icon:` frontmatter key (emoji), shown above the title; stays a plain YAML value. |
| Page header: cover image | Notion | **Skip** (for now) | Needs asset storage conventions in the vault; little value for memory/handbook notes. |
| Properties under the title | Notion | **Keep** | Frontmatter as rows, tags as chips, path shown; edits write YAML. Replaces the Properties modal. |
| Breadcrumbs | Notion | **Keep** | `vault / folder / note` in the pane header. |
| Sidebar sections (Pinned, Notes, Tags, Boards) | Notion | **Keep** | Pinned = per user (decision 4): each person's own list per vault, not in `fluffmind.toml` nor in the note. |
| Share menu | Notion | **Adapt** | No public sharing. In team mode the note `…` menu shows "Who has access" (vault grants, read-only) and "Copy link"; access is managed per vault in Settings → Team. |
| Team / members menus | Notion | **Adapt** | Settings → Team: Members, Teams, Vault access, Invitations (links, no email). |
| Comments, mentions, presence | Notion | **Skip** | Non-goal (no real-time collaboration in PRD-043). |
| Databases (table/gallery views over properties) | Notion | **Skip** | Large; boards cover the task need. Revisit after the redesign. |
| Templates gallery | Notion | **Skip** | Daily-note template only. |
| Inline `[[` autocomplete | both | **Keep** | Missing today (prompt dialog); the palette in "link" mode is the picker. |

## Prototype

A clickable UI-only prototype lives in
[`prototypes/ui-redesign/`](../prototypes/ui-redesign/README.md) (temporary, deleted in
UI-10): static HTML/CSS/JS, fake vault data, light/dark, opens with a double-click. Its
`tokens.css` holds the `--fm-*` tokens the real implementation reuses. The README has
the owner's review checklist.

## Wireframes

ASCII, desktop unless stated. `▸` = collapsed folder, `▾` = open, `●` = current.

### 1. App shell (sidebar + note page)

```
┌──────────────────────────┬────────────────────────────────────────────────────────────┐
│ [H] Handbook        ⌄    │ ◧ [Onboarding ×][Roadmap ×]      Saved  Rendered│Markdown ◫ ▤ … │
│──────────────────────────│ Handbook / guides / Onboarding                (breadcrumb) │
│ ⌕ Search          ⌘K     │        👋  (icon: frontmatter)                             │
│ ＋ New note              │        Onboarding                                          │
│ ▦ Today's note           │        ─────────────────────────────                       │
│ ⌬ Graph                  │                                                            │
│ Pinned                   │        tags      [people] [process]                        │
│   ☆ Roadmap              │        status    draft                                     │
│ Notes                    │        path      guides/onboarding.md                      │
│   ▾ guides               │                                                            │
│      ● Onboarding        │        Welcome to the team. Start with [[Roadmap]] and    │
│        Release process   │        the [[Glossary]] (unresolved, dashed).              │
│   ▸ decisions            │                                                            │
│   ▸ journal              │        ## First week                                       │
│ Tags                     │        - [ ] Read the handbook                             │
│   ● process  3           │        - [ ] Pair with a teammate                          │
│                          │                                                            │
│──────────────────────────│                                                            │
│ ⚙ Settings   ◑ Theme     │                                                            │
│ ● Snapshot 2 min ago     │                                                            │
└──────────────────────────┴────────────────────────────────────────────────────────────┘
  260px sidebar (#f7f6f3)    note column 720px centred, title 40px, body 16px
  ◧ sidebar toggle · ◫ split right · ▤ right rail · … note menu (rename, delete, copy link, open to the right)
```

With the right rail open (≥ 1280px):

```
│ … note column …                         │ Backlinks │ Outgoing │ Outline │
│                                         │───────────────────────────────│
│                                         │ Roadmap                       │
│                                         │   "…new people read the       │
│                                         │   [[Onboarding]] page…"       │
│                                         │ Release process               │
│                                         │   "…see [[Onboarding]] §2…"   │
│                                         │───────────────────────────────│
│                                         │ Local graph   depth 1 ▾       │
│                                         │      ○──●──○                  │
│                                         │         │                     │
│                                         │         ○                     │
```

Mobile (375px): sidebar is a drawer; right rail sections stack under the note.

```
┌───────────────────────────────┐
│ ☰  Onboarding        Saved  … │
│───────────────────────────────│
│ Onboarding                    │
│ [people] [process]            │
│                               │
│ Welcome to the team…          │
│                               │
│ ── Backlinks (2) ──────────── │
│ Roadmap                       │
│ Release process               │
└───────────────────────────────┘
```

### 2. Note editor (Rendered ⇄ Markdown)

```
 Rendered                                   Markdown (same file, mono 14px)
┌──────────────────────────────────────┐   ┌──────────────────────────────────────┐
│ Onboarding                           │   │ ---                                  │
│ tags    [people] [process]  + Add    │   │ tags: [people, process]              │
│ status  draft                        │   │ status: draft                        │
│                                      │   │ ---                                  │
│ Welcome to the team. Start with      │   │ # Onboarding                         │
│ Roadmap and the Glossary.            │   │                                      │
│        ▔▔▔▔▔▔▔ blue  ┄┄┄┄┄┄ dashed    │   │ Welcome to the team. Start with      │
│ ## First week                        │   │ [[Roadmap]] and the [[Glossary]].    │
│ ⋮⋮ ☐ Read the handbook               │   │                                      │
│    ☐ Pair with a teammate            │   │ ## First week                        │
│                                      │   │ - [ ] Read the handbook              │
│  ┌ B  I  </>  [[ ]]  🔗 ┐ (selection) │   │ - [ ] Pair with a teammate           │
└──────────────────────────────────────┘   └──────────────────────────────────────┘
 ⋮⋮ = block handle (hover / focus)           toggle: top bar segmented control, ⌘⇧M
 "/" opens the block menu (existing)         save state applies to both modes
```

### 3. Graph (global)

```
┌──────────────────────────────────────────────────────────────────────────────┐
│ ≡  Handbook / Graph                                              Saved   …   │
│──────────────────────────────────────────────────────────────────────────────│
│ ┌ Filters ─────────────┐                                                     │
│ │ ⌕ Filter notes…      │          ○ journal/…                                │
│ │ Tags   [people] ✕    │      ○───○                ◍ (tag: process)          │
│ │ Folder guides ▾      │       \   \              /                          │
│ │ ☐ Orphans            │        ○───● Onboarding─◍                            │
│ │ Colour by: Tag ▾     │            \            \                            │
│ │ [ Reset ]            │             ○ Roadmap    ◍ Release process          │
│ └──────────────────────┘                                                     │
│                                                    ┌ − + ⤢ ┐  zoom / fit     │
│ ● current (purple)  ○ note  ◍ coloured by tag  ─ link (hover path purple)    │
│ Keyboard: Tab → "Linked notes" list (same data as the canvas)                │
└──────────────────────────────────────────────────────────────────────────────┘
```

### 4. Search / command palette (`⌘K`)

```
            ┌────────────────────────────────────────────────────┐
            │ ⌕  onbo▌                                      Esc  │
            │────────────────────────────────────────────────────│
            │ Notes                                              │
            │ ▌● Onboarding              guides/onboarding.md    │ ← selected (lavender)
            │    Release process  "…see [[Onboarding]] §2…"      │
            │ Tags                                               │
            │    #onboarding  (4 notes)                          │
            │ Commands                                           │
            │    ＋ New note "onbo"                               │
            │    ⇄ Switch vault…                                 │
            │────────────────────────────────────────────────────│
            │ ↑↓ navigate   ↵ open   ⌘↵ open to the right       │
            └────────────────────────────────────────────────────┘
   640px, top 15vh, modal shadow; empty query shows Recent notes + common commands
```

### 5. Vault switcher

```
┌──────────────────────────┐
│ [H] Handbook        ⌄    │ ← click / ⌘⇧V
├──────────────────────────┤
│ Vaults                   │
│  [H] Handbook        ✓   │
│  [A] Archive  read-only  │
│  [N] neomind (agents)    │
│──────────────────────────│
│ ＋ Add vault…            │  (solo owner, admins)
│ ⚙ Vault settings         │
└──────────────────────────┘
 Single-vault mode (`--vault`): no list, name + settings only.
```

### 6. Solo lock (PIN / password)

```
┌──────────────────────────────────────────────┐
│                                              │
│              ┌────────────────────┐          │
│              │      (logo)        │          │
│              │  Unlock FluffMind  │  36px    │
│              │  ~/notes           │  slate   │
│              │                    │          │
│              │ [•][•][•][ ][ ][ ] │  PIN, inputmode=numeric, one field per digit
│              │                    │          │
│              │ [      Unlock     ]│  primary │
│              │ 2 attempts left    │  caption │
│              └────────────────────┘          │
│                                              │
└──────────────────────────────────────────────┘
 Password mode: one password field + show/hide button. After 5 failures:
 "Locked for 30 s" with a live countdown (aria-live="polite"), field disabled.
```

### 7. Team settings (`users` mode, admin)

```
┌──────────────┬──────────────────────────────────────────────────────────────┐
│ Settings     │ Team                                                         │
│              │ ┌ Members ┐ Teams   Vault access   Invitations               │
│ Appearance   │──────────────────────────────────────────────────────────────│
│ Vault        │ ⌕ Filter…                                   [ Invite people ]│
│ Agents       │                                                              │
│ Security     │ Name            Email               Teams        Role        │
│ ● Team       │ Ada Lovelace    ada@…               core         Admin   …   │
│              │ Linus T.        linus@…             core, ops    Member  …   │
│              │ (disabled) Bob  bob@…               —            Member  …   │
│              │                                                              │
│              │ Vault access — Handbook                                      │
│              │ core (team)        [ write ▾ ]                               │
│              │ Linus T. (user)    [ owner ▾ ]                    Remove     │
│              │ ＋ Add team or person                                        │
└──────────────┴──────────────────────────────────────────────────────────────┘
 Invite dialog: team and/or vault grant, expiry (24 h / 7 d), single use →
 "Copy link" (no email is sent).
```

### 8. Onboarding (first vault)

```
┌──────────────────────────────────────────────────────────┐
│  Welcome to FluffMind                         (36px)     │
│  Your notes stay plain Markdown files.        (slate)    │
│                                                          │
│  Step 1 of 2 · Add a vault                               │
│  ┌──────────────────┐ ┌──────────────────┐ ┌───────────┐ │
│  │ ▣ Existing folder│ │ ＋ New empty     │ │ ⎇ Git     │ │
│  │ Foam, Obsidian…  │ │ folder           │ │ remote    │ │
│  └──────────────────┘ └──────────────────┘ └───────────┘ │
│  Name  [ Handbook             ]                          │
│  Path  [ /data/vaults/handbook ]   help: server path     │
│                                                          │
│  Step 2 of 2 · Snapshots                                 │
│  ( ) Off   (•) Commit locally   ( ) Commit and push      │
│  "No git found on this machine" → options disabled       │
│                                                          │
│                              [ Back ]  [ Open vault ]    │
└──────────────────────────────────────────────────────────┘
 Mobile: cards stack; one step per screen.
```

## Related project memory

- ADRs: [[../foam/decisions/ADR-021-rust-core-single-binary|ADR-021]] (SPA served by the binary, auth modes), [[../foam/decisions/ADR-008-inline-rich-contenteditable|ADR-008]] (editor stays), [[../foam/decisions/ADR-005-design-system-dual-entry|ADR-005]] (design-system entry points), [[../foam/decisions/ADR-012-workspace-content-roots|ADR-012]] (content roots in vault settings)
- PRDs: [[PRD-043-rust-core|PRD-043]] (the screens it removes and adds), [[PRD-029-vault-sidebar-navigation|PRD-029]] (sidebar it replaces), [[PRD-030-editor-vault-v2|PRD-030]] (editor it restyles)
- Board: [[../foam/board/epic-ui-redesign|epic UI redesign]] · sibling [[../foam/board/epic-rust-core|epic Rust core]]

## Decisions

The former open questions, answered by the owner on 2026-12-07 (decision 2 taken by the
orchestrator on the owner's request: "what is best so agents always respect the DS").

1. **UI language: English and French, with i18n from the start.** English is the
   default locale; the French translation ships with it. Every UI string lives in the
   message files (no hard-coded text, enforced by a lint rule); the locale is chosen in
   Settings → Appearance. UI-1 sets up
   i18n; every later slice extracts its own strings. Cards: UI-1 (setup), UI-9 (switch),
   every slice (its strings).
2. **The design system lives in the root `DESIGN.md`.** The kit's `cda-design-loop`
   reads the root `DESIGN.md` first (then `docs/DESIGN.md`), and `cda-design-md` /
   `cda-design-audit` assume the same, so agents find the brief without being told.
   The brief moved there from `packages/design-system/DESIGN.md`; the former root
   product/architecture rationale moved to
   [[../foam/product/design-rationale|foam/product/design-rationale.md]] (content kept,
   linked both ways); `packages/design-system/README.md` points to the root file.
   Enforcement agents can't skip: an `AGENTS.md` rule (follow `DESIGN.md`, tokens only,
   `cda-design-loop` before done) and a UI-1 lint rule that fails on raw colours and raw
   `px` spacing outside the tokens file.
3. **Live preview in the editor: yes.** Obsidian-style: the focused block shows its raw
   Markdown, the other blocks stay rendered, as in the prototype. It stays on the ADR-008
   engine (contenteditable + markdown-as-you-type, no ProseMirror); UI-5 starts with a
   spike to fit it in.
4. **Pinned notes: per user.** Each person pins their own notes per vault (solo: the
   single owner); pins are not written to `fluffmind.toml` nor to the notes. Needs a
   per-user store in the Rust core (see § Non-goals exception): Rust-core slice R5c,
   which UI-3 is blocked by.
5. **Open tabs: localStorage for now.** Kept per vault per browser; no server state.
   Moving them per user on the server is a later change if asked.
6. **Icons: Lucide through UnoCSS `preset-icons`: yes.** Build-time SVG, offline, no
   runtime dependency (UI-1).
7. **Daily notes: the Foam template.** Compatible with existing Foam vaults: when the
   vault has `.foam/templates/daily-note.md`, today's note is created from it (Foam
   template variables such as `$FOAM_DATE_YEAR`, and its `foam_template.filepath` for
   the location); otherwise `journal/YYYY-MM-DD.md` from a built-in template with the
   same variables (UI-5).
8. **Tree actions (owner, 2026-12-09, D1a; asked by the UI-3 deferral
   [[../foam/board/ui-redesign-tree-folder-actions|ui-redesign-tree-folder-actions]]).** Folder and
   note actions live in **one row menu** opened by right-click, by the row's `⋯` (folder rows get
   one) and by a long press on touch: Move to…, Rename, New note here / New folder here (folders),
   Open in split, Copy link, Delete (confirmed; a folder delete says how many notes go with it).
   Not in the prototype: specified in [[PRD-047-tree-move|PRD-047]] (with drag and drop and links
   rewritten on move, ADR-028) and shipped by [[../foam/board/epic-tree-move|epic-tree-move]].
9. **2.0.0-beta.7 deferred cards (owner, 2026-12-13).**
   - Source view `⌘`-click ([[../foam/board/markdown-source-wikilink-click|card]]): a plain click
     places the caret; `⌘`/`Ctrl`-click opens in place, `⌘⇧`-click in a new tab, `Alt`-click in the
     right pane; `⌘Enter` (same modifiers + `Enter`) opens the link under the caret; an unresolved
     link is created as in Rendered mode; wikilinks and `![[embeds]]` only (no relative Markdown
     links); boards' Markdown mode too.
   - Source view `[[` autocomplete ([[../foam/board/markdown-source-wikilink-autocomplete|card]]):
     the palette's link mode, as Blocks (no new direct dependency); writes the bare target as Blocks
     (`[[id]]`, `attachmentLink`), no alias; boards' Markdown mode too.
   - Inline `#tags` ([[../foam/board/ui-redesign-inline-tags|card]]): the editor chip rule
     (`[\p{L}\p{N}_/-]+`) outside code, inline code, links, URLs and headings; a `tags` field on the
     UI `GET /api/notes` only (`/core/v1` and parity untouched); not for MCP, agent tools or search;
     case kept, exact duplicates dropped, frontmatter tags first.
   - Default vault onboarding ([[../foam/board/ui-redesign-onboarding-default-vault|card]]): a
     dismissible welcome banner on the vault home (name, path, Rename → Settings → Vault, Add vault)
     for the owner / an admin, dismissal remembered per browser, nothing for a team non-admin.

## Slices

All slices wait for **R4a** (SPA served by the binary); auth screens also wait for
the Rust slice that ships their behaviour. Order and cards:
[[../foam/board/epic-ui-redesign|epic UI redesign]].

| # | Slice | Size | Also waits for |
| - | ----- | ---- | -------------- |
| UI-1 | Tokens, Inter, Lucide, theme setting, i18n setup (EN + FR), token lint rule | M | — |
| UI-2 | Design-system components (buttons, fields, menu, dialog, toast, tabs, segmented) | M | UI-1 |
| UI-3 | App shell: sidebar, vault switcher, tabs, breadcrumb, drawer, landmarks | L | UI-2, R5c (per-user pins) |
| UI-4 | Command palette, quick switcher, `[[` picker | M | UI-3 |
| UI-5 | Note page: properties, live preview, Rendered ⇄ Markdown, right rail, Foam daily note | L | UI-3 |
| UI-6 | Graph: global + local, filters, keyboard list | M | UI-3 |
| UI-7 | Boards restyle + autosave + Markdown toggle fix | S | UI-3 |
| UI-8 | Lock screen, sign-in and onboarding | M | UI-3, R4b |
| UI-9 | Settings: sections, vault, agents, security, team | L | UI-3, R5a, R6 |
| UI-10 | Cleanup: MD3 generator, aliases, dead screens, prototype folder | S | UI-1…UI-9 |

## Success metrics

- **Prototype parity**: every item of the epic's "Definition of done = prototype parity" checklist ticked and signed off by the owner (owner, 2026-12-07: the shipped UI goes all the way to the prototype).
- Every screen in § Wireframes shipped; every screen in § Audit "removed" deleted.
- `cda-design-loop` PASS (or PASS_WITH_NITS) at 375/768/1440 on every slice.
- Zero axe-core serious/critical violations on the shell, note, palette, lock and settings routes.
- No hard-coded colour in `apps/web/app` (grep for `#[0-9a-f]{3,6}` and arbitrary `bg-[`/`text-[` returns only documented exceptions), and the UI-1 token lint rule green.
- No hard-coded UI string: every screen renders fully in English and in French.

## Implementation pointer

No separate plan: the [[../foam/board/epic-ui-redesign|epic card]] lists slices UI-1…UI-10 in order, each card with its acceptance. UI-1 records the token decision as ADR-022 (static Notion-derived tokens replace the MD3 seed generator).
