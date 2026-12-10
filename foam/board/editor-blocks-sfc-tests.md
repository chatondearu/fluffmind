---
title: "test(editor): Vue SFC test setup in packages/editor-blocks, image block focus tests"
status: backlog
priority: P2
updated: 2026-12-11
blocked_by: [media-0-drop-guard-quiet-image]
---

Follows [[media-0-drop-guard-quiet-image]] (maintainer decision 3a on issue #245, 2026-12-10): its
guard tests asked for Vitest coverage of the image block, but `packages/editor-blocks` has no Vue
SFC test setup, so these cases exist only in the Playwright test.

## Goal

Vitest can mount `packages/editor-blocks` SFCs, and the image block's focus behaviour is tested there.

## Acceptance

- [ ] Vitest can mount `editor-blocks` SFCs.
- [ ] A test shows the image block has no field at rest, and its fields while focused. It passes.
- [ ] A test shows `surface.focus()` focuses the block root. It passes.
- [ ] A test shows "Edit" focuses the alt field. It passes.
