# Fluffmind

**The fluffy, open-source second brain.** A self-hostable alternative to Obsidian: your notes
stay plain Markdown files with wikilinks on disk. One program, `fluffmind`, gives you a web UI,
search, a link graph, access for AI agents, and accounts when you want them.

[Website](https://chatondearu.github.io/fluffmind/) · [Docs](https://chatondearu.github.io/fluffmind/docs/) · [Releases](https://github.com/chatondearu/fluffmind/releases) · [Milestones](https://github.com/chatondearu/fluffmind/milestones)

![A note in FluffMind, with the folder tree and tags](./apps/docs/public/media/note.png)

- **Your files, forever.** Foam and Obsidian vaults open as they are. Version history and
  Recently deleted are kept apart, in the data folder.
- **A block editor** with slash menu, links, tags, images, PDFs, templates and Kanban boards.
- **One binary** for a laptop (no account) or a server (teams, per-vault access). No Node,
  database or Git needed.
- **Sync when you want it:** Git, GitHub, WebDAV or S3. Keep a backup of your notes all the same.
- **AI-ready:** MCP, a command line and a skill. Over the network, agents need a token and are off
  until you allow them for a vault; local stdio MCP (`fluffmind mcp`) needs no token and can write.

## Quick start

### Homebrew (macOS, Linux x86-64)

```sh
brew tap chatondearu/fluffmind https://github.com/chatondearu/fluffmind
brew install fluffmind
fluffmind              # http://127.0.0.1:8788
```

### Without Homebrew

[Install](https://chatondearu.github.io/fluffmind/docs/guide/install) has the steps for each of
these; the desktop downloads come with copy-paste commands that check their checksums:

- macOS and Windows: the release archives.
- Linux: `.deb`, `.rpm`, AppImage, desktop or static archive, NixOS.
- Docker: one `docker run`.
- Android 11 or later: a public test APK from the GitHub release (not on Google Play yet).

There is no stable release yet: pick a tag, such as `v2.0.0-rc.4`, on
[Releases](https://github.com/chatondearu/fluffmind/releases). The desktop builds are not signed
yet: on macOS, run `xattr -dr com.apple.quarantine fluffmind Fluffmind.app` once; on Windows choose More
info → Run anyway.

The first run creates a vault in `~/Documents/FluffMind/notes`; `--vault ~/notes` opens a folder
you already have. With no lock, FluffMind only answers your own computer. First steps and start
at login:
[Getting started](https://chatondearu.github.io/fluffmind/docs/guide/getting-started).

### VPS

One container, with [`docker-compose.coolify-image.yml`](./docker-compose.coolify-image.yml)
(Coolify, published image) or plain Docker Compose:

```sh
cp .env.example .env        # set FLUFFMIND_ADMIN_PASSWORD (+ FLUFFMIND_ADMIN_EMAIL for teams)
docker compose up --build   # http://127.0.0.1:8788
```

The [self-hosting guide](https://chatondearu.github.io/fluffmind/docs/guide/self-hosting) covers
volumes, backups, HTTPS proxies, GitHub vaults and
[moving from v1](https://chatondearu.github.io/fluffmind/docs/guide/self-hosting#from-v1).

## Development

```sh
pnpm install
cargo run -p fluffmind-server -- serve --vault /path/to/notes   # API on :8788
pnpm run web:dev                                                 # UI on :3000
```

Stack: Rust (axum, SQLite), a Nuxt SPA embedded in the binary, pnpm and Turborepo. See
[Dev setup](./apps/docs/contribute/dev-setup.md), [AGENTS.md](./AGENTS.md),
[DESIGN.md](./DESIGN.md), the [design rationale](./foam/product/design-rationale.md), the
[board](./foam/board/), [RELEASING.md](./RELEASING.md) and [CHANGELOG.md](./CHANGELOG.md).

## License

[MIT](./LICENSE).
