---
version: proposal
name: FluffMind — Notion-derived app design system
description: >-
  Visual brief for the FluffMind web UI (the SPA served by the Rust binary after
  slice R4a). Derived from the kit's Notion brand brief (ai-dev-kit
  `cda-design-md`, brands/notion), adapted from a marketing site to a calm,
  document-first app: warm neutrals, charcoal ink, one purple accent, blue links,
  pastel tag tints, 8px rectangles. Light and dark are both specified. Product
  and architecture rationale lives in foam/product/design-rationale.md.
status: in use (PRD-044; tokens shipped in UI-1, ADR-022)

colors:            # light theme
  primary: "#5645d4"            # Notion purple: primary CTA, focus ring, current graph node
  on-primary: "#ffffff"
  primary-pressed: "#4534b3"
  primary-container: "#e6e0f5"  # selected row in palette / lavender tint
  on-primary-container: "#391c57"
  link: "#0075de"               # inline links and resolved wikilinks (Notion link-blue)
  link-pressed: "#005bab"
  canvas: "#ffffff"             # page background
  sidebar: "#f7f6f3"            # sidebar / secondary panes
  surface: "#f6f5f4"            # code blocks, hover fills, segmented track (inputs stay on canvas)
  surface-high: "#efeeec"       # active sidebar row, pressed fills
  surface-highest: "#e9e8e5"
  hairline: "#e5e3df"           # dividers, card borders (decorative only)
  border-input: "#8f8b84"       # FluffMind deviation: 3.4:1 on canvas (WCAG 1.4.11); brand #c8c4be is 1.7:1
  ink: "#1a1a1a"                # titles
  charcoal: "#37352f"           # body text
  slate: "#5d5b54"              # secondary text (6.8:1 on canvas)
  steel: "#787671"              # tertiary: ≥ 18px text or icons only (4.5:1 on canvas, 4.2:1 on surface)
  stone: "#a4a097"              # decorative / disabled icons only (2.6:1, never text)
  success: "#1c7c34"            # FluffMind deviation: brand #1aae39 is 2.9:1 as text
  warning: "#b54a00"            # FluffMind deviation: brand #dd5b00 is 3.6:1 as text
  error: "#d42a2a"
  scrim: "rgba(15, 15, 15, 0.45)"

colors-dark:
  primary: "#8b7ff0"            # lighter purple: 5.3:1 on canvas-dark as focus ring and accent
  on-primary: "#14112b"
  primary-pressed: "#a59bf4"
  primary-container: "#2e2752"
  on-primary-container: "#d6b6f6"
  link: "#529cca"
  link-pressed: "#7ab4da"
  canvas: "#191919"
  sidebar: "#202020"
  surface: "#252525"
  surface-high: "#2c2c2c"
  surface-highest: "#333333"
  hairline: "#2f2f2f"
  border-input: "#6b6b6b"       # 3.3:1 on canvas-dark
  ink: "#f1f1ef"
  charcoal: "#e3e2e0"
  slate: "#9b9a97"
  steel: "#8a8a8a"
  stone: "#5a5a5a"
  success: "#6fcf8a"
  warning: "#f0a35e"
  error: "#ff7b72"
  scrim: "rgba(0, 0, 0, 0.6)"

tags:              # keyword / tag chips, board labels, graph groups: [light bg, light fg, dark bg, dark fg]
  gray:   ["#f0eeec", "#5d5b54", "#373737", "#d4d4d4"]
  orange: ["#ffe8d4", "#793400", "#5c3b23", "#ffc89e"]
  yellow: ["#fef7d6", "#6b5300", "#564328", "#f5d75e"]
  green:  ["#d9f3e1", "#1c6b30", "#243d30", "#9fdfb0"]
  blue:   ["#dcecfa", "#005bab", "#143a4e", "#9cc8ea"]
  purple: ["#e6e0f5", "#391c57", "#3c2d49", "#d6b6f6"]
  pink:   ["#fde0ec", "#a02e6d", "#4e2c3c", "#f7b3d4"]
  red:    ["#fde0e0", "#a51d1d", "#522e2a", "#ffb3ad"]

syntax:            # Markdown source view (ADR-030): each role names an existing colour token, both themes
  text: charcoal
  heading: primary              # `#` lines, weight 600
  mark: slate                   # `#`, `*`, `_`, `>`, `-`, fences, `---`, `[[ ]]` brackets
  link: link-pressed            # link text; not `link`: light #0075de is 4.19:1 on `surface`
  url: slate                    # link destination
  wikilink: link-pressed        # light 6.2:1 on `surface`, dark 6.8:1
  embed: tag-purple-fg          # `![[…]]`, `![](…)`
  tag: tag-pink-fg              # `#tag`
  code: tag-red-fg              # inline code
  quote: slate
  callout: warning              # `> [!note]` marker, weight 600
  list: primary                 # list and task markers
  lang: tag-blue-fg             # a fence's language name
  key: tag-orange-fg            # YAML keys
  string: tag-green-fg
  number: tag-orange-fg
  keyword: tag-purple-fg
  comment: slate                # italic
  function: tag-blue-fg
  type: tag-yellow-fg
  fence-bg: surface             # fenced code lines
  current-line: surface
  selection: primary-container
  gutter-number: slate
  gutter-number-current: ink

typography:
  family-sans: '"Inter Variable", Inter, -apple-system, system-ui, "Segoe UI", Helvetica, sans-serif'
  family-mono: 'ui-monospace, SFMono-Regular, "JetBrains Mono", Menlo, Consolas, monospace'
  page-title:   { size: 40px, weight: 600, line: 1.20, tracking: -0.5px }   # note title
  heading-1:    { size: 28px, weight: 600, line: 1.25 }                     # brand heading-3
  heading-2:    { size: 22px, weight: 600, line: 1.30 }                     # brand heading-4
  heading-3:    { size: 18px, weight: 600, line: 1.40 }                     # brand heading-5
  display:      { size: 36px, weight: 600, line: 1.20, tracking: -0.5px }   # onboarding / lock only
  body:         { size: 16px, weight: 400, line: 1.55 }                     # note text
  ui:           { size: 14px, weight: 400, line: 1.50 }                     # sidebar, menus, forms
  ui-medium:    { size: 14px, weight: 500, line: 1.50 }                     # buttons, active row
  caption:      { size: 13px, weight: 400, line: 1.40 }
  micro:        { size: 12px, weight: 500, line: 1.40 }                     # section labels, meta
  code:         { size: 14px, weight: 400, line: 1.60, family: mono }       # Markdown mode, code blocks

