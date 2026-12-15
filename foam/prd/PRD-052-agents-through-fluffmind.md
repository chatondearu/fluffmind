# PRD-052 — Coding agents read and write project docs through Fluffmind

- **Status**: approved for D1–D3 (owner, 2026-12-15); Q1–Q3 open and refinements R1–R2 proposed
  (§ Open questions, § 4)
- **Date**: 2026-12-15
- **Tags**: #product #agents #cli #git
- **ADR**: [[../decisions/ADR-034-agents-through-fluffmind-single-git-writer|ADR-034]] (proposed)
- **Board**: [[../board/epic-agent-vault-access|epic-agent-vault-access]]
- **Builds on**: [[PRD-037-agent-access-cli-skill|PRD-037]] (agent tokens, CLI, skill),
  [[PRD-045-remote-servers|PRD-045]] (remote servers through the local binary),
  [[PRD-043-rust-core|PRD-043]] (one binary), card [[../board/rust-core-github-vault|rust-core-github-vault]]

## Problem

Coding agents (Claude Code, Codex, Cursor, Grok Build, opencode, any other) keep project memory
in the repo: PRDs, plans, ADRs and board cards under `foam/`. Each agent edits those files in its
own git worktree and the change reaches the default branch through a PR merge. The owner edits the
same notes in Fluffmind. Two writers on the same files give merge conflicts: two PRs that move
cards, a PR that edits a PRD the owner rewrote meanwhile, a card status that rides a PR for days.

Fluffmind already holds the notes, indexes them, rewrites links on a move, snapshots to Git
(`snapshot.rs`) and syncs a GitHub vault (ADR-024). It also has an agent API (R6: `/api/agent/*`,
MCP), but that API cannot do what the foam protocol needs without a race:

- `write_note` overwrites the whole file with no hash check (`vault.rs` `write_note`); a read
  answers no `contentHash` (`mcp.rs` `read_note`).
- No frontmatter-only patch (a card `status` move), no query by frontmatter (`status: ready`), no
  listing, no move, no create from a template. Search is title and id only.
- `fluffmind mcp --vault` opens the vault on disk in its own process. A running `serve` on the same
  vault is a second writer with no lock between them (`vault.rs` comment on `fluffmind mcp`).
- The shell CLI is the Node package `packages/cli` (private, Node 22.6+, `scripts/install-cli.sh`),
  named `fluffmind` like the Rust binary.
- Agent routes are never relayed to a remote vault (`server.rs::proxied_route`, ADR-025 § 9).

## Goal

Fluffmind is the **single writer** of a project's docs. Agents read and write them through
Fluffmind, never by editing files in a worktree. Fluffmind syncs them to Git. Owner edits and agent
edits then never produce a merge conflict. This works with a local (desktop) Fluffmind and with a
server Fluffmind, for any user who installs Fluffmind their own way: nothing assumes the owner's
setup.

## Decisions (owner, 2026-12-15)

- **D1 — The authoritative instance is the one the user configured.** The agent is given a target
  vault. Resolution: if the client is configured with a server address for that vault, it goes to
  that server; else, if a desktop Fluffmind runs on the machine and has that vault, it goes
  through it. No instance is hard-coded. The desktop already shows a remote vault as
  `<server>~<vault>` (RS1–RS6): reuse that relay, do not build a second one.
- **D2 — A write is never lost when the instance is unreachable.** The client buffers it in a local
  outbox and retries with backoff. After a few failed attempts it reports a failure that offers:
  (a) if the vault maps to a git repository checked out on this machine, commit the change there;
  (b) else, if the vault's folder exists on this machine, write it there directly instead of
  through the server. A fully remote vault with no local copy fails. This PRD decides (§ 4) what
  happens to the outbox entry then, and how the user learns where it is. Fallbacks (a) and (b)
  bring back a second writer: § 4 states that risk and the reconciliation.
- **D3 — The CLI ships with the desktop app and installs as simply as the app** (one click, macOS
  and Windows). Per-OS installers and a build rework come **later**, on their own backlog card
  ([[../board/desktop-installers|desktop-installers]]), outside this epic.

## Users & scenarios

