# Search and navigate

## Search and commands

- `⌘K` / `Ctrl+K`: the **command palette**. Type to search note titles, paths and text, and
  tags. Start with `>` to list commands only (new note, today's note, graph view, history,
  Recently deleted, switch vault, theme, settings and more).
- `⌘O` / `Ctrl+O`: the **quick switcher**, notes only. If no note has that title, the last row
  creates it.
- In either, `⌘Enter` / `Ctrl+Enter` opens the note to the right.

Search looks in one vault at a time.

![Searching a word in the command palette and opening the note](/media/search.gif)

## Sidebar

- **Search**, **New note**, **Today's note** and **Graph**, then **Pinned** notes, the file tree
  and **Tags**; **Recently deleted**, **Settings** and the theme switch are at the foot. On a phone
  the sidebar is a drawer, with those actions near your thumb.
- Pin a note from its menu (**Pin to the sidebar**). Pins are yours: in a shared vault, each
  person has their own, and nothing is written to the vault.
- Every file and folder has a menu (right-click, `⋯`, or a long press on touch): see [Organise
  notes and folders](./organise-notes).
- `⌘\` / `Ctrl+\` hides or shows the sidebar.

## Tabs and split view

A click opens a note in the current tab. `⌘`-click (`Ctrl`-click) opens a new tab. `Alt`-click, or
the split button in the top bar, shows a second note on the right. Phones have no tabs and no
split view: the menu button opens the sidebar, and the actions are in the bottom bar.

## Today's note

**Today's note** opens `journal/YYYY-MM-DD`, creating it the first time (tagged `journal`, with
the date as heading).

To use your own layout, create the file `.foam/templates/daily-note.md` in the vault (the Foam
convention). Its `$FOAM_DATE_…` variables are filled, and its `foam_template.filepath` can move
the daily notes elsewhere:

```md
---
foam_template:
  filepath: 'journal/$FOAM_DATE_YEAR/$FOAM_DATE_MONTH-$FOAM_DATE_DATE.md'
tags: [journal]
---
# $FOAM_DATE_YEAR-$FOAM_DATE_MONTH-$FOAM_DATE_DATE
```

The `foam_template` block is not copied into the note. This is separate from the
[templates folder](./templates).

## Appearance and language

**Settings → Appearance** holds the theme (System, Light, Dark), the language (English or
French), whether notes open **Rendered** or in **Markdown**, and the note width (readable column
or full width). These stay in your browser.
