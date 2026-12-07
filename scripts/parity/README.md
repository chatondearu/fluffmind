# Parity runner (PLAN-043)

`run.mts` asks the Node vault code and the Rust core (`fluffmind serve`) the same
questions over `fixture/` and diffs the JSON: the note list (`GET /api/notes` ↔
`GET /core/v1/vaults/{vault}/notes`), every note read with its backlinks
(`GET /api/notes/:id` ↔ `GET /core/v1/vaults/{vault}/notes/{id}`), the graph
(`GET /api/graph` ↔ `GET …/graph`) and a set of searches (MCP `search_notes` ↔
`GET …/search`), once for the whole vault and once with `content_roots = ["projets"]`.
It exits 1 on any difference not listed below.

The Node side calls the functions behind those routes in-process (`buildVaultIndex`,
`readNote`, `listVaultFolders`, `getGraph`, `searchIndex`) and shapes them like the
routes do: booting Nuxt would need a full build.

```sh
cargo build -p fluffmind-server
pnpm parity                      # default binary: target/debug/fluffmind
pnpm parity /abs/path/fluffmind  # any other build (absolute: it runs from apps/web)
```

CI runs it in the `parity` job. Add a fixture note for every parser edge case you fix.

`cold-start.mts` times a generated 5 000-note vault (Rust: spawn to first list; Node:
`buildVaultIndex`); the result is recorded on the R2a board card.

## Known differences

The runner removes 1–2 from the Node answer and compares graph lists order-free (3)
before diffing; 4–9 are not exercised by the fixture; 10 is covered by `cargo test`
(`parser.rs`, `index.rs`).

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
6. **YAML corners.** Rust does not apply merge keys (`<<`), returns `null` for timestamps
   outside years 0–9999, skips a note with a non-scalar mapping key, and writes a
   timestamp key as an ISO string (Node: `Date#toString`).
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