| Persona | Scenario |
| ------- | -------- |
| Solo owner, desktop app | Runs Fluffmind on a laptop with a vault that is a GitHub clone of the project (content root `foam`). Clicks **Connect the command line** once in Settings → Agents. Agents in worktrees run `fluffmind note …`; the CLI finds the running app and writes through it. The app commits and pushes. |
| Team, server | The project's vault lives on a team server. Each member gives the CLI an agent token of that server once (`fluffmind agent login`), capped at the member's role. |
| Member with desktop + server | The desktop shows the server's vault as `srv~docs`. The agent targets `srv~docs`; the desktop relays (A8). |
| Agent offline | The server is down. The write goes to the outbox, retries, then the agent reports the failure and the fallbacks to the user, who picks one or waits. |
| Anyone cloning a public repo | Finds `.fluffmind.toml` naming a vault and maybe a server they have no access to. The CLI says how to connect or to point at their own instance; it sends no credential anywhere it was not given for. |

## Scope

### 1. Agent API gaps (server, card A2)

On `/api/agent/*` and the same tools on MCP (same names on both, as R6):

- `read` answers `contentHash` (SHA-256 of the file text, `vault::content_hash`).
- `write` takes `expectedContentHash`. A mismatch is `409 { reason: "conflict", contentHash }`; a
  missing note with a hash is `409 gone` (as the UI's `PUT /api/notes`). Without a hash it keeps
  today's behaviour (MCP compatibility); the CLI always sends one (§ 2).
- **Create**: create-only (`409 exists`), optional `template` (a file of the vault's templates
  folder) rendered with the SPA's variables (`templates.ts`), ported to Rust on one shared fixture
  table run by `vitest` and `cargo test`, as the wikilink tables.
- **Frontmatter patch**: `set` / `unset` keys with `expectedContentHash`, on a **strict** path:
  `patch_note_file` only (card `note-frontmatter-patch-style` first). When it cannot patch in place
  the answer is `400 frontmatter-style` and nothing is written; it never takes `save_note`'s
  fallback, which renders the whole block anew and drops comments and styles.
- **Query**: notes under a folder whose frontmatter matches `key=value` (scalar equality, or a list
  that contains the value), answering `id`, `title`, the requested keys and `contentHash`. Covers
  "Ready cards" (`folder=foam/board`, `status=ready`) and a plain listing.
- **Move / rename**: the ADR-028 job (`server.rs::move_item`), links rewritten, same refusals.
- `create_task` keeps its read-then-save but takes the vault lock once (closes R6's `shortcut:`).
- Delete stays out (non-goal).

### 2. The `fluffmind` CLI in the binary (cards A3, A4)

New subcommands of the one binary (no Node): `fluffmind note read|write|create|patch|query|search|move`,
`fluffmind agent login|status|logout`, JSON on stdout, the exit codes of `packages/cli` (0 ok,
1 business error, 2 config/auth, 3 network) plus **4 queued** (§ 4).

- Every write carries the hash the agent read. `note write` needs `--expect <hash>` or `--create`.
  A 409 exits 1 with the current hash; the agent re-reads, re-applies and retries.
- **Vault resolution (D1)**, first match wins (A4):
  1. `--server <origin>` + `--vault <id>`, or `FLUFFMIND_URL` + `FLUFFMIND_TOKEN` (CI);
  2. the user's own stored credentials for that vault id;
  3. the repo's `.fluffmind.toml` (`server` is a hint only: used only when the user has a
     credential stored for that exact origin);
  4. a desktop Fluffmind on this machine (loopback `/health` answers `"app": "fluffmind"`, its
     `/api/vaults` lists the id, and the user connected the CLI to it; a `<server>~<vault>` id goes
     through the desktop's relay, A8);
  5. else exit 2 naming what to configure.
- **Repo mapping file** `.fluffmind.toml` at the repo root, committed, no secret:

  ```toml
  vault = "fluffmind"        # vault id on the authoritative instance
  folder = "foam"            # vault folder that holds the project docs ("" = vault root)
  # server = "https://notes.example.com"   # optional hint, see resolution step 3
  ```

  The CLI refuses a mapping file that holds a `token` key or an `fm_agent_` / `fm_device_` string
  (exit 2), and maps repo paths (`foam/board/x.md`) to note ids (`foam/board/x`) with `folder`.
- **Tokens are minted by the user, never by an agent's call:**
  - Server: an agent token (R6, per vault, `read`/`write`, capped at the issuer's role) given once
    to `fluffmind agent login --server <origin> --vault <id>` (prompt or stdin, never a flag).
  - Desktop: no copy. The user clicks **Connect the command line** in Settings → Agents (solo,
    loopback only), or types `fluffmind agent login --desktop` in a terminal. Either issues
    `cli@<hostname>` (scope `write`) and stores it for origin `http://127.0.0.1:<port>`. A
    `fluffmind note …` call never opens the data dir: it holds `fluffmind.db` and the GitHub deploy
    keys (`<data dir>/keys/<vault>/id_ed25519`), and a sandboxed worker must not need it. A
    team-mode local instance uses `agent login` like a server.
  - Stored in the user's config dir (`<config dir>/fluffmind/credentials.toml`, 0600 in a 0700
    folder, keyed by origin + vault id), like the device credentials of ADR-025 § 4 (plain; OS
    keychain later). A credential is only ever sent to the origin it was stored for.
- `packages/cli` and `scripts/install-cli.sh` are removed; `core.test.ts`'s cases move to
  `cargo test` (one CLI named `fluffmind`).

### 3. Single writer (card A1)

- **One process per vault folder on a machine.** `serve`, `fluffmind mcp` (stdio) and the CLI's
  `--local` fallback take an exclusive advisory lock keyed on the vault root's **canonical path**
  (case-folded where the file system folds case), in the user's state dir
  (`<state dir>/fluffmind/locks/<sha256>.lock`). So the same folder opened by id from `serve` and by
  path from `mcp --vault`, or named by two data dirs, is excluded. `fluffmind mcp --vault` on a
  held vault exits with a message pointing at `/api/mcp`. A `--local` fallback that finds the lock
  held refuses: the holder is running, so the write goes through it. Limit: another OS user or a
  container on a shared volume is not excluded (documented).
- **One instance per Git branch, claimed by the owner.** A GitHub vault (or Git `sync`) may carry
  `.fluffmind/writer.toml` at the vault root (`instance`, a random id per data dir, and a hostname
  label). Fluffmind never writes it by itself: an owner clicks **Claim writer** for the instance D1
  says is authoritative (the one the user configured), which commits and pushes it. No marker =
  today's behaviour. With a marker naming another instance, a fetch stops this instance's pushes
  (state `foreign-writer`, banner with Claim to take over); commits keep working locally. Two
  first claims at once: the second push is rejected and its rebase hits an add/add conflict on the
  marker, which is ADR-024's `diverged`: nothing is overwritten. Only Fluffmind writes that file;
  people edit `.fluffmind.toml`.
- **Agents read through Fluffmind**, never from the git copy, which lags by the update interval.
- **No PR edits the mapped folder.** The kit guard stops guarded agents
  ([[../board/agents-kit-brief|agents-kit-brief]] K3), but it is no boundary: Cursor's hook is not
  one (kit ADR-019), and people and other CLIs are unguarded. The boundary is a required CI check
  in each mapped repo (`mapped-folder`, A7): a PR whose net diff touches `<folder>/` fails. It
  reads the base branch's mapping, never the PR's, exempts only `.fluffmind.toml` itself, and
  honours the `docs-through-pr` label only when the repository owner added it.

### 4. Outbox, retry and fallbacks (D2, card A5)

- **Outbox**: `<state dir>/fluffmind/outbox/` (0700; one JSON file per entry, 0600): target origin
  and vault, note id, operation (write, create, patch, move), the content or patch, the base hash,
  attempts, last error, created-at. Never the token (it names the credential by origin + vault).
  Never inside a repo or a vault. Caps: 16 MiB per entry (the note cap), 256 MiB and 500 entries in
  all; past that a write exits 2 (`outbox-full`).
- **Retry**: three attempts in the command (1 s, 2 s, 4 s) on a network error, a 502–504 or
  `502 offline` / `signed-out` from a relay. Then the entry is queued and the command exits **4**
  with `{ queued: <entry>, fallbacks: [...] }`. A 4xx other than a relay's 502 is not queued (it
  would fail again). Every later CLI call flushes the outbox first, oldest first, and
  `fluffmind outbox list|retry|drop|apply` manages it.
- **One pending write per note**, keyed on the vault and the note id in NFC and case-folded (the
  client cannot know whether the server folds case, so it always folds). A new write to a note
  with a queued entry exits 4 `pending`: no stacked patch can be applied out of order.
- **Fallbacks**, applied only on the user's command (the skill shows the exit-4 answer and asks;
  an agent never picks one alone). Offered in D2's order: (a) when the repo of `.fluffmind.toml` is
  checked out here, else (b) when the vault folder exists here.
  - (a) `fluffmind outbox apply <entry> --git`. Shape per R1 below: a local branch
    `fluffmind-outbox/<entry>` from the default branch's tip, holding one commit that changes the
    mapped path only, trailer `Fluffmind-Outbox: <entry> base=<hash>`, made with git plumbing so the
    user's branch and working tree are untouched. Never pushed. The user confirms (`--yes` is the
    user's, the kit never adds it).
  - (b) `fluffmind outbox apply <entry> --local`: the vault folder exists on this machine (a local
    vault whose desktop is not running). The binary takes A1's lock, opens the vault in process
    with the same guards (containment, content roots, no symlink, note cap), checks the base hash
    against the file and writes atomically. The desktop's next start indexes it; its snapshot
    commits it.
  - Neither available (a remote vault, no local copy, no checkout): the entry stays `failed`, never
    dropped by itself. The exit-4 answer and `outbox list` print its path and the two commands
    (`retry`, `drop`). Entries older than 30 days are flagged in `outbox list`, still kept.
