# MCP for AI agents

> Looking for the CLI or skill instead? MCP is one of three agent surfaces — see
> [Agent access: MCP, CLI & skill](/guide/agents) for the full comparison and setup
> for all three.

Fluffmind exposes vault tools over [Model Context Protocol](https://modelcontextprotocol.io):

| Tool | Description |
| ---- | ----------- |
| `get_workspace` | Confirm bound workspace + token scope |
| `search_notes` | Search by title or id |
| `read_note` | Read markdown + frontmatter |
| `write_note` | Create/update via `writeToWorkspace` (write scope) |
| `list_backlinks` | Incoming wikilinks |
| `get_graph` | Vault link graph |
| `create_task` | Append `- [ ]` task (write scope; default note: `inbox/tasks`) |

## Remote HTTP (recommended for staging / production)

1. Sign in as a workspace **owner**.
2. Open **Settings → workspace → Agents**.
3. Enable agent access, create a named token (`read` or `write`).
4. Copy the secret once and configure your client:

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

The Bearer token binds the agent to **that workspace** — the same token also
works for the [REST API and CLI](/guide/agents). Revoke tokens from the same
settings page. Disabling agent access rejects tokens even if they are still valid
hashes. Legacy `fm_mcp_…` tokens issued before this rename still authenticate.

Session cookies still work as a fallback when no Bearer header is sent (browser).

## Local (stdio)

For Claude Code, Cursor, or another stdio MCP client on the same machine:

```sh
VAULT_PATH=/absolute/path/to/your/vault pnpm --filter @fluffmind/web mcp:stdio
```

Example Cursor config (`.cursor/mcp.json`):

```json
{
  "mcpServers": {
    "fluffmind": {
      "command": "pnpm",
      "args": ["--filter", "@fluffmind/web", "mcp:stdio"],
      "env": {
        "VAULT_PATH": "/absolute/path/to/your/vault"
      }
    }
  }
}
```

## With the Rust binary (`fluffmind serve`)

The binary serves the same tools, the same `/api/mcp` URL and the same `/api/agent/*`
routes, with tokens per vault:

1. On the server, create a token (it turns agent access on for the vault and prints the
   secret once; `--vault default` for `fluffmind serve --vault <folder>`):

   ```sh
   fluffmind token create --vault default --scope write --name cursor
   fluffmind token list            # ids, scopes, last use; never the secrets
   fluffmind token revoke <id>
   ```

   In team mode add `--user <email>` of an account that owns the vault: the token acts for it.
2. Use it as above. Only a Bearer agent token is accepted on `/api/mcp` and
   `/api/agent/*`: no session cookie fallback, and v1 `fm_mcp_…` tokens must be re-issued.
   In team mode a token never does more than the account that created it can do now.

Local stdio, no token (write scope), a folder or a vault id of `fluffmind.toml`:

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

See [PRD-036](https://github.com/chatondearu/fluffmind/blob/main/prd/PRD-036-mcp-workspace-tokens.md)
and [ADR-010](https://github.com/chatondearu/fluffmind/blob/main/foam/decisions/ADR-010-mcp-workspace-tokens.md).