rounded: { xs: 4px, sm: 6px, md: 8px, lg: 12px, full: 9999px }

spacing: { xxs: 4px, xs: 8px, sm: 12px, md: 16px, lg: 20px, xl: 24px, xxl: 32px, xxxl: 40px, page: 96px, row: 10px }   # row: a list row's content inset (palette rows, group labels)

shadow:
  subtle: "rgba(15, 15, 15, 0.04) 0px 1px 2px 0px"        # hover-raised rows, board cards
  card:   "rgba(15, 15, 15, 0.08) 0px 4px 12px 0px"       # popovers, toasts
  modal:  "rgba(15, 15, 15, 0.16) 0px 16px 48px -8px"     # dialogs, command palette
  # dark: same offsets, rgba(0,0,0,.5) and a 1px hairline ring instead of relying on shadow

motion: { duration: 150ms, easing: ease-out, reduced: 0ms }

focus: { width: 2px, offset: 2px }   # :focus-visible ring (Colour roles § Focus)

layout:
  sidebar-width: 260px
  sidebar-collapsed: 0px          # hidden; reopened from the top bar
  right-rail-width: 300px         # backlinks / keywords / outline
  note-max-width: 720px
  settings-content-width: 880px   # one max width for every settings section
  top-bar-height: 44px
  page-frame-min-height: 60vh     # an HTML page's frame, where the pane has no fixed height
  breakpoints: { mobile: "< 768px", tablet: "768–1279px", desktop: "≥ 1280px" }
---

# FluffMind visual design (proposal)

This is the visual brief for the FluffMind UI. It is the input for UI work and for
the `cda-design-loop` visual pass, which reads this root file by default. Product and
architecture rationale lives in
[`foam/product/design-rationale.md`](foam/product/design-rationale.md); the redesign
scope, audit and wireframes live in [PRD-044](foam/prd/PRD-044-ui-redesign.md). The code
lives in [`packages/design-system`](packages/design-system/README.md).

Status: **in use since UI-1** ([ADR-022](foam/decisions/ADR-022-static-design-tokens.md)):
the tokens, Inter, Lucide icons, the token lint rule and i18n ship; the screens move to
the components and layouts of this brief slice by slice
([UI redesign epic](foam/board/epic-ui-redesign.md)).

## Rules for agents

- UI work follows this file. Colours, sizes, radii, shadows and spacing come from the
  `--fm-*` CSS variables of the tokens file (or the Uno classes that wrap them), never
  raw hex/`rgb()` values or raw `px` spacing. Need a new value? Add a token here first.
- A lint rule (UI-1) fails the build on raw colours and raw `px` spacing outside the
  tokens file; do not silence it, add a token.
- Every UI string comes from the i18n message files (English default, French shipped);
  no hard-coded text in components.
- Run `cda-design-loop` (375 / 768 / 1440) before marking a UI card done.

## Source and adaptation

Source: the kit's Notion brand brief (`cda-design-md`, `brands/notion/DESIGN.md`). That
file describes Notion's **marketing site**. FluffMind is a document app, so we keep the
brand's *product* language and drop its marketing language:

