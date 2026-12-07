---
title: "feat(core): embedded Git library for snapshots, no host git, no child process"
status: backlog
priority: P2
updated: 2026-12-07
blocked_by: [rust-core-r8-drop-node]
---

Post-R8 slice (R9) of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **M–L**, depends on the option). Epic: [[epic-rust-core]]. Follows [[rust-core-r3-git-snapshot]]: "option D" of the [PR #173](https://github.com/chatondearu/fluffmind/pull/173) security review (owner, 2026-12-07).

## Goal

The Rust core's snapshot (`git = commit | sync`, `crates/fluffmind-server/src/snapshot.rs`) uses an embedded Git library instead of the host `git` CLI. A snapshot never spawns an external program (no hooks, gpg, filter drivers, credential helpers, ssh commands), and a laptop no longer needs Git installed.

## Why

- R3 hardened the CLI path: hooks and fsmonitor off, `--no-verify`, a local-config allowlist, `GIT_*` env stripped, `GIT_CONFIG_NOSYSTEM=1`, no sync of an enclosing repo. That is a deny list over a program that can run other programs: it stays incomplete by construction (a new Git config key or version can add a new way to run code) and its behaviour depends on the host `git` version.
- A library runs in-process and only does what we call: the class of "a repo config runs a command" goes away, and so does the host-git dependency.
- **This amends PRD-043 decision 7** ("Laptop Git: host only … No Git is bundled"): Git support would ship inside the binary. The amendment is written into the PRD (and ADR-003 / ADR-021 if they need it) when this card moves to Ready, not before.

## Options (to compare at pickup, none picked)

Every support claim below is **unverified — re-check at pickup (use a --web worker)**. It comes from knowledge as of mid-2026. Sources to check: gitoxide [crate-status.md](https://github.com/GitoxideLabs/gitoxide/blob/main/crate-status.md), [gix CHANGELOG](https://github.com/GitoxideLabs/gitoxide/blob/main/gix/CHANGELOG.md), [git2 docs](https://docs.rs/git2), [libgit2 docs](https://libgit2.org/docs/).

**A. gitoxide (`gix`), pure Rust.**
- Commit: yes (write tree and commit objects, update refs). Staging the work tree into an index is lower level than `git add -A` (unverified).
- Fetch: yes, over https (reqwest or curl backend) and ssh. The ssh transport **spawns the `ssh` program** (unverified): it breaks the "no child process" rule unless `sync` is https-only.
- Rebase / merge: tree and blob merge exist (`gix::merge`), no rebase (unverified). `sync` would become fetch → merge (or a hand-rolled replay of our snapshot commits) → push, with a conflict still giving `diverged`.
- Push: **not implemented** in the last known crate-status (unverified). Without it, A alone cannot do `sync`.
- Spawning to switch off: gix can run `filter.<driver>` programs and `git credential` helpers from config (unverified); both must be disabled through its options, with a test.
- Pros: no C, easy cross-compile, small binary. Cons: push and ssh gaps above.

**B. libgit2 via `git2`, C dependency.**
- Commit, fetch, merge analysis, rebase API, push with `push_update_reference` (detects a rejected ref → `diverged`): all mature (unverified).
- No hooks, no gpg signing, no external filter drivers (only built-in CRLF/ident) unless the app registers them (unverified).
- Credentials go through callbacks we write; a helper runs only if we call `Cred::credential_helper` (we would not).
- ssh through libssh2 in-process: host-key checking (`known_hosts`) and agent use are ours to implement in the certificate / credential callbacks; getting that wrong is a security bug of its own.
- Cons: C build (libgit2, libssh2, OpenSSL or the platform TLS) on each `release-portable.yml` OS and in the Docker image, bigger binary, libgit2 CVEs to track.

**C. Fallback: a Fluffmind-owned shadow repository.** If neither library covers `sync` well enough: Fluffmind keeps the Git directory in its data dir (`<data dir>/git/<vault>.git`, a config it writes itself) with the vault folder as the work tree. The vault's own `.git/config` and hooks never apply, so the remaining surface is small enough to use the library for commit/fetch and, only for push, a library or the CLI against our own config. Open points: a vault that already is a repo (import its history or refuse), and what the user sees in the vault folder.

## Acceptance

- [ ] **First:** re-check every support claim above against current gix / git2 docs and changelogs (use a --web worker); write the result and the chosen option (with the owner's OK) in this card before coding.
- [ ] Same behaviour matrix as R3: `off | commit | sync`, debounce (2 min idle), "Snapshot now", status `off | unavailable | clean | pending | diverged | error`, a conflicting remote or rejected push → `diverged` with the local commit and files kept, never `init` without `git_init`, a probe error counts as "inside", an enclosing repo is never synced and only the vault subtree is committed.
- [ ] R3's snapshot tests reused (`crates/fluffmind-server/tests/snapshot.rs`, temp repos and bare remotes) and green on the new backend; `pnpm parity` stays clean.
- [ ] A test proves no child process is spawned during a snapshot or a sync (e.g. an empty `PATH` and a repo config naming hooks, `gpg.program`, a filter driver, `credential.helper` and `core.sshCommand`: the snapshot still succeeds and none of them runs). **Intended behaviour change from R3**, which refuses a repo whose local config has a key outside its allowlist: once no external program can run, those keys can no longer run code, so the allowlist is dropped or relaxed to what the library actually reads.
- [ ] Packaging without host Git: the Docker runtime image drops `git`, and the `release-portable.yml` smoke saves and snapshots on each OS with no `git` on `PATH`.
- [ ] Migration from R3 unchanged: the same `fluffmind.toml` keys (`git`, `git_init`) and `--git` flag, the same routes and status values; an R3 vault keeps its history and remote with no user step.
- [ ] PRD-043 decision 7 amended (Git ships in the binary); the meaning of `unavailable` (today: no `git` on `PATH`) is redefined or dropped, and the UI label follows.
