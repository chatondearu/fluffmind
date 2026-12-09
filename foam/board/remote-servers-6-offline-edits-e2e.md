---
title: "feat(web): no lost edit when a remote drops; remote e2e and docs"
status: in-review
priority: P1
updated: 2026-12-09
blocked_by: [remote-servers-5-switcher-ui]
---

Epic: [[epic-remote-servers]] · PRD [[../../prd/PRD-045-remote-servers|PRD-045]] § 3, 5, 10 ·
ADR [[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]] § 7. Closes the epic.

## Goal

Editing a remote note never loses text when the server drops or the credential is revoked, and
the whole feature is covered end to end and documented.

## Scope

- `useNoteAutosave` / `useBoardAutosave`: a `502 offline` keeps the buffer, shows "Offline — not
  saved" (note and board), retries when the vault's status is back `online` (status poll on
  focus and every 30 s while dirty, plus the SSE reconnect) with the same `expectedContentHash`,
  so a change made on the server meanwhile is the usual 409 conflict, never an overwrite.
  `502 signed-out` keeps the buffer and offers Sign in again. `beforeunload` warns while a remote
  buffer is unsaved. No local cache (R3a): a reload drops the unsaved buffer after the warning.
- Create / rename / delete / move on an offline remote: refused with the offline message, nothing
  half-done locally.
- Attachments on a remote vault (noted by the A1b review, 2026-12-09): RS3 relays them read-only
  (list and serve). Upload (`POST /api/attachments`, `application/octet-stream`, streamed with the
  25 MiB cap, ADR-026 § 8) and delete (`DELETE /api/attachments/{*path}`, PRD-046 Q5) are not
  relayed to the remote server yet: relay them here (with a guard test each), or hide the upload
  and delete controls for a remote vault and record the gap in the docs.
- e2e (extends `e2e/parity/remote.spec.ts`): live update both ways (save on the laptop instance,
  the remote's own tab updates, and back); remote stopped mid-edit → banner → remote restarted →
  saved; **updates resume after remote restart** (remote stopped with a note open → restarted →
  a save on the remote refreshes the laptop's page with no reload); note changed on the remote
  meanwhile → conflict shown; device revoked on the remote (Settings → Sessions) → "signed out"
  → sign in again → saved.
- Docs: `apps/docs` page "Connect to a remote server" (modes supported, HTTPS rule and OS trust
  store, SSH tunnel for a PIN server, revoke a laptop, the data dir now holds server credentials
  so a backup opens them until revoked, forward-auth not supported); README one paragraph;
  AGENTS.md (registry, proxy, device credential, route tables); PRD-045 metrics measured.

## Acceptance

- [x] The five e2e scenarios above pass on CI (job `parity-ui`, app target).
- [x] PRD-045 success metrics written in the PRD (status → `shipped`); epic acceptance ticked.
- [x] `pnpm lint`, `pnpm typecheck`, `pnpm test`, `pnpm build`, cargo checks green.

PR: https://github.com/chatondearu/fluffmind/pull/225

Notes: attachments on a remote vault took the card's second option: the gap is recorded (docs
§ Not available, A2 hides upload and delete there) and deferred to
[[remote-servers-attachment-writes]] (epic § Deferred work); A2 (merged meanwhile) hides upload and
"Delete file" on a remote vault (`isRemoteVault`). The
editor's "refresh" on a remote save is the sidebar and lists (the open note's text never reloads
under an edit: a stale save is the 409). "Sign in again" from a note opens Settings → Servers in
another tab so the edit stays; the note saves when the window gets the focus back or on Try again.
Review (orchestrator): the split asks before it replaces or closes a right pane holding an unsaved
edit (`leaveRightPane`); an undo back to the saved text clears the refusal; a timed-out save may 409
against its own text (documented).
Metrics on loopback only (PRD-045 § 10); the Dedibox check stays the owner's.

## Guard tests

- Unit (autosave): 502 offline keeps the buffer and retries with the old hash; 409 after a retry
  shows the conflict; 502 signed-out never retries by itself.
- e2e scenarios above (one test each).
