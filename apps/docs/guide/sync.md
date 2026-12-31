# Sync with WebDAV or S3

Back up a vault to, or sync it with, a WebDAV folder (Nextcloud, ownCloud, a NAS) or an S3
bucket folder (AWS, B2, R2, Wasabi, MinIO, Garage, Hetzner). The binary does it alone.

## Turn the module on

1. **Server:** Settings → Modules, turn on **WebDAV** or **S3** (admin).
2. **Vault:** Settings → Vault → **Modules** tab, turn it on (vault owner).

A server started with `--vault <folder>` cannot switch modules.

## Add a target

Settings → Vault → **Synchronisation** → **Add a target**:

- **Name** (letters, digits, `.` `_` `-`; used in conflict copies), **Kind**, **Mode**, and
  **Every (minutes)** (5). It also runs at server start, 2 minutes after your last edit, and on
  **Sync now**.
- WebDAV: `https://` address, folder, user name, password (an app password if offered).
- S3: endpoint, region (`us-east-1` if empty, `auto` for R2), bucket, folder, key ID and secret,
  **Path-style addressing** (MinIO, Garage, most self-hosted).

**Test and add** saves only if the connection works (or **Add anyway**). Secrets are never shown
again, and changing the address asks for the password again. Plain `http://` is accepted only to
`127.0.0.1` / `[::1]`.

## Modes

| Mode | What it does |
| ---- | ------------ |
| **Sync both ways** | Edits, new files, deletes and moves go both directions. |
| **Back up only** | Only uploads, but **a file you delete in the vault is deleted on the target too**: a copy of the vault now, not an archive. |

A vault has **one** two-way source (Git "Commit and push", its GitHub repository, or one
two-way target) plus any number of backups. With Git snapshots on, the sidebar status row is a
**Sync now** button; with a sync target it links to Settings.

## What syncs

Every file of the vault folder, whatever its content roots. Never: any path segment starting with
`.` (`.git`, `.obsidian`), `.DS_Store`, `Thumbs.db`, `desktop.ini`, symlinks. Files over 25 MiB
are skipped and listed.

## The first sync, and many deletes

- A **first sync** where both sides hold files waits: **Review and sync…** shows what will be
  downloaded, uploaded and deleted.
- A run deleting **more than half** of the files, or over 500, pauses the same way, so an empty
  share never wipes the vault.

A confirm holds for the plan shown, for an hour; if the plan changes, the run stops again.

## Conflicts

A file changed on both sides loses nothing: your version stays, the other is saved as
`name.conflict-<target>-<YYYYMMDD-HHMMSS>.md` (same extension) on both sides. The target lists
its conflicts; merge and delete the copy.

## Status and Sync now

**Sync now** runs a target (at most every 10 s). **Last run failed** retries with backoff (up to
6 h). **Signed out / Access refused** waits until you change the credentials (**Fix**).

## On Android

Besides the rules above, every target of every vault runs when you open the app (or come back to
it) and when you leave it, one whose **Last run failed** included (no network, for instance): no
need to wait for its retry, and failing then does not push that retry further away. **Signed out / Access refused** still waits for new credentials.
Nothing runs while the app is closed.

On leave, the open note is saved first, then Android lets the app finish for a few minutes at most.
A run cut short is finished by the next one. The app never asks to send notifications, so on
Android 13 and later you see no notification: while it finishes, FluffMind is only listed among the
running apps (from the notification shade's "active apps", where your phone shows it). Android 11
and 12 may show a "Syncing your notes…" notification.

A failed run, or one waiting for your confirm, shows at the bottom of the sidebar.

## Encryption

**Encrypt files on the target** stores contents encrypted with [age](https://age-encryption.org)
(names stay readable, with `.age`).

- The vault gets **one key**, shown **once**: save it in a password manager or print it.
- Another device on the same target must **Import a key** (`AGE-SECRET-KEY-1…`).
- **Without the key nobody can read the copy, you included.** With it:
  `age -d -i key.txt notes/ideas.md.age`.
- The key is stored in the server's data folder (`fluffmind.db`), like target passwords: protect
  and back up that folder.
- Toggling encryption re-uploads everything, then deletes the old copies (the next run pauses for
  a confirm). An old copy edited meanwhile is left and listed.

## Who can do what

| Role | Sync |
| ---- | ---- |
| Read | sees nothing of sync |
| Write | status, conflicts, Sync now, confirms |
| Owner | also turns the module on and manages targets |

In team mode, a target set by an owner who is not an admin must be `https://` to a public
address. An admin can allow a LAN store with `[sync] allowed_origins` in `fluffmind.toml`, or
set it themselves. A [remote vault](./remote-servers) is configured on its own server.

## Removing a target

**Remove target…** forgets it and its credentials; files stay on both sides.

See also [Syncthing and rclone](./sync-interop).
