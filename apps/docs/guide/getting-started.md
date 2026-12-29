# Getting started

FluffMind keeps your notes as plain Markdown files in a folder you choose, on your own computer
or server: no account or service to sign up for. Coming from another app? Read
[Coming from Obsidian, Notion or Foam](./coming-from) too.

![Writing a to-do and a link in a note](/media/write.gif)

## 1. Install

**macOS or Linux x86-64, with [Homebrew](https://brew.sh):**

```sh
brew tap chatondearu/fluffmind https://github.com/chatondearu/fluffmind
brew install fluffmind
```

`brew update && brew upgrade fluffmind` updates it (then `brew services restart fluffmind` if it
runs as a service). If an old `~/.local/bin/fluffmind` from the retired Node CLI is on your
`PATH`, delete it (`which -a fluffmind`).

**Without Homebrew:** download from [Releases](https://github.com/chatondearu/fluffmind/releases).

| Computer | File |
| -------- | ---- |
| Mac, Apple silicon / Intel | `fluffmind-darwin-arm64.tar.gz` / `-darwin-x64.tar.gz` |
| Windows | `fluffmind-win-x64.zip` |
| Debian, Ubuntu / Fedora, openSUSE | `fluffmind-linux-x64.deb` / `.rpm` |
| Other Linux desktops, nothing to install | `fluffmind-linux-x64.AppImage` |
| Linux, own window, unpacked by hand | `fluffmind-linux-x64-desktop.tar.gz` |
| Linux, in your browser, any distribution | `fluffmind-linux-x64.tar.gz` |

To check a download, fetch `SHA256SUMS` from the same release and run
`shasum -a 256 -c SHA256SUMS --ignore-missing`. On macOS, drag `Fluffmind.app` into
Applications. The builds are not signed yet: if macOS or Windows refuses to start the program,
see [Troubleshooting](./troubleshooting#the-app-does-not-start).

## 2. Open it

Run `fluffmind`, or double-click the program. It serves `http://127.0.0.1:8788`, which only your
computer can reach: in its own window on macOS, Windows and the Linux desktop builds, else in
your browser (that terminal stays open; `Ctrl+C` stops it). On Linux, if the window cannot start
it opens the browser; with no graphical session it just serves.

The first run creates a **vault** (a folder of notes) `notes` in `~/Documents/FluffMind/notes`
(`~/FluffMind/notes` without a Documents folder). This happens once;
`FLUFFMIND_DEFAULT_VAULT` picks another folder (empty: none). To use notes you already have:

```sh
fluffmind --vault ~/notes
```

`--vault` serves that folder for this run. For several vaults use **Add vault…** in the vault
menu, or [`fluffmind.toml`](./reference#fluffmind-toml).

Closing the window saves your open notes and stops FluffMind; if an edit cannot be saved it asks
first. Links to other sites and downloads open in your browser. `--browser` uses the browser
instead of the window, `--no-open` opens nothing, and `fluffmind serve` is the same server
without opening anything. Running `fluffmind` again just opens the running app.

## 3. Write your first note

1. In the sidebar, press **New note**, name it, press `Enter`.
2. Type. `/` on an empty line offers headings, lists, to-dos, tables, images and more. There is no
   Save button.
3. Type `[[` to link another note. For one that does not exist yet, press `Esc`, finish typing
   `name]]`, then click the link to create it.
4. Type `#idea` anywhere to tag the note.

[Writing notes](./writing) has the rest of the editor.

## 4. Find things again

`⌘K` (`Ctrl+K`) searches titles, text, tags and commands; **Today's note** opens a dated journal
page; **Graph** shows how notes link. See [Search and navigate](./finding).

## Keep it safe

Back up your vault folder like any other. Then pick what suits you:

- [Note history](./history): earlier versions and Recently deleted, built in.
- [Sync with WebDAV or S3](./sync), encrypted if you like.
- [Git snapshots](./self-hosting#git-snapshots).
- [Lock the app](./accounts-and-security) if others use your computer.

## Use it like an app

With the browser builds, install a window from Chrome or Edge (address bar install icon) or
Safari (**File → Add to Dock**); it needs `fluffmind` running. To run it at every login:

```sh
brew services start fluffmind   # stop: brew services stop fluffmind
```

The service serves on loopback only and restarts after a crash; logs are in
`$(brew --prefix)/var/log/fluffmind.log`. For AI agents there is also the
[agent service](./agents#agent-service).

## Linux

All need x86-64 and glibc 2.35 or later (Ubuntu 22.04, Debian 12, Fedora 36). None updates by
itself: install the next release the same way.

- **`.deb` / `.rpm`:** open the file, or `sudo apt install ./fluffmind-linux-x64.deb` /
  `sudo dnf install ./fluffmind-linux-x64.rpm`. Menu entry and WebKitGTK included.
- **AppImage:** `chmod +x fluffmind-linux-x64.AppImage` and open it from where you want to keep
  it; **Add to the menu** writes a menu entry and icon. It carries WebKitGTK but uses your
  graphics libraries, fonts and ALSA (on a minimal system install what the error names, e.g.
  `libgles2`). Behind a proxy it follows GNOME's settings, else `http_proxy`, `https_proxy` and
  `no_proxy`. Without FUSE, run it with `--appimage-extract-and-run`. To remove it, delete the
  file, `~/.local/share/applications/io.github.chatondearu.fluffmind.desktop` and
  `~/.local/share/icons/hicolor/512x512/apps/fluffmind.png`.
- **Desktop archive:** needs WebKitGTK 4.1 (2.38+), else it does not start (use the plain
  `linux-x64` archive):

  ```sh
  sudo apt install libwebkit2gtk-4.1-0          # Fedora: webkit2gtk4.1, Arch: webkit2gtk-4.1
  tar -xzf fluffmind-linux-x64-desktop.tar.gz --no-overwrite-dir -C ~/.local
  ```

  `~/.local/bin` must be on your `PATH`.
- **NixOS:** `nix profile install github:chatondearu/fluffmind#fluffmind-desktop`.

Next: [Writing notes](./writing) · [Links, tags and graph](./links-tags-graph) ·
[AI agents](./agents) · [Self-hosting](./self-hosting)
