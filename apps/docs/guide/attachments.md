# Images and PDFs

A note can show images and PDFs stored in its vault, like in Notion or Obsidian. The files are
plain files next to your notes: they sync, back up and show on GitHub like the rest of the
vault (ADR-026).

## Add a file

You need write access to the vault (a `read` grant, or a vault of a remote server older than
2.0.0-beta.7, shows no upload control: see [Remote servers](#remote-servers)). Four ways, all
doing the same thing:

- **Paste** a screenshot or a copied image into a line.
- **Drop** files from your desktop onto the note's text. A file dropped anywhere else (the
  sidebar, the top bar) is ignored: the browser never opens it in place of the app.
- **Attach file**: the paperclip in the top bar; on a phone, the `⋯` menu of the bottom bar.
- The slash commands **Image** (`/image`: the file picker shows images only) and **Image or
  file** (`/media`: any allowed file).

Each file gets its own line after the one you were on ("Uploading photo.png…", then the file):
an image shows in the page, any other file (a PDF) as a **file chip**, its name and size, which
opens it. Several files at once keep their order. A file that cannot be added is removed from the note and
a message says why: too large, a type that is not allowed, no permission, the GitHub vault's size
limit, or the network.

## Where the files go

- Next to the note: into the folder `attachments/` of the note's folder, created when missing
  (a file added to `clients/acme.md` goes to `clients/attachments/`). A note at the top of the
  vault uses `attachments/` at the vault root, or, when the vault lists `content_roots` (a code
  repository whose notes live in `docs/`, say), `attachments/` inside the first one
  (`docs/attachments/`): the app writes nowhere else.
- Files added before this rule stay where they are (the root `attachments/` folder): nothing is
  moved for you.
- The name is made safe for every system: spaces become `-`, characters such as `#`, `%`, `?` or
  brackets are dropped, the extension is lower-cased (`Contract (final).PDF` →
  `Contract-final.pdf`). A name already taken gets `-1`, `-2`, …: an upload never replaces a file.
- A pasted screenshot that the browser names `image.png` is saved as
  `pasted-YYYYMMDD-HHMMSS.png`.

The note gets one standard Markdown line, with a path **relative to the note**: an image is
embedded, any other file is linked:

```md
![](attachments/photo.png)
[Quote.pdf](attachments/Quote.pdf)
```

That form shows the image (and links the PDF) on github.com, in VS Code, in Obsidian (its
"relative path" setting) and in any Markdown tool.

## Embed or link

A file line is shown in one of two ways, and one action switches between them:

- **Embed** (`![](x)`): the image, or the PDF viewer, in the page.
- **Link** (`[name](x)`): a file chip, its name and size.

Right-click the line (long press on a phone, or the context-menu key / `Shift+F10` on the focused
line), or use its `⋯` (top right, on hover; always shown on a phone): **Show as embed** on a chip,
**Show as link** on an image or a PDF. From the keyboard, `⌘/` (`Ctrl+/`) on the focused line
lists the same switch as **Embed** or **Link**. Only the leading `!` of the line changes (a link
whose text was empty gets the file name: `![](a/x.pdf)` → `[x.pdf](a/x.pdf)`). An Obsidian embed
with a size (`![[photo.png|300]]`) and a web image cannot switch: the size or the address would
change meaning.

To show a file that is already in the vault, type **`/embed`** (**Embed a file**) on an empty
line: pick the file (those next to the note first; type a few letters of its name or path), and
the line `![](../assets/diagram.png)` is written, relative to the note. `/embed` at the start of a
line holding a file link (`/embed [x.pdf](attachments/x.pdf)`) embeds that link instead.
`/embed` works on a remote server's vault too (it uploads nothing).

## Edit an image

An image shows as the image only. Click it (or reach it with the arrow keys) to show its fields:
the URL, the alt text, which screen readers read (the field reminds you when it is empty), and
"Decorative image" for an image that needs none. They hide again when you leave the block. From
the keyboard, `⌘/` (`Ctrl+/`) opens the block menu: **Edit** puts the cursor in the alt text.
With the block itself focused, `Enter` adds a line below, `↑` / `↓` go to the next block, and
`Backspace` / `Delete` remove the line (the file stays in the vault).

Moving a note or folder in the app rewrites these lines, so the image still shows there and on
GitHub ([Organise notes and folders](./organise-notes.md)). A note moved outside the app keeps its
lines: the app still finds the file (it also tries the path from the vault root, then the only
file with that name), but GitHub and other tools will not: fix the line by hand if you need them.

## Allowed files

| Type | Extensions |
| ---- | ---------- |
| Images | `png`, `jpg` / `jpeg`, `gif`, `webp`, `avif`, `svg` |
| Documents | `pdf` |

- **25 MB per file** (25 MiB, 26 214 400 bytes). There is no quota per vault or per person.
- The content must match the extension: an HTML page renamed `photo.png` is refused, also when
  it was copied into the vault by hand (it is never served).
- Other types (audio, video, Office documents, archives) cannot be attached.

## Photos keep their metadata

Files are stored **byte for byte**. A photo taken with a phone keeps its metadata, **for example
the GPS location where it was taken**, the date and the camera. Anyone who can read the vault, or
its GitHub repository, can read them. Remove the location before you upload (most phones and
photo apps can) if the vault is shared or public.

## How files show in a note

- **Images**: a line that is only `![alt](path)`, or Obsidian's `![[photo.png]]` /
  `![[photo.png|alt]]`. A web image (`https://…`) shows too; its host then sees your IP address,
  as anywhere else on the web.
- **PDFs**: the same two forms with a `.pdf`. On a computer, the browser's own PDF viewer shows it
  in the page, with **Open** to see it on its own. On a phone, or in a browser without
  an inline viewer, a file card shows its name and size, with **Open**.
- **File chips**: a line that is only a link to a file, `[[spec.pdf]]`, `[[spec.pdf|The spec]]`
  or `[the spec](../files/spec.pdf)`, shows as a chip: the file's icon, its name (the link text,
  else the file name) and its size. Click it (or Tab to it, then `Enter`) to open the file in
  FluffMind (see [Open a file from a note](#open-a-file-from-a-note)). With the line itself focused (the arrow keys reach it), `Enter` adds a line below,
  `↑` / `↓` go to the next block, `Backspace` / `Delete` remove the line (the file stays), and
  `⌘/` (`Ctrl+/`) opens its menu: **Edit**, **Embed**, **Delete file** and **Delete block**.
  **Edit** (also in its `⋯` and right-click menus) shows its **Link text** and **Path** fields;
  they rewrite the line in its own form (`[[…]]` stays a wikilink while it can hold them) and hide
  when you leave the line. Showing a chip never changes the line on disk.
- **Menus**: an image, a PDF or a chip has a `⋯` and a right-click menu: **Edit**, **Show as
  embed** / **Show as link**, **Open**, **Delete file**. Someone who can only read the vault gets
  **Open**.
- **Links in a sentence**: `See [[spec.pdf]] and [the spec](../attachments/spec.pdf).` keeps
  them as links to the file. Typing `[[` suggests files under **Attachments**, after the notes.
- A file that cannot be found shows its line and "File not found"; two files with the same name
  anywhere in the vault show "2 files named photo.png" (write the path, `![[assets/photo.png]]`).

### Open a file from a note

An image, a PDF's **Open**, a file chip and a link to a file in a sentence all open the same way:

- **Click**: the file's own page in FluffMind (see [Files in the tree](#files-in-the-tree)); the
  browser's Back button returns to the note. To edit an image's fields, reach it with the arrow
  keys or use **Edit** in its menus.
- **Alt-click**: the file in the right pane, next to the note.
- **Ctrl-click** (**⌘-click** on a Mac) or a middle-click: the file itself in a new browser tab.

In Markdown mode a click places the caret; follow a link to a file the way you follow a wikilink
there ([Markdown mode](./getting-started#markdown-mode)): it opens the same three ways.

An **Obsidian vault** works as it is: `![[diagram.png]]` finds the file in any folder (Obsidian's
rule: the exact path, else the only file with that name), and opening or showing a note changes
none of its files.

## Delete a file

Anyone who can write in the vault can delete a file: **Delete file** in an image's or a file
chip's menus (`⋯`, right-click, `⌘/`), or on a PDF's frame or card, then confirm. The file leaves the vault; notes that show it keep their
line, which then says "File not found". The app does not check whether other notes still use
the file.

On a vault synced with Git or GitHub, the next snapshot commits the removal, but **the file stays
in the repository's history**: anyone with access to the repository can still get it from an
older commit. Removing it from the history means rewriting it (for example with
`git filter-repo`) and force-pushing, outside the app.

## Files in the tree

Files show in the sidebar tree, with the notes of their folder (folders first, then notes and
files by name). A file row shows its full name (`photo.png`); hover it for its name and size.
Click it to open the file in FluffMind, in place of the note: its name, size and folder, the
actions below, then the image or the PDF. The page has its own address (`/v/<vault>/f/<path>`),
so you can share it and the browser's Back button returns to where you were. An image fits the
page; click it to see it at its actual size, and again to fit it. A PDF shows in the same viewer
as in a note. **Ctrl-click** (**⌘-click** on a Mac) or a middle-click opens the file itself in a
new browser tab instead. Renaming or moving the file from there keeps you on it; deleting it
takes you to the vault's home. A file that is no longer there says "File not found".

**Alt-click** a file row (or its menu's **Open to the right**) while a note is open to show the
file in the right pane, next to the note, as a note opens there. Alt-click an image, a file chip
or a PDF's **Open** in a note does the same. The right pane follows the file when it is renamed or
moved, and closes when it is deleted; close it with its `×` like a note's. With no note open (on
a file's own page), Alt-click opens the file in place.

Its menu (`⋯`, right-click or long press):

- **Open** (the file itself, in a new tab), **Open to the right** and **Copy link** for everyone who can read the vault. Copy link copies the Markdown
  that links the file (`[[photo.png]]`, or `[[assets/photo.png]]` when two files share a name),
  never its address.
- **Move to…**, **Rename…** and **Delete…** for people who can write (on a remote server's vault,
  only when that server takes file changes: see [Remote servers](#remote-servers)). Drag a file
  onto a folder to move it. Notes that link the file are rewritten, as for a note move, and the
  toast counts them. **Rename** changes the name only: the extension (`.png`) stays and cannot be
  edited.

**Show special folders** (Settings → Vault, on by default) shows the `attachments/` folders and
the templates folder in the tree. Off, they and what they hold are hidden; every other folder
stays, even when it only holds an `attachments/` folder, so you can still add a note to it. Each
browser keeps its own choice for each vault.

## GitHub vaults

Uploads are committed by the next snapshot with the note, **as they are: no Git LFS**. A GitHub
vault's tracked files are capped (2 GiB and 200 000 files, ADR-024): an upload that would go over
is refused with "would take this GitHub vault over its size limit". Keep large PDFs elsewhere if
the repository must stay small.

## Remote servers

On a vault of a [remote server](./remote-servers.md), images, PDFs and file chips show and open.
Uploading, moving, renaming and deleting a file work as on a vault of this computer when the
server runs FluffMind 2.0.0-beta.7 or later (its `/health` says `attachmentWrites: true`): the
upload goes through your computer's app to the server, at most 25 MB, and stops after 30 s
without progress. If the server goes offline meanwhile, the change is refused and says so;
nothing is kept half-written there. On an older server those controls stay hidden: update it,
or open its own address to change its files.

## Safety

- Files are served only to people who can read the vault (lock, team grants, signed-in apps),
  like its notes. Agent tokens do not open them, and the MCP and agent tools have no attachment
  tool: `read_note` returns the Markdown lines.
- A served file can never run as a page of the app: its type comes from its content, never from
  its name, and an SVG (shown as an image only) opened directly runs no script.
