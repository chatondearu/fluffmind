# Dev setup

```sh
pnpm install
cargo run -p fluffmind-server -- serve --vault /absolute/path/to/a/markdown/vault   # API on :8788
pnpm run web:dev                                                                     # UI on :3000
```

`nuxi dev` proxies `/api` to `FLUFFMIND_CORE_URL` (default `http://127.0.0.1:8788`). Point
`--vault` at any Foam/Obsidian-style markdown folder.

Checks: `pnpm lint`, `pnpm typecheck`, `pnpm test`, `pnpm build` (the SPA),
`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, and
`pnpm run parity` (the binary against the answers recorded from the former Node server).
See the root `AGENTS.md` for the rest.
