# MCP for AI agents

> Looking for the CLI or skill instead? MCP is one of three agent surfaces — see
> [Agent access: MCP, CLI & skill](/guide/agents) for the full comparison and setup
> for all three.

Fluffmind exposes vault tools over [Model Context Protocol](https://modelcontextprotocol.io):

| Tool | Description |
| ---- | ----------- |
| `get_workspace` | Confirm the bound vault + token scope |
| `search_notes` | Search by title or id |
| `read_note` | Read markdown + frontmatter, with the file's `contentHash` |
| `write_note` | Create/update a note (write scope); with `expected_content_hash`, only over the file you read |
| `create_note` | Create a note, never over an existing one: from `content` / `frontmatter`, or a vault `template` (write scope) |
| `patch_frontmatter` | Set / unset properties in place, `expected_content_hash` required (write scope) |
| `query_notes` | Notes under a `folder` matching `where: "key=value"`, with their `contentHash` |
| `move_note` | Move or rename a note, links rewritten (write scope) |
| `list_versions` | A note's stored versions, newest first |
| `restore_version` | Write one version back, `expected_content_hash` required (write scope) |
| `list_backlinks` | Incoming wikilinks |
| `get_graph` | Vault link graph |
| `create_task` | Append `- [ ]` task (write scope; default note: `inbox/tasks`) |

The rules of each tool (conflicts, refusals) are the REST routes' of the same name: see
[REST reference](/guide/agents#rest-reference).

## Remote HTTP

1. On the server, create a token (it turns agent access on for the vault and prints the
   secret once; `--vault default` for `fluffmind serve --vault <folder>`):

   ```sh
   fluffmind token create --vault default --scope write --name cursor
   fluffmind token list            # ids, scopes, last use; never the secrets
   fluffmind token revoke <id>
   ```

   In team mode add `--user <email>` of an account that owns the vault: the token acts for
   it. Vault owners can also manage tokens over HTTP (`/api/vaults/{vault}/agent/tokens`).
2. Configure your client:

   ```json
   {
     "mcpServers": {
       "fluffmind": {
         "url": "https://your-fluffmind.example.com/api/mcp",
         "headers": {
           "Authorization": "Bearer fm_agent_…"
         }
       }
     }
   }
   ```

Only a Bearer agent token is accepted on `/api/mcp` and `/api/agent/*` (no session cookie);
v1 `fm_mcp_…` tokens must be re-issued. A token binds the agent to one vault, and in team
mode never does more than the account that created it can do now.

## Local (stdio)

No token (write scope); `--vault` takes a folder or a vault id of `fluffmind.toml`:

```json
{
  "mcpServers": {
    "fluffmind": {
      "command": "fluffmind",
      "args": ["mcp", "--vault", "/absolute/path/to/your/vault"]
    }
  }
}
```

**One process per vault folder.** `fluffmind mcp` writes the vault itself, so it refuses a
folder that a running FluffMind (`serve`, the app, or another `fluffmind mcp`) already has open,
however that one named it (by id, by path, through a symlink, from another data dir):

```text
Fluffmind is running on this vault (/Users/me/notes): use `http://127.0.0.1:8788/api/mcp`
```

Point your client at that address with an agent token instead (above). The lock lives in your
state folder under `fluffmind/locks/`: `~/Library/Application Support` on macOS,
`%LOCALAPPDATA%` on Windows, `$XDG_STATE_HOME` or `~/.local/state` on Linux (only Linux reads
`XDG_STATE_HOME`, which an app started from the desktop does not get). Another OS user, or a
container on a shared volume, uses another state folder and is not stopped by it; on Linux, a
case-insensitive folder (ext4 casefold) named in another case is not either.

See [ADR-010](https://github.com/chatondearu/fluffmind/blob/main/foam/decisions/ADR-010-mcp-workspace-tokens.md)
and [ADR-021](https://github.com/chatondearu/fluffmind/blob/main/foam/decisions/ADR-021-rust-core-single-binary.md).
