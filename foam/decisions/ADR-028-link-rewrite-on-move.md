# ADR-028 — A move or rename rewrites the links that pointed to it, vault-wide, losslessly, under one lock

- **Status**: accepted (owner, 2026-12-09: decisions D1a–D5a and answers Q1–Q5 in [[../prd/PRD-047-tree-move|PRD-047]] § 2 and § 9; Q2 = B brings frontmatter properties into the rewrite, § 2–4; the points marked *technical choice* are the planner's; revised the same day after the orchestrator's review of #230: path-vs-bare oracle, block references, resolver drift, journal, case-folding tests, M1 split, remote capability)
- **Date**: 2026-12-09
- **Tags**: #architecture #storage #editor #git
- **PRD**: [[../prd/PRD-047-tree-move|PRD-047]] · Board: [[../board/epic-tree-move|epic-tree-move]]
- **Amends**: [[ADR-026-vault-attachments|ADR-026]] § 1 ("never … renamed or moved by the app; a note's rename … leaves them alone") and § 2 ("the server's wikilink resolver … unchanged"): a folder the user moves takes its attachments with it, links to them are rewritten, and the server gets a port of the attachment resolver for that; PRD-046 Q2 ("no link rewrite on move in v1") is superseded by D2a
- **Amended by**: [[ADR-029-attachments-next-to-notes|ADR-029]] (2026-12-10): an attachment can be the moved item on its own (`PATCH /api/attachments/{*path}`), through the same job and oracle
- **Amended** (2026-12-14, card [[../board/wikilink-path-forms|wikilink-path-forms]], owner L1a–L4a): a wikilink also resolves by a unique path suffix and by a `./` or `../` path from the linking note; a rewritten link keeps that form. See the amendment below. The sentences in § 2–3 that say "exact id, else basename" and "a path gets the full new path" are the 2026-12-09 rule.
- **Amended** (2026-12-14, card [[../board/markdown-note-links|markdown-note-links]]): a click on a relative Markdown `.md` link opens the note the rewrite would read
- **Builds on**: [[ADR-021-rust-core-single-binary|ADR-021]] (vault write lock, atomic writes, snapshot), [[ADR-025-remote-servers-local-proxy|ADR-025]] (relay), the lossless-save rules of [[../board/lossless-blocks-save|lossless-blocks-save]] (#217, #218) and [[../board/editor-callouts|editor-callouts]] (#222)

## Context

`PATCH /api/notes/{id}` (`{ newId }` or `{ folder }`) and `PATCH /api/folders/{path}`
(`{ newPath }`) already move notes and folders (`vault.rs::rename_note`, `rename_folder`; the same
methods serve `/core/v1`). They rename on disk, move the pins (`AppState::pins_moved`) and emit
events, and **rewrite no link**: every `[[wikilink]]` with a path, every relative Markdown link
and every image or PDF embed that pointed to the moved item breaks, and so do the relative links
inside a note moved to another depth. The owner wants Obsidian's "Automatically update internal
links" (D2a).

What exists and constrains the design:

- The index resolves a wikilink by exact id, else the one note with that basename, case-sensitive
  (`index.rs::Resolver`); the parser finds wikilinks only in Markdown text runs (not code, inline
  code, image alt, HTML, frontmatter: `parser.rs::scan_markdown`). Attachments resolve on the client
  only (ADR-026 § 2, `utils/attachments.ts`): a Markdown path relative to the note, else from the
  vault root, else the one attachment with that file name; a wikilink by exact path, else the one
  file with that name, case-insensitive.
- Saves are lossless (#217, #218, #222): a save never changes bytes the user did not edit; the
  editor names `expectedContentHash`, so a file changed on disk since it was read is a 409.
- Every write holds the vault lock (`Vault::write_lock`); the snapshot takes the same lock
  (`snapshot.rs` `writes`) and commits with `git add -A` after a debounce.
- RS3 relays every `Need::Ui` route to a remote vault (`server.rs::proxied_route`), PATCH included,
  with a 30 s call deadline (`remote::LIMITS.call`).
- Today a `PUT /api/notes/{id}` on a missing file creates it, even with `expectedContentHash`: an
  editor still open on a moved note would recreate it at its old path.
- `rename_folder` accepts a dot segment (`newPath: ".git/x"`), compares "into itself" on strings
  only, and refuses a case-only rename on a case-insensitive file system as "already exists".

## Decision

1. **One code path.** The rewrite lives in `Vault::rename_note` / `Vault::rename_folder`, so
   `/api/notes`, `/api/folders`, `/core/v1/…` and a relayed call on a remote vault behave the same.
   *Technical choice:* the link scanning and splicing is a pure module (`relink.rs`: files and the
   move in, edits out) with its own tests; the vault does the I/O. No new route; the answers gain
   `links: { notes, links, skipped }` (notes rewritten, links rewritten, notes not rewritten as
   `{ id, reason }`, a kebab-case code the UI names, card M1c) and the refusals a `reason`
   (`{ error, reason }`, as the upload's 507).

2. **What is rewritten: the oracle.** *A link keeps its target, and keeps the way it found it.* An
   item is a note, or an attachment file moved with its folder. A link that did not resolve before
   is left alone (it may start resolving; Obsidian does the same). Per link, before and after the
   move:
   - **Written with a path** (the target holds a `/`, or is a Markdown destination): it resolved by
     exact path, so after the move it must still resolve **by exact path** to the same item;
     otherwise it is rewritten. A fallback match does not count: the index's `Resolver`
     (`index.rs` 620–628) would still find `[[old/n]]` by its basename `n` after `old/n` → `new/n`,
     but that link must become `[[new/n]]` (the SPA's resolver and other tools follow paths).
   - **A bare name** (no `/`): the only links the "still resolves" exemption covers (D2a). It stays
     as written while it resolves to the same item by the same rule after the move. It is rewritten
     when the moved item's basename changed, or when the name becomes **ambiguous** (the moved note
     now shares its basename with another note; the collateral case: bare links to that other note
     become ambiguous too and are rewritten to its full path).

   **The oracle's target** is the link text up to the first `|`, then cut at the first `#` (a
   heading `[[t#H]]` or an Obsidian block reference `[[t#^id]]`; a bare `^` is never a separator),
   then a trailing `.md` removed; the cut part is kept as written. *Known gap:* the parser keeps
   `#H` in the target today (`parser.rs` 670–700), so the index never resolves `[[b#H]]` (no
   backlink, no graph edge). The oracle accounts for it (it cuts `#…`) without changing the parser,
   whose answers the parity suite pins; the parser fix is card [[../board/wikilink-heading-targets|wikilink-heading-targets]].
   Rules per target, both ported once and pinned by JSON fixture tables run by `cargo test` and
   `vitest` (like `utils/fixtures/note-titles.json`):
   - **A note** (wikilink): the index's rule (exact id, else the one note with that basename,
     case-sensitive) **and** the SPA's (`utils/shell.ts` `resolveWikilink` 54–58: exact id, else a
     basename or title match, any case). They drift: the SPA also finds `[[my note]]` for `My note`,
     `[[Title Of Note]]` by title, and takes the first of several matches. *Decision:* the oracle
     protects both; a link either resolver found before must be found by that resolver after, else
     it is rewritten to a form both resolve (§ 3). The SPA's first-of-several is treated as
     unresolved by the oracle (no rewrite: it was already a coin toss). The SPA is not changed by
     this epic (aligning it to the server would unresolve links users see working today); the
     fixture table lists every drift case with both answers.
   - **An attachment** (wikilink or Markdown): ADR-026 § 2 (`utils/attachments.ts`
     `resolveAttachment`), ported to Rust.
   - **A Markdown note link** `[x](dest.md)`: note-relative, else from the vault root.

   The links in scope, read where the parser reads them:
   - **Wikilinks** in body text runs: `[[t]]`, `[[t|alias]]`, `[[t#H]]`, `[[t#^id]]`, `![[t]]`.
   - **Markdown links and images** `[x](dest)`, `![x](dest)` and reference definitions
     `[r]: dest`, when `dest` is relative (no scheme, not `/…`, not `#…`) and ends in `.md` or an
     attachment extension (ADR-026's seven).
   - **Frontmatter properties** (owner, PRD-047 Q2 = B, 2026-12-09): string values at any depth,
     list items included (block `- item` and flow `[a, b]` sequences), never keys. A value holds
     wikilinks (`up: "[[parent]]"`, `related: ["[[a]]", "[[b]]"]`, resolved as body wikilinks), or
     **is** a relative path ending in `.md` or an attachment extension (`cover:
     attachments/a.png`, resolved as a Markdown destination from the note's folder). The index
     does not read these (no backlink, no graph edge); the oracle does.
   - **Inside the moved notes** too: their folder changed, so their relative links (body and
     frontmatter) go through the same oracle.

   Out of scope, left as written: code, inline code, HTML (`<a href>`, `<img src>`), external URLs,
   notes outside the vault's content roots (the app does not see them), other vaults.

3. **The new link text.** *Technical choice:* keep the author's form.
   - A wikilink with a path gets the full new path. A bare name gets the new basename when both
     resolvers find the item by it uniquely after the move, else the full new path. A link found
     only by the SPA (title, case) and rewritten gets the full new path. A written `.md`, the `!`,
     the `#H` / `#^id` part, `|alias` and the spacing inside `[[ ]]` stay.
   - A Markdown destination becomes the path from the (new) folder of the note holding the link to
     the item's new path (`../` allowed, never above the vault root). A leading `./` stays when the
     result does not start with `../`; an `<angle bracket>` destination stays one (raw path inside);
     otherwise the path is percent-encoded as the app encodes the links it writes (same fixture
     table as § 2). The `#fragment`, `?query` and `"title"` stay.
   - A frontmatter value is patched in place, in the YAML block as written, like
     `parser.rs::patch_yaml_block` (#217, #218) but at the scalar, not the line: only the link
     text inside the scalar's source span (from the YAML parser's marks) changes; the key, the
     quoting style, the indentation, the comments and every other line stay. The new text is
     written in the scalar's own style: plain (only when it stays a plain scalar that reads back
     the same: no `: `, ` #`, leading indicator), single-quoted (`'` doubled), double-quoted (`"`
     and `\` escaped), literal block (`|`, raw). A folded block (`>`), or a new text the style
     cannot hold, is not patched: the note goes to `links.skipped` (§ 4). A path value keeps a
     path value (no encoding; YAML is not a URL).

4. **Lossless.** An edit replaces the bytes of the link target only; every other byte of the file
   is copied: the rest of the frontmatter block, line endings, BOM, escapes, blank lines, the rest
   of the link. Before anything is written, every edited file is checked by parsing it again: the
   frontmatter value equals the old one with only the planned strings changed, same title, same
   body link list but for the planned targets. A file that is not UTF-8, whose frontmatter the
   parser refuses, or that fails the check is **not written**: its id goes to `links.skipped`, the
   move still happens, and the UI names it. A skipped file is never a reason to write anything
   else differently.

5. **Atomic under the vault lock.** The whole operation holds `Vault::write_lock`, so saves,
   uploads, other moves and the snapshot run before or after it, never in between. Phases:
   1. *Validate* (§ 6): nothing read but metadata.
   2. *Plan* (read-only): from a fresh index snapshot (notes and attachments), compute the
      post-move paths, read each note in the content roots, compute its edits, check them (§ 4),
      remember each file's hash. *Technical choice:* the plan has a 15 s budget, under the relay's
      30 s; past it nothing was written and the answer is `503 { reason: "too-slow" }`.
   3. *Stage*: each new file content is written to a `fsio::temp_path` file next to the file it
      replaces (same file system). A file inside a moved folder is staged inside that folder, so its
      temp travels with the folder's rename.
   4. *Move*: one `rename(2)` of the note or folder (a case-only rename: two renames through a temp
      name).
   5. *Swap*: each staged file is renamed over its target, after checking that the target's hash
      is still the planned one (an outside program wrote it meanwhile → not swapped, listed in
      `skipped`; no overwrite).

   Failure before the move: temps removed, nothing changed, the error answered. Failure during the
   swap: the files already swapped get their original bytes back (kept in memory from the plan),
   the item is renamed back, temps removed, `500 { reason: "move-failed" }`; a rollback that fails
   too is logged with what is left, and the answer says so.

   **Crash recovery: a journal.** *Technical choice.* After staging and before the move, the
   operation writes (and fsyncs) `.fluffmind-move.journal.tmp` at the vault root: the move
   (`from`, `to`, `folder`), and per file its final path, its staged temp, the planned old hash and
   the new hash. It records `moved` right after the rename and is removed after the swap. The name
   matches `snapshot::EXCLUDE_TEMP`, so it is never committed, and its dot prefix keeps it out of the
   index. When a vault opens (`serve`, `mcp`) with a journal present:
   - not `moved`: the move never happened → remove the journal's temps and the journal;
   - `moved`: **roll forward** (the user asked for the move; finishing it restores the invariant):
     each file still at its old hash with its temp present is swapped; one already at the new hash
     is done; any other hash (edited since) is left and logged; then temps and journal are removed
     and the result logged. A journal that cannot be read is renamed `.broken` and logged, nothing
     else touched.

   Then a **temp sweep**: `.fluffmind-*.tmp` files under the vault older than 1 hour are removed
   (an upload idles out after 30 s and a move's budget is seconds, so no live write is that old; a
   second process on the same vault, `fluffmind mcp`, is never cut short). Each file is either old
   or new after a crash, never half written.

6. **Guards** (validate phase), for notes and folders, source and target:
   - `join_relative`'s rules; **no segment starting with `.`** (`.git`, `.foam`, `.obsidian`;
     today's `rename_folder` accepts `newPath: ".git/x"` (`vault.rs` 568–575), a live bug fixed
     first, in M1a → 400 `hidden`); both sides inside the content roots.
   - **Case-insensitive file systems.** *Technical choice:* each vault knows whether its file
     system folds case (probed once when it opens; a `Config` override for tests). When it does,
     the checks below compare case-folded paths in code (collision against the target folder's
     listing, into-itself on segments), so Linux CI exercises them with the override; the real
     APFS / NTFS behaviour (a case-only `rename(2)`, canonical paths) is a manual check on macOS,
     written in the PR.
   - The source is no symlink and resolves to itself (no symlinked folder above it); the target's
     deepest existing folder resolves to itself (the attachment rule, `Vault::open_attachment`).
     A symlink inside a moved folder moves as an entry, never followed; the scan skips it.
   - A folder never moves into itself or a descendant, compared on segments (case-folded where the
     file system folds case: `A` → `a/b` is refused) → 400 `into-itself`.
   - **Collision (D4a)**: a target that exists, a case variant included where the file system folds
     case, is `409 { reason: "exists" }`; no auto-rename, no overwrite. A case-only rename of the
     same item is allowed (two renames through a temp name).
   - **Bounded**: a folder holding more than 5 000 entries is `413 { reason: "too-large" }` (move
     it with a file manager or `git mv`; the index follows, links are not rewritten). With the plan
     budget (§ 5), the lock is never held for long.
   - `attachments/` (ADR-026 § 1) is a folder like any other: moving it rewrites the links to its
     files; the next upload creates `attachments/` again. *Technical choice.*
   - A recursive folder delete (D1a) refuses a folder holding an entry the app does not show (a
     file neither note nor attachment nor folder marker, a symlink, a dot entry) →
     `409 { reason: "unknown-files" }`, so the confirm's "N notes and M files" is the whole truth.

7. **Open editors never overwrite.**
   - A rewritten note open in an editor: its next save carries `expectedContentHash` → 409 (the
     #217/#218 rule), the edit stays in the editor with the conflict message. An editor with no
     unsaved edit reloads on the note's `changed` event (SPA, card M2).
   - A moved note still open somewhere (another window, device, remote app):
     `PUT /api/notes/{old id}` **with** `expectedContentHash` on a missing file is now
     `409 { reason: "gone" }` instead of creating the note again. A `PUT` without a hash keeps
     today's create-or-replace (scripts).
   - In the window that moves: the SPA flushes the pending saves of open editors on the moved items
     first and does not move when a flush fails; then tabs, panes, the URL, the last-note and
     expanded-folder memory follow the move.
   - Events: one `moved` (`id` = old path, `to` = new path, `folder`), then `changed` per rewritten
     note (a slow subscriber gets `lagged` and refetches, as today). `/api/events` gives the SPA
     `reason: "moved"`, `path`, `to`; every window applies it to its tabs.

8. **Git: one commit, history follows.** No `git mv`: snapshots are optional and git may be
   absent. Because the snapshot takes the vault lock, the debounced commit after the operation
   holds the move and every rewrite together (D2a: one commit). `git add -A` stages each move as a
   deletion plus an addition; git's rename detection (`git log --follow`, GitHub, ≥ 50 % similar)
   links the history. GitHub vaults (ADR-024) push that commit as usual.

9. **Who and where.**
   - Team mode: the routes stay `Need::Ui(Write)`: a `write` grant on the vault moves anything in
     it and rewrites any note of it; `read` gets 403 and the UI hides the actions.
   - Pins: `pins_moved` runs after a successful move only (every user of the vault, as today).
   - Remote vaults (D5a): `PATCH /api/notes/*`, `PATCH /api/folders/*`, `POST /api/folders` and
     the deletes are already relayed (RS3 `proxied_route`, `Need::Ui`); no proxy change. The remote
     binary does its own rewrite; RS4 relays `moved` with its `to` (a test). A remote running a
     binary without this ADR would move without rewriting. Owner, PRD-047 Q1 (2026-12-09):
     `/health` gains `relink: true` (M1b); the local registry keeps it from its probe (RS2) and
     `/api/vaults` gives it as `server.relink` on each remote vault; the SPA **hides** Move to…,
     Rename and drag and drop on a remote vault without it (create and delete stay: they rewrite
     nothing).
   - A vault with `content_roots` (owner, PRD-047 Q4, 2026-12-09): the SPA's "Vault root" target
     is the first content root (the vault root itself is outside the writable area).
   - Agents: no move tool (MCP, `/api/agent/*`); `/core/v1` PATCH gets the rewrite with the rest.

## Alternatives considered

| Option | Why not |
| ------ | ------- |
| Client-side rewrite (the SPA reads and saves every linking note) | N round trips, no atomicity, no lock with the snapshot, other windows race it, a remote vault doubles the latency. |
| Rewrite from the index's link list only | The index keeps wikilink targets without positions and no Markdown links; the plan must read the files anyway to splice bytes. |
| Re-serialize the linking notes (parse → change → write) | Breaks #217's lossless rule: only a byte splice keeps every other byte. |
| `git mv` | Git is optional (snapshot `off`, no git on PATH); a commit with the move and the rewrites already reads as renames. |
| Two commits (move, then rewrites) so `--follow` always sees a pure rename | D2a: one commit for the whole operation. |
| Abort the move when one file cannot be rewritten | One odd note (bad frontmatter, not UTF-8) would block every move touching it; `skipped` reports it instead and writes nothing wrong. |
| Always the full path in rewritten wikilinks | Rewrites links that still resolve (D2a forbids it) and changes the author's style. |
| Auto-rename on collision (`name 1`) | D4a: refuse with a clear message. |

## Amendment (2026-12-14) — path suffixes and relative links

Owner decisions L1a–L4a, card [[../board/wikilink-path-forms|wikilink-path-forms]]. Both resolvers
(`index.rs::Resolver`, `utils/shell.ts` `resolveWikilink`), from the linking note's folder:

1. **Exact id**, then a target that starts with `./` or `../` (joined to that folder; `..` above
   the vault root is unresolved, and no later rule runs), then the one note whose path ends with
   the target on a `/` boundary (`product/vision` finds `foam/product/vision`, not
   `myproduct/vision` or `product/visionary`), then the bare-name and title rules as they were.
   Several suffix matches stay unresolved. Case rules stay each resolver's: the index is
   case-sensitive and keeps a trailing `.md`; the SPA folds case, drops `.md`, and matches a title.
2. **A click** on an unresolved link that holds a path creates nothing and says the note was not
   found. A bare name still creates the note.
3. **On a move**, a relative link stays relative (recomputed from the linking note's folder after
   the move) and a suffix stays a suffix while it still names exactly one note; otherwise the full
   path, as the collateral rule. The oracle ("resolves before → resolves after, the same item, the
   same way") includes these ways. The shared table `wikilink-resolution.json` pins the cases.

## Opening a Markdown link (2026-12-14)

Card [[../board/markdown-note-links|markdown-note-links]]. The rewrite already reads a relative
Markdown link to a note (`World::note_link`: percent-decoded, `?` and `#` cut, relative to the
linking note's folder, else from the vault root, a trailing `.md` dropped). The SPA click, in
Rendered mode and in the source view, uses that reading, so the click and a later move agree.

- An `<angle>` destination is unwrapped first, as the parser does before `note_link`.
- A destination that climbs above the vault matches nothing and does not fall through to a root
  note of the same name.
- No matching note creates nothing. The click says the note was not found.
- An attachment still opens its media page. An external URL, a `/…` path and a `#…` fragment
  stay with the browser. Embeds are untouched. The `.md` suffix is case-sensitive.

## Consequences

- **Positive:** moving and renaming in the tree no longer breaks links, backlinks, the graph,
  embeds, or relative links on GitHub; one commit per move; the same behaviour in the UI, scripts
  (`/core/v1`) and remote vaults.
- **Negative:** a move reads every note of the vault under the write lock (bounded by § 5's
  budget and § 6's cap); saves wait meanwhile. A very small note whose bytes are mostly rewritten
  link text can fall under git's 50 % similarity and show as delete + add. The SPA and the index
  keep resolving wikilinks differently (§ 2); the oracle protects both, the fixture table pins the
  drift, and a link the SPA matched among several notes (first of several) is not protected.
  `[[b#H]]` stays invisible to backlinks and the graph until
  [[../board/wikilink-heading-targets|wikilink-heading-targets]].
- **Breaking (small):** `PUT /api/notes/{id}` with `expectedContentHash` on a missing note is a
  409 (was: created); `PATCH /api/folders/*` refuses dot segments; `DELETE /api/folders/*?recursive=1`
  refuses a folder holding files the app does not show; `/core/v1` PATCH now rewrites links.

## References

- [[../prd/PRD-047-tree-move|PRD-047]] · [[../board/epic-tree-move|epic-tree-move]] (M1a, M1b, M2, M3)
- `crates/fluffmind-server/src/vault.rs` (`rename_note`, `rename_folder`, `delete_folder`,
  `save_note`), `index.rs` (`Resolver`), `parser.rs` (`scan_markdown`, `extract_wikilinks`),
  `prefs.rs` (`move_pins`), `snapshot.rs` (`snapshot`, `EXCLUDE_TEMP`), `server.rs`
  (`proxied_route`, `need`, `emit`), `fsio.rs` (`temp_path`, `write_atomic`)
- `apps/web/app/utils/attachments.ts` (`resolveAttachment`), `utils/shell.ts` (`resolveWikilink`,
  `renameTab`), `composables/useShell.ts` (`noteMoved`)
- Obsidian, Settings → Files and links → "Automatically update internal links"
