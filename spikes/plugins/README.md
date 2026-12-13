# Plugin technology spike — throwaway

Not product code. Backs `foam/research/plugin-tech-comparison.md`. Its own Cargo
workspace (never a member of the root one); nothing in `crates/` depends on it.
Delete it once the plugin decision is taken.

The same "sync backend" plugin (`list(prefix)`, `put(path, bytes)`, one secret,
HTTP only to the granted `host:port`) is built for each candidate, and every host
runs the same scenario (`common/src/lib.rs::run`): load, correctness, latencies,
escape probes (`fs`, `env`, `net-host`, `net-port`, `socket`, `loop`), memory.

| Folder | Candidate |
| ------ | --------- |
| `host-baseline` | the backend compiled in (size and latency reference) |
| `host-wasmtime` + `plugin-wasm` + `wit/sync.wit` | WASM component, wasmtime, WIT |
| `host-extism` + `plugin-extism` | Extism |
| `host-stdio` + `plugin-stdio` (Rust) + `plugin-js` (Node) | executable, JSON-RPC on stdio |
| `host-rhai` + `plugin-rhai` | embedded Rhai script |

Run (needs rustup targets `wasm32-wasip2`, `wasm32-unknown-unknown`, optionally
`x86_64-unknown-linux-musl`; a missing target skips its part):

```sh
mise exec -- bash spikes/plugins/run.sh
```