- **Refinements proposed to the owner (not decisions; A5 waits on them):**
  - **R1 — (a) never commits on the user's branch.** D2 says "commit the change locally in the
    project". Committing on the current branch would put a `foam/` change into that branch's PR,
    which conflicts with Fluffmind's own push and fails the `mapped-folder` check. Proposed: the
    dedicated local branch above, deleted once the change is settled. **Recommended.**
  - **R2 — the user may pick (b) even when (a) is available.** D2 reads "(a), else (b)". Proposed:
    offer both when both exist, (a) listed first. Both exist only when the vault is on this
    machine, and then (b) puts the text where the app serves it on its next start, while (a) only
    keeps it in git. **Recommended.**
- **Conflict risk and reconciliation.** (a) and (b) are a second writer by design:
  - Every applied entry is replayed through Fluffmind when it answers, with its base hash.
    Fluffmind already holds that text → done. Base hash matches → applied. Base differs → 409: the
    entry becomes `conflict` and the CLI writes the agent's text as
    `<id>.conflict-agent-<YYYYMMDD-HHMMSS>.md` through Fluffmind (the sync engine's naming,
    ADR-031); the user merges.
  - (a) **Settle**: after the replay (or the conflict copy), the CLI deletes the local branch
    `fluffmind-outbox/<entry>` (`update-ref -d`) if it still points at the fallback commit, so the
    commit never reaches a PR. If the user pushed it meanwhile, `outbox list` tells them to close
    its PR and delete the remote branch; the CLI never touches a remote. A PR made from it anyway
    fails `mapped-folder`.
  - (b) The vault file changes with no server running. A Git or sync target sees it as a local edit
    on the next run; a concurrent remote change gives the existing `diverged` (Git) or a conflict
    copy (ADR-031). The base-hash check refuses a write over a file that changed since the read.

