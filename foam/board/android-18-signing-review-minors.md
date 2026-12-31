---
title: "fix(android): review minors of the release signing scripts"
status: backlog
priority: P3
updated: 2026-12-31
---

Epic: [[epic-android]] · from the review of PR 450 ([[android-2-signing-bundle|android-2]],
[[../decisions/ADR-038-android-release-signing|ADR-038]]).

## Goal

Close what the release scripts (`scripts/android-signing.mjs`) still leave open.

## Scope

- SIGQUIT, SIGKILL or a power loss leaves the private temp folder. Without `XDG_RUNTIME_DIR` (macOS) it is on disk,
  and `app-key`'s `plain.yaml` holds the keystore and its password.
- `upload-key` does not read the environment's "Allow administrators to bypass configured protection rules" setting,
  on by default (not proven).
- `apk` runs the tag's build (pnpm scripts, `build.rs`, Gradle plugins) as the user who can read `keys.txt` and the
  `release-keys` checkout (comes with O18).
- `play-export` was never run against the real `pepk.jar`: the tests fake `java` (it fails closed).
- `mise.lock` has no entry for `sops` and `age` (`mise lock` needs the network).

## Also: nits of the second review round of PR 450, noted 2026-12-31

- A beta tag leaves the release a draft with no APK that can be built.
- The `apk` build inherits `SOPS_AGE_KEY` / `SOPS_AGE_KEY_FILE`.
- The header of `release-portable.yml` and `AGENTS.md` still say the release is always published.
- A worktree under `repo/target` can pick up an untracked `.cargo/config.toml`.
- `android.yml` uses `jdx/mise-action@v2`, not pinned to a commit.

## Acceptance

- [ ] Each point is fixed, or recorded in ADR-038 as accepted.
