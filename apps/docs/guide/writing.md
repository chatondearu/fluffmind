# Writing notes

A note is one Markdown file. The editor shows it formatted and keeps it readable by any other
tool: saving rewrites only what you changed.

![The slash menu, a to-do and a note link](/media/write.gif)

## Title and properties

The big title is the note's title. Under it, **Properties** are the note's *frontmatter* (the
`---` block): **Add property** adds one; write a list with commas. See
[How a note's title is chosen](#how-a-note-s-title-is-chosen).

## Blocks

The note is a stack of blocks. The line you edit shows its Markdown; the others show the result.

- `/` at the start of a line opens the menu (headings, lists, to-do, quote, divider, link,
  date). Type a few letters for **Callout**, **Code block**, **Table**, **Mermaid diagram**,
  **Image**, **Image or file**, **Embed a file** and **Template**.
- Or type Markdown: `# `, `- `, `1. `, `- [ ] `, `> `.
- A block's handle drags it, or opens **Turn into** and **Delete block** (`⌘/`, `Ctrl+/`).
  `Tab` / `Shift+Tab` indent list items; `⌘B` `⌘I` `⌘E` for bold, italic, code.

See [Keyboard shortcuts](./shortcuts), [images and files](./attachments),
[templates](./templates) and [Kanban boards](./boards).

## Saving

There is no Save button: the top bar says **Saving…** then **Saved**. If the file changed on disk
meanwhile (another program wrote it), your edit is **not** written over it: copy your text and
reload the note.

## Code and diagrams

A **Code block** keeps its language and is highlighted when you are not editing it. A **Mermaid
diagram** switches between **Source** and **Preview**.

## Callouts

Obsidian's: a quote whose first line is `[!type]`, then an optional fold marker (`+` open, `-`
closed) and title.

```md
> [!warning]- Before you deploy
> Check the **backups**.
```

Types: `note`, `abstract` (`summary`, `tldr`), `info`, `todo`, `tip` (`hint`, `important`),
`success` (`check`, `done`), `question` (`help`, `faq`), `warning` (`caution`, `attention`),
`failure` (`fail`, `missing`), `danger` (`error`), `bug`, `example`, `quote` (`cite`). Other
types look like a note and are kept as written.

Insert with `/callout` or `> [!note] Title` + `Enter`. Click the title to edit it; type and fold
pickers appear when you point at the callout. `Enter` on an empty last line leaves it. The fold
arrow only changes the screen; the picker changes the `+` / `-` in the file. Saving rewrites only
the lines you changed; what the editor cannot show (HTML, footnote definitions, a list holding a
quote) is kept as written. A callout holding a list, code or a table only offers Delete.

## Markdown mode

**Rendered | Markdown** (top bar, or bottom bar on a phone; `⌘⇧M` / `Ctrl+Shift+M`) shows the
whole file as on disk. Edits save the same way. Frontmatter folds with the arrow on its first
line; `⌘F` / `Ctrl+F` searches the file. Frontmatter that does not read as properties is not
saved: the editor says why and keeps your text until you fix it.

A click places the caret, even on a link. To follow a `[[wikilink]]`, an `![[embed]]` or a
Markdown link to a note:

| Opens | Mouse | Keyboard (caret on the link) |
| ----- | ----- | ---------------------------- |
| here | `⌘`/`Ctrl`-click | `⌘`/`Ctrl+Enter` |
| new tab | `⌘⇧`/`Ctrl+Shift`-click | `⌘⇧Enter` / `Ctrl+Shift+Enter` |
| right pane | `Alt`-click | `⌘⌥Enter` / `Ctrl+Alt+Enter` |

A missing note follows [Links](./links-tags-graph#links); a file opens as in Rendered mode. `[[`
opens the note picker (also files); `Esc` keeps it as typed; inside code or frontmatter it does
nothing.

## How a note's title is chosen

The tree, tabs, search, graph and agents show the first of:

1. the frontmatter `title` (text, number or date; a list, map or empty value is skipped);
2. a `# Title` heading on the first non-blank line after the frontmatter (not `##`, not an
   underlined heading, not one further down);
3. the file name without `.md`.

Inline formatting is dropped (`# *Big* plan` is "Big plan"). The page header edits the
frontmatter `title` when there is one, else the first-line heading; with neither, it shows the
file name in grey and typing there adds a `#` heading. The title is not the file name: rename the
file with **Rename…** ([Organise notes and folders](./organise-notes#rename)).

## HTML pages

A vault can also hold `.html` files. They show in the sidebar and open in an isolated frame.
Writers can **Edit HTML** and save; owners can [share one with a public link](./public-links).