### 5. Desktop: the command on PATH (card A6, minimal)

The binary *is* the CLI; it is just not on `PATH` everywhere: Homebrew and the Linux desktop
archive (`bin/`) put it there; the macOS `Fluffmind.app` from the archive and the Windows zip do
not. Settings → Agents gets **Install the `fluffmind` command** (desktop light mode only: solo,
loopback, not in a container, not `FLUFFMIND_ALLOW_OPEN`): macOS links `~/.local/bin/fluffmind`
to the running binary; Windows adds the binary's folder to the user `PATH` (`HKCU\Environment`).
It never replaces a file that is not a Fluffmind link, and shows the line to add when the folder is
not on `PATH`. Installers: later (D3).

### 6. Remote vault through the desktop (card A8)

D1's step 4 for `<server>~<vault>`. The desktop relays `/api/agent/*` for a remote id with its
device credential, so the user's laptop needs no second secret. This changes ADR-025 § 3 (the
device credential's allowlist) and § 9 ("agents stay per server"): the remote accepts a device
credential on its agent routes only when the vault's agent access is on there, capped at the
member's role, and tags those writes as agent writes. Gated by Q2.

### 7. Pilot and docs (card A7)

This repo's own `foam/` goes through Fluffmind: a GitHub vault of `chatondearu/fluffmind`, content
root `foam`, writer claimed, `.fluffmind.toml` committed, the `mapped-folder` PR check required,
the kit's foam skills switched for this repo. Docs: `apps/docs/guide/agents.md` (CLI, mapping
file, outbox, fallbacks, PR check), `skills/fluffmind/SKILL.md` rewritten for the binary,
`AGENTS.md` (§ Project memory: cards move through Fluffmind).

## Non-goals

