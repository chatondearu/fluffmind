# MCP for AI agents

> Looking for the CLI or skill instead? MCP is one of three agent surfaces — see
> [Agent access: MCP, CLI & skill](/guide/agents) for the full comparison and setup
> for all three.

Fluffmind exposes vault tools over [Model Context Protocol](https://modelcontextprotocol.io):

| Tool | Description |
| ---- | ----------- |
| `get_workspace` | Confirm the bound vault + token scope |
| `search_notes` | Search by title or id |
| `read_note` | Read markdown + frontmatter |
| `write_note` | Create/update a note (write scope) |
| `list_backlinks` | Incoming wikilinks |
| `get_graph` | Vault link graph |
| `create_task` | Append `- [ ]` task (write scope; default note: `inbox/tasks`) |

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

See [ADR-010](https://github.com/chatondearu/fluffmind/blob/main/foam/decisions/ADR-010-mcp-workspace-tokens.md)
and [ADR-021](https://github.com/chatondearu/fluffmind/blob/main/foam/decisions/ADR-021-rust-core-single-binary.md).
