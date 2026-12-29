# Organise notes and folders

Move, rename and delete from the file tree. When something moves, every link to it follows, and
nothing else in your files changes.

## The row menu

**Right-click** a row, use its **`⋯`** button, or **long press** on touch (keyboard: `Tab` to
`⋯`, `Enter`, arrows; `Esc` closes). Notes offer open, copy link, show Markdown, pin, **Move
to…**, **Rename…**, **Delete…**; folders offer **New note here**, **New folder here**, **Move
to…**, **Rename…**, **Delete…**. Writing items need write access.

## Move to…

Opens the palette on the vault's folders (**Vault root** first): type to filter, `Enter`. With
`content_roots` (notes in `docs/` of a code repository, say), the root is the first of them and
only folders inside them are offered.

## Drag and drop

On a computer (window at least 768 px), drag a row onto a folder, or onto the **Notes** header or
**Vault root** zone. Places that take it light up; a closed folder opens if you hover; `Esc`
cancels. No drag and drop on phone, tablet or keyboard: use **Move to…**. The tree stays
alphabetical.

## Rename…

Changes the name only (a `/` says to use Move to…). A name already taken in that folder is
refused; nothing is replaced. A case-only rename works on macOS and Windows.

## New note here, New folder here

**New note here** creates and opens an `untitled` note; **New folder here** asks for a name.

## Delete…

Asks first, and for a folder says what goes with it. A folder holding files FluffMind does not
show (a `.zip`, hidden file, symlink) is refused: remove them outside the app. `.DS_Store`,
`Thumbs.db` and `desktop.ini` go with the folder.

## Links that follow

A message says where the item went and how many links changed. FluffMind rewrites, in every note
of the vault:

- wikilinks, including aliases, `#Heading`, `#^block` and embeds;
- relative Markdown links, images and reference definitions;
- the relative links **inside** what you moved;
- frontmatter values holding a wikilink or relative path (comments and quoting kept).

A link keeps its form: a short `[[plan]]` stays short while unique, a path ending stays one, a
`./` link stays relative; else it becomes the full path. Only the link text changes.

Left as written: links in code and HTML, web addresses, links from other vaults or outside the
content roots, and notes it cannot change safely. The message names them (not UTF-8, unreadable
or unpatchable frontmatter, `# | [ ] ^` in a new wikilink path, a link that would break, over
16 MB, a symlink, changed during the move): fix those by hand.

## When a move is refused

Nothing moves and the message says why: the name is taken; a folder into itself; a name starting
with a dot; a symlink; more than 5 000 entries (move it outside the app); took over 15 s to
prepare (try again); or it was moved or deleted elsewhere first.

Open editors save before a move. If a note under the item has an edit that cannot be saved, the
move stops; for another note, FluffMind asks "Move anyway?". Other windows follow.

## Remote vaults

On a [remote server](./remote-servers) vault the menu works while the server answers. **Move
to…**, **Rename…** and drag and drop need a server that rewrites links; with an older one they
are hidden.

## Git history

With Git snapshots, the next snapshot commits the move and rewritten notes together, **one commit
per move**; Git sees renames (`git log --follow` works).
