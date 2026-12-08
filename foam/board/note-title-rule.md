---
title: "feat: one rule for a note's displayed title (frontmatter title, first-line H1, file name)"
status: in-review
priority: P1
updated: 2026-12-08
---

Owner decision 2026-12-08 (answer T1a). The displayed title was the first heading found
anywhere in the file (any level, setext too), else the note id: a `## Section` halfway down
named the note.

## Goal

Everywhere a note's name shows (tree, tabs, search, backlinks, graph, page header, MCP and
agent listings), its title is, in this order:

1. the frontmatter `title`, trimmed, when it is a non-empty scalar (a list or a map is ignored);
2. else a level-1 ATX heading (`# Title`) on the first non-blank line after the frontmatter;
3. else the file name without `.md`.

## Acceptance

- [x] The binary applies the rule (`parser.rs`, `index.rs`): list, read, backlinks, graph,
  search, MCP and agent API. Titles are computed when the index loads a note (no stored
  title): a restart or a file change applies the rule to existing vaults.
- [x] The SPA has one mirror of the rule (`utils/note-title.ts`) with the same case table as
  the binary (`apps/web/app/utils/fixtures/note-titles.json`).
- [x] The page header shows the rule live: the frontmatter `title` when the note has one, else
  the first-line `#` heading, else the file name as placeholder; it never writes a heading
  the file did not have.
- [x] `pnpm run parity` clean (`expected.json` updated, the change listed in its README).
- [x] User guide section, CHANGELOG [Unreleased] Changed.

## Review (#210) follow-ups, done

- An unedited first-line heading is written back as written (links, marks, HTML); an edit
  replaces only that line (`documentMarkdown`).
- A `title` added in the properties puts the heading back in the body as a normal block; a
  `title` removed takes a first-line heading out again (`headingToBody`, `takeTitleHeading`).
- The header shows a loaded `title` as written (the binary's title, not the JSON value); a
  null, list or map `title` leaves the header on the heading; an empty header shows the note's
  title without it (`noteDisplayTitle`) as placeholder.
- The SPA splits frontmatter with gray-matter's fences and Rust's blank lines (NBSP, U+0085).
