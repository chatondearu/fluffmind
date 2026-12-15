---
title: "ci, docs: pilot — this repo's foam goes through Fluffmind; PR check, agent guide, skill, AGENTS.md"
status: backlog
priority: P1
updated: 2026-12-15
blocked_by: [agents-7-outbox, agents-8-desktop-cli-path, agents-kit-brief]
---

Epic: [[epic-agent-vault-access]] · PRD [[../prd/PRD-052-agents-through-fluffmind|PRD-052]] § 8.
Size **S**. Needs kit K1–K3 and K5 shipped. Branch rule: owner D6 (2026-12-15), this repo is
solo-owned: the vault's deploy key bypasses the default branch's protection, CI skips
`foam/`-only commits.

## Goal

Agents working on `chatondearu/fluffmind` read and write `foam/` only through Fluffmind for four
weeks, with no merge conflict on `foam/`.

## Scope

- Owner setup (documented, not scripted): a GitHub vault of this repository, content root `foam`,
  `update = "auto"`, writer claimed (A1), agent service on and the vault's agent access on
  (Settings → Agents, A4–A5); D6 applied: a ruleset bypass for the deploy key on the default
  branch, and `paths-ignore: ['foam/**']` on the CI workflows' `push` trigger.
- Commit `.fluffmind.toml` (`vault`, `folder = "foam"`; no `server`, the owner's instance stays
  the owner's).
- **PR check, the boundary that does not depend on the agent.** The kit guard (K3) only covers
  guarded agents: Cursor's hook is not a boundary (kit ADR-019, Cursor section), and people and
  other CLIs are not guarded. A CI job `mapped-folder` (`scripts/check-mapped-folder.mjs`, run on
  `pull_request` types `opened`, `synchronize`, `reopened`, `labeled`, `unlabeled`):
  - The mapping is always the **base branch's** (`git show <base sha>:.fluffmind.toml`), never the
    PR's: a PR cannot move or drop `folder` to let itself through. No mapping file on the base →
    pass.
  - It fails if the PR's net diff (`git diff --name-only <merge-base>...HEAD`) touches
    `<folder>/`, naming the files and pointing at `fluffmind note …`. Only the path
    `.fluffmind.toml` itself is exempt: a PR that also edits the mapping file is judged on its
    other files like any PR.
  - The label `docs-through-pr` lets one PR through (e.g. a bulk import) only when the latest
    `labeled` event for it was made by the repository owner (the event's actor, read with the
    workflow's read-only `GITHUB_TOKEN` from the issue events API); a label added by anyone else
    is ignored and the job says so.
  - Required check on the default branch.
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

- `check-mapped-folder.mjs` (node test, git fixtures and a stubbed events API):
  - no mapping file on the base → pass; a change under `foam/` → fail with the paths; a change
    elsewhere → pass; a commit then its revert under `foam/` (net diff empty) → pass;
    `folder = ""` (vault root) → any path but `.fluffmind.toml` fails;
  - a PR that changes `folder` in its own `.fluffmind.toml` and edits the base's `foam/` → fail
    (judged on the base's mapping); a PR that deletes `.fluffmind.toml` and edits `foam/` → fail;
  - a PR that edits `.fluffmind.toml` and a file under `foam/` → fail; `.fluffmind.toml` alone →
    pass;
  - label `docs-through-pr` added by the owner → pass; added by another collaborator → fail with
    "label ignored: not added by the owner"; added by the owner then removed → fail.
