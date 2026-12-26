# Commands and settings

## Commands

| Command | Does |
| ------- | ---- |
| `fluffmind` | Serve on `127.0.0.1:8788` and open the app |
| `fluffmind serve` | Serve without opening anything |
| `fluffmind set-pin`, `set-password` | Lock the instance ([Locks](./accounts-and-security)) |
| `fluffmind password-link --user <email>` | One-time password link for a team account |
| `fluffmind token create\|list\|revoke` | Agent tokens ([Agents](./agents)) |
| `fluffmind mcp --vault <folder\|id>` | MCP over stdio ([MCP](./mcp)) |
| `fluffmind agent login\|status\|logout` | Store an agent token for the CLI |
| `fluffmind note …` | Read and write notes from scripts ([Agents](./agents)) |
| `fluffmind outbox list\|retry\|drop\|apply` | Changes the CLI could not send yet |
| `fluffmind migrate-from-v1` | Move a v1 installation in once ([From v1](./self-hosting#from-v1)) |

`fluffmind --help` and `fluffmind <command> --help` list every option.

## Options of `serve`

| Option | Default | Meaning |
| ------ | ------- | ------- |
| `--vault <folder>` | | Serve this one folder as vault `default`, instead of `fluffmind.toml` |
| `--data-dir <folder>` | `~/.fluffmind` | Where `fluffmind.toml` and `fluffmind.db` live (`FLUFFMIND_DATA_DIR`) |
| `--port` | `8788` | Listen port |
| `--host` | `127.0.0.1` | Address. Another one needs a password, team mode or `FLUFFMIND_CORE_TOKEN` |
| `--git off\|commit\|sync` | `off` | Git snapshots of the `--vault` folder |
| `--no-open`, `--browser` | | Without a command: open nothing, or the browser instead of the window |

The environment variables for a server are in [Self-hosting](./self-hosting#variables).

## `fluffmind.toml`

In the data dir. Vaults can be added from the app; this is the same list:

```toml
[[vaults]]
id = "notes"
path = "/home/me/notes"
git = "commit"              # optional: off (default), commit, sync

[[vaults]]
id = "work"
path = "/home/me/work"
content_roots = ["docs"]    # optional: only these folders are shown and written
templates = "docs/meta/templates"   # optional: the templates folder
```

A vault folder may not be `/`, your home folder or one above it, a system folder, the data dir, or
inside (or around) another vault. The templates folder defaults to `templates`, or to
`<first content root>/templates`. A vault can also come from a
[GitHub repository](./self-hosting#a-vault-from-a-github-repository), and set how long
[history](./history#how-long-versions-are-kept) is kept.
