---
title: "ci(release): linux-arm64 binary and a multi-arch image"
status: backlog
priority: P2
updated: 2026-12-08
---

Follow-up of the first v2 release (`RELEASING.md`, size **S**).

## Goal

ARM servers (Raspberry Pi, ARM VPS) run a published `fluffmind` instead of building from source: 2.0.0-beta.1 ships `linux-x64` and a `linux/amd64` image only.

## Acceptance

- [ ] A `linux-arm64` (static musl) archive, built on a native `ubuntu-24.04-arm` runner and smoked like the others.
- [ ] `ghcr.io/chatondearu/fluffmind:<version>` is a `linux/amd64` + `linux/arm64` manifest (native builds merged, no QEMU Rust build), smoked on both.
- [ ] README § Laptop / § VPS and `apps/docs` list the new target and drop "amd64 only".
