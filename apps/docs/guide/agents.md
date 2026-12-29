# Agent access: MCP, CLI & skill

AI agents, scripts and CI reach a vault through per-vault **agent tokens** (`fm_agent_…`) and the
same server-side handlers. The exception is local **stdio MCP** (`fluffmind mcp`): **no token,
write scope**, whatever the Settings → Agents switch says. Pick the surface that fits your client:

| Surface | Best for |
| ------- | -------- |
| **[MCP](/guide/mcp)** (`/api/mcp`; stdio: no token) | MCP clients (Cursor, Claude Code) |
| **CLI** (`fluffmind note …`) | shell, CI, agents that run commands |
| **Skill** (`skills/fluffmind/SKILL.md`) | coding agents (uses the CLI) |

Prefer the CLI or skill: one process call costs far less context than loading MCP schemas.

## Settings → Agents {#settings-agents}

Lists every vault you own (team admins own all), each with **Allow agents on _vault_**. Access is
**off by default**; while off every token of that vault gets 403. Under an enabled vault: its MCP
endpoint and tokens (create, shown once; revoke).

**On a desktop** (solo, on `127.0.0.1`, not in a container, `FLUFFMIND_ALLOW_OPEN` and
`FLUFFMIND_NO_OPEN` unset), turning a vault on also connects the CLI: it issues a `write` token
`cli@<hostname>` into your `credentials.toml`. Turning it off revokes those tokens (a token you
gave `agent login` yourself stays). Terminal equivalent:

```sh
fluffmind agent login --desktop --vault notes   # --data-dir / --server as for serve
```

On a server, the switch only turns access on; create a token and give it to `agent login` on the
machine that uses it.

