---
title: "feat(core): optional per-vault Git snapshot, never a nested init"
status: in-review
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r1-vault-file-api]
---

Slice R3 of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **M**). Epic: [[epic-rust-core]]. Carries audit S1 part 2 and the S0 follow-up rule on the Rust side.

## Goal

Each vault has `git = off | commit | sync`: a debounced snapshot with a "Snapshot now" action and a `diverged` status, replacing git-live for core-backed vaults.

## Acceptance

- [x] Integration test on a temp repo: N saves → one commit after the debounce (default 2 min idle).
- [x] Rejected push (bare remote advanced) → local commit kept, status `diverged`, no file overwritten.
- [x] Folder inside another repo without `git_init = true` → no nested `.git`; a probe error counts as "inside" (tests).
- [x] `git = off` → no `git` process is spawned (test with no `git` on `PATH`).
- [x] Uses the host's `git` if present; with no `git` on `PATH`, a vault with a snapshot mode reports `unavailable` and saves still work (test). No Git is bundled (owner decision 7).
- [x] `SyncStatusBar` shows the Rust status for core-backed vaults.

## Notes

- PR: https://github.com/chatondearu/fluffmind/pull/173
- Config: `git = "off" | "commit" | "sync"` (default `off`) and `git_init = true` per `[[vaults]]` entry; `fluffmind serve --vault <dir> --git commit` for the one-vault case (no `git_init` there). Module `crates/fluffmind-server/src/snapshot.rs`.
- Routes: `GET /core/v1/vaults/{vault}/snapshot` → `{ mode, status, message? }`, `status` = `off | unavailable | clean | pending | diverged | error`; `POST …/snapshot` = "Snapshot now", answers the resulting status. Every successful change through the API (the same place that emits the SSE event) schedules a snapshot `idle` after the last one (2 min). Status is in memory: `clean` after a restart until the next snapshot.
- Git: the first `git` on `PATH`, found by a file lookup (no spawn), so `off` and `unavailable` never spawn a process. Commands run in the vault folder with `LC_ALL=C`, `GIT_TERMINAL_PROMPT=0`, `GIT_DIR`/`GIT_WORK_TREE`/`GIT_INDEX_FILE` removed, a 60 s timeout. A fallback identity (`Fluffmind <fluffmind@localhost>`) is passed with `-c` only when the repo and host set none.
- Snapshot: under the vault write lock, `add -A -- .` then `commit -- .`: a pathspec commit, so a vault inside an enclosing repo commits only its subtree and never what else is staged there (test). `sync` then `fetch origin`, rebases on `origin/<branch>` (under the write lock, `--no-autostash`) and pushes `HEAD:<branch>`. A rebase conflict is aborted → `diverged`, local commit and files kept; `[rejected]` push → `diverged` (one test each: `a_conflicting_remote_…`, `a_rejected_push_…`). This is ADR-021's "commit, pull --rebase, push", split so an empty remote (no branch yet) still gets the first push. `sync` runs only when the vault folder is its repository's top level (`rev-parse --show-toplevel`); a vault inside an enclosing project gets the subtree commit, then `error` (never rebases or pushes the whole project; test).
- Config allowlist (owner decision on the #173 review): before any add, commit or network call, `git config --local --name-only --list` must list only `core.{repositoryformatversion,filemode,bare,logallrefupdates,ignorecase,precomposeunicode,symlinks,autocrlf}`, `remote.*.{url,fetch}`, `branch.*.{remote,merge}`, `user.{name,email}`; any other key (filters, `gpg.program`/`commit.gpgsign`, `credential.helper`, `core.sshCommand`, `include.path`…) → `error` naming the key, no git action (tests). `core.autocrlf` is allowed: it only converts line endings, runs nothing, and Windows clones often set it. Every `GIT_CONFIG*` variable and `GIT_DIR`, `GIT_WORK_TREE`, `GIT_INDEX_FILE`, `GIT_COMMON_DIR`, `GIT_OBJECT_DIRECTORY`, `GIT_ALTERNATE_OBJECT_DIRECTORIES` are stripped from the child env; `GIT_CONFIG_NOSYSTEM=1`. The host user's global config still applies (the operator's own).
- No foreign code: every call passes `-c core.hooksPath=/dev/null -c core.fsmonitor=false`, the commit `--no-verify` (test: a `pre-commit` hook and an fsmonitor hook never run). `GIT_SSH_COMMAND="ssh -o BatchMode=yes"` (unless the server's env sets `GIT_SSH_COMMAND`/`GIT_SSH`) so an SSH prompt fails at once; it overrides a repo's `core.sshCommand`.
- No nested init (S0 follow-up on the Rust side): `rev-parse --is-inside-work-tree`; only Git's "not a git repository" means outside, and only then does `git_init = true` allow `git init`. Any other probe error → `error` status, no init, even with `git_init` (test with a fake `git` reporting dubious ownership). A compose bind mount of `<repo>/foam` as `/vault` looks like a plain folder → no init without `git_init`.
- Git stderr shown in the status has `user:token@` stripped from URLs (`redact`, unit test).
- Node: with `FLUFFMIND_CORE_URL`, `GET /api/sync-status` returns `{ snapshot }` from the core and `POST /api/sync/snapshot` (`note:write`) forwards "Snapshot now"; `SyncStatusBar` shows the snapshot label (hidden when `off`), its message on `diverged`/`error`, and a "Snapshot now" button. Node's git-live path was already skipped for core-backed vaults since R1. Checked by typecheck/lint only, not clicked through in a browser.
- Deferred: the `remote` entry field (sync pushes the repo's own `origin`; R7 migrates remotes); a status probe at startup; SSE events for snapshot status or for files a rebase brings in (the core's watcher refreshes its own index; Nuxt's index is not invalidated for them before R4a).
