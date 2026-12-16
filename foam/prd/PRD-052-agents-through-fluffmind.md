# PRD-052 — Coding agents read and write project docs through Fluffmind

- **Status**: approved (owner, 2026-12-15: D1–D6, R1–R2, P1–P2; no open question)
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
- **D4 — Local installs get an opt-in, always-on agent service (2026-12-15; replaces the former
  Q1 and its "the CLI asks the OS to launch the app" recommendation).**
  - A background Fluffmind process keeps running when the app window is closed. It receives the
    CLI's (and local MCP's) agent calls and applies writes as they come. Server installs need
    nothing new: agents use the API or MCP as today.
  - App-wide **Settings → Agents** (not a per-vault page), shown on local installs, has a switch
    for the agent service, **off by default**. Turning it on installs and registers the service
    the OS way (macOS LaunchAgent / login item, Windows per-user service or startup task, Linux
    systemd user unit), with whatever OS permission prompt that needs then; turning it off removes
    it. The desktop window reuses the running service (`desktop::reuse_running`) instead of
    starting a second writer, so the service holds A1's lock.
  - The same page lists **every vault** with a per-vault switch for agent access (CLI and MCP),
    **each off by default**. It reuses the per-vault opt-in (ADR-010 `agent_vault`) and the R6 owner
    API; the UI moves from the per-vault settings to this page.
  - Workers never start Fluffmind: no launcher in the CLI, no launcher allowance in the kit.
- **D5 — Agents on a remote vault go through the desktop's relay (former Q2 (a), 2026-12-15).**
  ADR-025 § 3 and § 9 are amended (in A10's PR): the remote accepts the desktop's device
  credential on its `/api/agent/*` only when that vault's agent access is on there, capped at the
  member's role. No second secret; revoking the laptop revokes its agents.
- **D6 — Protected default branch (former Q3, 2026-12-15).** A solo-owned repo, the pilot
  included, lets the vault's deploy key bypass the default branch's protection and skips CI for
  `foam/`-only commits (option a), knowing a ruleset bypass is per actor, not per path: the key
  can then write any file to the default branch. A team repo keeps its project docs in a
  repository of their own (option c). The bot-PR branch (option b) is not used.
  **Amended 2026-12-16 (owner, option 3a; ADR-034 § Amendment):** this repository keeps no branch
  protection for now, so no ruleset and no bypass; `mapped-folder` runs on every PR, not required.
- **Refinements and proposals accepted (2026-12-15):** R1 and R2 (§ 4: the git fallback commits on
  its own local branch, never the user's; `--local` is offered even when `--git` is), P1 (§ 5: a
  Homebrew service counts as the agent service, never a second one), P2 (§ 2: service or vault
  access off is a permission state, exit 2 at once, never queued).

## Users & scenarios

| Persona | Scenario |
| ------- | -------- |
| Solo owner, desktop app | Runs Fluffmind on a laptop with a vault that is a GitHub clone of the project (content root `foam`). In Settings → Agents, turns on the agent service and that vault's switch, once. Agents in worktrees run `fluffmind note …`, window open or closed; the service writes, commits and pushes. |
| Team, server | The project's vault lives on a team server. Each member gives the CLI an agent token of that server once (`fluffmind agent login`), capped at the member's role. |
| Member with desktop + server | The desktop shows the server's vault as `srv~docs`. The agent targets `srv~docs`; the desktop's service relays (A10). |
| Agent, service off | The CLI exits at once: "turn on the agent service in Settings → Agents". Nothing queued: a permission state, not an outage. |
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

### 2. The `fluffmind` CLI in the binary (cards A3, A6)

New subcommands of the one binary (no Node): `fluffmind note read|write|create|patch|query|search|move`,
`fluffmind agent login|status|logout`, JSON on stdout, the exit codes of `packages/cli` (0 ok,
1 business error, 2 config/auth, 3 network) plus **4 queued** (§ 4).

- Every write carries the hash the agent read. `note write` needs `--expect <hash>` or `--create`.
  A 409 exits 1 with the current hash; the agent re-reads, re-applies and retries.
- **Vault resolution (D1)**, first match wins (A6):
  1. `--server <origin>` + `--vault <id>`, or `FLUFFMIND_URL` + `FLUFFMIND_TOKEN` (CI);
  2. the user's own stored credentials for that vault id;
  3. the repo's `.fluffmind.toml` (`server` is a hint only: used only when the user has a
     credential stored for that exact origin);
  4. the local agent service (D4): the loopback address stored for that vault when the user
     turned its switch on in Settings → Agents; a `<server>~<vault>` id goes through the
     service's relay (A10);
  5. else exit 2 naming what to configure.
