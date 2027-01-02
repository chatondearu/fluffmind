# FluffMind on Android

The app keeps notes on the phone and works with no network and no account. It is a public test
build: an APK on GitHub, not on Google Play yet. What it keeps and sends:
[Privacy policy](/privacy).

## Install

Android 11 or later. Download and check the APK as in [Install § Android](./install#android).
A newer release's APK installs over it and keeps your notes. There is no automatic update.

## Write

The app opens on a vault named `notes`. Writing, links, search, boards, the graph, templates,
[history and Recently deleted](./history) work as on a computer, offline.

To add a file: **Attach file** (`⋯`), `/image` or `/media`, then **Take a photo**, **Photos**
(where the phone has the photo picker) or **Files**. The types and the 25 MB cap are those of
[Images and PDFs](./attachments); a HEIC photo is refused. A PDF or file opens with **Open in…**
another app, or **Save to…**.

## More than one vault

Vault switcher (top of the sidebar) → **Add vault…**, give a name and leave **Folder path** empty:
the app puts the folder in its own storage. Removing a vault (Settings → Vault) takes it off the
list only: its files stay in the app. Extra vaults have **not been checked on a phone yet**.

Keep at least one vault: with none left, adding one asks for a folder path.

## Export before you uninstall

**Uninstalling the app deletes its notes**, and so does clearing its storage in Android's settings.
Android copies nothing of the app, neither by backup nor by device transfer.

**Settings → Vault → Export** saves one vault as a `.zip` where you choose, without note history,
Recently deleted or hidden files. Export each vault. **Import…** adds a zip to the current vault:
nothing is overwritten, and a different file with the same name is kept beside yours.

## Move to another phone

Either export each vault, install the app on the new phone, and import the zips; or add the same
[sync target](./sync) on both. Neither carries note history or settings, and sync passwords must be
typed again.

## Sync with a computer

Add the same WebDAV or S3 target on the phone and on the computer. Both modules are already allowed
on the phone: turn one on in Settings → Vault → **Modules**, then add the target under
**Synchronisation** ([Sync](./sync)). With encryption, import the key on the second device.

A vault has **one** two-way sync. If the computer keeps the same vault in Git, set Git there to
**commit only** and let the WebDAV or S3 target carry the notes. The phone has no Git.

## A FluffMind server's vaults

**Settings → Servers** is in the app and works as [on a computer](./remote-servers): online only,
over HTTPS, with the server kept up to date. It has **not been checked on a phone yet**. Two
differences to expect:

- The server's device list shows "FluffMind app on" and the phone's host name, which is often not
  the phone's model.
- An edit that could not be saved is **lost if Android closes the app**. Copy the text before you
  leave.

## Limits

- No Git: no snapshots of the phone's own vaults, no GitHub vault.
- No sync while the app is closed. It runs when the app is open, comes to the foreground, or is
  left, and a run cut short is finished by the next one.
- No app lock, no AI agent access, no public links from the phone.

## If the app does not start

The screen says why. **Copy logs** puts the versions, the reason and the app's log lines on the
clipboard; paste them in an
[issue](https://github.com/chatondearu/fluffmind/issues) after removing anything private. The app
sends nothing by itself.
