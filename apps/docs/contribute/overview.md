# Contribute

Fluffmind is one Rust binary with a Nuxt SPA embedded in it. The UI is a pnpm + Turborepo
monorepo; the server is a Cargo workspace at the repository root.

| Path | Role |
| ---- | ---- |
| `crates/fluffmind-server` | The `fluffmind` binary: API, index, auth, MCP, SPA serving |
| `crates/fluffmind-daemon` | iroh mesh sync daemon (frozen, not shipped) |
| `apps/web` | Nuxt SPA source (`nuxt generate`), no server code |
| `apps/docs` | This VitePress site |
| `packages/design-system` | Reka UI + UnoCSS tokens and components |
| `packages/editor-blocks` | Custom block editor |
| `packages/kanban` | Kanban board parsing |
| `packages/cli` | `fluffmind` agent CLI (REST `/api/agent/*`) |

Product memory for humans/agents lives under `foam/`, `prd/`, and `plans/` — not on this site.

Start with [Dev setup](./dev-setup), then [Architecture](./architecture).
