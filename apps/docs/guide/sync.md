# Sync with WebDAV or S3

FluffMind can back up a vault to, or sync it with, a WebDAV folder (Nextcloud, ownCloud, a NAS)
or a folder of an S3 bucket (AWS, Backblaze B2, Cloudflare R2, Wasabi, MinIO, Garage, Hetzner).
The binary does it alone: no other program runs on the machine.

## Turn the module on

Sync is a **module**: off until you turn it on, in two steps.

1. **For the server**: Settings → Modules, turn on **WebDAV** or **S3**. Only an admin can do this
   (on a solo install, you).
2. **For the vault**: Settings → Vault → **Modules** tab, turn the same module on. Only the vault's
   owners can.

Turned off for the server, its settings disappear everywhere; each vault's switch is kept for
when it comes back. A server started with `--vault <folder>` cannot switch modules.

## Add a target

Settings → Vault → **Synchronisation** → **Add a target**. A target is one place the vault syncs
with:

- **Name**: letters, digits, `.`, `_` or `-`. Conflict copies carry it in their name.
- **Kind**: WebDAV or S3 (the modules turned on for this vault).
- **Mode**: **Sync both ways** or **Back up only** (below).
- **Every (minutes)**: 5 by default. A target also runs when the server starts, 2 minutes after
  your last edit, and on **Sync now**.
- The kind's own fields:
  - WebDAV: the address (`https://…`, such as
    `https://cloud.example.org/remote.php/dav/files/ana/`), a folder under it (made on the first
    sync if missing), a user name and a password. Use an app password where the server offers one.
  - S3: the endpoint (the store's address only), region (`us-east-1` when empty, `auto` for R2),
    bucket, an optional folder in the bucket, the access key ID and secret access key, and
    **Path-style addressing** (on for MinIO, Garage, most self-hosted stores, or an IP address).

**Test and add** checks the connection first: nothing is saved until it works (or you choose
**Add anyway**). Passwords and secret keys are never shown again: the form says **(set)**, with
**Change** to type a new one. Changing the address asks for the password again.

Addresses are `https://`. Plain `http://` is accepted only to `127.0.0.1` or `[::1]` (an SSH
tunnel, a store on the same machine).

## Modes

| Mode | What it does |
| ---- | ------------ |
| **Sync both ways** | Changes on either side reach the other: edits, new files, deletes, moves. |
| **Back up only** | Only uploads. It never downloads, but a file you delete in the vault is deleted on the target too: it is a copy of the vault as it is now, not an archive. |

A vault has **one** two-way source: Git in "Commit and push" mode, its GitHub repository, or one
target in **Sync both ways**. Any number of backups can sit next to it. The form says when a vault
already has its two-way source.

With Git snapshots on, the status row at the foot of the sidebar is a **Sync now** button for
writers: it reads "Modified, not synced" right after a save, and a click saves a snapshot at once.
A second click within 10 seconds shows "Try again in N s". Once the vault has a sync target, the
row summarises the targets and links to Settings instead.

## What syncs

Every file of the vault folder: notes, attachments, any other file, whatever the vault's content
roots. Never synced, either way: anything whose path has a segment starting with `.` (`.git`,
`.obsidian`, `.stfolder`, FluffMind's own temporary files), file-manager leftovers (`.DS_Store`,
`Thumbs.db`, `desktop.ini`) and symbolic links. A file over 25 MiB is skipped and listed in the
run's summary.

## The first sync, and many deletes

- The **first sync of a vault that already holds files**, into a target that holds files too,
  waits: the overview says "First sync waits for a confirm", and **Review and sync…** shows what it
  will download, upload and delete before it runs.
- A run that would delete **more than half** of the synced files, or more than 500, waits the same
  way ("Paused: many deletes to confirm"). A share that answers empty for a moment never wipes the
  vault.

A confirm holds for the plan you were shown, for an hour. If the plan changed meanwhile, the run
stops again with the new one.

## Conflicts

A file changed on both sides since the last sync is a conflict. Nothing is lost:

- your version stays at its path;
- the other one is saved next to it as `name.conflict-<target>-<YYYYMMDD-HHMMSS>.md` (same
  extension as the file), on both sides.

The target's section lists its conflicts, each with a link to both files. Merge them by hand,
then delete the copy. The sidebar's status shows the count ("Synced · 1 conflict").

Two devices that sync the same target and edit the same note offline end, once both have synced,
with the same two files: the version of the device that synced last at the path, the other one in
the copy.

## Status and Sync now

The overview has one line per target: mode, how the last run ended, and when. **Sync now** runs a
target at once (at most every 10 seconds). On a phone, Sync now and Add a target sit at the bottom.

| Status | Meaning |
| ------ | ------- |
| Up to date | The last run finished. |
| Last run failed | It retries later, waiting longer each time (up to 6 hours). |
| Signed out / Access refused | The credentials were refused: **Fix** opens the form. It does not retry until you change them. |
| First sync waits for a confirm / Paused | See above. |

## Encryption

Tick **Encrypt files on the target** to store the vault encrypted there (with
[age](https://age-encryption.org)). File names stay readable (each with `.age` added); contents
are encrypted with the vault's key.

- The vault gets **one key**, created in the form (**Create a key**) and shown **once**. Save it in
  a password manager or print it before **I saved this key** lets you add the target.
- Another device syncing the same target needs the same key: **Import a key** there and paste it
  (`AGE-SECRET-KEY-1…`).
- Without the key, nobody can read the copy, you included. With it, any age tool can:
  `age -d -i key.txt notes/ideas.md.age`.
- The key is kept in the server's data folder (`fluffmind.db`), like target passwords: protect
  and back up that folder.
- Turning encryption on or off on a saved target uploads every file again in the new form, then
  deletes the old copies. Those deletes count as deletes, so the next run pauses for a confirm
  ("Paused: many deletes to confirm"). An old copy edited on the target meanwhile is left there
  and listed in each run's summary: deal with it by hand.

## Who can do what

| Role on the vault | Sync |
| ----------------- | ---- |
| Read | Sees nothing of sync: no status, no conflicts. |
| Write | Sees the status and conflicts, runs Sync now, confirms a first sync or a paused run. |
| Owner | All of the above, plus turns the module on for the vault and adds, edits and removes targets. |

Admins turn modules on for the server. In team mode, a target address set by an owner who is not
an admin must be `https://` to a public address. An admin can allow a LAN store (still
`https://`) for everyone with `[sync] allowed_origins` in `fluffmind.toml`, or set the address
themselves.

Sync is not available on a [remote vault](./remote-servers.md): set it up on that server.

## Removing a target

**Remove target…** stops syncing and forgets its credentials. The files stay on both sides.

## See also

- [Syncthing and rclone](./sync-interop.md): other tools on the same vault folder.
