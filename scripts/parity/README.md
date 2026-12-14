# Parity runner (PLAN-043)

`run.mjs` asks the binary (`fluffmind serve`) the questions the UI and agents ask over
`fixture/` — the note list (`GET /core/v1/vaults/{vault}/notes`), every note read with its
backlinks (`…/notes/{id}`), the graph (`…/graph`) and a set of searches (`…/search`) — once
for the whole vault and once with `content_roots = ["projets"]`, and diffs the JSON with
`expected.json`. It exits 1 on any difference.

`expected.json` holds the answers of the Node server (`GET /api/notes`, `/api/notes/:id`,
`/api/graph`, MCP `search_notes`) on this fixture, recorded in PLAN-043 R8 just before the
Node code was deleted (the side-by-side run was clean). Until R8 the runner compared the
two live; the differences below were found that way and are applied to the recorded answers.

```sh
cargo build -p fluffmind-server
pnpm run parity                        # default binary: target/debug/fluffmind
node scripts/parity/run.mjs /abs/fluffmind
node scripts/parity/run.mjs --update   # rewrite expected.json from the binary
```

`--update` is for a deliberate change only: review the `expected.json` diff by hand and list
the reason below when the new answer departs from what Node did. CI runs it in the `parity`
job. Add a fixture note for every parser edge case you fix.

## Known differences

The recorded answers have 1–2 removed and graph lists stored order-free (3); 4–9 are not exercised by the fixture; 10 is covered by `cargo test`
(`parser.rs`, `index.rs`); 11, 12 and 13 were applied to the recorded answers with `--update`.

1. **No `filePath` in list items and backlinks.** It is an absolute server path; the
   core keeps it private. The UI does not read it.
2. **No `note.html` on read.** Gone from both since PLAN-043 R4a: the browser renders
   the raw Markdown (ADR-021). Kept so the numbers below stay stable.
3. **Graph order.** Node lists graph nodes and edges in `readdir` order, Rust in id
   order. The graph view does not depend on it.
4. **Sort order.** Node sorts titles and folders with ICU `localeCompare`; Rust
   approximates it (accents and case folded, then whitespace < punctuation < digits <
   letters). Rare punctuation orders can differ. Notes with equal titles (list,
   backlinks, search) follow `readdir` order in Node and id order in Rust. The tree view
   re-sorts client-side.
5. **`---js` frontmatter.** gray-matter `eval`s a `---js` / `---javascript` block on the
   Node server; Rust never runs note content and skips the note. Other languages than
   YAML and JSON are skipped by both.
6. **YAML corners.** Rust does not apply merge keys (`<<`) and skips a note with a
   non-scalar mapping key. A plain YAML timestamp (`2026-12-12`, `2026-12-12 10:00:00`),
   as a value or a key, reads as written, where Node gives a `Date` (an ISO string as a
   value, `Date#toString` as a key): PRD-049 D15, so a date property shows as typed.
7. **GFM autolink literals.** remark splits text at a bare URL, pulldown-cmark does not:
   a wikilink whose target is a bare URL can differ.
8. **gray-matter cache.** gray-matter caches results by file content: in one Node process,
   a note skipped for bad frontmatter is indexed with `{}` frontmatter on the next
   rebuild. Rust skips it every time.
9. **Error bodies.** Node answers 404 with `Note not found: <id>`, Rust with
   `{ "error": "Note not found" }`; the runner compares the status only.
10. **Hard caps.** Rust skips a note whose frontmatter nests deeper than 128 levels or
    holds more than 100 000 nodes (anchored copies and expanded aliases count), or whose file is over
    16 MB. Node has no such cap: deep nesting ends in a RangeError (note skipped), an
    alias bomb or a huge file can exhaust its memory.
11. **Note titles** (owner decision 2026-12-08, `foam/board/note-title-rule.md`). Node took
    the first heading anywhere (any level, setext too), else the note id. The binary takes
    the frontmatter `title`, else a `# ` heading on the first non-blank line, else the file
    name: `index` is "Home page", `projets/alpha` (setext) is "alpha", `notes/meeting`
    (setext after the frontmatter) is "meeting", `notes/empty` is "empty". The case table is
    `apps/web/app/utils/fixtures/note-titles.json`.
12. **Heading and block links** (owner decision 2026-12-13, `foam/board/wikilink-heading-targets.md`).
    Node resolved `[[note#Heading]]` and `[[note#^block]]` as a note named `note#Heading`, so
    never. The binary cuts the target at its first `#` when it resolves it (a bare `^` is not
    cut); `links[].target` keeps the full text. Fixture `notes/heading-links`: its links resolve
    to `index`, `projets/beta/plan` and `notes/meeting`, which list it as a backlink and get
    graph edges; `[[#Heading links]]` (this note's own heading) names no note. The case table is
    `apps/web/app/utils/fixtures/wikilink-resolution.json`.
13. **Path suffixes and relative links** (owner decision 2026-12-14, `foam/board/wikilink-path-forms.md`).
    Node resolved a wikilink by full path or by a unique bare file name, so `[[../index]]` in
    `notes/path-links` named nothing (`index` is also `projets/index`). The binary resolves a
    `./` or `../` path from the linking note's folder, so that link is `index`, which lists
    `notes/path-links` as a backlink and gets a graph edge. `[[beta/plan]]` is `projets/beta/plan`
    by its unique file name either way; `[[../../missing]]` is above the vault root and names
    nothing. The new note also matches the capped `q=note` search, which then ends before
    `notes/todo`. The case table is `apps/web/app/utils/fixtures/wikilink-resolution.json`.
