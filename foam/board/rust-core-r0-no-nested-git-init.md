---
title: "fix(integrations): no automatic nested git init, fail closed on probe errors"
status: in-review
priority: P0
updated: 2026-12-07
---

PR: https://github.com/chatondearu/fluffmind/pull/164 (docker compose check not run locally; covered by unit tests).

Slice R0 of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **S**). Epic: [[epic-rust-core]].
Follow-up of [[s0-safety-fixes]] — Node stays live for weeks during the port, so the hazard is fixed there now.

## Goal

A vault folder that is not a repository never gets an automatic in-place `git init`, and a failed work-tree probe never leads to one.

## Acceptance

- [x] `ensureWorkingCopy` adopts a **non-empty** non-repository folder with `git init` only when `VAULT_GIT_INIT=1` (added to `.env.example` and both compose files). Empty or missing folders keep today's behavior.
- [x] `isInsideWorkTree` (`packages/integrations/src/git.ts`) fails closed: only "not a git repository" means "outside"; any other error skips Git for that vault.
- [x] Unit test: probe error other than "not a git repository" → no `git init`, the save still writes the file.
- [x] Unit test: a non-empty plain folder without opt-in → no `.git` after a save; with `VAULT_GIT_INIT=1` → `.git` created.
- [x] Unit test: an empty folder still gets `git init`.
- [x] Portable: the launchers set `VAULT_GIT_INIT=1` only for the default `<package>/vault`
      (it ships `README.md`); `portable-smoke.mjs` saves into that seeded vault and checks the commit.
- [ ] `docker compose up` with `VAULT_PATH=./foam` (inside this repo) leaves no `foam/.git` after an edit; compose docs say only `/vault` is mounted.

## Known gaps (not fixed by R0)

- Docker: an **empty** `VAULT_PATH` that is a host subfolder of a repo still gets a nested
  `.git` (the container cannot see the parent repo, and empty folders are still init'd).
  Workaround: put a file in it first, or point `VAULT_PATH` elsewhere. Gone with
  [[rust-core-r1-vault-file-api]] (no Git on the save path).
- A clone into an empty folder with an explicit remote does not run the work-tree probe, so it
  can nest inside an enclosing repo.
- A hosted workspace created before R0 and never bootstrapped (has `welcome.md`, no `.git`) now
  skips Git. Fix: set `VAULT_GIT_INIT=1` (or `git init` the folder) and restart.
