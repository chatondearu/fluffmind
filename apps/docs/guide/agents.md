# Agent access: MCP, CLI & skill

Fluffmind exposes three ways for an AI agent (or a script, or CI) to work with a
remote vault. All three sit on the exact same auth (per-vault **agent tokens**,
`fm_agent_…`) and the same server-side vault handlers — pick the surface that
matches your client, not a different capability set.

| Surface | Best for | Auth | Docs |
| ------- | -------- | ---- | ---- |
| **MCP** (`/api/mcp`, stdio) | Native MCP tool-calling clients (Cursor, Claude Code) | Bearer agent token (stdio: none) | [MCP for AI agents](/guide/mcp) |
| **CLI** (`fluffmind note …`) | Shell scripts, CI, agents that shell out | `fluffmind agent login`, or `FLUFFMIND_URL` + `FLUFFMIND_TOKEN` | below |
| **Skill** (`skills/fluffmind/SKILL.md`) | Coding agents that read skills and prefer low-context tool use | same as CLI (it just invokes the CLI) | below |

Prefer the **CLI or skill** for agent workflows — a single process call with a
small JSON response is far cheaper in context than loading full MCP tool schemas.
Reach for **MCP** when the client already has a native tool-calling UI that pays
that schema cost once, for every server (e.g. Cursor's own MCP panel).

## Settings → Agents {#settings-agents}

**Settings → Agents** lists every vault you own (team mode: the vaults you own; admins own
every vault), each with its own **Allow agents on _vault name_** switch. Agent access is **off for
every vault** until its owner turns it on; while it is off, every token of that vault is
refused (403). Under a vault that is on: its MCP endpoint and its tokens (create one, shown
once; revoke one). A vault's own settings page only links here.

**On a desktop** (Fluffmind on your own computer: solo, listening on `127.0.0.1`, not in a
container, not `FLUFFMIND_ALLOW_OPEN`, `FLUFFMIND_NO_OPEN` unset), turning a vault on also
connects the `fluffmind` command line to it: the app issues a `write` token named
`cli@<hostname>` and stores it in your `credentials.toml` (§ 3) for this instance's address, so
`fluffmind note … --vault <id>` (in a mapped repo, no flag at all, § 4) works with nothing to
copy.
Turning it off revokes the vault's `cli@<hostname>` tokens and removes their entry (other
entries, and a token you gave `agent login` yourself, stay). The same from a
terminal, for one vault (it opens the data dir, `--data-dir` as for `serve`; `--server` is the
instance's address, `http://127.0.0.1:8788` by default):

```sh
fluffmind agent login --desktop --vault notes
```

On a server (any other install) the switch only turns access on or off: create a token, copy it
once, and give it to `fluffmind agent login` on the machine that uses it.

**A remote server's vaults** ([Connect to a remote server](/guide/remote-servers)) are listed
after yours, as **Allow agents on _vault_ (_server_)**. Their switch works the same way, and on a
desktop it connects the command line to `<server>~<vault>` (or, from a terminal, `fluffmind agent
login --desktop --vault <server>~<vault>`; `fluffmind token create --vault <server>~<vault>` also
takes one of them). The app relays those tokens' calls to the server with its own sign-in there,
on the agent API only (no MCP endpoint is shown): the server must have agent access on for that
vault, and its agents act as you there, at most `write`. See [Agents on a server's
vault](/guide/remote-servers#agents-on-a-servers-vault).

### Agent service

Without it, agents reach a desktop's vaults only while Fluffmind is open. The **Agent service**
switch at the top of Settings → Agents (a desktop only, off by default) keeps a background
`fluffmind serve` running for them after you close the window, and starts it again when you log
in. Turning it on registers that service the way your system does it, as you, with no admin
rights (your system may show a notice or ask once):

| System | What is registered | Turning it off |
| ------ | ------------------ | -------------- |
| macOS | a LaunchAgent, `~/Library/LaunchAgents/io.github.chatondearu.fluffmind.agent.plist` (restarted if it fails; its log is `agent-service.log` in the data dir, emptied at a start once over 1 MiB) | the plist is removed and unloaded |
| Windows | a scheduled task "Fluffmind Agent" at your logon (restarted if it fails; it runs without a console window) | the task is deleted |
| Linux | a systemd user unit, `~/.config/systemd/user/fluffmind-agent.service` (`Restart=on-failure`; its log: `journalctl --user -u fluffmind-agent`) | the unit is disabled and removed |

**Linux without an open session** (a machine reached over SSH, an agent running while you are
logged out): systemd stops user services when your last session ends. Keep them running with
`loginctl enable-linger $USER` (once; `loginctl disable-linger $USER` undoes it).

It runs this same app (its path at the time you turned it on; for a Homebrew install, its
stable `opt/` path, which survives `brew upgrade`) on the same data dir and address. **After you
update or move the app** (an archive unpacked elsewhere, a new version in another folder), turn
the switch off, then on again, from the app you now use.
The window's own server stops first, then the service starts and the window uses it: only one
Fluffmind writes your vaults at a time. Turning it off hands the vaults back to the window. While
it is on, the command line's entries for this computer in `credentials.toml` say `service =
true`: no answer from it then means it is down, not that agents are turned off.

**Homebrew.** `brew services start fluffmind` already runs an always-on `fluffmind serve`: the
switch shows it as **On, managed by Homebrew** and registers nothing (it looks for Homebrew's
`sh.brew.fluffmind` and older `homebrew.mxcl.fluffmind` registrations, yours and
`sudo brew services`' alike). Any other Fluffmind already answering on the address is refused
the same way: stop it first. Turn it off with `brew
services stop fluffmind`; the app never edits Homebrew's files. If both end up registered, only
the first one serves (the second cannot take the address or the vaults) and the switch says so:
turn one off.

If the app was moved or deleted after you turned the service on, the switch says the service is
broken: turn it off and on again from the app where it is now.

### Install the command

Homebrew, the Linux `.deb` / `.rpm` and the desktop archive (`bin/fluffmind`) already put
`fluffmind` on your `PATH`; with the AppImage, the button below links the command to the file.
The macOS `Fluffmind.app` from a release archive and the Windows zip do not: on a desktop,
Settings → Agents has **Install the fluffmind command**. It needs no admin rights and installs
nothing else:

| System | What the button does |
| ------ | -------------------- |
| macOS, Linux | links `~/.local/bin/fluffmind` to the app you are running (creating `~/.local/bin` if needed) |
| Windows | adds the folder of `fluffmind.exe` to your user `PATH` (`HKCU\Environment`), once; terminals opened afterwards find it |

Open a new terminal, then `fluffmind --version`. The status line under the button says where the
command is. On macOS and Linux, when the app's own `PATH` lacks `~/.local/bin`, it also shows the
line to add to your shell's profile once, if a new terminal does not find `fluffmind`:

```sh
export PATH="$HOME/.local/bin:$PATH"   # bash (~/.bashrc), zsh (~/.zshrc)
fish_add_path ~/.local/bin             # fish (once, from a fish prompt)
```

**macOS:** an app opened from the Finder or the Dock never sees your shell's `PATH`, so the
status always says "Installed at …" with those lines, even when your terminal already finds the
command. A stock macOS zsh does not have `~/.local/bin` on its `PATH`: add the zsh line once.
With Homebrew, if `/opt/homebrew/bin` comes before `~/.local/bin` on your `PATH`, `fluffmind`
runs Homebrew's copy: the same program, possibly another version (`which -a fluffmind` lists
both).

It never replaces a file that is not a link to this app: if `~/.local/bin/fluffmind` is already
something else (your own script, a link to another program, another `fluffmind` that is there,
such as Homebrew's or a build of your own), the button is off and says so; rename or remove that
file first. Only a link left dangling by a Fluffmind you moved or deleted is replaced. **Remove**
takes back the link the button made (Windows: the folder's entry in your user `PATH`), and
nothing else. **After you move the app**, click the button again from where it is now (Windows:
remove the old folder first, or in *Edit environment variables for your account*). Run the app
from a lasting place: the button refuses an app opened from a disk image (`/Volumes`), from the
folder it was unzipped in on macOS (a temporary copy), or a Windows `fluffmind.exe` run from
inside its zip.

## 1. Create an agent token

In Settings → Agents (above), or on the machine that runs `fluffmind` (team mode: add
`--user <owner email>`):

```sh
fluffmind token create --vault default --scope write --name ci   # prints fm_agent_… once
```

Tokens are per vault, `read` or `write`, stored as hashes in `fluffmind.db`; `fluffmind
token list` and `fluffmind token revoke <id>` manage them. v1 `fm_mcp_…` tokens must be
re-issued.

The same token authenticates MCP, the REST `/api/agent/*` routes, and the CLI —
there's only one token model to manage and revoke.

## 2. The CLI is the `fluffmind` binary

There is nothing else to install: the binary that serves Fluffmind is also the CLI
(Homebrew, the release archives and the image all ship it). No Node. On a desktop app not
installed by Homebrew, put it on your `PATH` with one click: [Install the
command](#install-the-command).

## 3. Log in once, then read and write

Give the CLI the token once, for one server and one vault. It reads the token from a prompt
(no echo) or from stdin, never from the command line, checks it against the server, and
stores it in `<config dir>/fluffmind/credentials.toml` (`~/.config` on Linux,
`~/Library/Application Support` on macOS, `%APPDATA%` on Windows; the file is 0600 in a 0700
folder):

```sh
fluffmind agent login --server https://notes.example.com --vault default
fluffmind agent status --server https://notes.example.com --vault default   # vault and scope
fluffmind agent status                                                     # stored origins and vaults
fluffmind agent logout --server https://notes.example.com --vault default  # forgets it here; revoke it on the server separately
```

Every `note` command then takes the same `--server` and `--vault`. A stored token is only ever
sent to the origin it was stored for. In CI, set `FLUFFMIND_URL` and `FLUFFMIND_TOKEN`
instead (both, or neither: the env token is never sent to a `--server`). The address is an
origin: `https://…`, or `http://` to a loopback IP such as `127.0.0.1` (an SSH tunnel); a
redirect is never followed.

```sh
T="--server https://notes.example.com --vault default"
fluffmind note read foam/board/x $T                                  # { id, title, frontmatter, content, contentHash }
fluffmind note write foam/board/x --file x.md --expect <contentHash> $T
fluffmind note write foam/board/new --stdin --create $T              # never over an existing note
fluffmind note create foam/board/new --template card $T              # or --file / --stdin
fluffmind note patch foam/board/x --set status=ready --unset owner --expect <contentHash> $T
fluffmind note query --folder foam/board --where status=ready --keys status,title $T
fluffmind note search "<query>" [--limit N] $T
fluffmind note move foam/board/x foam/archive/x $T                   # links to it are rewritten
fluffmind note history foam/board/x [--before <version>] [--limit N] $T   # { versions, next }
fluffmind note restore foam/board/x <version> --expect <contentHash> $T
```

`note history` lists the note's stored versions, newest first (`id`, `at`, `author`, `via`,
`size`, `hash`, `label`). `note restore` writes one of them back, only over the hash you read, as
the app's Restore does: text someone else wrote and that has no version yet is kept first; your
own, from the writing session still going on, is not.

Every write carries the hash it read: `note write` needs `--expect <contentHash>` (from `note
read`) or `--create`, and `note patch` needs `--expect`. A note that changed since is exit `1`
with `{ error, reason: "conflict", contentHash }` on stderr: read it again, apply the change,
retry. `--set` values are strings. Note ids are vault paths without `.md`; an id with `..`, a
leading `/`, a backslash or a segment starting with a dot is refused before any request.

Output is JSON on stdout (`--pretty` for humans), errors `{ error, reason? }` on stderr. Exit
codes: `0` ok, `1` business error (not found, conflict, refused), `2` config or auth (no
token, a bad id, a wrong flag (`reason: "usage"`), 401/403, a server older than agent API 3:
"upgrade the server", a permission state, § 4), `3` network, worth retrying later (offline, too
slow, a redirect, a 429 rate limit, a 5xx), `4` queued: a change kept in the outbox while
Fluffmind does not answer (§ 5).

## 4. How the CLI finds Fluffmind

In a project whose docs live in Fluffmind, commit a mapping file at the repo root,
`.fluffmind.toml`. It names the vault and never holds a secret:

```toml
vault = "fluffmind"        # vault id on your instance
folder = "foam"            # the folder of the project docs ("" = the vault root)
# server = "https://notes.example.com"   # optional hint, see step 2
```

The CLI reads the first `.fluffmind.toml` from the current folder up to the repository root
(the folder holding `.git`), only inside a repository and never from above your home folder. It
must be a regular file (not a symlink) of at most 64 KiB. A `token` key, or an `fm_agent_…` /
`fm_device_…` string anywhere in it (comments included), is refused (exit 2): revoke that token.
Other keys are ignored with a `{ warning }` line on stderr, as is the mapping's vault when
`FLUFFMIND_URL` + `FLUFFMIND_TOKEN` are set (the token names its own vault). Inside a mapped repo, `--vault` defaults to the mapping's vault,
and a repo path under the folder is accepted as a note id: `fluffmind note read
foam/board/x.md` reads `foam/board/x` (paths from the repo root; a `.md` path outside the folder
is refused).

Each command goes to the first match:

1. `--server <origin>` with `--vault` (or the mapping's vault): the token `agent login` stored
   for exactly both. Else `FLUFFMIND_URL` + `FLUFFMIND_TOKEN`: that token goes to that URL
   only, never to a mapping file's `server`.
2. The mapping file's `server`, when it has one: only if you stored a token for that exact
   origin. Otherwise exit 2 (`reason: "no-credential"`): log in there, or give `--server` with
   your own instance. A repo naming a server never makes a token you stored for another origin
   travel.
3. A server's token you stored for the vault (`agent login`). Two servers with a token for the
   same vault id: exit 2, give `--server`.
4. This computer's Fluffmind: the entry Settings → Agents wrote when you turned the vault on. A
   remote server's vault, `<server>~<vault>`, goes this way too: the app relays it.
5. Else exit 2: "Settings → Agents: turn on agent access for `<vault>`".

The CLI only reads `credentials.toml` and talks HTTP: it never opens the data dir and never
starts Fluffmind. A **permission state** exits 2 at once, is never retried or queued, and says
where to fix it:

| `reason` | Message | When |
| -------- | ------- | ---- |
| `no-credential` | Settings → Agents: turn on agent access for `<vault>` | no token stored for the vault |
| `no-credential` | Settings → Agents on `<server>`: create an agent token for `<vault>` and give it to `fluffmind agent login …` | the mapping file names a `server` you stored no token for (step 2) |
| `service-off` | Settings → Agents: turn on the agent service, or open Fluffmind | this computer's Fluffmind does not answer and its agent service is off |
| `agent-off` | Settings → Agents: turn on agent access for `<vault>` | the instance refuses the token: the vault's agent access is off (403) |

With the agent service on (or a server), no answer is an **outage**: a read exits 3, worth
retrying later; a change waits in the outbox (§ 5).

## 5. When Fluffmind is unreachable

A change (`note write`, `create`, `patch`, `move`, `restore`) is never lost when its instance does not
answer (no answer at all, or a 502–504, such as a relay's `offline` or `signed-out`). The CLI
tries again after 1 s, 2 s and 4 s (each attempt cut at 5 s, all of them at 15 s: a server that
hangs holds an agent seconds, not minutes), then keeps the change in the **outbox** and exits `4`:

```json
{ "error": "…", "reason": "queued", "kept": true, "queued": "<entry>", "path": "…/<entry>.json", "fallbacks": ["git", "local"] }
```

Before sending a change again, the CLI reads the note: an attempt whose answer never came back
may have landed, and is then reported as done (`landed: true`), never sent twice.

Only an outage is kept: a permission state (§ 4) exits 2 at once, and any other refusal (a
conflict, a bad id) exits as usual. The outbox is one JSON file per change (0600, in a 0700
folder, never in a repo or a vault), holding the text or the patch, the hash it was made over
and the last error. It holds **no token**: it names the credential by origin and vault, so a
change goes back where it was meant to go.

| System | Outbox |
| ------ | ------ |
| macOS | `~/Library/Application Support/fluffmind/outbox/` |
| Linux | `$XDG_STATE_HOME/fluffmind/outbox/` (default `~/.local/state/fluffmind/outbox/`) |
| Windows | `%LOCALAPPDATA%\fluffmind\outbox\` |

At most 500 entries and 256 MiB in all, 16 MiB each; a full outbox keeps nothing and exits 2
(`reason: "outbox-full"`).

**Every later `note` command sends the waiting changes first**, oldest first, one process at a
time (a lock in the outbox folder; a command that finds another one sending skips it). An instance
that still does not answer is skipped for the rest of that command, and for a minute by commands
aimed at another instance. A conflict copy, a refusal or a notice found then is printed on stderr
as a `{ warning }` line.

While a change to a note waits, a new change to that note exits 4 with `reason: "pending"` and
`kept: false` at once: **that new change is not saved**; run it again once the waiting one is
sent or dropped. No second change is stacked behind the first. The note id is compared
case-folded and in one Unicode form (`docs/A` and `docs/a` are one note).

```sh
fluffmind outbox list                 # every entry: status, last error, fallbacks, notices
fluffmind outbox retry [<entry>]      # send now (failed entries too)
fluffmind outbox drop <entry>         # forget it
fluffmind outbox apply <entry> --git    [--yes]   # fallback (a), below
fluffmind outbox apply <entry> --local  [--yes] [--data-dir <dir>]   # fallback (b)
```

Statuses: `queued` (waits), `failed` (the instance answered with a refusal: `retry` or `drop`),
`applied-git` / `applied-local` (a fallback holds it; waits to be replayed), `conflict` (replayed
into a conflict copy, below: merge it, then `drop`), `settled` (done; listed only while a notice
remains). `outbox list` flags an entry older than 30 days; the CLI never removes one by itself.

### Fallbacks: on your command only

An agent never picks a fallback: it shows you the exit-4 answer. Each fallback asks before it
does anything (`--yes` is for you to type, never for an agent). Both bring a **second writer**
back for that one change, so each is replayed through Fluffmind later. Only a change that carries
its own text has them (`write`, `create` from text, `patch`): a create from a template, a move or
a restore waits for Fluffmind. A queued restore holds the version id and the hash, no text;
`outbox apply` on it exits 2 (`reason: "needs-server"`). If the note changed by the time it is
sent, the `409` is printed as a `{ warning }` and the entry is dropped: the version is still in
the note's history.

- **`--git`** (offered when the change was made in a checkout of the repo whose `.fluffmind.toml`
  maps the note): commits the text on a new local branch `fluffmind-outbox/<entry>`, from
  `origin/<default branch>` (else your local `main` / `master`), one commit changing only that
  note's path, with the trailer `Fluffmind-Outbox: <entry> base=<hash>`. It uses git plumbing: your
  branch, HEAD, index and working tree are never touched (a dirty tree included), and **nothing is
  pushed**. Do not push it or open a pull request from it: the branch is a holding place, deleted
  once Fluffmind has the change. Risk: if you push it anyway, its PR touches the mapped folder
  (the `mapped-folder` check fails it) and races Fluffmind's own push; `outbox list` then tells you
  to close that PR and delete the remote branch (the CLI never touches a remote).
- **`--local`** (offered for this computer's Fluffmind): writes the vault folder on this computer
  directly, found in the data dir's `fluffmind.toml` (`--data-dir`, `FLUFFMIND_DATA_DIR`, else
  `~/.fluffmind`). It is refused while a Fluffmind holds that folder (the agent service or the
  window is running: `retry` instead), goes through the same guards as the server (inside the
  vault and its content roots, no symlink, no `..`), and writes only over the hash the change was
  made over. Risk: the file changes with no Fluffmind running; its next start indexes it and a Git
  snapshot commits it. A Git vault changed elsewhere meanwhile gives the usual `diverged`, a sync
  target a conflict copy.

**Reconciliation.** Once the instance answers, an applied change is replayed with its base hash:
the text already there is done; the note unchanged since takes it; a note changed since keeps its
text and the agent's goes next to it as `<id>.conflict-agent-<YYYYMMDD-HHMMSS>` (status
`conflict`: merge them, then `outbox drop`). Then the `--git` branch is deleted, if it still points
at the fallback commit; a branch you moved is kept and `outbox list` says so.

## 6. Install the skill (for coding agents)

Copy `skills/fluffmind/SKILL.md` from the
[Fluffmind repo](https://github.com/chatondearu/fluffmind/blob/main/skills/fluffmind/SKILL.md)
into your agent's skills directory (e.g. `.cursor/skills/fluffmind/SKILL.md` or
`~/.cursor/skills/fluffmind/SKILL.md`). It documents the same setup and commands
above, plus hard rules the agent must follow: never invent endpoints, never commit
tokens, and when to fall back to MCP instead.

## 7. Project docs through Fluffmind

A repository's docs folder (cards, decisions, specs) can live in a Fluffmind vault while staying
in the repository: Fluffmind is then the only one that commits it, agents in any worktree change
it with `fluffmind note …`, and people edit it in the app. No pull request carries those files,
so they never conflict between branches.

### Set it up (the repository's owner, once)

The example maps the folder `docs` of `you/project` (any folder works; `""` is the whole
repository, rarely what you want).

1. **A vault of the repository.** Vault menu → **Add vault…** → **Git remote** with
   `git@github.com:you/project.git`, a deploy key **with write access**, the default branch,
   updates `auto` ([A vault from a GitHub repository](/guide/self-hosting#a-vault-from-a-github-repository)).
   Then, in Settings → Vault → **Content roots**, keep the docs folder only (`docs`;
   `content_roots = ["docs"]` in `fluffmind.toml`), so the app shows and indexes the docs, not
   the code.
2. **Claim writer** on the instance that should push (Settings → Vault → Synchronisation): it
   commits `.fluffmind/writer.toml`, and any other instance that fetches the branch stops pushing.
3. **Agents.** On a desktop: Settings → Agents → **Agent service** on (agents keep working once
   the window is closed), then **Allow agents on _vault_** for this vault, and **Install the
   fluffmind command** if `fluffmind` is not on your `PATH` yet. On a server: turn the vault's
   agent access on, create a token and give it to `fluffmind agent login` on each machine.
4. **Check it from the repository**, before mapping anything:
   `fluffmind note query --folder docs --vault <vault id> --keys title` lists the notes.
5. **CI.** Skip the folder on the `push` trigger of your workflows, so Fluffmind's commits run
   nothing (pull requests still run everything):

   ```yaml
   on:
     push:
       branches: [main]
       paths-ignore: ['docs/**']
   ```

   If a test reads a file under the folder, keep that file in with `paths` instead (it takes
   negations, `paths-ignore` does not): `paths: ['**', '!docs/**', 'docs/checklist.md']`.

6. **The PR check.** Copy
   [`scripts/check-mapped-folder.mjs`](https://github.com/chatondearu/fluffmind/blob/main/scripts/check-mapped-folder.mjs)
   and its workflow
   [`.github/workflows/mapped-folder.yml`](https://github.com/chatondearu/fluffmind/blob/main/.github/workflows/mapped-folder.yml)
   into the repository (Node 22, no dependency), with its test `scripts/check-mapped-folder.test.mjs`
   or without the workflow's Self-test step. It passes while the default branch has no mapping
   file, so it can land first.
7. **A protected default branch.** Fluffmind pushes straight to the default branch with the
   vault's deploy key. If that branch is protected, let the deploy key bypass the rule (a GitHub
   ruleset bypass is per actor, not per path: whoever holds the key, that is the instance's data
   dir, can then push any file), and make `mapped-folder` a required check. A required check
   still runs the pull request's own copy of the script and workflow, so a pull request can
   weaken it: protect them with a `CODEOWNERS` line (`/scripts/check-mapped-folder.* @you` and
   `/.github/workflows/ @you`) and "Require review from Code Owners". Without protection the
   check is advisory: do not merge a pull request it fails. A repository shared by a team keeps
   its docs in a repository of their own instead.
8. **Switch on.** Commit the mapping file at the repository root, alone, on the default branch:

   ```toml
   vault = "<vault id>"
   folder = "docs"
   ```

   From that commit on, the folder moves through Fluffmind. Merge or close the open pull requests
   that change it first: afterwards the check fails them.

### Working in a mapped repository

Inside the repository the CLI needs no flag: the vault comes from the mapping file, the
credential from step 3, and a repo path is a note id.

```sh
fluffmind note query --folder docs/board --where status=ready --keys title
fluffmind note read docs/board/login.md                     # { …, contentHash }
fluffmind note patch docs/board/login --set status=in-progress --expect <contentHash>
fluffmind note create docs/decisions/ADR-012-cache --template adr
```

Read through the CLI too: the checkout is behind Fluffmind until you pull. When Fluffmind does not
answer, a change waits in the outbox (§ 5); a fallback is yours to pick.

### The `mapped-folder` check

On every pull request (opened, updated, reopened, labelled, unlabelled), the check:

- reads the mapping of the **base branch** (its tip when the check runs), never the pull
  request's own: a pull request cannot move or delete `folder` to let itself through. No mapping
  file on the base: pass. A `folder` the CLI refuses (a leading `/`, `..`, a segment starting with
  a dot) fails the check rather than matching nothing;
- fails when the pull request's net diff (from the merge base, so a change then its revert is no
  change; a rename counts its old path) touches the folder, in any case, and lists the files. Only
  `.fluffmind.toml` itself is exempt: a pull request that changes it is judged on its other files;
- lets one pull request through with the label `docs-through-pr` (a bulk import, say) only when
  the repository owner added it last, read from the pull request's events with the workflow's
  read-only token. A label added by anyone else is ignored and the check says so. On a repository
  owned by an organisation no account is the owner, so the label never applies. The label covers
  the whole pull request for as long as it stays on: files under the folder added by later
  commits pass too. Remove it once the import is in, or re-add it after reviewing new commits.

## REST reference

The CLI and skill call `/api/agent/*` under the hood — a JSON mirror of the MCP
tools, Bearer-only (no session-cookie fallback):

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

Writes that change an existing note take the `contentHash` you read:

- `PUT` with `expectedContentHash` writes only over that file. If the note changed since, the
  answer is `409 { reason: "conflict", contentHash }` (read it again, apply your change, retry);
  if it was moved or deleted, `409 { reason: "gone" }`. Without the hash `PUT` overwrites, as
  before.
- `POST /api/agent/notes` never overwrites (`409 { reason: "exists" }`). `content` is the whole
  file, or the body when `frontmatter` is given. `template` names a file under the vault's
  templates folder (`card` or `card.md`), filled like the app's "New note from template"
  (`{{title}}` is the last part of the id; dates in the server's time zone) and excludes
  `content` and `frontmatter`.
- `PATCH …/frontmatter` sets and removes properties in place: the body, the other properties and
  their comments keep their bytes. A frontmatter it cannot edit that way (JSON, one-line `{…}`,
  indented keys, none at all) is `400 { reason: "frontmatter-style" }` and nothing is written;
  use `PUT` with the whole file instead. Keys are literal top-level keys: `a.b` is a key named
  `a.b`, not a path into `a`. Unsetting every key would leave no frontmatter block to keep, so it
  is `400 frontmatter-style` too.
- `GET /api/agent/notes` answers `{ notes: [{ id, title, contentHash, frontmatter }], truncated }`:
  notes under `folder` whose property equals `value` (or is a list holding it), at most `limit`
  (default and maximum 1 000), `frontmatter` holding only the `keys` asked for.
- `…/move` is the app's move: links to the note are rewritten, a taken id is `409 { reason:
  "exists" }`; it answers `{ id, links }`.

- `GET /api/agent/versions` answers `{ versions: [{ id, at, author, via, size, hash, label }],
  next }`, newest first, at most 100 a page (`next` is the following `before`).
- `POST …/versions/:version/restore` answers `{ id, contentHash, version }` (the version the
  restore is stored as). The version must be one of note `id` (else `404`); `409 conflict` and
  `409 gone` as for `PUT`. The MCP tools are `list_versions` and `restore_version`.

`GET /health` says `agentApi: 3` on a server with these routes. A desktop relaying to a remote
server older than that answers `404` for the two version routes.

These routes also take a desktop's device credential (`Authorization: Bearer fm_device_…`, the
one a [remote server](/guide/remote-servers) sign-in gives) with `?vault=<id>`, while that vault's
agent access is on, at the device account's role (at most `write`); never `/api/mcp` or the token
routes. That is how a desktop relays its agents' calls; `/health` says `api: 2` on such a server.

See [PRD-052](https://github.com/chatondearu/fluffmind/blob/main/foam/prd/PRD-052-agents-through-fluffmind.md)
and [ADR-034](https://github.com/chatondearu/fluffmind/blob/main/foam/decisions/ADR-034-agents-through-fluffmind-single-git-writer.md).
