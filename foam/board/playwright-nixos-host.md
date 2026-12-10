---
title: "chore(dev): run Playwright (e2e parity, cda-design-loop) on the NixOS dev host"
status: backlog
priority: P2
updated: 2026-12-10
---

## Goal

Playwright's Chromium starts on the NixOS dev host, so new e2e specs and `cda-design-loop` can run
locally.

## Context

On the NixOS dev host, Playwright's Chromium cannot start (missing system libraries), so new e2e
specs and `cda-design-loop` never run locally (seen on #244). Mise alone cannot provide those
libraries.

Candidate fix (not decided), in the `flake.nix` devShell:

- nixpkgs `playwright-driver.browsers`, matching `@playwright/test` 1.56.1 (root `package.json`)
- `PLAYWRIGHT_BROWSERS_PATH`
- `PLAYWRIGHT_SKIP_VALIDATE_HOST_REQUIREMENTS=true`

## Acceptance

- [ ] `pnpm run test:parity` launches Chromium on the NixOS host.
- [ ] Documented in `AGENTS.md` § Toolchain.
