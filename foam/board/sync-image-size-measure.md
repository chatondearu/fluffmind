---
title: "chore(release): measure the Docker image size against PRD-050's 40 MB target"
status: backlog
priority: P2
updated: 2026-12-19
---

Epic: [[epic-sync-modules]] (§ Deferred work, "Image size under 40 MB") · PRD-050 § Success
metrics · [[sync-6-e2e-docs]] ([#341](https://github.com/chatondearu/fluffmind/pull/341), "Image
size not measured, no Docker on the worker host"). Size **S** (≤ 1 hour once a Docker host is
there).

## Goal

The published image's size is measured and written next to the PRD-050 metric.

## Acceptance

- [ ] `docker build .` (or the GHCR `latest` image) size read on a host with Docker; the number and
      the date written in PRD-050 § Success metrics.
- [ ] Under 40 MB: metric ticked. Over: the gap and the biggest layers listed, and a follow-up
      card created if the maintainer wants it reduced.
- [ ] No CHANGELOG edit (maintainer 2026-12-14).
