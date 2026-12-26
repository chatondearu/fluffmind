# Getting started

FluffMind is a note-taking app. Your notes are plain Markdown files in a folder you choose, so
you can open them with any other editor, back them up like any file and leave whenever you like.
The app runs on your own computer (or your own server): there is no account to create and no
service to sign up for.

This page takes you from nothing to your first linked notes. Coming from another app? Read
[Coming from Obsidian, Notion or Foam](./coming-from) too.

## 1. Install

One program, `fluffmind`, is the whole app.

**macOS, or Linux x86-64, with [Homebrew](https://brew.sh):**

```sh
brew tap chatondearu/fluffmind https://github.com/chatondearu/fluffmind
brew install fluffmind
```

**Without Homebrew:** download the archive for your computer from
[Releases](https://github.com/chatondearu/fluffmind/releases) and unpack it.

| Computer | Archive |
| -------- | ------- |
| Mac with Apple silicon | `fluffmind-darwin-arm64.tar.gz` |
| Mac with an Intel chip | `fluffmind-darwin-x64.tar.gz` |
| Windows | `fluffmind-win-x64.zip` |
| Linux, its own window | `fluffmind-linux-x64-desktop.tar.gz` (see [Linux](#linux)) |
| Linux, in your browser, any distribution | `fluffmind-linux-x64.tar.gz` |

On macOS the archive also holds `Fluffmind.app`: drag it into Applications. `SHA256SUMS` on the
release page lists each archive's checksum. The builds are not signed yet: if macOS or Windows
refuses to start the program, see [Troubleshooting](./troubleshooting#the-app-does-not-start).

## 2. Open it

Run `fluffmind` in a terminal, or double-click the program. It opens
`http://127.0.0.1:8788`, an address only your computer can reach: in its own window on macOS,
Windows and the Linux desktop archive, in your browser otherwise.

The first time, FluffMind creates a **vault** (a folder of notes) named `notes` in
`~/Documents/FluffMind/notes`. A welcome banner shows that folder, with **Rename** and
**Add vault**.

Already have a folder of Markdown notes? Start on it instead:

```sh
fluffmind --vault ~/notes
```

(`--vault` serves that one folder for this run. To keep several vaults, use **Add vault…** in the
vault menu, or `fluffmind.toml`, see [Commands and settings](./reference#fluffmind-toml).)

## 3. Write your first note

1. In the sidebar, press **New note**. It opens a note called *Untitled*.
2. Click the title and name it, then press `Enter` to move to the text.
3. Type. Press `/` on an empty line for headings, lists, to-dos, tables, images and more.
   There is no Save button: your text is saved as you type.
4. Type `[[` to link to another note and pick it from the list. For a note that does not exist
   yet, close the list with `Esc`, finish typing `name]]`, then click the link to create it.
5. Type `#idea` anywhere to tag the note.

That is the whole idea: notes that link to each other, in ordinary files.
[Writing notes](./writing) has the rest of the editor.

## 4. Find things again

- `⌘K` (`Ctrl+K` on Windows and Linux) searches titles and text, tags and commands.
- **Today's note** in the sidebar opens a dated journal page.
- **Graph** shows how your notes link together.

See [Search and navigate](./finding).

## Keep it safe

Your notes are the files in the vault folder: back that folder up like any other. Then pick
what suits you:

- [Note history](./history): earlier versions and Recently deleted, built in.
- [Sync with WebDAV or S3](./sync), for Nextcloud, a NAS or a bucket, encrypted if you like.
- [Git snapshots](./self-hosting#git-snapshots), if you use Git.
- [Lock the app](./accounts-and-security) with a PIN or password if others use your computer.

## Use it like an app

The macOS, Windows and Linux desktop builds open their own window. With the browser builds you
can still give it one: in Chrome or Edge, the install icon in the address bar; in Safari on macOS,
**File → Add to Dock**. That window needs `fluffmind` running. Running `fluffmind` again while
it runs just opens the app.

To have it always running at login: `brew services start fluffmind` (and
`brew services stop fluffmind`; logs in `$(brew --prefix)/var/log/fluffmind.log`).

`--browser` opens your browser instead of the window, `--no-open` opens nothing, and
`fluffmind serve` is the same server without opening anything.

## Linux

`fluffmind-linux-x64-desktop.tar.gz` needs WebKitGTK 4.1 (2.38 or later) and glibc 2.35 or later:

```sh
sudo apt install libwebkit2gtk-4.1-0          # Fedora: webkit2gtk4.1, Arch: webkit2gtk-4.1
tar -xzf fluffmind-linux-x64-desktop.tar.gz --no-overwrite-dir -C ~/.local
```

It installs `~/.local/bin/fluffmind`, an app-menu entry and its icon (`~/.local/bin` must be on
your `PATH`; `--no-overwrite-dir` keeps the modes of folders you already have). Without WebKitGTK
it does not start at all: use the plain `linux-x64` archive, which opens your browser. On NixOS:
`nix profile install github:chatondearu/fluffmind#fluffmind-desktop`.

## For developers and AI agents

FluffMind has MCP, a command line for scripts and agents, and runs on a server for teams:

- [AI agents: MCP, CLI and skill](./agents)
- [Self-hosting](./self-hosting)
- [Commands and settings](./reference)

Next: [Writing notes](./writing) · [Links, tags and graph](./links-tags-graph)
