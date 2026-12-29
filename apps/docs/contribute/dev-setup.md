# Dev setup

```sh
pnpm install
cargo run -p fluffmind-server -- serve --vault /absolute/path/to/a/markdown/vault   # API on :8788
pnpm run web:dev                                                                     # UI on :3000
```

`nuxi dev` proxies `/api` to `FLUFFMIND_CORE_URL` (default `http://127.0.0.1:8788`). Point
`--vault` at any Foam/Obsidian-style markdown folder. To try the embedded UI instead, run
`pnpm build`, then the same `serve` serves it on :8788.

Checks: `pnpm lint`, `pnpm typecheck`, `pnpm test`, `pnpm build` (the SPA),
`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, and
`pnpm run parity` (the binary against the answers recorded from the former Node server).
See the root `AGENTS.md` for the rest.

## Environment files (dotenvx)

Optional, for maintainers: env values in local files encrypted with
[dotenvx](https://dotenvx.com). Every `.env*` file but `.env.example` is gitignored, `.env.keys`
(the private keys) included.

| File | Use | Variables |
| ---- | --- | --------- |
| `.env` | Local solo | `FLUFFMIND_ADMIN_PASSWORD` (optional lock) |
| `.env.host` | Local team mode | `FLUFFMIND_ADMIN_EMAIL`, `FLUFFMIND_ADMIN_PASSWORD`, `FLUFFMIND_DATA_DIR` (its own, absolute) |
| `.env.motoko` | Motoko / Coolify | `FLUFFMIND_ADMIN_EMAIL` |
| `.env.local` | Plaintext overrides loaded by Mise, no secrets | e.g. `FLUFFMIND_CORE_URL` |
| `.env.example` | Catalog of the variables (committed) | |

```sh
pnpm env:dev                    # serve with .env (add --vault ~/notes); UI: pnpm web:dev
pnpm env:dev:host               # serve with .env.host
pnpm env:motoko printenv FLUFFMIND_ADMIN_EMAIL
pnpm env:set FLUFFMIND_ADMIN_EMAIL you@example.com -f .env.motoko
pnpm env:encrypt                # re-encrypt after editing plaintext values
```

`dotenvx encrypt` / `set` can prefer a variable already in your shell: unset any `FLUFFMIND_*`
first. Docker Compose reads `.env` itself and would take an encrypted value literally (the
ciphertext would become the password): run
`pnpm exec dotenvx run -f .env -- docker compose up --build`. Coolify does not read these files:
copy the values into its environment UI.
