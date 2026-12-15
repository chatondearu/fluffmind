# Agent access: MCP, CLI & skill

Fluffmind exposes three ways for an AI agent (or a script, or CI) to work with a
remote vault. All three sit on the exact same auth (per-vault **agent tokens**,
`fm_agent_…`) and the same server-side vault handlers — pick the surface that
matches your client, not a different capability set.

| Surface | Best for | Auth | Docs |
| ------- | -------- | ---- | ---- |
| **MCP** (`/api/mcp`, stdio) | Native MCP tool-calling clients (Cursor, Claude Code) | Bearer agent token (stdio: none) | [MCP for AI agents](/guide/mcp) |
| **CLI** (`fluffmind`) | Shell scripts, CI, agents that shell out | `FLUFFMIND_URL` + `FLUFFMIND_TOKEN` | below |
| **Skill** (`skills/fluffmind/SKILL.md`) | Coding agents that read skills and prefer low-context tool use | same as CLI (it just invokes the CLI) | below |

Prefer the **CLI or skill** for agent workflows — a single process call with a
small JSON response is far cheaper in context than loading full MCP tool schemas.
Reach for **MCP** when the client already has a native tool-calling UI that pays
that schema cost once, for every server (e.g. Cursor's own MCP panel).

## 1. Create an agent token

On the machine that runs `fluffmind` (team mode: add `--user <owner email>`):

```sh
fluffmind token create --vault default --scope write --name ci   # prints fm_agent_… once
```

Tokens are per vault, `read` or `write`, stored as hashes in `fluffmind.db`; `fluffmind
token list` and `fluffmind token revoke <id>` manage them. v1 `fm_mcp_…` tokens must be
re-issued.

The same token authenticates MCP, the REST `/api/agent/*` routes, and the CLI —
there's only one token model to manage and revoke.

## 2. Install the CLI

```sh
curl -fsSL https://raw.githubusercontent.com/chatondearu/fluffmind/main/scripts/install-cli.sh | bash
```

`@fluffmind/cli` is not published on npm yet (still a private workspace
package), so this writes a `~/.local/bin/fluffmind` wrapper against a local
monorepo checkout instead — set `FLUFFMIND_ROOT` if the script can't detect it
(e.g. when piped through `curl | bash`, which can't see its own path on disk).
See `scripts/install-cli.sh` for override env vars (`FLUFFMIND_INSTALL_MODE`,
`FLUFFMIND_BIN_DIR`). A Nix flake package is also available:
`nix run github:chatondearu/fluffmind#fluffmind-cli`.

The wrapper shares its name with the server binary: if `~/.local/bin` comes before the
Homebrew prefix in `PATH`, it hides a `brew install fluffmind` server (`which -a fluffmind`
lists both); set `FLUFFMIND_BIN_DIR` to a folder later in `PATH`, or reorder `PATH`.

The CLI requires **Node 22.6+** (for `--experimental-strip-types`, since the
package ships TypeScript source directly). Its shebang uses `env -S`, which
Alpine's default busybox `env` doesn't support — on Alpine, either install GNU
coreutils' `env`, or run it via `pnpm --filter @fluffmind/cli start` instead of
the `fluffmind` binary directly.

## 3. Configure and use it

```sh
export FLUFFMIND_URL=https://your-fluffmind.example.com
export FLUFFMIND_TOKEN=fm_agent_...
fluffmind whoami
```

Config precedence: `--url`/`--token` flags > `FLUFFMIND_URL`/`FLUFFMIND_TOKEN` env
vars > `~/.config/fluffmind/config.json`.

```sh
fluffmind search "<query>" [--limit N]
fluffmind read <note-id>
fluffmind write <note-id> [--file path | --stdin]
fluffmind backlinks <note-id>
fluffmind graph
fluffmind task "<text>" [--note inbox/tasks]
fluffmind config
```

Output is JSON by default (`--pretty` for humans). Exit codes: `0` ok, `1`
business error, `2` auth/config, `3` network/server error.

## 4. Install the skill (for coding agents)

Copy `skills/fluffmind/SKILL.md` from the
[Fluffmind repo](https://github.com/chatondearu/fluffmind/blob/main/skills/fluffmind/SKILL.md)
into your agent's skills directory (e.g. `.cursor/skills/fluffmind/SKILL.md` or
`~/.cursor/skills/fluffmind/SKILL.md`). It documents the same setup and commands
above, plus hard rules the agent must follow: never invent endpoints, never commit
tokens, and when to fall back to MCP instead.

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

`GET /health` says `agentApi: 2` on a server with these routes.

See [PRD-037](https://github.com/chatondearu/fluffmind/blob/main/prd/PRD-037-agent-access-cli-skill.md)
and [ADR-011](https://github.com/chatondearu/fluffmind/blob/main/foam/decisions/ADR-011-agent-tokens-and-cli.md).
