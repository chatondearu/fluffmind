# Writing notes

A note is one Markdown file. The editor shows it formatted and keeps the file readable by any
other tool: saving rewrites only what you changed.

## Title and properties

The big title at the top is the note's title. Under it, **Properties** are the note's
*frontmatter* (`---` block at the top of the file): **Add property** adds one, and a list value is
written with commas between items. See [How a note's title is chosen](#how-a-note-s-title-is-chosen).

## Blocks

The note is a stack of blocks: a paragraph, a heading, a list item, a table. The line you are
editing shows its Markdown (`## `, `**bold**`); the others show the result.

- Press `/` at the start of a line for the menu: Text, Heading 1 to 3, Bulleted and Numbered
  list, To-do, Quote, Divider, Link to note, Today's date. Type a few letters to reach the rest:
  **Callout**, **Code block**, **Table**, **Mermaid diagram**, **Image**, **Image or file**,
  **Embed a file** and **Template**.
- Or type the Markdown: `# `, `- `, `1. `, `- [ ] `, `> ` turn the line into that block.
- Point at a block to get its handle: drag it to move the block, click it for **Turn into**
  and **Delete block**. `⌘/` (`Ctrl+/`) opens the same menu from the keyboard.
- `Tab` and `Shift+Tab` indent and outdent list items.

Select text and press `⌘B`, `⌘I` or `⌘E` (`Ctrl` on Windows and Linux) for bold, italic or code.
All shortcuts: [Keyboard shortcuts](./shortcuts).

Also here: [images, PDFs and files](./attachments), [templates](./templates) and
[Kanban boards](./boards).

## Saving

There is no Save button. On a computer the top bar says **Saving…** then **Saved**. If the file changed on disk in the meantime, for instance because another program wrote it,
your edit is not written over it: the app tells you, and you copy your text and reload the note.

## Code and diagrams

A **Code block** keeps its language (` ```python `) and is highlighted when you are not editing
it. A **Mermaid diagram** block switches between **Source** and **Preview**.

## Callouts

Callouts are Obsidian's: a quote whose first line is `[!type]`, then an optional fold marker
(`+` open, `-` closed) and title.

```md
> [!warning]- Before you deploy
> Check the **backups**:
> - database
> - files
```

The editor shows each with the icon and colour of its type: `note`, `abstract` (`summary`,
`tldr`), `info`, `todo`, `tip` (`hint`, `important`), `success` (`check`, `done`), `question`
(`help`, `faq`), `warning` (`caution`, `attention`), `failure` (`fail`, `missing`), `danger`
(`error`), `bug`, `example`, `quote` (`cite`); any other type (`[!NOTE]`, `[!my-type]`) looks
like a note and is kept as written.

- **Insert one:** type `/callout`, or type `> [!note] Title` and press Enter.
- **Edit it:** click the title to edit it (its Markdown shows while you type); the type and fold
  pickers appear when you point at the callout or are inside it. Inside, write as in the rest
  of the note: text, headings, lists, to-dos, code, nested quotes and callouts. Enter on an
  empty last line leaves the callout; ↑ and ↓ move in and out of it.
- **Fold it:** the arrow next to a foldable callout's title opens or closes it on screen only;
  the fold picker changes the `+` / `-` written in the note.

A quote holding more than text (a list, code, a nested quote) is edited the same way, without
the header. Saving rewrites only the lines you changed: the rest of the callout stays as it was
written (spacing, `>` without a space, lines without `>`). What the editor cannot show (HTML, a
footnote definition) stays visible as written and is kept as is; so does a list with a quote or
callout in one of its items (edit it in Markdown mode). "Turn into" turns a callout of text into
a text block with its formatting; a callout holding a list, code or a table only offers Delete.

## Markdown mode

Rendered | Markdown in the top bar (the bottom bar on a phone), or `⌘⇧M` / `Ctrl+Shift+M`, shows
the whole file as it is on disk, in a code editor that fills the pane: highlighted Markdown,
frontmatter, wikilinks, embeds, tags, callouts and code fences (in their language), line numbers
on a wide screen, long lines wrapped. Edits save as in Rendered mode. The frontmatter folds with
the arrow next to its first line, or `Ctrl+Shift+[` / `]` (`⌘⌥[` / `]` on a Mac); `⌘F` /
`Ctrl+F` searches the file, `Esc` closes the search. A board has the same Markdown mode.

The frontmatter shows as written, comments, quotes and list style included, and saves as you type
it. One that does not read as properties (a broken line, an unknown `!tag`) is not saved: the
editor says why and keeps your text until you fix it.

A click places the caret, even on a link. To follow a `[[wikilink]]`, an `![[embed]]` or a
Markdown link to a note (`[text](note.md)`):

| Opens | Mouse | Keyboard (caret on the link) |
| ----- | ----- | ---------------------------- |
| here | `⌘`-click / `Ctrl`-click | `⌘Enter` / `Ctrl+Enter` |
| in a new tab | `⌘⇧`-click / `Ctrl+Shift`-click | `⌘⇧Enter` / `Ctrl+Shift+Enter` |
| in the right pane | `Alt`-click | `⌘⌥Enter` / `Ctrl+Alt+Enter` |

A link to a note that does not exist follows the rules of [Links](./links-tags-graph#links). A
link to a file opens as in Rendered mode: "here" is the file's own page in FluffMind, "in the right
pane" next to the note, "in a new tab" the file itself in a new browser tab.

Typing `[[` opens the same note picker as in Rendered mode: pick a note to write `[[its/path]]`,
or a vault file to write its link; the caret lands after the link. `Esc` keeps the `[[` as typed.
`[[` inside code or the frontmatter opens nothing, and neither does one typed just before a `]]`.

## How a note's title is chosen

The tree, tabs, search, backlinks, the graph, the page header and agents (MCP, CLI) show the
same title for a note, the first of:

1. the frontmatter `title`, when it is a text, a number or a date (`title: 2024-01-02` shows as
   written); a list, a map or an empty value is skipped;
2. a level-1 heading, `# Title`, on the first non-blank line after the frontmatter. A `##`
   heading, `#tag`, an underlined (`Title` / `===`) heading or a heading further down does not
   count;
3. the file name without `.md` (`projects/plan.md` is "plan").

```md
---
title: Q3 plan
---
# Planning notes
```

This note is "Q3 plan"; without its `title` line it would be "Planning notes". Inline
formatting is dropped (`# *Big* plan` is "Big plan"). In the editor, the page header edits the
frontmatter `title` when the note has one, else the first-line heading (written back as is until
you edit it); with neither, it shows in grey what the note is called (the file name), and typing
there adds a `#` heading.

The title is not the file name: to rename the file, use **Rename…** in the note's menu
([Organise notes and folders](./organise-notes#rename)).

## HTML pages

A vault can also hold `.html` files. They show in the sidebar and open in an isolated frame.
Writers can switch to **Edit HTML** and save; owners can [share one with a public
link](./public-links).
