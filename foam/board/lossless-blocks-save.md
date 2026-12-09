---
title: "fix: a blocks-mode save never rewrites what the user did not edit"
status: in-review
priority: P0
updated: 2026-12-09
---

Bug, severity high. Found in the review of #210, pre-existing on `main`. **Data loss**: saving
a note in blocks mode rewrote content the block editor does not model.

1. An HTML comment, inline or block HTML, a link reference definition (`[r]: https://x`), a
   footnote definition… became `[unsupported:html]` / `[unsupported:definition]` on any save,
   even when the user never touched that block; reference links `[text][r]` then broke.
2. Every save rewrote the frontmatter from the JSON the server sent: YAML comments dropped,
   `title: 1e3` → `1000`, dates → ISO strings, quoting changed.

No GitHub issue covers it (searched "unsupported", "lossless", "round-trip", "frontmatter").

## Goal

A save never alters the bytes of the parts the user did not edit.

## Acceptance

- [x] Body: every top-level Markdown node keeps its source slice (`BlockSource`); a save
  writes the slice of each node whose blocks did not change, and the original text between
  two nodes still in place (blank lines, CRLF, the lines before the first heading)
  (`serializeDocument`). Nodes the editor does not model are a read-only raw block
  (`fallback`) holding their exact source; inline nodes it does not model (inline HTML,
  reference links, footnote references, strikethrough) are text holding their source.
- [x] Frontmatter: the server keeps the file's block as written when the properties did not
  change, and rewrites only the lines of the keys that changed (removed in place, added after
  the last key) otherwise; a patch that would not read back as the properties (an alias to a
  changed anchor, a flow mapping) falls back to the full rewrite (`parser.rs::patch_note_file`).
- [x] Tests: "load → save with no edit == original bytes" over a 22-note corpus
  (`packages/editor-blocks/src/fixtures/lossless-corpus.ts`, also run through the note page's
  title split in `apps/web`), "edit one block → only that block's bytes change", and the
  frontmatter cases (comments, dates, `1e3`, `0x1F`, quoted, literal and folded strings, CRLF,
  BOM, `---yaml`, `---json`, empty block) in `parser.rs` and `tests/front_door.rs`.
- [x] The serializer's normalisations are gone for unedited text: blank lines before the
  first heading, CRLF, the blank line added after the first heading.
- [x] CHANGELOG [Unreleased] Fixed.

## Review (#217) follow-ups

- [x] A quote with anything but paragraphs (a list, code, a nested quote; callouts too) is a
  read-only raw block: an edit of the quote used to keep its paragraphs only.
- [x] Unmodelled inline text in a quote drops the `>` of its continuation lines: an edit no
  longer writes `> >` (a nested quote).
- [x] A full rewrite of a frontmatter the server cannot patch logs the note and why.
- [x] A property edit keeps the indented comment lines after the key.
- [x] The editor's first save names the hash of the file as read (`GET /api/notes/:id` adds
  `note.contentHash`; the core route keeps Node's shape): a change on disk since is a 409,
  the edit stays in the editor with the conflict message.

## Review (#218) follow-ups

- [x] A board's first save names `note.contentHash` too (`useBoardAutosave`).
- [x] The note page asks before leaving edits that are not on disk (an error, a 409, a
  pending save): a route change saves first, then asks in the app; a reload or a closed tab
  asks the browser. One guard for the note and the board (`composables/useLeaveGuard.ts`).
- [x] The board asks too after a refused save (a 409) or with a pending one, not only on a
  YAML error; a save that hangs is waited for 5 s at most, then the guard asks.

## Deferred (still normalised when the user edits that part)

- An edited list is written anew as a whole (`-` markers, numbering, two-space indent; a code
  block inside an item moves after it, as before). Same for an edited table (alignment row,
  padding).
- An edited paragraph loses its backslash escapes (`\*` → `*`): the serializer writes text
  unescaped, as before.
- An edited title heading is written `# Title` followed by a blank line, with `\n`.
- An edited property is written in block style (its inline comment goes); Markdown mode shows
  the properties from their JSON (comments not shown), though a save keeps unchanged keys as
  written.
