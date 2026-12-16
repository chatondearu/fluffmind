# ADR-024 — GitHub vaults: per-vault SSH deploy keys, pinned host keys

- **Status**: accepted — § 4 amended 2026-12-17 by [[ADR-035-snapshot-attribution|ADR-035]] § 4a (remote commits come in through a conflict-free in-memory replay, only while no change is pending)
- **Date**: 2026-12-08
- **Tags**: #git #security #rust-core

## Context

A vault can be cloned from a GitHub repository (card [[../board/rust-core-github-vault|rust-core-github-vault]]).
PRD-043 replaced every GitHub integration (App, OAuth, PAT links) with "a Git remote + a
credential (deploy key or credential helper)". The binary must reach private repositories
without storing a personal token, and without trusting whatever host answers on first use.
ADR-021 keeps Git as an optional snapshot that shells out to the host `git` (ADR-003, amended).

## Decision

Owner decisions 2026-12-08 (1a 2a 3a):

1. **Private repositories over SSH with a deploy key the server generates per vault**
   (ed25519, `<data dir>/keys/<vault>/id_ed25519`, 0600: one folder per vault, so no vault id
   names another vault's file; the pinned `known_hosts` sits outside `keys/`). The private half never leaves the server: no
   route answers it and no message prints it. The public key is shown to copy into GitHub →
   repository → Settings → Deploy keys ("Allow write access" for push). A public `https://`
   repository needs no key and commits only.
2. **SSH is pinned**: `GIT_SSH_COMMAND` runs `ssh -F /dev/null` with the vault key alone
   (`IdentitiesOnly`, no agent), `BatchMode`, and `StrictHostKeyChecking=yes` against
   GitHub's host keys shipped in the binary (no TOFU). Only `github.com` URLs pass.
3. **Same engine as R3**: clone, fetch, rebase and push go through `snapshot.rs`'s hardened
   `git` (hooks, fsmonitor, `ext::` off, local-config allowlist, no system config) plus, for
   these vaults, https/ssh transports only, no global config, no submodule. A clone is full
   history under a size and time cap, never checked out before its `.gitattributes` are read
   (a filter driver is refused). Every clone and fetch is capped (2 GiB downloaded, partial
   packs removed when stopped), and every tree is counted (`git ls-tree -r -l`: 2 GiB, 200 000
   files) before a checkout, fast-forward or rebase writes it: a few KB of pack can expand to
   GBs. "Check now" and "Apply" run at most once per 10 s per vault; failing periodic checks
   back off (doubling, up to 6 h).
4. **Updates**: `update = "auto"` (default) rebases local snapshots on new commits every
   `update_interval` minutes (5), a conflict gives `diverged`; `notify` only fetches and the
   UI offers "Apply". Snapshots are `sync` over SSH; a push refused for lack of write access
   falls back to commit only until a manual "Check now".

## Alternatives considered

| Alternative | Why rejected |
| ----------- | ------------ |
| A personal access token or GitHub App per instance | One secret reaching every repository of an account; PRD-043 dropped GitHub integrations |
| `ssh-keygen` on the host to make keys | Another host dependency (an Alpine image ships `ssh` without it); ed25519 + the OpenSSH format are a few lines |
| Trust on first use (`StrictHostKeyChecking=accept-new`) | The first connection could be intercepted; GitHub publishes its keys |
| An embedded Git library | Card `rust-core-embedded-git` (R9) keeps that comparison open; this reuses R3 as it is |

## Consequences

- **Positive**: one key per vault, revocable on GitHub alone; no credential in `fluffmind.toml`.
- **Negative**: a GitHub host-key rotation needs a release; the image installs `openssh-client`.
- **Constraint**: `github.com` only for now; another host needs its pinned keys first.

## References

- `crates/fluffmind-server/src/github.rs`, `snapshot.rs` (`git_command`, `Remote`)
- [[ADR-021-rust-core-single-binary|ADR-021]], [[ADR-003-simple-git-binary|ADR-003]]
