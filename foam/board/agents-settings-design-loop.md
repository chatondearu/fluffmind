---
title: "chore(web): run cda-design-loop on Settings → Agents desktop controls"
status: backlog
priority: P2
updated: 2026-12-19
---

Epic: [[epic-agent-vault-access]] · Cards [[agents-4-settings-page]],
[[agents-5-desktop-service]] ([#354](https://github.com/chatondearu/fluffmind/pull/354)),
[[agents-8-desktop-cli-path]] ([#357](https://github.com/chatondearu/fluffmind/pull/357)) ·
DESIGN.md. Size **S–M**. Left over from #354: "`cda-design-loop` and the parity UI suite were not
run"; the parity instances set `FLUFFMIND_NO_OPEN`, so the per-vault switch, the always-on service
toggle and the "Install the fluffmind command" button are hidden there and no screenshot covers
them.

## Goal

The desktop-only controls of Settings → Agents are seen at 375 / 768 / 1440 and checked against the
root `DESIGN.md`, since no parity instance renders them.

## Acceptance

- [ ] An instance that shows them (solo, loopback, no `FLUFFMIND_NO_OPEN`) is reachable by the
      loop; how is written in the PR (not a change to the parity instances unless asked).
- [ ] `cda-design-loop` at 375 / 768 / 1440, both themes, on: the vault switch (off / on /
      Homebrew-managed / error), the agent service row (running, stopped, broken), the CLI-path
      row (installed, taken, not on PATH): PASS or PASS_WITH_NITS; Blocker and High fixed.
- [ ] Primary buttons at the bottom on mobile (`DESIGN.md` § Responsive).
- [ ] Screenshots in the PR; remaining nits listed; no hard-coded string (EN and FR).