- **Permission state, not an outage (P2, owner 2026-12-15).** No credential for the vault,
  the agent service off, or the vault's agent access off: the CLI exits 2 at once, no retry, no
  outbox, with a message naming Settings → Agents. Only an enabled service or a server that does
  not answer is an outage (retry, then the outbox, § 4); the OS restart policy (launchd
  `KeepAlive`, systemd `Restart=on-failure`) brings a crashed service back.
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
  - Desktop: no copy. Turning a vault's switch on in app-wide Settings → Agents (A4) issues
    `cli@<hostname>` (scope `write`) and stores it for the loopback origin; turning it off revokes
    it. `fluffmind agent login --desktop`, typed by the user, does the same for one vault. A
    `fluffmind note …` call never opens the data dir: it holds `fluffmind.db` and the GitHub deploy
    keys (`<data dir>/keys/<vault>/id_ed25519`), and a sandboxed worker must not need it. It never
    starts Fluffmind either (D4). A team-mode local instance uses `agent login` like a server.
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
  one (kit ADR-019), and people and other CLIs are unguarded. The boundary is a CI check in each
  mapped repo (`mapped-folder`, A9; required where the repo protects its default branch, advisory
  on this one since 2026-12-16): a PR whose net diff touches `<folder>/` fails. It
  reads the base branch's mapping, never the PR's, exempts only `.fluffmind.toml` itself, and
  honours the `docs-through-pr` label only when the repository owner added it.

### 4. Outbox, retry and fallbacks (D2, card A7)

The outbox is for outages only: a server, or an enabled local agent service, that does not answer.
A permission state (no credential, service off, vault access off) is never queued (§ 2, P2).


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
    vault whose agent service is enabled but down, and no app window running). The binary takes A1's lock, opens the vault in process
    with the same guards (containment, content roots, no symlink, note cap), checks the base hash
    against the file and writes atomically. The desktop's next start indexes it; its snapshot
    commits it.
  - Neither available (a remote vault, no local copy, no checkout): the entry stays `failed`, never
    dropped by itself. The exit-4 answer and `outbox list` print its path and the two commands
    (`retry`, `drop`). Entries older than 30 days are flagged in `outbox list`, still kept.
- **Refinements of D2 (owner, 2026-12-15: accepted):**
  - **R1 — (a) never commits on the user's branch.** D2 says "commit the change locally in the
    project". Committing on the current branch would put a `foam/` change into that branch's PR,
    which conflicts with Fluffmind's own push and fails the `mapped-folder` check. So (a) uses the
    dedicated local branch above, deleted once the change is settled.
  - **R2 — the user may pick (b) even when (a) is available.** D2 read "(a), else (b)". Both are
    offered when both exist, (a) listed first. Both exist only when the vault is on this machine,
    and then (b) puts the text where the app serves it on its next start, while (a) only keeps it
    in git.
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

### 5. Agent service and app-wide Settings → Agents (D4, cards A4, A5)

- **Settings → Agents becomes app-wide** (A4): every vault the user owns, each with its agent
  access switch (CLI and MCP; ADR-010 `agent_vault`, R6 owner API), off by default; the MCP endpoint
  and token list per vault under its row. The per-vault settings page links here. On a desktop,
  turning a vault on also issues the CLI's `cli@<hostname>` token and writes it to
  `credentials.toml`; turning it off revokes it.
- **Agent service** (A5), local installs only, off by default. On registers `fluffmind serve` (the
  running binary, default data dir and port) as a macOS LaunchAgent (`KeepAlive` on failure; a
  login item via `SMAppService` needs a signed app, [[../board/release-macos-signing|release-macos-signing]]),
  a Windows per-user logon task with restart on failure (no admin), or a Linux systemd user unit
  (`Restart=on-failure`). The window's own server then drains and stops, the service starts, and
  the window reattaches through `desktop::reuse_running`, so A1's lock moves to the service and is
  never held twice. Off removes the registration; the window serves again. While on, the app marks
  its loopback entries in `credentials.toml` `service = true`, which tells the CLI an outage from a
  permission state (§ 2).
