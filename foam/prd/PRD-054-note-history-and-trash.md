# PRD-054 — Note version history, restore and Recently deleted

- **Status**: shipped (2026-12-22; approved by the maintainer 2026-12-16: QH1 b, QH2 a, QH3 a,
  QH4 a, QH5 a+c, QH5-bis a; 2026-12-17: H1 a, H2 a, H3 b, H4 b', H5 a, H6 a, H7 b, H8 b; no open question)
- **GitHub**: [#368](https://github.com/chatondearu/fluffmind/issues/368) (cards #369–#373, #375)
- **Date**: 2026-12-16
- **Tags**: #product #editor #history #team
- **ADR**: [[../decisions/ADR-036-version-store|ADR-036]] (amends [[../decisions/ADR-021-rust-core-single-binary|ADR-021]] § 6)
- **Plan**: [[../plans/PLAN-054-note-history-and-trash|PLAN-054]]
- **Board**: [[../board/epic-note-history|epic-note-history]]
- **Shares**: the per-author editing session and author identity of
  [[PRD-053-git-snapshot-attribution|PRD-053]] / [[../decisions/ADR-035-snapshot-attribution|ADR-035]]
  (card `git-attribution-1-server`, #364)

## Problem

A FluffMind note has no history the app can show. The editor's undo lives in memory and dies with
the tab. A vault with Git snapshots has a history, but only in `git log`, only on those vaults, one
commit for everybody's changes. A vault without Git has nothing: a paragraph deleted by mistake, a
note overwritten by an agent, or a folder deleted from the tree is gone for good.

Notion, Google Docs and Obsidian Sync all answer this with a per-page version list (who, when,
restore) and a trash. FluffMind should too, on every vault, without asking the user to learn Git.

## Goals

- [ ] Every vault, Git or not, keeps versions of its notes: one per editing session of each author.
- [ ] A note's history panel lists its versions (author, time), shows one, compares it with the
      current text, and restores it.
- [ ] A per-vault "Recently deleted" view lists deleted notes and folders and restores them.
- [ ] A restore is an ordinary write by the person restoring: attributed, versioned, never a Git
      rewrite.
- [ ] Retention is set per vault: 30 days by default with Git, unlimited without.

## Non-goals

- Fine-grained checkpoints inside a session (the editor's Ctrl-Z stays the fine undo; QH2 a).
- Reading or rewriting Git history; versions are never built from `git log`.
- Versions of attachments (an attachment has no history panel; deleted ones go to the trash, H1).
- Versions of changes nobody saved through FluffMind while it was not running (H5: caught at the
  next app write only).
- Sharing history between two instances that open the same folder (each instance keeps its own).

## Users & scenarios

| Persona | Scenario |
| ------- | -------- |
| Solo owner | Rewrites a section, regrets it the next day: opens History, picks yesterday's version, sees the diff, restores. The restore is a new version "Restored from 15 Dec 18:02". |
| Team member | Sees in History that Bob changed `plan.md` at 10:40 and Alice at 11:15; previews Bob's version. |
| Agent owner | An agent rewrote a card badly: History shows the agent's version (author = token owner, via agent `claude-laptop`); the owner restores the one before it. |
| Anyone | Deletes a folder from the tree by mistake: "Recently deleted" lists it with its notes and images; Restore puts it back with its history. |
| Owner | Sets the vault's retention to 90 days in Settings → Vault → History; empties the trash. |

## Decisions (maintainer, 2026-12-16)

- **QH1 b Own store.** FluffMind keeps its own version store for every vault, Git or not, in the
  data dir. Store shape: [[../decisions/ADR-036-version-store|ADR-036]] (a separate
  `history.db`). Retention configurable in the vault's settings.
- **QH2 a One version per editing session**, the same session as PRD-053's per-author quiet
  commits: per-author idle window of 5 minutes reset by each write; after 1 hour of continuous
  activity, the session is cut at the author's first pause of 30 s or more. One clock serves both
  (ADR-036 § 2). Finer checkpoints maybe later, not planned.
- **QH3 a Recently deleted** per vault: notes and folders, restorable.
- **QH4 a Restore = a new write** by the person restoring, attributed like any write (PRD-053's
  actor), never a Git rewrite; needs the `write` role.
- **QH5 a+c / QH5-bis a Retention.** Default 30 days on a vault with Git (`git = "commit" |
  "sync"` or a GitHub vault), unlimited without Git; configurable per vault. The same retention
  applies to trash entries.
- Versions carry an author (PRD-053 identity rules: Q1, G2–G4) and a time.
- UI: a per-note history panel (list, preview / diff, restore) and the trash view; English and
  French; DESIGN.md tokens; the UI parity rules of the root `AGENTS.md`.

Planner gaps, answered by the maintainer on 2026-12-17:

- **H1 a Trash content.** Notes, folders (with everything they hold: notes, attachments, folder
  markers) and attachments deleted alone.
- **H2 a Trash cap.** One delete keeps up to 512 MiB in the trash; above it the delete is refused
  and only an explicit "Delete permanently" (second confirm) removes it.
- **H3 b Roles.** `read`: see history, preview, compare, see the trash; `write`: restore (versions
  and trash), delete a trash entry permanently, empty the trash, "Delete permanently" above the
  cap; `owner`: set retention, delete one version, clear a note's history (H8).
- **H4 b' Trash restore target.** Back to the original path (missing parent folders recreated)
  when it is free; only when it is taken, auto-renamed before the extension: `name (restored).md`,
  `photo (restored).png`, a folder `name (restored)`, then `(restored 2)`, …. No dialog, no 409.
- **H5 a Outside edits.** No watcher versions: before the next app write of a note, a file that
  matches neither its last stored version nor the last app write is stored first, no author, via
  `outside` (or `sync <target>` for a sync-engine pull). Deletes outside the app do not reach the
  trash. (Wording made precise after review of PR #374, same intent: autosaves never count as
  outside edits; ADR-036 § 4.)
- **H6 a Remote vaults.** History and trash of a remote vault are the remote's, relayed.
- **H7 b Agent tools in v1.** `list_versions` and `restore_version` on MCP, the agent REST API and
  the CLI, with the same scopes as the other agent tools (`read` lists, `write` restores).
- **H8 b Purge in v1.** Owners can delete one version and clear a note's history.

## Requirements

### Functional

- [ ] F1 Every write that emits a vault event with an actor (PRD-053 F1) adds the note to that
      author's open session; when the session ends (QH2), the author's text of the note is stored
      as their version if it differs from the note's last stored version: `{ note, time, author,
      via, hash, size }`. Autosaves within a session add nothing. A server shutdown ends every
      open session first.
- [ ] F2 Each app write classifies the text it replaces (ADR-036 § 4): another author's
      unversioned write → stored as that author's version (two people on one note each keep their
      text); neither the last version nor the last app write (a note the store never saw, a change
      made outside FluffMind) → stored, author none, via `outside` (`sync <target>` for a
      sync-engine pull; H5 a).
- [ ] F3 Moves and renames (ADR-028) keep a note's history, a folder move included, also for a
      note written then moved within one session; a link rewrite by a move is a write of the
      mover.
- [ ] F4 `GET` a note's versions (newest first, paginated), `GET` one version's text, `POST`
      restore one (`expectedContentHash` of the current file; 409 as any stale write). Restore
      ends the restorer's open session on that note, writes, and stores the result at once as a
      version labelled "Restored from <time>".
- [ ] F5 Deletes through FluffMind (note, recursive folder, attachment, a sync-engine delete) keep
      the deleted files' bytes in the trash before removing them, as one entry per delete: `{ id,
      kind, path, time, by, files, size }`. A note's versions stay attached to its entry (and are
      kept while the entry lives). A file the sync engine deletes may be of any type, outside the
      content roots too: kind `file`, restored through the sync engine's guards, previewed as a
      download.
- [ ] F6 Trash routes: list (newest first), preview a file of an entry, restore an entry (to its
      path, missing parent folders recreated; a taken path → renamed before the extension,
      `name (restored).md`, then `(restored 2)`, …; the answer names where it landed: H4 b'),
      delete one entry permanently, empty the trash (writers: H3 b).
- [ ] F6b `/health` `history: true`; a remote vault without it (an older server) shows no History
      or Recently deleted, and its delete confirm keeps "cannot be undone".
- [ ] F7 A delete over the trash cap (512 MiB; H2 a) is refused `413 too-large-for-trash`; the
      SPA's confirm then offers "Delete permanently", sent with `permanent: true` (writers).
- [ ] F7b Owners delete one version, or clear a note's history (every version but none of the
      file; H8 b). Blobs no longer referenced go at once.
- [ ] F7c Agents (H7 b): `list_versions` (read scope) and `restore_version` (write scope, with
      `expectedContentHash`) on MCP, `/api/agent/*` and `fluffmind note history|restore`; agent
      API version bumped. A `note restore` that meets an outage is queued and resent as is; a 409
      on replay is reported and the entry dropped (the version stays in the store, nothing is
      lost); `outbox apply --git|--local` refuses it (a restore needs the server).
- [ ] F8 Retention: vault entry `history_days` (integer ≥ 1, or `0` = unlimited); absent = 30 with
      Git, unlimited without. Pruning drops versions and trash entries older than it, never the
      latest version of a note that still exists nor a version of a note a live trash entry
      holds. Owners set it with the rest of the vault's
      settings (`PUT /api/vaults/{vault}/history/settings`).
- [ ] F9 Roles (H3 b): `read` lists, previews and compares; `write` restores (versions and trash),
      deletes trash entries permanently and empties the trash; `owner` sets retention, deletes a
      version and clears a note's history. Device credentials as for notes; a remote vault's
      history and trash are the remote's, relayed (H6 a).
- [ ] F10 UI: History panel on the note page (list grouped by day, author + via, preview, diff
      against the current text, Restore with a confirm; owners: Delete version, Clear history);
      "Recently deleted" view per vault (sidebar footer entry and palette command; list, preview,
      Restore, Delete permanently, Empty); Settings → Vault → History (retention). EN + FR, DESIGN.md tokens, mobile primary
      controls at the bottom.

### Non-functional

- [ ] The store never sits in the vault folder (no Git noise, no sync of it) and never blocks a
      save: a store write runs after the file write, off the vault lock.
- [ ] Content-addressed and deduplicated (a restore or an undo back to an old text adds no bytes).
- [ ] A note over 16 MiB is not versioned (listed as skipped in the log).
- [ ] The store is per instance; a lost or deleted `history.db` loses history, never notes.
- [ ] No account email in a version (author = PRD-053 identity).

## Related project memory

- ADRs: [[../decisions/ADR-021-rust-core-single-binary|ADR-021]] § 3, 6,
  [[../decisions/ADR-028-link-rewrite-on-move|ADR-028]] (moves, events),
  [[../decisions/ADR-031-modules-and-sync-engine|ADR-031]] § 2 (`sync_write` / `sync_delete`),
  [[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]] (relay),
  [[../decisions/ADR-035-snapshot-attribution|ADR-035]] (actor, session, identity),
  [[../decisions/ADR-036-version-store|ADR-036]] (this store)
- PRDs: [[PRD-053-git-snapshot-attribution|PRD-053]]
- Code: `crates/fluffmind-server/src/vault.rs` (`save_note`, `write_note`, `delete_note`,
  `delete_folder`, `delete_attachment`, `sync_delete`), `server.rs` (`send_quiet`, emit helpers),
  `snapshot.rs`, `auth.rs` (`migrate`)

## Open questions

None. H1–H8 answered by the maintainer on 2026-12-17 (§ Decisions).

## Success metrics

- A note edited in three sessions by two people shows three versions with the right authors.
- A folder deleted from the tree comes back with its notes, attachments and their history.
- No save is slower with history on (store writes off the save path).

## Implementation pointer

[[../plans/PLAN-054-note-history-and-trash|PLAN-054]]; cards on
[[../board/epic-note-history|epic-note-history]].
