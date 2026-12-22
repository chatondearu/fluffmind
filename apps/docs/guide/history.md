# Note history

FluffMind keeps earlier versions of your notes, so you can see who changed one, read an old text
and go back to it. A version is stored when someone's writing session ends (after a pause, or when
the server stops), not on every keystroke.

## Open the history

In a note, open the `⋯` menu (or right-click the note in the sidebar) → **History**, or press
`⌘K` / `Ctrl+K` and run **Show history**. On a wide screen it opens as a side panel; on a phone,
as a sheet from the bottom.

Versions are grouped by day. Each row shows the time, the author, how the change was made (the
app, an agent, a sync target…) and a **Restored** label when it came from a restore.

A remote vault on an older server has no History entry.

## Read and compare

Pick a version to read its text (read-only). **Compare with current** shows a line diff against
the note as it is now: `−` lines are only in the old version, `+` lines only in the current
note. Over 1 MiB, the note is too large to compare.

## Restore

**Restore this version…** (writers) asks first. The editor saves its text, then the note goes
back to that version; the text it had before is kept as a version of its own, so a restore can be
undone. If the note changed meanwhile you get the editor's usual conflict message and nothing is
overwritten.

## Delete versions

A vault owner can **Delete this version…** or **Clear history…** (every version of the note).
The note itself is never touched. Both ask first and cannot be undone.

## Recently deleted

Everything you delete in FluffMind (a note, a folder with what is in it, a file) waits in
**Recently deleted** until you restore it or the retention time passes. Open it from the
sidebar's footer, or press `⌘K` / `Ctrl+K` and run **Open Recently deleted**. Each vault has its
own list, newest first: what it was, who deleted it, when, and how many files and how big.

Pick an item to look at it: a note's text, an image, or a download link for any other file.

- **Restore** (writers) puts it back where it was, with no dialog; a message says where it
  landed. If something took that name meanwhile, it comes back as `name (restored)`, and a
  note's earlier versions come with it.
- **Delete permanently…** (writers) removes one item for good, and **Empty Recently deleted…**
  removes them all. Both ask first and cannot be undone.
- A `read` member can look, but not restore or delete.

The delete confirm in the sidebar tells you the item goes to Recently deleted. An item over
512 MiB is too large to keep: FluffMind then offers **Delete permanently** in a second confirm.
A remote vault on an older server has no Recently deleted, and its delete confirm says it cannot
be undone.

## How long versions are kept

Settings → Vault → **History**: keep versions and deleted items for 30, 90 or 365 days, a custom
number of days, or unlimited. Only the vault's owners can change it. A vault with Git snapshots
keeps 30 days by default; any other vault keeps everything.
