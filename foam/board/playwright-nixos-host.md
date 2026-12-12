---
title: "docs(dev): run Playwright (e2e parity, cda-design-loop) on the NixOS dev host"
status: in-review
priority: P2
updated: 2026-12-12
---

Size S (docs and one host run, about 1 h). No product code, no `flake.nix` change.

## Goal

A worker on the NixOS dev host knows what Playwright needs there and runs `pnpm run test:parity`
and `cda-design-loop` screenshots locally.

## Context (2026-12-12)

The host now carries the ai-dev-kit's `browser-qa.nix`: nix-ld with glib / gobject / nss / gtk, and
`/etc/set-environment` exports `PLAYWRIGHT_SKIP_VALIDATE_HOST_REQUIREMENTS=1` and
`PLAYWRIGHT_HOST_PLATFORM_OVERRIDE=ubuntu24.04-x64`. `@playwright/test` is 1.56.1 (root
`package.json`); `~/.cache/ms-playwright` holds `chromium-1194` and `chromium_headless_shell-1194`.
The earlier failure (#244, `libglib-2.0.so.0` not found, noted on [[media-3-drop-and-chips]]) came
only from sessions started before those variables existed: a new login shell has them.

## Decisions (owner, 2026-12-12)

1. Acceptance is the functional specs green on the host. Screenshot tests (`toHaveScreenshot`,
   baselines rendered on CI's Ubuntu) may differ there (fonts): documented as expected, CI stays the
   reference; nobody re-renders baselines from the host.
2. Docs only: `AGENTS.md` § Toolchain and `e2e/parity/README.md` § Run it. No flake devShell
   fallback (`playwright-driver.browsers`) — the host module provides the libraries.

## Scope

- `AGENTS.md` § Toolchain: on NixOS, Playwright needs the host's `browser-qa.nix` (nix-ld libs +
  the two variables above, from a login shell started after the module); check with `printenv
  PLAYWRIGHT_HOST_PLATFORM_OVERRIDE`; `pnpm run test:parity:install` once; Mise cannot provide the
  libraries.
- `e2e/parity/README.md` § Run it: the same in two lines, plus "screenshot diffs on NixOS are
  expected; CI's `parity-ui` is the reference" (next to the existing Linux-only screenshot note).
- One run on the host recorded in the PR: `pnpm run test:parity --project=prototype` and
  `pnpm run test:parity:app` (after `pnpm run web:generate` and `cargo build -p fluffmind-server`):
  totals, and the failing screenshot tests listed by name if any.
- Remove the "Known gap on the NixOS dev host" notes that point here from open cards
  ([[templates-3-slash-insert]], [[media-4-embed-link-modes]]) once the run passes.

## Out of scope

Font pinning for screenshot parity on NixOS, a `flake.nix` browser, CI changes, new specs.

## Acceptance

- [x] On the NixOS host, `pnpm run test:parity --project=prototype` and `pnpm run test:parity:app`
      launch Chromium and every non-screenshot test passes (PR body: the run's summary).
- [x] `AGENTS.md` § Toolchain and `e2e/parity/README.md` say what the host needs and that
      screenshot diffs there are expected.
- [x] `cda-design-loop` takes a 375 / 768 / 1440 screenshot of the app on the host (one route,
      attached to the PR). Maintainer, 2026-12-12: met by the parity `screens.spec` shots
      (375 / 768 / 1440, passed on the host), since workers may not run `pnpm exec playwright`
      (ADR-019).
