# syntax=docker/dockerfile:1
#
# One image (PLAN-043 R8): the `fluffmind` binary with the Nuxt SPA embedded. Three stages:
# the SPA build (Node, build time only), the Rust build (static musl binary), and a small
# Alpine runtime. `runner` must stay the last stage: Coolify builds the last one.
# Base images are pinned by digest (multi-arch index); bump tag and digest together.

# ---- SPA: `nuxi generate` of apps/web, pruned to its dependency subset -----------------
FROM node:22-alpine@sha256:4e5e4d771c83a7427bf92fa7706b43a3bb0e0374ff2583319a4af2e46e05e694 AS spa
RUN corepack enable && apk add --no-cache libc6-compat
WORKDIR /app
RUN npm install -g turbo@2
COPY . .
RUN turbo prune @fluffmind/web --docker --out-dir /pruned
WORKDIR /pruned
RUN cp -r json/. . && pnpm install --frozen-lockfile && cp -r full/. .
# turbo prune only keeps files referenced by a package's package.json: shared root config
# referenced by relative path (packages/*/tsconfig.json extends it) is copied explicitly.
COPY tsconfig.base.json ./tsconfig.base.json
ENV NUXT_TELEMETRY_DISABLED=1
RUN pnpm --filter @fluffmind/web run generate

# ---- Rust: the binary, with the SPA embedded (rust-embed reads apps/web/.output/public) --
FROM rust:1.99.1-alpine@sha256:44819b27be4c97b0e4d7203bd2e02c4820f97700211b6a37fb4c246a2de59383 AS build
# build-base: the bundled SQLite is C.
RUN apk add --no-cache build-base
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
# The lock page embeds these tokens (auth.rs `include_str!`).
COPY prototypes/ui-redesign/tokens.css ./prototypes/ui-redesign/tokens.css
COPY --from=spa /pruned/apps/web/.output/public ./apps/web/.output/public
RUN cargo build --release --locked -p fluffmind-server

# ---- Runtime --------------------------------------------------------------------------
FROM alpine:3.22@sha256:49340b346798875b5592e5d420241f2f9cfba5f47e62ebb1446a1b34734e898f AS runner
# Links the GHCR package to the repository (its access, not its visibility: RELEASING.md).
LABEL org.opencontainers.image.source="https://github.com/chatondearu/fluffmind"
# git: optional, only for vaults with a snapshot mode (PRD-043 decision 7). ca-certificates:
# HTTPS Git remotes. openssh-client: GitHub vaults over SSH with their deploy key (ADR-024).
RUN apk add --no-cache git ca-certificates openssh-client \
  && addgroup -S -g 1001 fluffmind && adduser -S -u 1001 -G fluffmind fluffmind \
  && mkdir -p /data /vaults && chown fluffmind:fluffmind /data /vaults && chmod 700 /data
COPY --from=build /src/target/release/fluffmind /usr/local/bin/fluffmind
USER fluffmind
# Two volumes: the data dir (fluffmind.toml, fluffmind.db) and the notes. A vault may not sit
# inside the data dir (config::check_roots), so vaults go under /vaults. A first start with
# no vault creates vault `notes` at /vaults/notes (FLUFFMIND_DEFAULT_VAULT: another folder,
# or empty for none); if that folder cannot be created it warns and starts without a vault.
ENV FLUFFMIND_DATA_DIR=/data
# Desktop light mode opens a browser when run with no command: never in the image.
ENV FLUFFMIND_NO_OPEN=1
VOLUME ["/data", "/vaults"]
EXPOSE 8788
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
  CMD wget -q --spider http://127.0.0.1:8788/health || exit 1
# A non-loopback bind needs a lock: FLUFFMIND_ADMIN_PASSWORD (with FLUFFMIND_ADMIN_EMAIL for
# team mode), [forward_auth], or FLUFFMIND_ALLOW_OPEN=1. Without one the server exits.
ENTRYPOINT ["fluffmind"]
CMD ["serve", "--host", "0.0.0.0", "--port", "8788"]
