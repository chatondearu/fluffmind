# Foam board

#kanban #foam

Execution status for this repo. **Source of truth**. GitHub Projects is not.
GitHub Issues are optional (`github_issue` in frontmatter).

One markdown file per card. Readers glob `foam/board/*.md` and skip
`README.md` plus names starting with `_`. Files without required frontmatter
are not cards. Do not add a hand-edited `index.md` here.

Status flow: **Backlog → Ready → In progress → In review → Done**.

Change a card's `status` here. Once `.fluffmind.toml` is on the default branch, cards and docs
move through Fluffmind (`fluffmind note …`, e.g. `fluffmind note patch foam/board/<slug>
--set status=ready --expect <contentHash>`), never in a PR (the `mapped-folder` check fails it).

## Frontmatter

Copy [_template.md](_template.md). Required: `status`, `priority`, `updated`.
Optional: `title`, `github_issue`, `blocked_by`.

| Field | Values |
| ----- | ------ |
| `status` | `backlog` \| `ready` \| `in-progress` \| `in-review` \| `done` |
| `priority` | `P0` \| `P1` \| `P2` |
| `updated` | `YYYY-MM-DD` |
| `github_issue` | integer; omit if the card has no GitHub issue |
| `blocked_by` | list of issue numbers and/or slugs; omit if none |

Filename: `{slug}.md`. When `github_issue` is set, prefer `{N}-{slug}.md`.

One-shot map from existing GitHub issues (not a loop): `cda-foam` `import-board.sh`.
Ready listing: `cda-kanban` `foam-board.sh list-ready`.

## Board privacy

One board = **this** repository. Cards must not include secrets, personal
data, other-project inventories, or host filesystem paths. Runtime
discovery (`cdamux projects`, `$CDAMUX_HOME`) stays on the operator
machine — do not copy that list into git.