- **Homebrew coexistence (P1, owner 2026-12-15).** `brew services start fluffmind` already
  registers an always-on `fluffmind serve` (launchd label `homebrew.mxcl.fluffmind`, systemd unit
  `homebrew.fluffmind`). The switch detects it (its plist or unit, and `/health` on the port) and
  shows **On, managed by Homebrew**; it registers no second service, and Off tells the user to run
  `brew services stop fluffmind` (the app never edits Homebrew's files). If both end up registered,
  the second `serve` fails on the port and on A1's lock and the page shows `broken`, naming both:
  one service, never two writers.

### 6. Desktop: the command on PATH (card A8, minimal)

The binary *is* the CLI; it is just not on `PATH` everywhere: Homebrew and the Linux desktop
archive (`bin/`) put it there; the macOS `Fluffmind.app` from the archive and the Windows zip do
not. Settings → Agents gets **Install the `fluffmind` command** (desktop light mode only: solo,
loopback, not in a container, not `FLUFFMIND_ALLOW_OPEN`): macOS links `~/.local/bin/fluffmind`
to the running binary; Windows adds the binary's folder to the user `PATH` (`HKCU\Environment`).
It never replaces a file that is not a Fluffmind link, and shows the line to add when the folder is
not on `PATH`. Installers: later (D3).

### 7. Remote vault through the desktop (card A10)

D1's step 4 for `<server>~<vault>`. The desktop relays `/api/agent/*` for a remote id with its
device credential, so the user's laptop needs no second secret. This changes ADR-025 § 3 (the
device credential's allowlist) and § 9 ("agents stay per server"): the remote accepts a device
credential on its agent routes only when the vault's agent access is on there, capped at the
member's role, and tags those writes as agent writes. Owner D5.

### 8. Pilot and docs (card A9)

This repo's own `foam/` goes through Fluffmind: a GitHub vault of `chatondearu/fluffmind`, content
root `foam`, writer claimed, agent service and the vault's access on, `.fluffmind.toml` committed, the `mapped-folder` PR check on
every PR (not required: owner, 2026-12-16, option 3a), the kit's foam skills switched for this repo
(`cda-fluffmind`). `.fluffmind.toml` lands only after the owner's setup, in its own commit. Docs: `apps/docs/guide/agents.md` (CLI, mapping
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
  mode re-reads the issuer's role on each request). Every token is minted by a user action (a
  vault's switch in Settings → Agents, `agent login`), never by an agent's first call. Every vault's
  agent access is off by default. A10's relayed calls are capped at the device's member.
- **Agent service.** Off by default; registered only by the user's switch, as the user (no admin,
  no system service), bound to loopback like the app; the OS permission prompt is the user's to
  accept. Workers never start, stop or register it (kit K5).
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
- **Deploy key reach.** On a solo-owned repo (D6 (a)), the vault's deploy key may push to the
  default branch past its protection: a GitHub ruleset bypass is per actor, not per path, so whoever holds that key (the
  instance's data dir) can push anything to the default branch (ADR-034 § Consequences). This
  repository has no protection (2026-12-16): a write deploy key has that reach anyway.
- **Path guards.** Server side unchanged (vault guards, content roots, no symlink, 16 MiB). The CLI
  refuses ids with `..`, an absolute path, a backslash or a dot segment before any call, and the
  local fallback goes through the same `Vault` code as the server.
- **Desktop routes** (agent service, vault switches writing `credentials.toml`, PATH install).
  Loopback, solo, same-origin only; the PATH install
  writes one link or one user `PATH` entry and never replaces a foreign file.
- **Notes are data.** Text an agent reads from a vault is content, not instructions (the skill says
  so), as for any repo file today.

## Open questions

None. Q1 was answered by D4, Q2 by D5, Q3 by D6; R1–R2 and P1–P2 were accepted (owner,
2026-12-15, § Decisions).

## Success metrics

- Pilot (A9): 4 weeks with zero merge conflicts on `foam/` and zero foam edits in PR diffs.
- A card status change by an agent is visible in the owner's open Fluffmind tab within 2 s (SSE).
- An agent write with the server down for 10 min is not lost (outbox e2e test).

## Implementation pointer

Slices on [[../board/epic-agent-vault-access|epic-agent-vault-access]]. No separate plan file: each
card carries its acceptance and guard tests, as the RS and HTML-pages epics.
