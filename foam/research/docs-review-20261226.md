# User documentation review (2026-12-26)

Scope: `apps/docs` (published at https://chatondearu.github.io/fluffmind/). Readers, decided by the
maintainer: note takers first (Obsidian, Notion), developers who self-host and use AI agents still
served and visible. English only. No marketing landing page (a showcase site is another card).

## Reference sites compared

Fetched once each on 2026-12-26; only what was on the fetched page is claimed.

| Site | What it does well |
| ---- | ----------------- |
| [Immich](https://docs.immich.app/) | Home is a quick start: numbered steps with commands, screenshots, then "Where to go from here?". Top nav split Overview / Install / Features / Administration / Developer / FAQ. Warnings as admonitions. "Last updated" and "Edit this page". |
| [Astro](https://docs.astro.build/en/getting-started/) | Learning (tutorial) and lookup (reference) are separate tabs; a troubleshooting page and upgrade guides in the sidebar; guided tour on entry. |
| [Joplin](https://joplinapp.org/help/) | First paragraph states the file format (Markdown) and links the import guides; FAQ in the sidebar. |
| [Obsidian](https://obsidian.md/help/) (not open source; the reference for note takers) | A short ordered "Get started": install, create a vault, first note, link, import, sync. Seen as raw markup only, rendering not checked. |
| [Paperless-ngx](https://docs.paperless-ngx.com/) | Top-level Setup / Usage / Configuration / Troubleshooting; migration guides as first-class entries; screenshots captioned by task. |
| [Diátaxis](https://diataxis.fr/) | The four page kinds (tutorial, how-to, reference, explanation); used to split the sidebar by reader need. |
| [AppFlowy](https://docs.appflowy.io/) (stand-in: Logseq's site was too large to fetch) | `llms.txt` and per-page `.md` URLs, useful for agent readers. Structure not verified. |

No fetched page showed a keyboard-shortcut reference; we added one anyway, for keyboard users.

## Gaps found, ranked

1. **The core of the product had no page.** Editor, blocks, search, palette, graph, backlinks,
   tags, tabs, split view, daily note, Kanban boards: absent or buried in "Getting started".
2. **Onboarding was for developers.** It opened with Homebrew, archive names, WebKitGTK versions
   and TOML, with no "write your first note" step.
3. **No way in for switchers.** Nothing for Obsidian, Foam or Notion users, the stated first readers.
4. **No troubleshooting, FAQ or shortcut reference.** Error messages were explained only where each
   feature was documented.
5. **Locks, team roles and invitations** were scattered across self-hosting and remote servers.
6. **Navigation:** one flat "Guide" list of 12, mixing everyday use, server setup and agents; top nav
   had no path to self-hosting or agents.
7. **Accuracy:** "Getting started" said a Git snapshot follows after 2 minutes (the code waits 5,
   `snapshot::DEFAULT_IDLE`, ADR-035); the MCP tool table lacked `list_versions` and
   `restore_version`; two in-site anchors pointed nowhere.
8. Search (VitePress local search) was already in place and adequate. "Last updated" was missing.

## Done in this pass

- Sidebar by reader need: Start here, Write and organise, Sync and share, Run your own server,
  Developers and AI agents, Help, Contribute (collapsed). Top nav gains Self-hosting and Developers &
  agents. Outline shows H2 and H3; "last updated" on.
- Getting started rewritten: install, open, first note, keep it safe; developer material linked at
  the end.
- New pages: Writing notes, Links/tags/graph, Search and navigate, Kanban boards, Coming from
  Obsidian or Notion, Keyboard shortcuts, Locks/accounts/security, Commands and settings,
  Troubleshooting and FAQ.
- Home page turned into a documentation index (not a marketing page).
- Fixes of item 7.

## Left for later, ranked

1. **Screenshots** of the main screens (Immich, Paperless): needs a running instance with a demo
   vault and a way to keep them current (the Playwright parity suite could render them).
2. **Rendered check** of the site on a phone and in dark mode.
3. **A real Obsidian and Notion import test**, then a more precise "Coming from" page.
4. **Split the long reference pages**: `agents.md` (~500 lines) into setup / CLI / outbox /
   project docs; `self-hosting.md` into install / GitHub vault / SSO.
5. **Upgrade and backup guide** (binary, image, what to restore).
6. `llms.txt` / Markdown copies of pages for agent readers.
7. **Concept page** ("your files are the source of truth": what lives in the vault and what in the
   data dir).

## Seen in the product while checking (not changed here)

- Settings → Vault says snapshots happen "after 2 minutes without edits"
  (`settings.vault.gitHelp`); the code uses 5 minutes.
- Notes inside dot folders (`.trash/`, `.foam/`) are indexed and listed, unlike attachments.
- `InlineRichSurface.vue` and its formatting toolbar are not used by any component.

## Not verified

- No page was checked against a running app; claims come from the source, UI strings and the
  `AGENTS.md` files.
- Notion's export format (external product) and whether an Obsidian vault of real size behaves as
  described.
- Install commands (Homebrew, apt, Nix, archives) were kept from the previous docs, not re-run.
