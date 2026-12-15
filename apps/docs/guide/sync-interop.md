# Syncthing and rclone

A FluffMind vault is a plain folder, so tools that sync folders work on it. FluffMind sees their
changes as it sees any edit made outside the app: it watches the folder and updates its index.

These tools are not part of FluffMind: install, configure and update them yourself. For a
service FluffMind syncs with by itself, see [Sync with WebDAV or S3](./sync.md).

## The one rule

**Give each vault one two-way sync.** Syncthing, `rclone bisync`, Git in "Commit and push" mode,
and a FluffMind target in "Sync both ways" each decide on their own what changed and what to
delete. Two of them on the same folder undo each other's work: a delete comes back, a conflict
copy of a conflict copy appears, or a file is deleted on both sides.

FluffMind enforces this for its own sources (Git, GitHub, its targets) but cannot see Syncthing
or rclone. If one of them syncs the folder both ways:

- set FluffMind's targets for that vault to **Back up only**, and leave Git in "Commit" mode (or
  off);
- or stop the external tool and let FluffMind sync.

One-way copies (`rclone sync` to a backup, a nightly archive) are fine next to anything.

The same rule holds between FluffMind instances. On one machine, a vault folder is open in one
FluffMind process at a time: a second `serve` or `fluffmind mcp` on it refuses to start. Across
machines, several instances may sync one Git branch (GitHub, or Git "Commit and push"); to make
one of them its only writer, a vault owner clicks **Claim writer** in Settings → Vault →
Synchronisation. FluffMind then commits `.fluffmind/writer.toml` naming that instance, and every
other instance that fetches it stops pushing (it keeps committing locally and shows "Another
instance writes this branch" with a Claim button to take over). Without that file, every
instance pushes, as before. Two first claims at the same time end in "Diverged" for the second
one: nothing is overwritten.

## Syncthing

[Syncthing](https://syncthing.net) syncs a folder between your devices, peer to peer.

1. Share the **vault folder** itself (the folder shown in Settings → Vault → General), not the
   FluffMind data folder: that one holds the server's database, sessions and credentials, and is
   never meant to be copied while it runs.
2. Run a FluffMind on each device on its own copy of the folder, or open the folder with any
   other editor there.

What to know:

- Syncthing's own files (`.stfolder`, `.stignore`, `.stversions/`) start with a `.`: FluffMind
  neither shows nor syncs them.
- A Syncthing conflict is a file named `name.sync-conflict-<date>-<time>-<device>.md` next to the
  note. FluffMind shows it as an ordinary note: merge it by hand, then delete it. It is not in
  the Conflicts list of Settings (that list is for FluffMind's own targets).
- A note you are editing while Syncthing changes it on disk is never overwritten silently:
  saving says the file changed and keeps your text.

## rclone

[rclone](https://rclone.org) copies a folder to and from 70+ storage services, Google Drive,
Dropbox and OneDrive included, which FluffMind does not reach by itself.

Back up only (one way, safe next to anything):

```sh
rclone sync ~/Documents/FluffMind/notes remote:fluffmind/notes --exclude ".*/**" --exclude ".*"
```

Both ways, with `rclone bisync` (run it from a timer or cron; the first run needs `--resync`):

```sh
rclone bisync ~/Documents/FluffMind/notes remote:fluffmind/notes --exclude ".*/**" --exclude ".*" --resync
rclone bisync ~/Documents/FluffMind/notes remote:fluffmind/notes --exclude ".*/**" --exclude ".*"
```

What to know:

- Exclude dot files and folders as above: `.git` and FluffMind's temporary files are the
  vault's own, never the remote's.
- `rclone bisync` is the vault's two-way sync: see [the one rule](#the-one-rule).
- rclone keeps its secrets in its own config file (`rclone config file` shows where), not in
  FluffMind.
- Its conflict copies (`name.md.conflict1`, `name.md.conflict2` in recent versions) do not end in
  `.md`: FluffMind does not show them as notes. Look for them after a bisync that reports
  conflicts.

## Which one?

| You want | Use |
| -------- | --- |
| Sync with Nextcloud, a NAS (WebDAV) or an S3 bucket, set up from the app, with encryption | A FluffMind [target](./sync.md) |
| Sync your own devices directly, no server | Syncthing on the vault folder |
| Google Drive, Dropbox, OneDrive | `rclone bisync`, or `rclone sync` as a backup |
| History of every change | [Git snapshots](./self-hosting.md) |
