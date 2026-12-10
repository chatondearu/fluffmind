# Dotenvx environment profiles

#architecture #ops

- **Status**: active (2026-11-14; adapted to the Rust server's variables 2026-12-10)
- **Tool**: [`@dotenvx/dotenvx`](https://dotenvx.com)

## Profiles

| File | Mode | Variables | Private key env |
| ---- | ---- | --------- | --------------- |
| `.env` | Local solo | `FLUFFMIND_ADMIN_PASSWORD` (optional lock) | `DOTENV_PRIVATE_KEY` |
| `.env.host` | Local team mode | `FLUFFMIND_ADMIN_EMAIL`, `FLUFFMIND_ADMIN_PASSWORD`, `FLUFFMIND_DATA_DIR` | `DOTENV_PRIVATE_KEY_HOST` |
| `.env.motoko` | Motoko Coolify / production | `FLUFFMIND_ADMIN_EMAIL` | `DOTENV_PRIVATE_KEY_MOTOKO` |

The profiles are encrypted **and not committed**; neither is `.env.keys`. All are
gitignored (only `.env.example` is tracked), so back them up yourself.

`.env.host` needs its own `FLUFFMIND_DATA_DIR` (absolute path): team mode starts from a
blank data dir, and the default `~/.fluffmind` is the solo one.

## Commands

- `pnpm env:dev` / `pnpm env:dev:host` — `fluffmind serve` with that profile
- `pnpm env:motoko <cmd>`
- `pnpm env:encrypt` / `pnpm env:set KEY value -f .env.motoko`

## Motoko

1. Set `FLUFFMIND_ADMIN_EMAIL` (`pnpm env:set … -f .env.motoko`).
2. Copy the values into Coolify’s Environment UI (`docker-compose.coolify.yml` maps them;
   the admin password is Coolify’s generated `SERVICE_PASSWORD_ADMIN`). Nothing on the
   server decrypts these files.

## Gotchas

- `dotenvx encrypt` / `set` can prefer **ambient `process.env`** over the file. Before
  `pnpm env:encrypt`, unset `FLUFFMIND_*`, or use `mise --no-env exec -- pnpm exec dotenvx …`.
- Docker Compose reads `.env` without decrypting it: use
  `pnpm exec dotenvx run -f .env -- docker compose up --build`.

## Related

- [[../index|Foam index]]
- Root `README.md` § Environment (dotenvx)
- `.env.example` (variable catalog)
