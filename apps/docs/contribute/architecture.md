# Architecture

Fluffmind's founding principle: **plain markdown files are the notes' source of truth.**
Their history and Recently deleted are kept apart, in `history.db`.

One process, `fluffmind` ([ADR-021](https://github.com/chatondearu/fluffmind/blob/main/foam/decisions/ADR-021-rust-core-single-binary.md)),
serves the embedded SPA, the vault API, the index, graph and search, MCP and the agent API,
and auth (none, PIN or password for one person; users, teams and per-vault roles on a
server; forward-auth behind an SSO proxy). Vaults are listed in `fluffmind.toml`; accounts,
sessions and tokens live in SQLite (`fluffmind.db`), never note content. If the databases are
lost, the notes are untouched.

A save writes the file only. Git is an optional per-vault snapshot (`commit` or `sync`) run
with the host's `git`, debounced, and never a nested `git init`.

For the full design rationale, see [design-rationale.md on GitHub](https://github.com/chatondearu/fluffmind/blob/main/foam/product/design-rationale.md).
