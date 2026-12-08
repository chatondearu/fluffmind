---
title: "fix: a blocks-mode save never rewrites what the user did not edit"
status: in-progress
priority: P0
updated: 2026-12-09
---

Bug, severity high. Found in the review of #210, pre-existing on `main`. **Data loss**: saving a note in blocks
mode rewrote content the block editor does not model.

1. An HTML comment, inline or block HTML, a link reference definition (`[r]: https://x`), a
   footnote definition… became `[unsupported:html]` / `[unsupported:definition]` on any save,
   even when the user never touched that block; reference links `[text][r]` then broke.
2. Every save rewrote the frontmatter from the JSON the server sent: YAML comments dropped,
   `title: 1e3` → `1000`, dates → ISO strings, quoting changed.

No GitHub issue covers it (searched "unsupported", "lossless", "round-trip", "frontmatter").

## Goal

A save never alters the bytes of the parts the user did not edit.

## Acceptance

- [ ] Body: every top-level Markdown node keeps its source slice; a save writes the slice of
  each node whose blocks did not change, and the original text between two such nodes
  (blank lines, CRLF, the lines before the first heading). Nodes the editor does not model
  are a read-only raw block holding their exact source.
- [ ] Frontmatter: the server keeps the file's YAML block as written when the properties did
  not change, and rewrites only the lines of the keys that changed (added at the end,
  removed in place) otherwise; a patch that would not read back as the properties falls back
  to the full rewrite.
- [ ] Tests: "load → save with no edit == original bytes" over a corpus (HTML comments,
  block HTML, `<details>`, definitions + reference links, footnotes, tables, math, wikilinks,
  CRLF, frontmatter with comments, dates, `1e3`, `0x1F`, quoted and multiline strings), and
  "edit one block → only that block's bytes change".
- [ ] CHANGELOG [Unreleased] Fixed.
