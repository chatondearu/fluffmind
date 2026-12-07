---
title: "fix: S0 safety fixes (open instance, nested git, portable daemon default)"
status: in-review
priority: P0
updated: 2026-12-07
---

PR: https://github.com/chatondearu/fluffmind/pull/162 (portable smoke not run locally; release-portable only runs on tags).

## Goal

Ship slice S0 of the refactor direction (PR #161, `foam/architecture/refactor-direction-2026-12.md`),
independent of the D1 decision (owner D5 = yes, 2026-12-07).

## Acceptance

- [x] (a) Auth off + non-loopback bind or public URL → server exits at boot with a message on how
      to enable auth, unless `FLUFFMIND_ALLOW_OPEN=1`. Coolify compose defaults to
      `AUTH_DISABLED=false`; docs no longer advertise an open "solo mode". Loopback stays allowed.
- [x] (b) `ensureWorkingCopy` never `git init`s a folder inside an existing work tree; a
      `<repo>/foam` vault gets no nested `.git` (unit test).
- [ ] (c) Portable launcher defaults to no daemon (`--daemon` opts in): a portable edit of `foo`
      changes `foo.md` (portable smoke).

## Follow-up (S1)

- In docker compose only `/vault` is mounted, so a `VAULT_PATH=./foam` inside a repo still gets a
  nested `git init` (the container cannot see the parent `.git`), and `isInsideWorkTree` fails open
  on error. Fixed in [[rust-core-r0-no-nested-git-init]] (Node, now) and
  [[rust-core-r3-git-snapshot]] (Rust); Git off the save path lands in
  [[rust-core-r1-vault-file-api]] (PLAN-043).