**Remote servers' vaults** ([Connect to a remote server](/guide/remote-servers)) are listed too;
on a desktop the CLI is connected to `<server>~<vault>`. See [Agents on a server's
vault](/guide/remote-servers#agents-on-a-servers-vault).

### Agent service

By default agents reach a desktop's vaults only while FluffMind is open. The **Agent service**
switch (desktop only, off by default) keeps `fluffmind serve` running after the window closes and
starts it at login, as you, without admin rights:

| System | Registered | Turning it off |
| ------ | ---------- | -------------- |
| macOS | LaunchAgent `~/Library/LaunchAgents/io.github.chatondearu.fluffmind.agent.plist` (log `agent-service.log` in the data dir) | removed and unloaded |
| Windows | scheduled task "Fluffmind Agent" | deleted |
| Linux | user unit `~/.config/systemd/user/fluffmind-agent.service` (`journalctl --user -u fluffmind-agent`) | disabled and removed |

- Linux without an open session: `loginctl enable-linger $USER`.
- Only one FluffMind writes your vaults at a time: the window hands over to the service.
- **After you update or move the app**, turn the switch off and on again from the new copy (a
  moved app shows the service as broken).
- **Homebrew:** `brew services start fluffmind` counts as the service (shown "managed by
  Homebrew"); turn it off with `brew services stop fluffmind`. Another FluffMind already on the
  address is refused.

### Install the command

Homebrew, `.deb`, `.rpm` and the desktop archive already put `fluffmind` on your `PATH`.
Otherwise (AppImage, macOS `Fluffmind.app`, Windows zip) use Settings → Agents → **Install the
fluffmind command**: it links `~/.local/bin/fluffmind` (macOS, Linux) or adds the folder to your
user `PATH` (Windows), with no admin rights. Open a new terminal. If `~/.local/bin` is not on your
`PATH`:

```sh
export PATH="$HOME/.local/bin:$PATH"   # bash, zsh
fish_add_path ~/.local/bin             # fish
```

macOS apps opened from Finder cannot see your shell's `PATH`, so the status always shows these
lines. The button never replaces a file that is not a link to this app; **Remove** takes back only
what it made. Install from a lasting location (not a disk image or unzipped temporary folder);
after moving the app, install again.

## 1. Create an agent token

In Settings → Agents, or on the machine (team mode: add `--user <owner email>`):

```sh
fluffmind token create --vault default --scope write --name ci   # prints fm_agent_… once
```

Tokens are per vault, `read` or `write`, stored hashed; manage them with `fluffmind token list`
and `fluffmind token revoke <id>`. One token works for MCP, REST and CLI. v1 `fm_mcp_…` tokens
must be re-issued.

## 2. The CLI is the `fluffmind` binary

Nothing else to install (no Node): see [Install the command](#install-the-command).

## 3. Log in once, then read and write

The token is read from a prompt or stdin, never the command line, checked, and stored in
`<config dir>/fluffmind/credentials.toml` (0600 in a 0700 folder):

```sh
fluffmind agent login --server https://notes.example.com --vault default
fluffmind agent status                 # stored origins and vaults
fluffmind agent logout --server https://notes.example.com --vault default  # revoke on the server too
```

A stored token is only sent to the origin it was stored for. In CI set `FLUFFMIND_URL` and
`FLUFFMIND_TOKEN` (both or neither; never sent to a `--server`). The address is `https://…`, or
`http://` to a loopback IP; redirects are not followed.

```sh
T="--server https://notes.example.com --vault default"
fluffmind note read foam/board/x $T                  # { id, title, frontmatter, content, contentHash }
fluffmind note write foam/board/x --file x.md --expect <contentHash> $T
fluffmind note write foam/board/new --stdin --create $T      # never overwrites
fluffmind note create foam/board/new --template card $T
fluffmind note patch foam/board/x --set status=ready --unset owner --expect <contentHash> $T
fluffmind note query --folder foam/board --where status=ready --keys status,title $T
fluffmind note search "<query>" [--limit N] $T
fluffmind note move foam/board/x foam/archive/x $T           # links rewritten
fluffmind note history foam/board/x [--before <version>] [--limit N] $T
fluffmind note restore foam/board/x <version> --expect <contentHash> $T
```

- Every write carries the hash it read. A changed note: exit 1
  `{ reason: "conflict", contentHash }`; read again and retry.
- `restore` keeps someone else's unversioned text first; your own session's text is not.
- Ids are vault paths without `.md`; `..`, a leading `/`, backslashes and dot segments are
  refused. `--set` values are strings.
- JSON on stdout (`--pretty`), errors `{ error, reason? }` on stderr. Exit `0` ok, `1` business
  error, `2` config or auth (or a permission state, or a server below agent API 3), `3` network,
  retry later, `4` queued in the outbox.

## 4. How the CLI finds Fluffmind

A project whose docs live in FluffMind commits `.fluffmind.toml` at its root (no secret):

```toml
vault = "fluffmind"        # vault id
folder = "foam"            # "" = the vault root
# server = "https://notes.example.com"   # optional hint
```

The CLI reads the first one from the current folder up to the repository root (only inside a
repository; a regular file ≤ 64 KiB, no symlink). A `token` key or an `fm_agent_…` /
`fm_device_…` string in it is refused: revoke that token. Inside a mapped repo `--vault` and
repo paths under the folder work as ids. Order:

1. `--server` + `--vault`: the stored token for both; else `FLUFFMIND_URL` + `FLUFFMIND_TOKEN`
   (only to that URL, and then the mapping's vault is ignored).
2. The mapping's `server`, only if you stored a token for that exact origin, else exit 2: a repo
   can never make a token travel to another server.
3. A server's token stored for the vault (two servers: give `--server`).
4. This computer's FluffMind (the entry Settings → Agents wrote; `<server>~<vault>` too).
5. Else exit 2.

The CLI only reads `credentials.toml` and talks HTTP: it never opens the data dir or starts
FluffMind. **Permission states** (exit 2, never retried or queued; the message says where to fix):
`no-credential` (turn agent access on, or `agent login`), `service-off` (turn the agent service
on or open FluffMind), `agent-off` (turn the vault's access on). With the service on, or a server,
no answer is an outage: a read exits 3, a change is queued.

## 5. When Fluffmind is unreachable

A change (`write`, `create`, `patch`, `move`, `restore`) is never lost if the instance does not
answer (or 502–504): the CLI retries (1, 2, 4 s, at most 15 s), then keeps it in the **outbox** and
exits 4 with `{ reason: "queued", queued, path, fallbacks }`. It checks whether an unanswered
attempt landed, so nothing is sent twice.

The outbox is one 0600 file per change (never in a repo or vault, **no token**), holding the text
or patch, its base hash and last error: `~/Library/Application Support/fluffmind/outbox/`,
`$XDG_STATE_HOME/fluffmind/outbox/` (default `~/.local/state/…`), or
`%LOCALAPPDATA%\fluffmind\outbox\`. At most 500 entries, 256 MiB, 16 MiB each; full keeps
nothing (exit 2, `outbox-full`).

Every later `note` command sends waiting changes first, oldest first. While a change to a note
waits, **a new change to that note is not saved** (exit 4, `pending`, `kept: false`): run it again
later. Note ids are compared case-insensitively (`docs/A` is `docs/a`).

```sh
fluffmind outbox list                 # status, errors, fallbacks, notices
fluffmind outbox retry [<entry>]
fluffmind outbox drop <entry>
fluffmind outbox apply <entry> --git   [--yes]                       # fallback (a)
fluffmind outbox apply <entry> --local [--yes] [--data-dir <dir>]    # fallback (b)
```

Statuses: `queued`, `failed` (refused: retry or drop), `applied-git` / `applied-local`,
`conflict` (merge the copy, then drop), `settled`. Entries are never removed by age.

### Fallbacks: on your command only

An agent never picks a fallback; `--yes` is for you to type. Each adds a **second writer**, so it
is replayed through FluffMind later. Only changes carrying text have them; a queued create from a
template, move or restore waits (a restore conflict on replay is dropped; the version stays in
history).

- **`--git`** (in a checkout of the mapped repo): commits the text on a new local branch
  `fluffmind-outbox/<entry>` without touching your branch, index or tree. **Nothing is pushed;
  do not push it or open a PR from it** (it would touch the mapped folder and race FluffMind).
- **`--local`** (this computer): writes the vault folder directly, only while no FluffMind holds
  it, with the server's guards and only over the base hash. A Git vault changed elsewhere gives
  `diverged`, a sync target a conflict copy.

On replay, the same text is done; an unchanged note takes it; a changed note keeps its text and
yours goes to `<id>.conflict-agent-<YYYYMMDD-HHMMSS>`. Then the `--git` branch is deleted if
unmoved.

## 6. Install the skill (for coding agents)

Copy
[`skills/fluffmind/SKILL.md`](https://github.com/chatondearu/fluffmind/blob/main/skills/fluffmind/SKILL.md)
into your agent's skills folder (e.g. `.cursor/skills/fluffmind/SKILL.md`).

## 7. Project docs through Fluffmind

A repository's docs folder can live in a FluffMind vault: FluffMind is then the only one that
commits it, agents change it with `fluffmind note …`, and no pull request carries those files.

### Set it up (the repository's owner, once)

Example: folder `docs` of `you/project`.

1. **Vault:** Add vault… → Git remote `git@github.com:you/project.git`, deploy key **with write
   access**, default branch, updates `auto`
   ([GitHub vaults](/guide/self-hosting#a-vault-from-a-github-repository)). Set Settings → Vault →
   **Content roots** to `docs`.
2. **Claim writer** (Settings → Vault → Synchronisation) on the instance that pushes.
3. **Agents:** turn on the agent service, **Allow agents**, and install the command (server:
   enable access, create a token, `agent login`).
4. **Check:** `fluffmind note query --folder docs --vault <vault id> --keys title`.
5. **CI:** skip the folder on `push` (`paths-ignore: ['docs/**']`; to keep one file, use
   `paths: ['**', '!docs/**', 'docs/checklist.md']`).
6. **PR check:** copy
   [`scripts/check-mapped-folder.mjs`](https://github.com/chatondearu/fluffmind/blob/main/scripts/check-mapped-folder.mjs),
   [its workflow](https://github.com/chatondearu/fluffmind/blob/main/.github/workflows/mapped-folder.yml)
   and test (or drop the Self-test step). It passes while the default branch has no mapping file.
7. **Protected branch:** let the deploy key bypass the rule (the bypass is per key, not per path:
   whoever holds it can push anything) and require `mapped-folder`. A required check runs the PR's
   own script, so protect `/scripts/check-mapped-folder.*` and `/.github/workflows/` with
   CODEOWNERS and "Require review from Code Owners". Without protection the check is advisory: do
   not merge a PR it fails. A repository shared by a team should keep its docs in their own
   repository.
8. **Switch on:** commit `.fluffmind.toml` alone on the default branch (merge or close open PRs
   touching the folder first):

   ```toml
   vault = "<vault id>"
   folder = "docs"
   ```

### Working in a mapped repository

```sh
fluffmind note query --folder docs/board --where status=ready --keys title
fluffmind note read docs/board/login.md
fluffmind note patch docs/board/login --set status=in-progress --expect <contentHash>
fluffmind note create docs/decisions/ADR-012-cache --template adr
```

Read through the CLI too: the checkout lags until you pull.

### The `mapped-folder` check

On every PR it reads the **base branch's** mapping (a PR cannot move it to let itself through) and
fails if the net diff touches the folder, listing the files (only `.fluffmind.toml` is exempt). A
`folder` the CLI would refuse also fails it. The label `docs-through-pr` passes a PR only when the
**repository owner** added it (not on organisation repositories); it covers the whole PR while on,
so remove it after the import.

## REST reference

The CLI and skill call `/api/agent/*`, a JSON mirror of the MCP tools; Bearer only, no session
cookie.

| Method | Path | Min scope |
| ------ | ---- | --------- |
| GET | `/api/agent/workspace` | read |
| GET | `/api/agent/notes/search?q=&limit=` | read |
| GET | `/api/agent/notes/:id` (answers `contentHash`) | read |
| PUT | `/api/agent/notes/:id` (`{ content, expectedContentHash? }`) | write |
| POST | `/api/agent/notes` (`{ id, content?, frontmatter?, template? }`) | write |
| PATCH | `/api/agent/notes/:id/frontmatter` (`{ set?, unset?, expectedContentHash }`) | write |
| GET | `/api/agent/notes?folder=&where=key=value&keys=a,b&limit=` | read |
| POST | `/api/agent/notes/:id/move` (`{ to }`) | write |
| GET | `/api/agent/notes/:id/backlinks` | read |
| GET | `/api/agent/graph` | read |
| POST | `/api/agent/tasks` (`{ content, noteId? }`) | write |
| GET | `/api/agent/versions?id=<note>&before=&limit=` | read |
| POST | `/api/agent/versions/:version/restore` (`{ id, expectedContentHash }`) | write |

- `PUT` with a hash writes only over that file: else `409 conflict` (+ `contentHash`) or `409
  gone`. **Without the hash `PUT` overwrites.**
- `POST …/notes` never overwrites (`409 exists`); `template` (e.g. `card`) excludes `content` /
  `frontmatter`.
- `PATCH …/frontmatter` keeps the body and comments; a frontmatter it cannot edit in place (or
  unsetting every key) is `400 frontmatter-style`, nothing written: use `PUT`. Keys are literal.
- `GET …/notes` answers `{ notes, truncated }` (≤ 1 000, only the asked `keys`).
- `move` rewrites links (`409 exists`) and answers `{ id, links }`.
- `versions` answers `{ versions, next }` (≤ 100 a page); `restore` answers `{ id, contentHash,
  version }`; a version of another note is `404`.

`GET /health` says `agentApi: 3` (older relayed servers 404 the version routes). These routes also
accept a desktop's device credential (`Bearer fm_device_…`) with `?vault=<id>` while that vault's
agent access is on, at the account's role capped at `write`; never `/api/mcp` or token routes.
