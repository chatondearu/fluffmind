# Monorepo layout

#architecture

```
crates/fluffmind-server/  The `fluffmind` binary: API, index, auth, MCP, embedded SPA (ADR-021)
crates/fluffmind-daemon/  iroh mesh daemon, frozen (ADR-020, owner D4); not in the image or releases
apps/web/                 Nuxt SPA source only (`nuxt generate`); no server code since PLAN-043 R8
apps/docs/                VitePress docs site
packages/design-system/   Reka UI + UnoCSS tokens and components
packages/editor-blocks/   Custom block editor
packages/kanban/          Kanban board parsing
packages/cli/             Agent CLI over /api/agent/*
scripts/parity/           Parity runner: the binary vs answers recorded from the Node server
```

The Cargo workspace (root `Cargo.toml`) sits outside pnpm/Turborepo. The vault engine
(parser, index, links, search) lives in `crates/fluffmind-server` since PLAN-043; the Node
copy in `apps/web/server/vault/` ([[../decisions/ADR-004-vault-engine-colocated|ADR-004]],
superseded) was deleted in R8 with `packages/db` and `packages/integrations`.

Design tokens vs Vue components use separate package entry points —
[[../decisions/ADR-005-design-system-dual-entry|ADR-005]].
