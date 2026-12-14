---
title: "feat: wikilinks resolve a path suffix and a relative path"
status: in-review
priority: P2
updated: 2026-12-14
blocked_by: []
---

Found in `foam/index.md`: `[[product/vision|Vision & positioning]]` shows its alias and is broken,
and a click says "That did not work". Foam-style `[[../product/vision|Vision]]` is broken the
same way. Amends [[../decisions/ADR-028-link-rewrite-on-move|ADR-028]] (2026-12-14). Size M.

## Goal

A wikilink can name a note by the end of its path, or by a `./` / `../` path from the note that
holds the link. A click on a path that matches nothing says the note was not found and creates
nothing. A move rewrites the link without changing that form.

## Why

`Resolver::resolve` (`crates/fluffmind-server/src/index.rs`) and `resolveWikilink`
(`apps/web/app/utils/shell.ts`) matched a full vault path or a unique bare file name only. A
target containing `/` that is not an exact id stayed unresolved. The click then called
`createNote`, whose failed `POST` toasted `sidebar.actionFailed` ("That did not work.").

## Decisions (owner, 2026-12-14)

- **L1a** Resolve (1) a path suffix, Obsidian-style: `product/vision` is the one note whose path
  ends with `/product/vision` (segment boundary; each resolver keeps its case rules), and (2) a
  relative path, Foam-style: a target starting with `./` or `../` resolves from the linking
  note's folder, and is unresolved above the vault root. Order: exact full path, then relative
  (only for `./` and `../`), then a unique suffix, then the unique bare name / title rules as
  before.
- **L2a** A suffix that matches several notes stays unresolved, like an ambiguous bare name. It
  does not fall through to a basename or a title.
- **L3b** Clicking an unresolved link that holds a path creates nothing and shows that the note
  was not found (i18n EN+FR), never "That did not work." A bare-name unresolved link still
  creates the note.
- **L4a** On a move, a rewritten link keeps its form: a relative link stays relative (recomputed
  from the linking note's folder), a suffix stays a suffix while it still designates exactly one
  note, otherwise the full path (the existing collateral rule). The oracle includes the new ways.

## Acceptance

- [x] Both resolvers follow L1a–L2a (index: backlinks, graph, links; SPA: click, hover, Rendered,
      Markdown and source view). The link picker is unchanged.
- [x] `wikilink-resolution.json` covers a unique suffix, an ambiguous suffix, a segment boundary,
      `./` and `../`, a path above the vault root, with `#Heading`, `|alias` and `![[…]]`.
      `cargo test` and vitest run the one table.
- [x] A move keeps a relative link relative and a unique suffix as a suffix (`relink.rs`).
- [x] Parity stays clean, or the difference is listed with its reason in `scripts/parity/README.md`.
- [x] `e2e/parity/wikilink-paths.spec.ts` (app target) clicks a suffix link, a relative link and
      an unresolved path link.
- [x] The user guide and the resolver sentence in `AGENTS.md` name the new forms.

## Notes

- A relative target does not fall through to a suffix or a bare name. `./vision.md` is still
  SPA-only (the index keeps a trailing `.md`).
- The link picker is untouched.
