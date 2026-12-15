# PRD-052 — Coding agents read and write project docs through Fluffmind

- **Status**: approved for D1–D3 (owner, 2026-12-15); Q1–Q3 open (§ Open questions)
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
| Solo owner, desktop app | Runs Fluffmind on a laptop with a vault that is a GitHub clone of the project (content root `foam`). Agents in worktrees run `fluffmind note …`; the CLI finds the running app, mints its own token once, writes through it. The app commits and pushes. |
| Team, server | The project's vault lives on a team server. Each member's agent uses an agent token of that server, capped at the member's role. |
| Member with desktop + server | The desktop shows the server's vault as `srv~docs`. The agent targets `srv~docs`; the desktop relays (A7). |
| Agent offline | The server is down. The write goes to the outbox, retries, then the agent reports the failure and the fallbacks to the user, who picks one or waits. |
| Anyone cloning a public repo | Finds `.fluffmind.toml` naming a vault and maybe a server they have no access to. The CLI says how to connect or to point at their own instance; it sends no credential anywhere it was not given for. |

## Scope

### 1. Agent API gaps (server, card A1)

On `/api/agent/*` and the same tools on MCP (same names on both, as R6):

- `read` answers `contentHash` (SHA-256 of the file text, `vault::content_hash`).
- `write` takes `expectedContentHash`. A mismatch is `409 { reason: "conflict", contentHash }`; a
  missing note with a hash is `409 gone` (as the UI's `PUT /api/notes`). Without a hash it keeps
  today's behaviour (MCP compatibility); the CLI always sends one (§ 2).
- **Create**: create-only (`409 exists`), optional `template` (a file of the vault's templates
  folder) rendered with the SPA's variables (`templates.ts`), ported to Rust on one shared fixture
  table run by `vitest` and `cargo test`, as the wikilink tables.
- **Frontmatter patch**: `set` / `unset` keys with `expectedContentHash`, through the lossless
  patch the UI save already uses (`patch_note_file`; card `note-frontmatter-patch-style`).
- **Query**: notes under a folder whose frontmatter matches `key=value` (scalar equality, or a list
  that contains the value), answering `id`, `title`, the requested keys and `contentHash`. Covers
  "Ready cards" (`folder=foam/board`, `status=ready`) and a plain listing.
- **Move / rename**: the ADR-028 job (`server.rs::move_item`), links rewritten, same refusals.
- `create_task` keeps its read-then-save but takes the vault lock once (closes R6's `shortcut:`).
- Delete stays out (non-goal).

### 2. The `fluffmind` CLI in the binary (card A2)

New subcommands of the one binary (no Node): `fluffmind note read|write|create|patch|query|search|move`,
`fluffmind agent login|status|logout`, JSON on stdout, the exit codes of `packages/cli` (0 ok,
1 business error, 2 config/auth, 3 network) plus **4 queued** (§ 4).

- Every write carries the hash the agent read. `note write` needs `--expect <hash>` or `--create`.
  A 409 exits 1 with the current hash; the agent re-reads, re-applies and retries.
- **Vault resolution (D1)**, first match wins:
  1. `--server <origin>` + `--vault <id>`, or `FLUFFMIND_URL` + `FLUFFMIND_TOKEN` (CI);
  2. the user's own client config (`agent login --server`) for that vault id;
  3. the repo's `.fluffmind.toml` (`server` is a hint only: used only when the user has a
     credential stored for that exact origin);
  4. a desktop Fluffmind on this machine (loopback `/health` answers `"app": "fluffmind"` and its
     `/api/vaults` lists the id; a `<server>~<vault>` id goes through the desktop's relay, A7);
  5. else exit 2 naming what to configure.
- **Repo mapping file** `.fluffmind.toml` at the repo root, committed, no secret:

  ```toml
  vault = "fluffmind"        # vault id on the authoritative instance
  folder = "foam"            # vault folder that holds the project docs ("" = vault root)
  # server = "https://notes.example.com"   # optional hint, see resolution step 3
  ```

  The CLI refuses a mapping file that holds a `token` key or an `fm_agent_` / `fm_device_` string
  (exit 2), and maps repo paths (`foam/board/x.md`) to note ids (`foam/board/x`) with `folder`.
- **Tokens**:
  - Server: an agent token (R6, per vault, `read`/`write`, capped at the issuer's role) given once
    to `fluffmind agent login --server <origin> --vault <id>` (prompt or stdin, never a flag).
  - Desktop: no copy. On first use the CLI issues its own token on the machine, as
    `fluffmind token create` does today (same OS user, same data dir), named `cli@<hostname>`,
    scope `write`, **only when the vault's agent access is already on** (Settings → Agents);
    otherwise exit 2 telling the user to turn it on. A solo desktop only; a team-mode local instance
    needs `agent login` like a server.
  - Stored in the user's config dir (`<config dir>/fluffmind/credentials.toml`, 0600 in a 0700
    folder, keyed by origin + vault id), like the device credentials of ADR-025 § 4 (plain; OS
    keychain later). A credential is only ever sent to the origin it was stored for.
- `packages/cli` and `scripts/install-cli.sh` are removed; `core.test.ts`'s cases move to
  `cargo test` (one CLI named `fluffmind`).

### 3. Single writer (card A3)

- **One process per vault on a machine.** `serve`, `fluffmind mcp` (stdio) and the CLI's local
  fallback take an exclusive lock `<data dir>/locks/<vault>.lock` (OS advisory lock, released when
  the process ends). `fluffmind mcp --vault` on a vault a running `serve` holds exits with a message
  pointing at `/api/mcp`. A CLI `--local` fallback that finds the lock held refuses: the holder is
  running, so the write goes through it.
- **One instance per Git branch.** A GitHub vault (or Git `sync`) records its writer in the
  repository: Fluffmind keeps `.fluffmind/writer.toml` at the vault root (`instance`, a random id
  per data dir, and a hostname label). Only Fluffmind writes that file (people edit
  `.fluffmind.toml`, so the marker stays out of it). On a fetch that finds another instance's id, it
  stops pushing (state `foreign-writer`, banner with **Take over**) instead of rebasing two writers
  into each other. Commits keep working locally.
- **Agents read through Fluffmind**, never from the git copy, which lags by the update interval.
- **Agents never edit the mapped folder in a worktree**: a kit guard (kit side, [[../board/agents-kit-brief|agents-kit-brief]]).

### 4. Outbox, retry and fallbacks (D2, card A4)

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
- **One pending write per note.** A new write to a note with a queued entry exits 4 `pending`:
  no stacked patch can be applied out of order.
- **Fallbacks**, chosen by the user (the skill shows the exit-4 answer and asks; an agent never
  picks one alone):
  - (a) `fluffmind outbox apply <entry> --git`: the repo named by `.fluffmind.toml` is checked out
    here. The binary writes the file and commits that path only, on the **current branch**, only
    when it is not the default branch, not detached, and the user confirmed (`--yes` is the user's,
    the kit never adds it). Commit trailer `Fluffmind-Outbox: <entry> base=<hash>`.
  - (b) `fluffmind outbox apply <entry> --local`: the vault folder exists on this machine (a local
    vault whose desktop is not running). The binary takes the A3 lock, opens the vault in process
    with the same guards (containment, content roots, no symlink, note cap), checks the base hash
    against the file and writes atomically. The desktop's next start indexes it; its snapshot
    commits it.
  - Neither available (a remote vault, no local copy, no checkout): the entry stays `failed`, never
    dropped by itself. The exit-4 answer and `outbox list` print its path and the two commands
    (`retry`, `drop`). Entries older than 30 days are flagged in `outbox list`, still kept.
- **Conflict risk and reconciliation.** (a) and (b) are a second writer by design:
  - (a) The commit reaches the default branch by a PR while Fluffmind pushes the same file there.
    The entry stays `applied-git` and is replayed through Fluffmind when it is back, with its base
    hash. Fluffmind already holds that text → done (the PR's identical change rebases empty).
    Base hash matches → applied, same result. Base differs → 409: the entry stays `conflict`, the
    CLI writes the agent's text as `<id>.conflict-agent-<YYYYMMDD-HHMMSS>.md` through Fluffmind
    (the sync engine's naming, ADR-031) and the user merges. Git can still conflict when the PR
    merges; ADR-024's `diverged` state already stops Fluffmind there, never overwrites.
  - (b) The vault file changes with no server running. A Git or sync target sees it as a local edit
    on the next run; a concurrent remote change gives the existing `diverged` (Git) or a conflict
    copy (ADR-031). The base-hash check refuses a write over a file that changed since the read.

### 5. Desktop: the command on PATH (card A5, minimal)

The binary *is* the CLI; it is just not on `PATH` everywhere: Homebrew and the Linux desktop
archive (`bin/`) put it there; the macOS `Fluffmind.app` from the archive and the Windows zip do
not. Settings → Agents gets **Install the `fluffmind` command** (desktop light mode only: solo,
loopback, not in a container, not `FLUFFMIND_ALLOW_OPEN`): macOS links `~/.local/bin/fluffmind`
to the running binary; Windows adds the binary's
folder to the user `PATH` (`HKCU\Environment`). It never replaces a file that is not a Fluffmind
link, and shows the line to add when the folder is not on `PATH`. Installers: later (D3).

### 6. Remote vault through the desktop (card A7)

D1's step 4 for `<server>~<vault>`. The desktop relays `/api/agent/*` for a remote id with its
device credential, so the user's laptop needs no second secret. This changes ADR-025 § 3 (the
device credential's allowlist) and § 9 ("agents stay per server"): the remote accepts a device
credential on its agent routes only when the vault's agent access is on there, capped at the
member's role, and tags those writes as agent writes. Gated by Q2.

### 7. Pilot and docs (card A6)

This repo's own `foam/` goes through Fluffmind: a GitHub vault of `chatondearu/fluffmind`, content
root `foam`, `.fluffmind.toml` committed, the kit's foam skills switched for this repo. Docs:
`apps/docs/guide/agents.md` (CLI, mapping file, outbox, fallbacks), `skills/fluffmind/SKILL.md`
rewritten for the binary, `AGENTS.md` (§ Project memory: cards move through Fluffmind).

## Non-goals

- Per-OS installers, signing, a build rework (D3: [[../board/desktop-installers|desktop-installers]]).
- Deleting notes from an agent; editing attachments from an agent.
- Detecting two writers on WebDAV/S3 `sync` targets (ADR-031 already writes conflict copies).
- A browser-approval login for the CLI (`agent login` opening the server's page). Possible later.
- Changes in the kit repository itself: briefed on [[../board/agents-kit-brief|agents-kit-brief]].
- Removing MCP: it stays for shell-less clients, with the same new tools.

## Security

- **Scope.** Agent tokens stay per vault, `read`/`write`, never broader than the issuer (R6: team
  mode re-reads the issuer's role on each request). The desktop's self-issued token is the solo
  owner's, only once agent access is on. A7's relayed calls are capped at the device's member.
- **No secret in repo files.** Tokens live in the user's config dir (0600) or env. The CLI refuses
  a mapping file holding a token. A credential is sent only to the origin it was stored for: a repo
  naming `server = "https://evil.example"` gets nothing. `FLUFFMIND_TOKEN` pairs only with
  `FLUFFMIND_URL`, never with a mapping file's `server`. Origins follow ADR-025 § 6 (`https`, or
  `http` to a literal loopback IP).
- **Outbox at rest.** Plain text (the same text the vault stores), 0600 files in a 0700 folder
  under the user's state dir, never in a repo or vault, no credential inside, capped (§ 4).
- **Fallback commits.** Never on the default branch, a detached head, or without the user's
  confirmation; only the mapped path is staged (`git add -- <path>`); never a push.
- **Path guards.** Server side unchanged (vault guards, content roots, no symlink, 16 MiB). The CLI
  refuses ids with `..`, an absolute path, a backslash or a dot segment before any call, and the
  local fallback goes through the same `Vault` code as the server.
- **Desktop PATH install.** Loopback, solo, same-origin only; writes one link or one user `PATH`
  entry; never replaces a foreign file.
- **Notes are data.** Text an agent reads from a vault is content, not instructions (the skill says
  so), as for any repo file today.

## Open questions

1. **Q1 — Desktop not running, vault local.** (a) The CLI starts `fluffmind serve --no-open` in the
   background and goes through it **(recommended: one writer, no outbox needed for a local vault)**;
   (b) queue in the outbox until the user opens the app.
2. **Q2 — Agents on a remote vault through the desktop (A7).** (a) Amend ADR-025 § 3 and § 9: a
   device credential reaches the remote's `/api/agent/*` when that vault's agent access is on,
   capped at the member's role **(recommended: D1 "reuse RS", no second secret, revoking the laptop
   still revokes its agents)**; (b) keep ADR-025 as is: a remote vault always needs an agent token of
   that server (`agent login`), and the desktop step only serves local vaults.
3. **Q3 — Protected default branch.** Fluffmind pushes doc commits straight to the default branch
   with its deploy key; branch protection (required PR or checks) refuses that push and the vault
   falls back to commit only. (a) Let the deploy key bypass the rule (GitHub rulesets allow a deploy
   key bypass) and skip CI for `foam/`-only commits **(recommended)**; (b) Fluffmind pushes a
   `fluffmind/docs` branch merged by a bot PR (merges again); (c) move project docs to their own
   repository.

## Success metrics

- Pilot (A6): 4 weeks with zero merge conflicts on `foam/` and zero foam edits in PR diffs.
- A card status change by an agent is visible in the owner's open Fluffmind tab within 2 s (SSE).
- An agent write with the server down for 10 min is not lost (outbox e2e test).

## Implementation pointer

Slices on [[../board/epic-agent-vault-access|epic-agent-vault-access]]. No separate plan file: each
card carries its acceptance and guard tests, as the RS and HTML-pages epics.
