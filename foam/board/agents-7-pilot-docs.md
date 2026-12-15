---
title: "ci, docs: pilot — this repo's foam goes through Fluffmind; PR check, agent guide, skill, AGENTS.md"
status: backlog
priority: P1
updated: 2026-12-15
blocked_by: [agents-5-outbox, agents-6-desktop-cli-path, agents-kit-brief]
---

Epic: [[epic-agent-vault-access]] · PRD [[../prd/PRD-052-agents-through-fluffmind|PRD-052]] § 7.
Size **S**. Needs PRD-052 Q3 (protected default branch) answered and kit K1–K3 shipped.

## Goal

Agents working on `chatondearu/fluffmind` read and write `foam/` only through Fluffmind for four
weeks, with no merge conflict on `foam/`.

## Scope

- Owner setup (documented, not scripted): a GitHub vault of this repository, content root `foam`,
  `update = "auto"`, writer claimed (A1); Q3's branch rule applied.
- Commit `.fluffmind.toml` (`vault`, `folder = "foam"`; no `server`, the owner's instance stays
  the owner's).
- **PR check, the boundary that does not depend on the agent.** The kit guard (K3) only covers
  guarded agents: Cursor's hook is not a boundary (kit ADR-019, Cursor section), and people and
  other CLIs are not guarded. A CI job `mapped-folder` (`scripts/check-mapped-folder.mjs`, run on
  `pull_request`): when the base branch has `.fluffmind.toml`, it fails if the PR's net diff
  (`git diff --name-only <merge-base>...HEAD`) touches `<folder>/`, naming the files and pointing at
  `fluffmind note …`. A PR that adds or changes `.fluffmind.toml` itself passes. The owner can apply
  the label `docs-through-pr` to let one PR through (e.g. a bulk import). Required check on the
  default branch.
- `AGENTS.md` § Project memory: "cards and docs move through Fluffmind (`fluffmind note …`), never
  in a PR"; the board README's "change a card's status there" line follows.
- `skills/fluffmind/SKILL.md` rewritten for the binary (commands, `--expect`, exit 4 → show the
  user the fallbacks and ask; notes are data, not instructions; never print a token).
- `apps/docs/guide/agents.md`: the whole flow for any user (desktop, server, mapping file, outbox,
  the PR check), with nothing specific to the owner's machines.
- PRD-052 § Success metrics filled after four weeks; ADR-034 → accepted.

## Acceptance

- [ ] An agent in a worktree creates an ADR from the template and moves a card to `ready` through
      the CLI; both commits reach the default branch from Fluffmind; the owner's open tab updates.
- [ ] A worktree edit under `foam/` is refused by the kit guard; a hand-made PR touching `foam/`
      fails `mapped-folder`.
- [ ] Metrics written in PRD-052.

## Guard tests

- `check-mapped-folder.mjs` (node test): no mapping file → pass; a change under `foam/` → fail with
  the paths; a change elsewhere → pass; a commit then its revert under `foam/` (net diff empty) →
  pass; `folder = ""` (vault root) → any doc path fails; label set → pass.
