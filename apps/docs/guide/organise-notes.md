# Organise notes and folders

Move, rename and delete notes and folders from the file tree, like in Obsidian or Notion. When a
note or folder moves, every link to it follows, and nothing else in your files changes
(ADR-028, PRD-047).

## The row menu

Every note and folder in the sidebar's tree has a menu. Three ways open it, all with the same
items:

- **Right-click** the row.
- The row's **`⋯`** button (it shows when you point at the row or reach it with the keyboard;
  always on a phone or tablet).
- A **long press** on a touch screen.

A note's menu: Open in new tab, Open to the right, Copy link, Show Markdown, Pin to the sidebar,
then **Move to…**, **Rename…** and **Delete…**. A folder's menu: **New note here**, **New folder
here**, **Move to…**, **Rename…** and **Delete…**.

You need write access to the vault: with a `read` grant, a note's menu has no writing item and a
folder has no menu.

With the keyboard only: `Tab` to the row's `⋯`, `Enter`, the arrow keys, `Enter` again. `Esc`
closes the menu and puts the focus back on the row.

## Move to…

**Move to…** opens the command palette on the vault's folders: **Vault root** first, then every
folder by path. Type to filter, `Enter` to move. The folder the item is already in, and for a
folder the folder itself and everything inside it, are not offered.

In a vault that lists `content_roots` (a code repository whose notes live in `docs/`, say),
**Vault root** is the first content root, and only folders inside the content roots are offered.

## Drag and drop

On a computer (a mouse or trackpad, a window at least 768 px wide), drag a note or folder row
onto:

- a **folder row**: the item moves into that folder;
- the **Notes** header, or the **Vault root** zone that shows under the tree while you drag: the
  item moves to the vault root (the first content root, as above).

The place that takes the item lights up. Its own row, the folder it is already in, and a folder
inside the folder you drag do not light up, and the pointer says the drop is not allowed. Hold a
closed folder for a moment and it opens; near the top or bottom of the tree, the list scrolls.
`Esc` cancels the drag. A drop does exactly what **Move to…** does.

There is no drag and drop on a phone or tablet, nor with the keyboard: use **Move to…** from the
row menu (a long press, or the `⋯`).

The tree stays in alphabetical order: there is no manual ordering.

## Rename…

**Rename…** changes the name only; the item stays in its folder. A `/` in the name says "Use Move
to… to change the folder". A name another note or folder already has in that folder is refused:
nothing is replaced. On macOS and Windows, a rename that only changes the case (`plan` →
`Plan`) works.

## New note here, New folder here

A folder's **New note here** creates an `untitled` note in it and opens it; **New folder here**
asks for a name. The folder opens in the tree.

## Delete…

**Delete…** asks first. For a folder, it says what goes with it ("3 notes and 1 file in projects
will be deleted"). A folder holding files FluffMind does not show (a `.zip`, a hidden file, a
link to another folder) is refused: "This folder holds files FluffMind does not show. Remove them
outside the app first." Leftovers of file managers (`.DS_Store`, `Thumbs.db`, `desktop.ini`) go
with the folder.

## Links that follow

After a move or a rename, a message says where the item went and how many links changed: "Moved
to projects. 4 links updated in 3 notes."

FluffMind rewrites, in every note of the vault:

- wikilinks: `[[note]]`, `[[folder/note]]`, `[[note|alias]]`, `[[note#Heading]]`, `[[note#^block]]`,
  `![[photo.png]]`;
- Markdown links, images and reference definitions with a relative path to a note or a file:
  `[text](../plan.md)`, `![](attachments/photo.png)`, `[ref]: ../plan.md`;
- the relative links **inside** the moved note or folder, so its images and links still work
  there;
- frontmatter properties whose value is a wikilink or a relative path (`up: "[[parent]]"`, list
  items included), changed in place: comments and quoting are kept.

A link keeps its form: a short `[[plan]]` stays short while only one note is called `plan`; a
path ending such as `[[product/vision]]` stays that ending while only one note ends that way; a
relative link (`[[./vision]]`, `[[../vision]]`) stays relative to the note that holds it. Otherwise
it becomes the full path (`[[projects/plan]]`), which counts in the message too. Only the link
text changes: spacing, aliases, headings and the rest of the file stay as they were.

Left as written:

- links in code blocks and inline code, and HTML (`<a href>`, `<img src>`);
- web addresses (`https://…`);
- links from **other vaults**, and from files outside the vault's content roots;
- a note FluffMind cannot change safely. The message names it ("1 note not updated: plan (its
  frontmatter could not be read)"): not UTF-8 text, frontmatter that does not read as YAML, a
  frontmatter value written in a style that cannot be patched (a folded `>` block, a value over
  several lines), a new path with `#`, `|`, `[`, `]` or `^` in a wikilink, a link that would no
  longer find its item, a file over 16 MB, a symbolic link, or a note changed on disk during the
  move. Fix those links by hand.

## When a move is refused

Nothing moves, and the message says why:

| Message | Why |
| ------- | --- |
| "plan is already in projects. Pick another name." | The name is taken there; nothing is replaced. |
| "A folder cannot go inside itself." | You cannot move a folder into one of its own folders. |
| "A name starting with a dot is hidden…" | Names starting with `.` (`.git`, `.foam`) are not moved. |
| "… is a link to another place on disk" | FluffMind does not move a symbolic link, nor anything through one. |
| "This folder holds too many files to move at once." | More than 5 000 entries: move it outside the app. |
| "The move took too long to prepare." | The vault was too busy (15 s): try again. |
| "… was moved or deleted elsewhere." | Another window or person moved or deleted it first. |

Before a move, every open editor of the vault saves. When a note under the item still has an edit
that could not be saved, the move stops; when another note does, FluffMind asks "Move anyway?".
Other windows follow the move: their tabs, the split pane and the address change, and an editor
with no unsaved edit reloads the rewritten note.

## Remote vaults

On a vault of a [remote server](./remote-servers.md), the menu works the same while the server
answers. **Move to…**, **Rename…** and drag and drop also need that server to rewrite links (a
FluffMind with this feature): with an older one they are hidden, so a move there never leaves
broken links. **New note here**, **New folder here** and **Delete…** stay.

## Git and GitHub history

On a vault with Git snapshots, the next snapshot commits the move and every rewritten note
together: **one commit per move**. Git sees the moved files as renames (`git log --follow`, and
GitHub's history of a file, follow them). A GitHub vault pushes that commit as usual.
