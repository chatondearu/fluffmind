---
title: "feat(web): live Git status, Modified not synced, sync now on click"
status: in-progress
priority: P1
updated: 2026-12-18
github_issue: 366
blocked_by: [git-attribution-1-server]
---

Epic: [[epic-git-attribution]] · PRD [[../prd/PRD-053-git-snapshot-attribution|PRD-053]] (A6, §
What the indicator shows today) · Plan [[../plans/PLAN-053-git-snapshot-attribution|PLAN-053]] §
snap-3. Size S.

## Goal

From the first write, the sidebar's Git status says "Modified, not synced", and clicking it
commits (and pushes) now.

## Today

`VaultSidebar.vue`'s status row (`data-testid="snapshot-status"`, parity item `shell.footer`)
reads `GET /api/sync-status` once on mount and links to Settings → Vault → Synchronisation. It
also sums up the vault's sync targets ("1 conflict", read by `e2e/parity/sync.spec.ts`), shows
when Git is off, and readers see it (403 on `POST /api/sync/snapshot`).

## Scope

- Server: `POST /api/sync/snapshot` gets a 10 s gap per vault → `429 { retryAfter }` (maintainer
  OK, 2026-12-16). `manual_slot` returns early without a remote and its gap is
  `Remote::manual_gap`: move the gap to the `Snapshotter` (config renamed for every vault) and add
  `Manual::Snapshot`.
- `e2e/parity/tree-move.spec.ts` posts `/api/sync/snapshot` twice a few seconds apart expecting
  `ok()`: retry after the 429's `retryAfter`; check `e2e/parity/github.spec.ts` (one post) too.
- `useSnapshotStatus`: refetch on the vault's events (throttled, ≤ 1 per 2 s) and on `reason:
  "snapshot"` (snap-1).
- `sync.snapshot.pending` → "Modified, not synced" / "Modifié, non synchronisé".
- Click (PRD-053 R2 a): a sync-now button (`POST sync/snapshot`, busy state, a 429 shows the
  wait, an error toasts as the palette's `snapshotNow`; the tone dot stays) only while the row
  shows Git's own state (`summary.label === 'git'`), Git snapshots are on and the user can write;
  otherwise (a sync-target summary such as "1 conflict", Git off, a reader) today's link to
  Settings → Vault → Synchronisation. "Pending" means changes not
  committed or commits not pushed (snap-1 status).

## Acceptance

- [ ] After a save the row reads "Modified, not synced" without a reload; after a click it reads
      "Snapshot saved" (or the push problem) and the commit exists.
- [ ] A second `POST /api/sync/snapshot` within 10 s is a 429 (route test); a second click shows
      the wait, no error toast.
- [ ] Keyboard and screen reader: a named button, focus visible, status change announced
      (`aria-live` polite).
- [ ] A reader, a vault with Git off and a row showing a sync-target summary ("1 conflict") keep
      the link to Settings (tests); `sync.spec.ts` and `tree-move.spec.ts` pass with the gap.
- [ ] `shell.footer` parity test updated and passing on the `app` target; `cda-design-loop` run;
      `pnpm lint|typecheck|test` green.
