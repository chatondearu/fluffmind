# Getting started

Fluffmind is one program, `fluffmind`. It serves the web UI, your notes (plain markdown
files), MCP for AI agents and, on a server, accounts.

## On a laptop (2 steps)

On macOS or Linux x86-64, Homebrew does step 1 (and macOS runs the unsigned binary as is,
because Homebrew downloads with `curl`):

```sh
brew tap chatondearu/fluffmind https://github.com/chatondearu/fluffmind
brew install fluffmind
```

To have it running at every login (`fluffmind serve` on http://127.0.0.1:8788, no browser
opens; `fluffmind` then just opens it): `brew services start fluffmind`, and
`brew services stop fluffmind` to end it. Logs: `$(brew --prefix)/var/log/fluffmind.log`.

1. Download `fluffmind-<os>-<arch>` from
   [Releases](https://github.com/chatondearu/fluffmind/releases) (`darwin-arm64`,
   `darwin-x64`, `linux-x64`, `win-x64`) and unpack it: one file, `fluffmind`
   (`fluffmind.exe` on Windows). `SHA256SUMS` lists each archive's checksum. The macOS
   binary is not signed: if macOS refuses to run it, run
   `xattr -dr com.apple.quarantine fluffmind` once.

   **Linux, in its own window** (from 2.0.0-beta.7): take `fluffmind-linux-x64-desktop`
   instead. It needs WebKitGTK 4.1 at version 2.38 or later and glibc 2.35 or later
   (`sudo apt install libwebkit2gtk-4.1-0`; Fedora `webkit2gtk4.1`, Arch `webkit2gtk-4.1`);
   without them it does not start at all ("cannot open shared object file"), so the static
   `linux-x64` archive is the one that runs anywhere. Install it for your user with
   `tar -xzf fluffmind-linux-x64-desktop.tar.gz --no-overwrite-dir -C ~/.local`
   (`bin/fluffmind`, an app-menu entry and its icon; `--no-overwrite-dir` keeps the modes of
   folders you already have). The app-menu entry runs `fluffmind` from `PATH`: `~/.local/bin`
   must be on it. On NixOS: `nix profile install github:chatondearu/fluffmind#fluffmind-desktop`.
2. Run it (or double-click it) on a folder of notes: it opens http://127.0.0.1:8788 in its
   own window (macOS, Windows, the Linux desktop archive) or in your browser (the static Linux
   archive, `--browser`; also when GTK cannot start). Ctrl+C stops it; running it again while
   it runs just opens the app on it.

   ```sh
   ./fluffmind --vault ~/notes
   ```

   To get a window of its own, install it from the browser: Chrome or Edge, the install
   icon in the address bar; Safari on macOS, File → Add to Dock. `--no-open` skips the
   browser; `fluffmind serve` is the same server without it.

There is no account. An unlocked instance listens on loopback only.

**Where your notes live.** Without `--vault` or a `fluffmind.toml` vault, the first start
creates the vault `notes` in `~/Documents/FluffMind/notes` (`/vaults/notes` in the image;
`FLUFFMIND_DEFAULT_VAULT` picks another folder). While it is empty, its home page shows a
welcome banner with that folder, "Rename" (Settings → Vault, where you change its name) and
"Add vault". Close it with its × or `Esc`: it stays hidden in that browser.

- **Lock it** against other users of the machine: `fluffmind set-pin` (6+ digits) or
  `fluffmind set-password` (8+ characters), then restart `serve`.
- **Git snapshots**: `--git commit` (local commits) or `--git sync` (commit, pull and push)
  on a folder that already is a Git repository, with `git` on `PATH`. A save always writes
  the file only; the snapshot follows after 2 minutes of quiet, or on "Snapshot now".
- **Several vaults**: list them in `~/.fluffmind/fluffmind.toml` and run `fluffmind serve`
  without `--vault`:

  ```toml
  [[vaults]]
  id = "notes"
  path = "/home/me/notes"
  git = "commit"           # optional: off (default), commit, sync

  [[vaults]]
  id = "work"
  path = "/home/me/work"
  content_roots = ["foam"]  # optional: only these folders
  templates = "foam/meta/templates"  # optional: the templates folder
  ```

  The templates folder is `templates` by default, or `<first content root>/templates` when
  the vault has content roots. It must be a folder inside the vault (no leading `/`, no `..`,
  no hidden folder) and inside the content roots. Vault owners change it in Settings → Vault.

`fluffmind --help` lists every command (`serve`, `set-pin`, `set-password`, `mcp`, `token`,
`migrate-from-v1`, `password-link`).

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

## Links

`[[note]]` opens that note (a click creates it when you can write and no note has that name).
A Markdown link to a note in the vault, `[Index](index.md)` or `[Vision](../product/vision.md)`,
opens the note: the path is read from the linking note's folder, then from the vault root, and
the `.md` is dropped. A path that matches nothing, or that climbs above the vault, does not
create a note — the app says the note was not found. A link to a file opens the file. An
address such as `https://…` opens in a new tab, as written.

## Tags

A note's tags are its frontmatter `tags` plus every `#tag` written in its text (letters, numbers,
`_`, `-`, `/`, after a space or at the start of a line; not in code, headings, links or wikilinks).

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

## Links

A wikilink names a note by its full path (`[[foam/product/vision]]`), by the end of that path
when only one note ends that way (`[[product/vision]]`), by a path from this note
(`[[./vision]]`, `[[../product/vision]]`; `..` past the vault root finds nothing), or by a file
name or title when only one note has it. A heading (`[[note#Heading]]`), an alias
(`[[note|text]]`) and an embed (`![[note]]`) use the same rules.

A link to a note that does not exist yet creates it when the link is a file name (if you can
write in the vault). A link that already names a path and matches nothing does not create a
note: FluffMind says no note is there.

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

A missing path link follows the same rule as in [Links](#links): it does not create a note.
A Markdown link to a missing note does not either: it says the note was not found, as in
[Links](#links). A link to a file opens as in Rendered mode: "here" is the file's own page in
FluffMind, "in the right pane" next to the note, "in a new tab" the file itself in a new browser
tab.

Typing `[[` opens the same note picker as in Rendered mode: pick a note to write `[[its/path]]`,
or a vault file to write its link; the caret lands after the link. `Esc` keeps the `[[` as typed.
`[[` inside code or the frontmatter opens nothing, and neither does one typed just before a `]]`.

Next: [Self-hosting](./self-hosting) · [MCP](./mcp)
