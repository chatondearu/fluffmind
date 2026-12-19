---
title: "chore(web): run cda-design-loop on the HTML page view"
status: backlog
priority: P2
updated: 2026-12-19
---

Epic: [[epic-html-pages]] · Card [[html-pages-view]] (viewer, #384; edit toggle #393) · DESIGN.md.
Size **S**. Left over from #384 and #387: "`cda-design-loop` screenshots (375 / 768 / 1440, both
themes)" were not done; #393 ran the loop for the editor only. The real desktop window is
[[html-pages-desktop-window]], not this card.

## Goal

The page frame, its toolbar and the empty / error states are checked against the root `DESIGN.md`
at the three widths.

## Acceptance

- [ ] `cda-design-loop` on an HTML page route (view mode, a too-large page, a missing page, a
      reader without Edit) at 375 / 768 / 1440, light and dark: PASS or PASS_WITH_NITS; Blocker
      and High fixed.
- [ ] Tree entry for a page (icon, label) checked in the same pass.
- [ ] Screenshots in the PR; remaining nits listed.
- [ ] No hard-coded colour, size or string (EN and FR).