- Per-OS installers, signing, a build rework (D3: [[../board/desktop-installers|desktop-installers]]).
- Deleting notes from an agent; editing attachments from an agent.
- Detecting two writers on WebDAV/S3 `sync` targets (ADR-031 already writes conflict copies).
- A browser-approval login for the CLI (`agent login` opening the server's page). Possible later.
- Changes in the kit repository itself: briefed on [[../board/agents-kit-brief|agents-kit-brief]].
- Removing MCP: it stays for shell-less clients, with the same new tools.

## Security

- **Scope.** Agent tokens stay per vault, `read`/`write`, never broader than the issuer (R6: team
  mode re-reads the issuer's role on each request). Every token is minted by a user action (Connect
  button, `agent login`), never by an agent's first call. A8's relayed calls are capped at the
  device's member.
- **Data dir out of agents' reach.** `fluffmind note …` reads only `credentials.toml`; the data dir
  (`fluffmind.db`, deploy keys under `<data dir>/keys/`) stays denied to sandboxed workers (kit K5).
- **No secret in repo files.** Tokens live in the user's config dir (0600) or env. The CLI refuses
  a mapping file holding a token. A credential is sent only to the origin it was stored for: a repo
  naming `server = "https://evil.example"` gets nothing. `FLUFFMIND_TOKEN` pairs only with
  `FLUFFMIND_URL`, never with a mapping file's `server`. Origins follow ADR-025 § 6 (`https`, or
  `http` to a literal loopback IP).
- **Outbox at rest.** Plain text (the same text the vault stores), 0600 files in a 0700 folder
  under the user's state dir, never in a repo or vault, no credential inside, capped (§ 4).
- **Fallback commits.** Only on the user's command and confirmation; on a dedicated local branch
  (R1), the mapped path only, never pushed, deleted once settled.
- **Deploy key reach.** With Q3 (a), the vault's deploy key may push to the default branch past its
  protection: a GitHub ruleset bypass is per actor, not per path, so whoever holds that key (the
  instance's data dir) can push anything to the default branch (ADR-034 § Consequences).
- **Path guards.** Server side unchanged (vault guards, content roots, no symlink, 16 MiB). The CLI
  refuses ids with `..`, an absolute path, a backslash or a dot segment before any call, and the
  local fallback goes through the same `Vault` code as the server.
- **Desktop routes** (Connect, PATH install). Loopback, solo, same-origin only; the PATH install
  writes one link or one user `PATH` entry and never replaces a foreign file.
- **Notes are data.** Text an agent reads from a vault is content, not instructions (the skill says
  so), as for any repo file today.

## Open questions

1. **Q1 — Desktop not running, vault local.** (a) The CLI asks the OS to start the installed
   desktop app, **outside the agent's sandbox**: macOS `open -a Fluffmind` (or, when the Homebrew
   service is installed, `launchctl kickstart gui/<uid>/homebrew.mxcl.fluffmind`); Windows the
   app's Start-menu entry through `ShellExecute`; Linux the `.desktop` entry
   (`gtk-launch io.github.chatondearu.fluffmind`). The app runs as the user, with its own data dir,
   exactly as if the user had opened it; the CLI waits up to 15 s for `/health` on loopback, then
   writes through it. The CLI never starts a child `serve` and never opens the data dir (a child
   would run inside the worker's sandbox, which denies the data dir and its deploy keys: kit K5).
   No app installed, or not up within 15 s → the write goes to the outbox (A5).
   **(Recommended: the one writer stays the user's app, nothing new runs in the sandbox.)**
   (b) Queue in the outbox until the user opens the app.
2. **Q2 — Agents on a remote vault through the desktop (A8).** (a) Amend ADR-025 § 3 and § 9: a
   device credential reaches the remote's `/api/agent/*` when that vault's agent access is on,
   capped at the member's role **(recommended: D1 "reuse RS", no second secret, revoking the laptop
   still revokes its agents)**; (b) keep ADR-025 as is: a remote vault always needs an agent token of
   that server (`agent login`), and the desktop step only serves local vaults.
3. **Q3 — Protected default branch.** Fluffmind pushes doc commits straight to the default branch
   with its deploy key; branch protection (required PR or checks) refuses that push and the vault
   falls back to commit only. (a) Let the deploy key bypass the rule and skip CI for `foam/`-only
   commits. A ruleset bypass is per actor, not per path: the key can then push any file to the
   default branch. (b) Fluffmind pushes a `fluffmind/docs` branch merged by a bot PR (merges
   again). (c) Move project docs to their own repository, whose vault has no protection to bypass.
   **Recommended: (a) for a solo-owned repo whose owner accepts that key reach (the pilot); (c) for
   team repos.**

## Success metrics

- Pilot (A7): 4 weeks with zero merge conflicts on `foam/` and zero foam edits in PR diffs.
- A card status change by an agent is visible in the owner's open Fluffmind tab within 2 s (SSE).
- An agent write with the server down for 10 min is not lost (outbox e2e test).

## Implementation pointer

Slices on [[../board/epic-agent-vault-access|epic-agent-vault-access]]. No separate plan file: each
card carries its acceptance and guard tests, as the RS and HTML-pages epics.
