# UI redesign prototype (temporary)

> **Temporary.** This folder exists only while the UI redesign is designed and built
> ([PRD-044](../../foam/prd/PRD-044-ui-redesign.md), [epic](../../foam/board/epic-ui-redesign.md)).
> It is **deleted in slice UI-10**, once the redesign ships. Do not import from it or
> link to it from the app. CI only runs the parity suite against it (`e2e/parity/`, job `parity-ui`):
> every parity test must pass here, and its screens are the screenshot baselines. The `data-testid`
> attributes in `app.js` are the selectors that suite shares with the app; keep them.
>
> It is also the **definition of done**: the shipped UI must match it all the way. Every
> screen, menu, interaction and state here is listed in the epic's
> "Definition of done = prototype parity" checklist with the card that ships it. UI-10
> deletes this folder only when that checklist is fully ticked and the owner signs off.
> A change to the prototype must update that checklist in the same PR.

A clickable, UI-only prototype of the Notion + Obsidian redesign, for the owner to
validate the screens before any app code changes. Plain HTML/CSS/JS: no build step,
no backend, no network. The data is a small fake vault in `data.js` and resets on reload.

## Open it

Double-click `index.html` (or `open prototypes/ui-redesign/index.html`). Any recent
Chrome, Firefox or Safari. The font falls back to the system UI font (the real app
self-hosts Inter).

## Files

| File | What it is |
| ---- | ---------- |
| `tokens.css` | The design tokens from the root `DESIGN.md` as `--fm-*` CSS variables, light and dark. **The one file the real implementation reuses** (slice UI-1). |
| `styles.css` | Prototype component styles, using only the tokens. |
| `data.js` | Fake vaults (Handbook, neomind agent memory, a read-only Archive), users, teams, tokens. |
| `app.js` | Hash-routed screens and interactions. Throwaway code. |

## How to review (owner checklist)

The **Prototype controls** panel (bottom right, dashed border) switches the instance
type, the lock mode and the theme, and links to every screen. It is not part of the design.

1. [ ] **Shell** — sidebar (vault switcher, Search, New note, Today’s note, Graph,
   Pinned, Notes tree, Tags), tabs in the top bar, breadcrumb, save state. Does it feel calm enough?
2. [ ] **Editor** — open *Onboarding*. Click a line: it shows its whole Markdown line,
   prefix included (Obsidian-style live preview; adopted, PRD-044 decision 3). Typing or
   removing `## `, `- `, `- [ ] `, `> ` changes the line's type. Type `/` on an empty
   line for the slash menu; `⌘/` / `Ctrl+/` turns the current line into another type.
   `Enter` / `Backspace` / arrows between lines. Click a blue wikilink to follow it; a
   dashed one creates the note.
3. [ ] **Rendered ⇄ Markdown** — top-bar toggle (`⌘⇧M` / `Ctrl+Shift+M`) shows the whole file, frontmatter included.
4. [ ] **Properties** — frontmatter as rows under the title, tags as coloured chips, file path visible.
5. [ ] **Right rail** — Backlinks / Outgoing / Outline tabs and the local graph.
6. [ ] **Tabs and split** — `⌘`/`Ctrl`-click a note for a new tab; `Alt`-click or the split button for a side-by-side pane (always a different note: one note is never edited in two panes).
7. [ ] **Command palette** — `⌘K` / `Ctrl+K`: notes (title and content), tags, commands; type `>` for commands only; `⌘↵` opens to the right.
8. [ ] **Quick switcher** — `⌘O` / `Ctrl+O`: notes only, “Create note …” when nothing matches.
9. [ ] **Vault switcher** — click the vault name (top of the sidebar). Try *neomind* (agent memory) and *Archive* (read-only in team mode).
10. [ ] **Graph** — sidebar → Graph: filter, tag, colour by tag/folder, zoom; the list below is the keyboard alternative.
11. [ ] **Daily note** — “Today’s note” creates `journal/<today>.md`.
12. [ ] **Board** — *Sprint board*: board view of a Markdown file; Markdown mode shows the file.
13. [ ] **Lock screen** — controls → Lock: *PIN* (`123456`) or *Password* (`fluffmind`); 5 wrong tries lock it with a countdown. *Team login* shows the VPS sign-in.
14. [ ] **Settings** — Appearance, Vault (Git snapshots, remove entry), Agents (create/revoke token), Security (solo lock vs team sessions), Team (members, teams, vault access, invitation links). Switch *Solo laptop* / *VPS team* to see what changes.
15. [ ] **Onboarding** — controls → Onboarding (or vault switcher → Add vault…).
16. [ ] **Dark theme** and **mobile** — toggle the theme; narrow the window to about 375px: every primary control moves to the bottom, near the thumbs (owner, 2026-12-07): a bottom bar with ☰, Rendered/Markdown and `⋯`; the drawer's Search … Graph rows and vault switcher at its bottom; the palette as a bottom sheet; the settings section strip, Team tabs and Invite / Create token buttons at the bottom. The rail moves under the note.

Write feedback as comments on the PR, or tick/annotate this list in a review.

## Known limits (on purpose)

- Nothing is saved to disk; reload resets the data.
- Drag and drop, renaming links on rename, real search ranking, image/code/table blocks: not prototyped.
- Some buttons only show a toast (“Not wired in the prototype”).
