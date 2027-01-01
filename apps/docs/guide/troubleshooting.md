# Troubleshooting and FAQ

## The app does not start

- **macOS says it "cannot be verified".** The build is not signed. Install with
  [Homebrew](./install#homebrew), or remove the quarantine mark once:
  `xattr -dr com.apple.quarantine fluffmind Fluffmind.app`.
- **Windows SmartScreen warns.** **More info → Run anyway.**
- **Linux: "libwebkit2gtk-4.1.so.0: cannot open shared object file".** Install WebKitGTK 4.1, or
  use the plain `linux-x64` archive ([Linux](./install#linux)).
- **Linux, NVIDIA on Wayland: the window dies with "Error 71 (Protocol error) dispatching to
  Wayland display".** FluffMind turns NVIDIA's explicit sync off there by setting
  `__NV_DISABLE_EXPLICIT_SYNC=1` before the window starts. A value you set yourself wins: if the
  window still dies, check that you have not set it to `0`, or run `fluffmind --browser`.
- **The server exits, saying it needs a lock.** An instance with no lock will not listen on a
  public address: set a password, or use team mode ([Locks](./accounts-and-security)).
- **"Fluffmind is running on this vault".** A vault folder is used by one FluffMind process at a
  time. Use the running one, or stop it.

## Sign-in

- **Forgot your PIN or password** (solo): `fluffmind set-password` or `set-pin` on the machine.
- **Forgot your team password**: ask an administrator for a reset link, or run
  `fluffmind password-link --user <email>` on the server.
- **"Try again in N s"**: too many wrong attempts; wait.

## Notes

- **A note says it "cannot be read".** Its frontmatter (the `---` block) is not valid YAML. Fix it
  in another editor: the app leaves the note out of its lists until then. The other notes are
  unaffected.
- **"The file changed on disk since it was opened".** Another program, window or person wrote it.
  Copy your text, reload the page, and paste what you need.
- **A file I added outside the app does not show.** Notes are `.md` files; images and PDFs must be
  an [allowed type](./attachments#allowed-files); `.html` pages show too. Files starting with a
  dot are not attachments. A vault with content roots shows only those folders.
- **A deleted note.** Look in [Recently deleted](./history#recently-deleted); with Git or a sync
  target, the file is also in their history or copy.
- **A move is refused.** See [When a move is refused](./organise-notes#when-a-move-is-refused).

## Sync

- **Sync is missing from Settings.** It is a module: an administrator turns it on for the server,
  then the vault's owner for the vault ([Sync](./sync#turn-the-module-on)).
- **"Paused: many deletes to confirm".** Review the plan before confirming
  ([The first sync](./sync#the-first-sync-and-many-deletes)).

## Common questions

**Where are my notes?** In the vault folder, as `.md` files. The default is
`~/Documents/FluffMind/notes`. **Settings → Vault** shows it.

**What should I back up?** The vault folders. Back up the data dir (`~/.fluffmind`) too if you want
accounts, settings, note history and Recently deleted back.

**Does it work offline?** On your own computer, yes: it is a local program. A vault on a [remote
server](./remote-servers) needs that server.

**Is there a mobile app?** There is an [Android test build](./install#android), not on Google Play
yet. On iPhone and iPad there is none: open your server in the browser; the interface adapts to
small screens.

**Can two people edit a note at once?** No live co-editing. If both save, the second is told the
file changed and keeps their text.

**Still stuck?** Open an issue on
[GitHub](https://github.com/chatondearu/fluffmind/issues).
