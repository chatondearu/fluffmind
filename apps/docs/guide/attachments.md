# Images and PDFs

A note can show images and PDFs stored in its vault. They are plain files next to your notes:
they sync, back up and show on GitHub like the rest.

## Add a file

With write access: **paste** a screenshot, **drop** files onto the note's text, **Attach file**
(paperclip; `⋯` on a phone), or `/image` / `/media`. A file that cannot be added is removed from
the note with the reason (too large, type not allowed, permission, GitHub size limit, network).

## Where the files go

- Into `attachments/` next to the note. At the vault root it is `attachments/` there, or inside
  the first content root when the vault lists `content_roots`. Older files stay where they are.
- Names are made safe (`Contract (final).PDF` → `Contract-final.pdf`); a taken name gets `-1`,
  `-2`: an upload never replaces a file. A pasted `image.png` becomes
  `pasted-YYYYMMDD-HHMMSS.png`.

The note gets standard Markdown with a relative path, which works on GitHub, VS Code and
Obsidian:

```md
![](attachments/photo.png)
[Quote.pdf](attachments/Quote.pdf)
```

## Embed or link

A file line is an **embed** (`![](x)`: image or PDF viewer) or a **link** (`[name](x)`: a file
chip). Switch with right-click, long press or `⋯` (**Show as embed** / **Show as link**), or
`⌘/` (`Ctrl+/`). Obsidian embeds with a size and web images cannot switch. `/embed` shows a file
already in the vault.

## Edit an image

Click an image to edit its URL, alt text (read by screen readers) or mark it decorative. Moving
a note or folder in the app rewrites these lines. A note moved outside the app keeps them: the
app still finds the file, other tools may not.

## Allowed files

| Type | Extensions |
| ---- | ---------- |
| Images | `png`, `jpg` / `jpeg`, `gif`, `webp`, `avif`, `svg` |
| Documents | `pdf` |

- **25 MB per file**; no quota per vault or person.
- Content must match the extension (an HTML page renamed `photo.png` is refused, and never
  served).
- Other types (audio, video, Office, archives) cannot be attached.

## Photos keep their metadata

Files are stored **byte for byte**: a phone photo keeps its **GPS location**, date and camera.
Anyone who can read the vault or its repository can read them. Remove the location before you
upload to a shared or public vault.

## How files show in a note

- A line that is only `![alt](path)` or `![[photo.png]]` shows the image or PDF (a phone shows a
  file card). A web image shows too, and its host sees your IP address.
  - A web image is loaded **without your cookies** (one that needs you to be signed in on its site
    does not show).
  - In **Safari** and in the **macOS and Linux app windows**, only `https://` web images show;
    an `http://` one does not (**Open** still works).
  - An address of another port on this machine (`127.0.0.1`, `localhost`, `[::1]`) is never
    shown: it would receive your FluffMind session.
- A line that is only a link to a file shows a chip; **Edit** shows its link text and path.
  Showing it never changes the file. Links inside a sentence stay links; `[[` suggests files
  under **Attachments**.
- A missing file says "File not found"; an ambiguous name says how many match (write the path).
  Obsidian vaults work as they are.

### Open a file from a note

**Click** opens the file's page (Back returns to the note), **Alt-click** the right pane,
**Ctrl/⌘-click** or middle-click a new browser tab. In Markdown mode follow it like a wikilink
([Markdown mode](./writing#markdown-mode)).

## Delete a file

**Delete file** in the file's menu, then confirm. Notes keep their line ("File not found"); the
app does not check other uses. On a Git or GitHub vault **the file stays in the repository's
history**: removing it there means rewriting history (e.g. `git filter-repo`) and force-pushing,
outside the app.

## Files in the tree

Files show with the notes of their folder; click for a page with name, size, folder, actions and
a preview (click an image for actual size). Its menu has **Open**, **Open to the right**, **Copy
link** (the Markdown, never its address), and for writers **Move to…**, **Rename…** (extension
kept) and **Delete…**; links are rewritten as for notes. Drag onto a folder to move.

**Show special folders** (Settings → Vault, on by default) hides `attachments/` and templates
folders when off, per browser and vault.

## GitHub vaults

Uploads are committed with the next snapshot **as they are, no Git LFS**. A GitHub vault is
capped at 2 GiB and 200 000 tracked files: an upload over that is refused.

## Remote servers

On a [remote server](./remote-servers) vault, files show and open. Upload, move, rename and
delete need a server on 2.0.0-beta.7 or later (`attachmentWrites: true` in `/health`), else the
controls are hidden. Upload is capped at 25 MB and stops after 30 s without progress; if the
server drops, nothing is left half-written.

## Safety

Files are served only to people who can read the vault. Agent tokens and agent tools cannot open
them. A file's type comes from its content, not its name, so it can never run as a page of the
app; an SVG opened directly runs no script.