| Kept from the brand | Dropped (marketing only) |
| ------------------- | ------------------------ |
| Warm neutrals (canvas, surface, hairline), charcoal body text | Navy hero bands, sticky-note dots, mesh wires |
| One purple accent (`primary`), distinct blue for links | 80px hero type, display-lg, pricing cards, logo walls |
| 8px rectangular buttons, 12px cards, 4–6px chips | Bold yellow banners and pastel *feature cards* |
| Pastel tints, re-used as **tag/keyword colours** (as in Notion's databases) | Workspace mockup card with Level-3 shadow |
| Shadow levels 1, 2 and 4 | Footer, top marketing nav |

FluffMind deviations, each for a reason:

- **Inter, not Notion Sans.** Notion Sans is proprietary. Inter Variable is self-hosted
  (`@fontsource-variable/inter`, Latin subset, about 100 KB) because the SPA is
  embedded in the binary and must work offline; no Google Fonts call.
- **Darker input border** (`border-input` #8f8b84). The brand's #c8c4be is 1.7:1 on
  white and fails WCAG 1.4.11 for form fields.
- **Darker success/warning text** colours. The brand greens and oranges fail 4.5:1 as text.
- **Obsidian app patterns on top** (owner direction): file explorer, tabs and one
  split, quick switcher, tags section, local graph, settings as section list + pane.
  The look stays Notion; the navigation borrows from Obsidian. See PRD-044 § Notion and Obsidian.
- **Icons: Lucide** through UnoCSS `preset-icons` (build-time SVG, works offline),
  16px, 1.8 stroke, `slate`. Replaces today's Unicode glyphs.
- **A dark theme.** The brand brief has none ("Known gaps"); `colors-dark` follows
  Notion's own app (#191919 page, #202020 sidebar) and is contrast-checked.

## Principles

1. **The note is the page.** Chrome recedes: no top bar colour, no card around the
   note, no shadows on flat content. The title is the biggest thing on screen.
2. **Files stay visible.** FluffMind is Markdown on disk. The raw Markdown mode, the
   file path, the frontmatter (as properties) and the save state are first-class UI,
   not hidden settings (Foam/Obsidian users trust what they can see).
3. **One accent.** Purple marks the primary action, keyboard focus and "you are here"
   (current note in the graph, selected palette row). Links are blue. Everything else
   is neutral or a tag tint.
4. **Keyboard first.** Every action reachable from the command palette (`⌘K` / `Ctrl+K`);
   every interactive element focusable with a visible ring.
5. **Same UI, every mode.** Solo laptop, locked solo, VPS team: the shell is the same;
   only the vault switcher contents and the settings sections change.

## Colour roles

Light and dark values are in the front matter. Rules:

- **Text**: titles `ink`, body `charcoal`, secondary `slate`. `steel` only for
  ≥ 18px text or icons; `stone` never for text (2.6:1).
- **Placeholders** use `slate` in light and `steel` in dark (4.5:1+ on `canvas`; inputs
  are always on `canvas`, dark `steel` is only 4.4:1 on `surface`), never `stone`/`muted`.
- **Fills**: hover = `surface`, active/pressed/selected row = `surface-high`.
- **Borders**: `hairline` for decorative dividers; `border-input` for anything that
  must be seen to be used (inputs, checkboxes, segmented control outline).
- **Focus**: `2px solid primary` ring with 2px offset on `:focus-visible` only.
- **Tags**: a tag's colour is stable per name (hash of the tag → one of the 8 tints)
  unless the vault config pins it. Same colour in chips, board labels and graph groups.
- **Primary is never** body text, a large background, or a sidebar fill.
- **Syntax** (the Markdown source view, ADR-030, owner 6a 2026-12-12): the `syntax` table maps
  each highlighting role to an existing colour token, so it needs no new value and follows the
  theme. Use the token's `--fm-*` variable directly (no `--fm-syntax-*` copy). Every role is text
  at `code` size, so `stone` and `steel` are never used (marks, URLs, comments and line numbers
  are `slate`, and links and wikilinks `link-pressed`, since `link` is under 4.5:1 on `surface` in
  light); each pair is checked ≥ 4.5:1 on `canvas` and on `surface` (current line, fences) in both
  themes. The app-wide `link` colour is unchanged. Colour is never the only signal of meaning: the Markdown marks stay visible.

### Implementation path

The tokens ship as `--fm-<name>` CSS variables (names as in the front matter:
`--fm-canvas`, `--fm-slate`, `--fm-tag-blue-bg`…) in the **tokens file**,
[`packages/design-system/src/tokens/fluffmind.css`](packages/design-system/src/tokens/fluffmind.css),
with the same values as the prototype's
[`prototypes/ui-redesign/tokens.css`](prototypes/ui-redesign/tokens.css) (a test keeps
them equal), plus the type scale (`--fm-text-page-title` … `--fm-text-micro`, Uno
`text-page-title` … `text-micro`) and the focus ring width (`--fm-focus-width`, 2px).

The UnoCSS preset keeps the `color-mix()` transparency trick (see
`packages/design-system/AGENTS.md`) and exposes the new names as colours (`bg-canvas`, `text-slate`,
`border-hairline`). So that every screen moves at once with a small diff, UI-1 also
points the old MD3 role names at the new variables (table below); UI-10 removes the
aliases and `@material/material-color-utilities`.

| Old Uno / `--md-*` role (alias until UI-10) | Light | Dark |
| ------------------- | ----- | ---- |
| `primary` / `on-primary` | primary / on-primary | primary / on-primary (dark) |
| `primary-container` / `on-primary-container` | lavender / deep purple | |
| `secondary-container` / `on-secondary-container` (active nav row) | surface-high / ink | |
| `tertiary` (links) | link | link (dark) |
| `background`, `surface`, `surface-container-lowest` | canvas | canvas (dark) |
| `surface-container-low` (sidebar) | sidebar | sidebar (dark) |
| `surface-container` / `-high` / `-highest` | surface / surface-high / surface-highest | |
| `on-surface` / `on-background` | charcoal | charcoal (dark) |
| `on-surface-variant` | slate | slate (dark) |
| `outline` / `outline-variant` | border-input / hairline | |
| `error` and containers | error / red tag tint | |
| new: `tag-<name>-bg` / `tag-<name>-fg` | `tags` table | `tags` table |

## Typography

- Inter Variable for all UI and note text; mono stack for Markdown mode (`source-view`) and code.
- Note column: `body` 16/1.55, max 720px wide. In-note headings use `heading-1..3`
  (28/22/18), never the marketing display sizes.
- App chrome (sidebar, menus, forms, settings): `ui` 14px. Buttons `ui-medium`.
- `display` (36px) only on onboarding and the lock screen.
- Section labels in the sidebar and settings: `micro` (12px, 500, `slate`), sentence case,
  no uppercase tracking (Notion's app does not shout).

## Shape, depth, motion

- Radius: tags `xs`; sidebar rows, menu items, ghost buttons `sm`; buttons, inputs,
  popovers, palette rows `md`; cards, dialogs, palette panel `lg`; avatars and status
  dots `full`. **No pill nav items** (today's `rounded-full` sidebar rows go).
- Depth: flat by default (`hairline` borders). `subtle` on board cards; `card` on
  menus, popovers, toasts; `modal` on dialogs and the palette. Dark theme adds a
  1px `hairline` ring because shadows barely read on #191919.
- Motion: 150ms ease-out for hover, menus, sidebar collapse; nothing animates under
  `prefers-reduced-motion: reduce`. The graph's physics settle without animation in
  that case.

## Components

Buttons (all `md` radius, `ui-medium`, 32px tall in chrome, 40px in forms, 44px
touch target on mobile):

| Name | Use | Style |
| ---- | --- | ----- |
| `button-primary` | one per view: "Create vault", "Unlock", "Invite" | `primary` fill, `on-primary` text |
| `button-secondary` | "Cancel", secondary dialog actions | transparent, `border-input` 1px, `charcoal` |
| `button-ghost` | toolbar and row actions | transparent, `surface` on hover, `sm` radius |
| `button-danger` | delete vault entry, revoke token | `error` text, `border-input`; filled `error` only inside a confirm dialog |
| `icon-button` | sidebar/top-bar icons | 28px ghost, **always** `aria-label` + tooltip |

Forms: `text-input` 40px, `canvas` fill, `border-input` 1px, `md` radius, focus ring;
labels above (`ui-medium`), help text below (`caption`, `slate`), error text `error`
with `aria-describedby`. `segmented-control` (Rendered | Markdown, Local | Global):
`surface` track, `canvas` selected segment with `subtle` shadow, `ui-medium`.

App components specific to FluffMind:

| Component | Spec |
| --------- | ---- |
| `sidebar` | `sidebar` fill, 260px, right `hairline`. Header = vault switcher; then "Search" (opens palette), "New note", "Today's note", "Graph" rows; sections "Pinned", "Notes" (file explorer; its header "+", named "Add a note to the root", opens a `context-menu` of New note / New folder / From template… at the vault root, hidden when the vault is not writable; a folder row's menu has "New note from template…" right after "New note here"), "Tags" (with counts); footer = settings, theme, lock, snapshot status. Collapses to 0 with `⌘\`; on mobile it is a modal drawer. |
| `tab` | Top-bar tab strip (Obsidian): 30px, `sm` radius, `ui`; active = `surface-high` + `ink`; close button 20px with `aria-label`. Links with `aria-current`, not ARIA tabs (each tab is a page). |
| `pane-head` | Sticky line at the top of each pane: breadcrumb (`caption`, `slate`), read-only badge, close button on the split pane. |
| `page-icon` | Optional emoji from the `icon:` frontmatter key, 56px, above the title (Notion page header). No cover images. |
| `sidebar-row` | 28px, `ui`, `slate` icon 16px, `sm` radius, hover `surface-high`, current = `surface-high` + `ink` text + `aria-current="page"`. Tree rows indent 12px per level, chevron button separate from the link. A tree or "Pinned" name too long for the row stays on one line and is cut by a fade to the row's fill over its last `spacing.xl` (a CSS `mask-image` linear gradient, so it works on any fill: hover, current, `tree-drop`), applied only when the name overflows; never `text-overflow: ellipsis` (it reads like the `…` button). The full name shows in a `tooltip` and stays the accessible name (the fade is visual only); the row never widens the sidebar and its `…` button keeps its place. A **file row** (an attachment, ADR-029 § 3; MR2) is a link to the file (`noopener noreferrer`): a plain click shows it in the content view (`media-view`, its row then current like a note's), ⌘/Ctrl-, Shift- and middle-click open the raw file in a new tab or window; with a 16px `slate` type icon (`i-lucide-image`, `i-lucide-file-text` for a PDF) and its **full name** with the extension (`a.png`), under the same fade. Its `tooltip` always shows name and size (`a.png · 12 KB`), cut or not (note and folder rows keep the cut-only rule). Its menu is Open and Copy link, plus Move to…, Rename… and Delete… for a writer on a local vault; it drags like a note. Rename edits the stem only: the extension sits after the field as fixed `slate` text, never editable. "Show special folders" (Settings → Vault, a `checkbox` kept per browser and vault, on by default) shows or hides the `attachments/` folders and the templates folder with their content; every other folder always shows. |
| `vault-switcher` | Row with a 20px letter-avatar (tag tint from vault id), vault name `ui-medium`, chevron. Opens a menu: vault list with check on current, "Add vault…" (admin/solo), "Vault settings". |
| `top-bar` | 44px, `canvas`, no border until scrolled (then `hairline`). Left: sidebar toggle (when collapsed), breadcrumb (`vault / folder / note`). Right: save state, mode toggle, "Attach file" `icon-button` (paperclip, `aria-label` + tooltip; a writer in Rendered mode only), split, right-rail toggle, `…` menu. On mobile "Attach file" is the first item of the bottom bar's `…` menu. |
| `save-state` | `caption`, `slate`: "Saved", "Saving…", "Offline — changes kept locally"; snapshot state "Snapshot 2 min ago" / "Snapshot unavailable" with a dot (`success` / `warning` / `error`). Text, not colour alone. |
| `properties` | Frontmatter shown under the title as rows: key (`slate`, 120px) and value; `tags`/`keywords` render as `tag-chip`s. Collapsible; edits write YAML. |
| `tag-chip` | `xs` radius, 2px 8px, `caption` 500, tag tint bg/fg. Clickable → search `tag:<name>`. |
| `wikilink` | resolved: `link` colour, no underline until hover; unresolved: `slate` with dashed underline, title "Create note". A link to a vault file (`[[doc.pdf]]`, `[text](../attachments/doc.pdf)`: an attachment extension) opens its `media-view` on a click, the right pane on Alt-click, the raw file in a new tab on ⌘/Ctrl- or middle-click (its href); when no file matches it takes the unresolved look without "Create note". |
| `right-rail` | 300px, `canvas`, left `hairline`. Tabs (`segmented-tab`): Backlinks, Outgoing, Outline. Backlink item = note title + 2-line context snippet with the link highlighted. Below 1280px it becomes a bottom section of the note. |
| `command-palette` | 640px max, `lg` radius, `modal` shadow, top 15vh. Input 52px with no border; results grouped (Recent/Notes, Tags, Commands, Vaults) with `micro` headers; selected row `primary-container`. `combobox` + `listbox` ARIA, `aria-activedescendant`. Modes: all (`⌘K`, `>` = commands), notes (quick switcher `⌘O`), link (`[[` picker: notes, then an "Attachments" group matching the query), vaults, template (the vault's templates, `i-lucide-layout-template`: label = file name without `.md`, hint = its path, sorted by name; no results list but one line while it loads, and one `body` + `caption` empty state: "No templates in `<folder>/`" and "Add notes to that folder to use them as templates", or "This server is too old for templates" on an older remote vault), file (the editor's `/embed`, "Embed which file?": the vault's files under "Attachments", those of the note's folder and its `attachments/` first, then the rest by path; fuzzy on the path, the name included; label = file name, hint = its path; no server search). |
| `slash-menu` / `menu` | `menu` surface, `card` shadow, `md` radius, 32px items. Slash menu = `listbox` with focus kept in the block; other menus = `menu`/`menuitem` with arrow keys, `Esc` returns focus to the trigger. Files in the slash menu (found by name, not in the base list): "Image" (`/image`: the file picker, images only), "Image or file" (`/media`: any vault file type; an image is shown, any other file a chip) for a writer on a local vault, and "Embed a file" (`/embed`: a file link line after it is embedded, else the palette's file mode) for a writer on any vault. |
| `context-menu` | The same `menu` surface and items at the pointer: right-click, or a 500ms long press on touch (no text selection). A tree row's context menu holds the items of its `…` button (PRD-047 D1a); `Esc` returns focus to the row. An image, PDF or chip line's context menu (also the context-menu key / Shift+F10 on its focused line) holds the items of its `block-more`. |
| `block-more` | A file line's `⋯` (image, PDF, `attachment-chip`; PRD-048 § 12): an `icon-button` (`ellipsis`, named "Actions for <name>") at the line's top right (`xxs` inset, `canvas` fill), shown on hover or while focus is in the line at ≥ 768px, always below 768px (44px target). Its `menu` and the line's `context-menu` hold, in order: "Edit" (pencil; the line's form), "Show as embed" (image icon; on a chip) or "Show as link" (link icon; on an image or PDF; none for a sized `![[x.png\|300]]` or a web image), "Open" (external-link; the file in a new tab, when it exists), then after a separator "Delete file" (`error`, trash; a writer on a local vault, the A2 confirm). A reader gets "Open" only. An item gives the focus back to the line (Edit: to the form's first field). The block menu (`⌘/`, the handle) of such a line lists "Edit", then only the conversion that applies ("Embed" `![]()` or "Link" `[]()`), "Delete file", "Delete block". |
| `tree-drop` | Drag and drop in the tree (PRD-047 § 6): fine pointer at ≥ 768px only, for writers who may move. The folder row, "Notes" header or root zone that takes the dragged row: `primary-container` fill, `on-primary-container` text, a 2px inset `primary` ring (`--fm-focus-width`), `sm` radius. A zone that cannot take it (the row itself, its folder, a folder inside it) shows nothing and the cursor says "not allowed". While a row drags, a root zone (28px, dashed `border-input`, `sm` radius, `caption` "Vault root" with a folder icon) shows under the tree; a folder hovered 600ms opens; the list scrolls near its edges; `Esc` cancels. |
| `graph-canvas` | `canvas` bg; nodes `slate` 4–10px by degree; current note `primary` with a 2px ring; tag-group colours from `tags` fg; edges `hairline` (hover path `primary` 1.5px). Labels `caption` shown on hover/zoom ≥ 1.2. Controls in a floating `card` panel. |
| `board` | Columns on `surface` with `md` radius; cards `canvas`, `hairline`, `subtle` shadow, `ui` title, tag chips. |
| `lock-card` | Centered 360px card (`lg`, `hairline`, no shadow) on `sidebar` fill: logo, vault/instance name, PIN (6 boxes, `inputmode="numeric"`) or password field, `button-primary` "Unlock", lockout message. |
| `image-block` | An image line (or a vault PDF, a `broken-embed`) in a note (PRD-048 § 6). At rest: the image only, no field, no frame (`sm` radius on the image, up to 256px high). A writer focuses it by the arrow keys or a click on it (a web image; a click on a vault image opens its `media-view`, Alt-click the right pane, ⌘/Ctrl-click the raw file in a new tab) (`role="group"` named by its alt text, else the file name): a 2px `primary` outline (`--fm-focus-width`, `md` radius, offset 4px); while focus is anywhere in it a `hairline` 1px outline frames it and its fields show under the image: URL, alt text (a missing one is `caption` `slate` help text, never the error state) and "Decorative image". The block menu (`⌘/`, the handle), its `block-more` and its context menu start with "Edit" (focuses alt text; URL for a PDF). A reader sees the image only (its menus: "Open"). |
| `upload-placeholder` | The line a file takes while it uploads (ADR-026): `caption`, `slate`, a 16px spinner icon (still under `prefers-reduced-motion`) and "Uploading photo.png…" in a `role="status"`; replaced by the image, or removed with an error `toast` (too large, type, permission, vault size limit, network). |
| `broken-embed` | An image line that cannot show (file missing, several files with that name, a refused URL, a file that is not an image): `slate` `ui` text in a box with a dashed `hairline` border, `md` radius, `sm` padding, an image-off icon, the raw target in mono, the reason, and an "Open" link (`link`, new tab, `noopener noreferrer`) when the file exists but cannot show. |
| `pdf-frame` | A line that is only a vault PDF (`![](doc.pdf)`, `![[doc.pdf]]`; ADR-026): full content width, `md` radius, `hairline` border; a title bar (`ui`, `slate` file icon, the file name, then "Delete file" for a writer and "Open" as `button-ghost`; "Open" = in a note, a click the `media-view`, ⌘/Ctrl-click a new tab; on the `media-view`, a new tab; `noopener noreferrer`) over the browser's PDF viewer in an `iframe` (no `sandbox`: the response headers are the safety) titled with the file name, 4:3 up to 70vh, scrolling inside the frame. |
| `attachment-card` | A vault file shown as a card instead (a PDF below 768px or where the browser has no inline PDF viewer): `hairline` border, `md` radius, `sm` padding, a 20px `slate` file icon, the name (`ui-medium`) and size (`caption`, `slate`), then "Delete file" for a writer and "Open" as `button-ghost`. |
| `history-panel` | A note's versions (card history-4, PRD-054 F10). A modal `dialog` named "History of <title>": a side panel on the right, `28rem` at most, `canvas` fill, `hairline` left border, over a transparent scrim (it only catches the outside click); below 768px a bottom sheet (up to 85vh, `lg` radius on top). Head: the title (`h3` scale) and a close icon button. List: one `h3` per day (`micro`, uppercase, `slate`: "Today", "Yesterday", else the date), under it one row `button` per version (44px tall on mobile): time, author, a `tag` (`gray`) for how it was written, and a `tag` (`purple`) "Restored". A version opens in place: its meta line, then its text in a read-only `mono` region (`surface` fill, `md` radius, wrapping), or, after "Compare with current", the line diff: `−` rows on the `tag-red` tint, `+` rows on the `tag-green` tint, unchanged rows plain, each changed row also named for screen readers (never colour alone). The footer holds the actions, last in the DOM and at the bottom of the sheet: "All versions" (`button-ghost`), "Compare with current" (`button-secondary`, `aria-pressed`), then for an owner "Delete this version…" (`button-danger`) and for a writer "Restore this version…" (`button-primary`); the list's footer holds "Older versions" and, for an owner, "Clear history…". Restore, delete and clear each ask in a `confirm-dialog`. Errors are an inline `role="alert"` line. |
| `trash-view` | Recently deleted (card history-5, PRD-054 F6, F7). A vault page in the page container (`h1` "Recently deleted", a `caption` line). One `button` row per deleted item, newest first (44px tall on mobile, `aria-current` on the chosen one with a `surface` fill): a `tag` (`gray`) for its kind, its path, and a `caption` line with who, when, files and size. The chosen item opens under the list, after a `hairline` top border: its path (`h3` scale), a caption, for a folder a list of its files (rows like the list's, `aria-pressed`), then the preview: a note's text in the `history-panel`'s read-only `mono` region, an image (`md` radius, at most 24rem tall), or a download link. Actions last in the DOM and right-aligned: "Delete permanently…" (`button-danger`) then "Restore" (`button-primary`), and below the list "Empty Recently deleted…" (`button-danger`), for writers only. Restore asks nothing and a toast says where it landed; the others ask in a `confirm-dialog`. Empty state: `empty` with the trash icon. |
| `media-view` | A vault file opened from the tree, `/v/<vault>/f/<path>` (card media-5): a content page, wide (no max width), under the `pane-head` (breadcrumb `vault / folders / file`, read-only badge). The file name as the view's `h1` (`page-title`, wraps anywhere), one `caption` `slate` line "size · folder" ("Vault root" at the root), then the actions as `button-ghost` `sm` with a 16px icon: "Open in new tab" (the raw file, `noopener noreferrer`), "Copy link" (the Markdown link, as the row's), and for a writer on a local vault "Move to…", "Rename…" and "Delete…" (`button-danger`; the row's dialogs). Then the file: an image (an SVG too, always an `<img>`, never inline) centred, fit to the page width and 70vh, `sm` radius, inside a toggle `button` (one name, "Actual size", with `aria-pressed`; zoom-in / zoom-out cursor, focus ring): a click shows it at its actual size from the left edge, scrolling inside the page; a PDF is the `pdf-frame` (or `attachment-card`). Below 768px the actions come after the file (44px tall). A file not in the vault (moved, deleted, failing to load, or a path with a dot segment) is the `empty-state` "File not found" with "Go to the vault home"; a remote vault whose server cannot be reached shows the remote-unavailable state (Retry, Sign in again) instead. |
| `html-page` | A vault `.html` / `.htm` file, `/v/<vault>/p/<path>` (ADR-033): under the `pane-head`, one `caption` label line outside the frame (shield icon, "<name> · HTML page, sandboxed", `hairline` bottom border), then the sandboxed `iframe` filling the pane, at least `page-frame-min-height`, no border, `surface` fill (in the dark theme the browser paints an opaque white backdrop, so an unstyled page stays readable). A page over 25 MiB or not in the vault is an `empty-state`. |
| `share-dialog` | "Share…" on an `html-page` (owners of a local vault; in the page's button bar, after the content below 768px). A dialog: the residual risk as a `caption`, expiry (radio: a number of days, default 7, at most 30; or "Until revoked", never preselected), "Create link". The URL is shown once in a secret box with an "Open the link" link. Below, the vault's links (the open page's first): path, expiry, "Revoke" (danger, confirmed). |
| `public-page` | The wrapper of a public link, served by the binary without the app: a `caption` label bar ("Shared HTML page, sandboxed", `hairline` bottom border) outside a full-height sandboxed frame, in the browser's colour scheme. An unknown, expired or revoked link is a centred "Link not available" message. No script. |
| `attachment-chip` | A line that is only a link to a vault file (`[name](path)`, `[[target]]`, `[[target\|name]]`; ADR-029 § 6), and what a dropped file that is not an image becomes. An inline-flex row on a line of its own: a 16px `slate` type icon, the name (`ui-medium`, `charcoal`; the link text, else the file name) and the size (`caption`, `slate`), `hairline` 1px border, `md` radius, `xs` (vertical) / `sm` (horizontal) padding, hover fill `surface`. The whole chip is the link (`noopener noreferrer`, its accessible name "name, size"): a click opens the file's `media-view`, Alt-click the right pane, ⌘/Ctrl- or middle-click the raw file in a new tab. Unresolved (no file, several with that name, a refused path): the `broken-embed` look (dashed `hairline` border, `slate` text, a file-x icon, the reason in place of the size), not a link. Like an `image-block`, the line around it is focusable for a writer (`role="group"`, 2px `primary` outline, `md` radius, offset 4px): Enter adds a line below, ↑ / ↓ go to the neighbouring block, Backspace / Delete delete the block, `⌘/` opens the block menu ("Edit", "Embed", "Delete file" for a writer on a local vault, "Delete block"); Tab reaches the link, then its `block-more`. "Edit" shows, under the chip, a "Link text" field (placeholder: the file name) and a "Path" field (`text-input`s, `xs` gap) like the `image-block` form: they write the line in its own form (Markdown link, or wikilink while it can hold them) and hide once focus leaves the line. |
| `source-view` | Markdown mode of a note or a board (ADR-030): the whole file in a code editor that **fills the pane** (a wide page: not the note width setting), `canvas` fill, no border or card around it, the file path `caption` under it. Text `code` (14/1.6, mono), coloured by the `syntax` roles; soft wrap always, no horizontal scroll. **Gutter** (≥ 768px): line numbers right-aligned in `gutter-number`, the current line's in `gutter-number-current`, `xs` padding each side, no border; below 768px no gutter and `md` side padding. **Current line**: `current-line` fill across the text and gutter while focused. **Selection**: `selection`. **Fold marker**: the frontmatter block (`---` … `---`) only, open by default; a 16px Lucide chevron (`slate`) in the gutter on its first line, a `button` named "Fold properties" / "Unfold properties" with a tooltip (CodeMirror hides its gutter from assistive tech, so that button stays out of the Tab order: the keyboard folds with `⌘⌥[` / `⌘⌥]`, `Ctrl+Shift+[` / `]`, announced in a live region); a folded block shows its first line then `…` in a `surface` chip (`xs` radius). Below 768px the marker stays at the start of the line (44px touch target). **Search** (`⌘F` / `Ctrl+F`, focus in the view): a panel at the top of the view (at the bottom below 768px, § Mobile), a `text-input` and `icon-button`s Previous / Next / Close, matches `primary-container`, the current match with a 2px `primary` outline; `Esc` closes it and returns focus to the text; `Enter` / `⌘G` / `F3` next match, with `⇧` previous. No other search key (go to line, select next or all matches). The text area has the accessible name "Markdown source of <title>"; no focus ring on it (the caret and current line show focus). Read-only: the same view, not editable, no current-line fill. |
| `code-block` | A fenced code block in Blocks mode (ADR-030 § 1 extension, owner 1c and 2b, 2026-12-12): `surface` fill, `md` radius, `sm` padding, text `code` (mono). **Unfocused**: the text coloured by the `syntax` roles of its fence language (plain `charcoal` for an unknown or missing language, and until the highlighter has loaded), soft wrap; line numbers in a gutter (`gutter-number`, right-aligned, `xs` padding, no border) when the block has 2 lines or more, at ≥ 768px only. **Focused** (a writer editing it): today's plain text editing, no colours and no gutter, so the text does not move when focus enters (the gutter's width is kept as left padding at ≥ 768px), nor while typing (that padding stays as it was at focus time, even when a 2nd or a 10th line is added; it follows the text when focus leaves). Line numbers are not part of the text: not selectable, not copied, hidden from assistive tech. |
| `toast` | Bottom centre (above the bottom bar on mobile), `card` shadow, `ui`, auto-dismiss 5s except errors (closed by hand); `role="status"` / `role="alert"`. "Copied: …" after every copy button. An info toast may carry one action, a `ghost` `sm` button after the text ("Undo" after `/template`; 44px tall below 768px); it runs once and closes the toast. Such a toast lasts 10s, its time paused while the pointer is over it or the focus in it. **F8** moves the focus to the newest action (its text ends, for screen readers only, with "Press F8 for “Undo”."); `Esc` there, or running it, gives the focus back where it was. |
| `empty-state` | Icon 32px `stone`, `heading-3`, one `ui` sentence, one action. |
| `module-row` | A built-in module in Settings → Modules (instance) or Settings → Vault's Modules tab (ADR-031 § 1): the settings `setting` row (name `ui-medium` `ink`, one `caption` `slate` description, a "Network" `tag-chip` (`data-c="orange"`) after the name when it reaches the network or the host), its switch a `checkbox` on the right labelled "<name> on"; read-only (`disabled`) for whoever cannot switch it. Below 768px the checkbox goes under the text. No module: the `empty-state` (puzzle icon) "No modules available" and one sentence, no action. The section list always shows Settings → Modules (puzzle icon, after Security) to admins and the solo owner, with or without modules (owner decision 2026-12-14). |
| `schema-form` | A module's settings rendered from its schema: one `field` per entry (label above, help `caption` below): `string` / `url` / `int` a `text-input` (`type` url / number), `enum` a native `settings-select`, `bool` a `checkbox`, `secret` never a value: "(set)" or "Not set" in `ui` `slate` and a `button-secondary` "Change" that replaces it with an empty password `text-input` (write-only). Required fields say so in their label. |
| `sync-overview` | Settings → Vault → Synchronisation's first block (PRD-050 § UI sketch, card sync-4), for writers and up: one row per source, Git first then each target (44px min, `hairline` bottom border): a status dot (`success` up to date; `warning` waiting for a confirm or with conflicts; `error` failed, signed out or refused; `stone` never run or off), the name `ui-medium` `ink` ("WebDAV — nas"), then one `caption` `slate` line "mode · status · N conflicts · last run 5 min ago" (text, never the dot alone). On the right, as `button-secondary` `sm`: "Fix" (owners, signed out or refused: opens the target's form and focuses it) and "Sync now" (writers and up, named "Sync <id> now"). Under the rows "+ Add a target" (`button-secondary`, owners, when a sync module is on for the vault; else a `caption` pointing at the Modules tab). Below 768px the rows keep only "Fix"; "Sync now" (every target) and "Add a target" stack full width, 44px tall, at the bottom of the tab, above the tab strip. The sidebar footer's status row sums Git and the targets in one dot and line ("Synced", "Synced · 3 conflicts", "Sync waits for a confirm", "Sync needs attention"; Git's own words with no target) and links to this tab. |
| `sync-target` | One target below the Git block: a native `details` (open when it is the only one, just added, or fixed) whose `summary` is "<kind> — <id>" (`ui` 600, 44px, focus ring). Inside: the status line (dot + words), the error `caption` in `error`; a waiting first run or mass delete as a `surface` box (`hairline`, `md` radius, `sm` padding) with what it will do and "Review and sync…" (`button-secondary`, writers and up; a confirm dialog, `danger` for a mass delete); then the `conflict-list`; then for owners only "Settings": the `schema-form`, Mode (`radio-group` "Sync both ways" / "Back up only"; "Sync both ways" disabled with the reason as help when the vault already has a two-way source), "Every (minutes)", and the actions Save (`button-primary`), Test connection (`button-secondary`; tests the form as it stands, nothing saved, the result in a `caption` `role="status"`, `error` when it fails) and Remove target… (`button-danger`, confirm). Save tests first and saves only when the test passes; a failed test keeps the form and offers "Save anyway" (`button-secondary`). "Add a target" is the same form in a section titled "Add a target" with Kind (native `settings-select`) and Name first, and "Test and add" / Test connection / Cancel ("Add anyway" after a failed test). One announcement per change: a Sync now says its outcome once, as a toast ("nas: Up to date · 1 conflict"); the status lines (overview rows, the target's) are plain text, never live regions. The test result's `role="status"` paragraph is always rendered (empty until a test), so its text is announced. A reader sees neither; a remote vault shows only its server link. |
| `sync-key` | Encryption of a target (card sync-5): under "Every (minutes)", the `checkbox` "Encrypt files on the target" with its help (in "Add a target": names stay readable, contents use this vault's key; on a saved target: a change re-uploads every file after the next run's confirm, then deletes the old copies, T1a). Turning it on shows a `surface` box (`hairline`, `md` radius, `sm` padding) with the vault's key: with none yet, a `caption` and "Create a key" / "Import a key" (`button-secondary`; import is a `text-area` + "Import" / Cancel); a key just created as a `secret-box` (Copy) under a `caption` saying it is shown once, then the `checkbox` "I saved this key", required before "Test and add" / Save enables; a key already there as its public `age1…` recipient (mono `caption`, wrap anywhere), never the secret, with the `checkbox` "I have this key saved elsewhere" required the same way; "Remove the key" (`button-secondary`, confirm, `danger`) while no target of the vault encrypts. Unticking keeps the box mounted (hidden), so a key shown once is not lost. A saved encrypted target shows "Encrypted with this vault's key" (`caption`, lock icon) under its status. |
| `conflict-list` | Under a target, writers and up: the heading "Conflicts", one `caption` sentence, then one line per conflict copy still in the vault: the original's path and the copy's path as links (`link`, mono `caption`, wrap anywhere) joined by a `slate` "↔"; each opens its note (or media view). |
| `welcome-banner` | On a vault home, above its `empty-state`, for the solo owner and team admins until dismissed in this browser (PRD-044 decision 9): a labelled region, `surface` fill, `hairline` 1px border, `lg` radius, `md` padding, left-aligned. A head line (16px `primary` sparkles icon, the title "Welcome to your vault “name”" `ui` 600, a dismiss `icon-button` on the right), one `ui` `slate` sentence, the vault's folder in mono `caption` `charcoal` (wraps anywhere), then "Rename" (→ Settings → Vault) and "Add vault" (→ the onboarding) as `button-secondary` links. `Esc` inside it dismisses too; the focus then goes to `main`. Below 768px the two actions stack under the text, 44px tall. |
| `menu-entry-banner` | The Linux AppImage only, on a vault home above `welcome-banner`, until answered: the same box as `welcome-banner`, the title "Add FluffMind to the menu?" `ui` 600, one `ui` `slate` sentence, then `button-primary` "Add to the menu" and `button-secondary` "No thanks" (no dismiss icon: a no is remembered). Below 768px the buttons stack, 44px tall. |

## Accessibility rules (non-negotiable)

- Contrast: text ≥ 4.5:1 (≥ 3:1 at ≥ 18px), UI boundaries and focus ring ≥ 3:1; the
  values above are checked for both themes.
- Every icon-only control has an `aria-label`; no `div`/`span` with click handlers.
- Landmarks: `nav` (sidebar), `main` (note), `aside` (right rail); a "Skip to content"
  link; one `h1` per view (the note title).
- Tree: `role="tree"` with arrow-key navigation, or plain nested lists of links with
  separate toggle buttons. Graph: a keyboard-reachable alternative (the "Linked notes"
  list in the right rail) because a canvas is not navigable.
- Focus moves into dialogs/palette and back to the trigger on close; `Esc` closes.
- `prefers-reduced-motion` and `prefers-color-scheme` respected; theme override in
  Settings → Appearance (System / Light / Dark).
- Touch targets ≥ 44px on mobile; no `user-scalable=no`.

## Responsive

| Width | Shell |
| ----- | ----- |
| < 768px | Title on top; a bottom bar holds ☰, the view switch and `⋯`; sidebar = modal drawer with its action rows at the bottom; no tabs, no split; right rail → sections under the note; palette = bottom sheet; note padding 16px; touch targets 44px. |
| 768–1279px | Sidebar visible (collapsible); tabs; right rail renders under the note. |
| ≥ 1280px | Sidebar + tabs + note (720px column, centred, or two panes when split) + optional right rail. |

The `cda-design-loop` pass checks these three widths: **375, 768, 1440**.

### Mobile: controls at the bottom (owner, 2026-12-07)

Below 768px, **primary controls go at the bottom of the screen, near the thumbs**: the
controls a view is for (filters, view switches, the main action, navigation between
sections) sit at the bottom, or stack under the content, never as a bar at the top.
The top keeps only the title and context (breadcrumb, read-only badge). Example: the
graph's filters panel stacks **below** the graph and its zoom buttons sit bottom-right
(parity test `graph.mobile`). Owner, the same day ("mobile tout en bas"): **all** of them,
the command palette included. The prototype applies it at 375px; the screens and their
parity tests are listed in `foam/board/epic-ui-redesign.md` § Mobile rule.

On real phones: size the shell with `100dvh` (`100vh` fallback) so the bottom bar is never
behind the browser toolbar; the viewport meta sets `viewport-fit=cover,
interactive-widget=resizes-content`; bottom bars pad by `env(safe-area-inset-bottom)`.
**Keyboard rule**: anything pinned to the bottom (palette sheet, its input) stays above the
on-screen keyboard: `resizes-content` covers Android, a `visualViewport` resize offset covers
iOS Safari.

### Page containers (one rule each, no per-page widths)

- **Content page** (note, tag view, missing note): pane header with breadcrumb, then
  the page container — `note-max-width` column plus `spacing.page` side padding,
  centred in the pane on wide screens; **everything inside is left-aligned** (title,
  captions, lists). Only empty states centre their own text.
- **Wide page** (board, graph list): same pane header and left edge as a content page,
  no max width.
- **Settings**: the section list plus a pane that fills the rest of the main area; every
  section (and every Team or Vault tab) renders in the same content container, left-aligned,
  `settings-content-width` max. Fields, tables and tabs take the container's full width;
  no section sets its own width.
- **Full-screen card** (lock, sign-in, onboarding): centred card, by design.

## Do / Don't

Do: keep the note column calm; use tag tints for meaning (tags, statuses); show the
file truth (path, Markdown, save state); use one `button-primary` per view.

Don't: marketing hero bands or illustrations inside the app; purple on large areas;
pill-shaped buttons or nav rows; colour as the only signal (always text or icon too);
new one-off hex values in components (add a token here first).
