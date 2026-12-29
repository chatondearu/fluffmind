# Kanban boards

A board is a Markdown note in the **Obsidian Kanban** format: columns are `##` headings, cards
are checklist lines. It opens as a board in FluffMind and stays an ordinary file everywhere else.

![A Kanban board with three columns](/media/board.png)

## Make a board

There is no "New board" button: create a note, switch it to **Markdown** mode (`⌘⇧M` /
`Ctrl+Shift+M`) and write:

```md
---
kanban-plugin: board
---

## To do

- [ ] Write the outline
- [ ] Ask Sam for figures

## Done

- [x] Pick a title
```

Switch back to **Board**. Boards already made with Obsidian's Kanban plugin open as they are.

## Use it

![Dragging a card to the next column](/media/boards.gif)

- **Add card**, **Add column**, and rename a column by clicking its title.
- Click a card to edit it. `Enter` saves, `Shift+Enter` adds a line, `Esc` cancels. Card text
  takes `[[wikilinks]]`, `#tags`, bold, italic and code.
- **Drag** cards and columns. With the keyboard, open a card's `⋯` menu and pick
  **Move to …**.
- **Mark as done** ticks the card's checkbox.

Changes save by themselves. If someone else changed the file meanwhile, your edit is not written
over it: reload the board.
