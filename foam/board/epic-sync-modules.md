---
title: "epic: built-in modules and sync backends (WebDAV, S3)"
status: backlog
priority: P1
updated: 2026-12-13
---

PRD: [[../../prd/PRD-050-sync-backends|PRD-050]] · Plan: [[../../plans/PLAN-050-sync-backends|PLAN-050]] ·
ADR: [[../decisions/ADR-031-modules-and-sync-engine|ADR-031]] (proposed) · Research:
[[../research/plugins-and-modules|plugins and modules]]

## Goal

Features turn on one by one (Settings → Modules for the instance, Settings → Vault → Modules per
vault), and a vault backs up to or syncs two ways with a WebDAV folder or an S3 prefix without
losing an edit (owner decisions A1a–A7a, B1a–B10d, 2026-12-13).

## Gate

Owner decisions recorded in PRD-050 § Decisions (2026-12-13). Open sub-questions Q1–Q10 (PRD-050
§ Open questions) block only the cards that name them.

## Slices, in order

Sizes: S ≤ 1 day, M 2–5 days, L 1–2 weeks.

| # | Card | Size | Blocked by | Side |
| - | ---- | ---- | ---------- | ---- |
| sync-0 | [[sync-0-settings-tab]] | S | Q7 | SPA (vault tab strip, Git + GitHub moved) |
| modules-0 | [[modules-0-registry]] | M | sync-0, Q8–Q10 | server + SPA (registry, `[modules]`, Modules pages, schema forms) |
| sync-1 | [[sync-1-engine]] | L | modules-0, Q1–Q3 | server (trait, tables, planner, conflicts, scheduler, one-source rule) |
| sync-2 | [[sync-2-webdav]] | M | sync-1 | server (WebDAV module) |
| sync-3 | [[sync-3-s3]] | M | sync-1 | server (S3 module, SigV4) |
| sync-4 | [[sync-4-ui]] | M | sync-0, sync-1, Q6 | SPA (status, Conflicts, Sync now, forms) |
| sync-5 | [[sync-5-age-encryption]] | M | sync-1, sync-4, Q4, Q5 | server + SPA (`age`) |
| sync-6 | [[sync-6-e2e-docs]] | M | sync-2, sync-3, sync-4, sync-5 | e2e + docs (guide, Syncthing / rclone) |

sync-2, sync-3 and sync-4 can run in parallel after sync-1.

## Acceptance

- [ ] All slices `done`.
- [ ] PRD-050 success metrics measured and written in the PRD; PRD `shipped`.
- [ ] ADR-031 `accepted`.
- [ ] Root `AGENTS.md`, `apps/web/AGENTS.md`, user guides, `CHANGELOG.md` updated (sync-6).

## Deferred work

- Moving Git, GitHub, agents and remote servers behind the registry (PRD-050 Q8 a): one card each
  when picked.
- Third-party plugin technology (A3): `foam/research/plugin-tech-comparison.md`, then its own PRD.
- OpenDAL re-evaluation at a third backend (B4a); none planned (B10d).
