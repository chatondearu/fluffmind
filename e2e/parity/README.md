# UI parity suite

Proves that the UI redesign reaches the validated prototype (`prototypes/ui-redesign/`).
Card: [`foam/board/ui-redesign-0-parity-suite.md`](../../foam/board/ui-redesign-0-parity-suite.md).
Checklist: [`foam/board/epic-ui-redesign.md`](../../foam/board/epic-ui-redesign.md) § Definition of done = prototype parity.

## What is here

| File | What it is |
| ---- | ---------- |
| `*.spec.ts` | One test per checklist item. The test title starts with the item id (`shell.tabs …`), the same id the checklist line names. |
| `screens.spec.ts` | Screenshot comparison of 10 key screens at 375 / 768 / 1440. |
| `meta.spec.ts` | Fails when the checklist, `status.json` and the tests drift apart. |
| `status.json` | Item → owning card + `done`; screen → owning card + `done`. |
| `parity.ts` | The shared fixture: `ui.open(path, { mode, lock, scheme })`, helpers. Target-specific code lives only here. |
| `__screenshots__/` | Prototype baselines (Linux, rendered in CI). Shared by both targets. |
| `summary.mjs` | Markdown summary of a CI run for the job summary. |

## Targets

- **`prototype`** — `prototypes/ui-redesign/index.html` over `file://` (hash routes). Every test must pass:
  that is what proves the tests are right.
- **`app`** — the SPA served by `fluffmind serve` (R4a), enabled by `PARITY_APP_URL` (for example
  `http://127.0.0.1:8788`). An item is `fixme` on `app` until its card sets `done: true` in `status.json`;
  from then on its test must pass. The app serves the **test vault**: `test-vault.mjs` writes the
  prototype's `data.js` out as Markdown files (Handbook, neomind, Archive, so both targets show the same
  notes) plus the `fluffmind.toml` declaring them (Handbook first: a solo instance serves the first vault).
  The `parity-ui` job builds the SPA and the server, runs `fluffmind serve` on it (solo, no lock) and sets
  `PARITY_APP_URL` (UI-1).
  One instance has one shape: `PARITY_APP_MODE` (`solo`, default, or `team`) and `PARITY_APP_LOCK` (`none`,
  default, `pin`, `password`, `users`). A test whose shape differs **skips only while its item is not done**;
  a done item (or done screen) **fails** instead, so "done" always means "ran and passed on the app"
  (`shapeGate` in `parity.ts`, proven by `meta.spec.ts`). Run one instance per shape the done items need.
- **Clock**: `page.clock` fakes the browser's time only. On the app, the lockout (`lock.lockout`) is
  counted by the server (R4b), so the app target needs a server-time hook (or real waits) for that test.

Tests use only what both targets share: roles, accessible names, the `--fm-*` tokens, and a few
`data-testid`s added to the prototype (`page`, `breadcrumb`, `block-<type>`, `block-text`, `tag-chip`,
`wikilink`, `wikilink-unresolved`, `graph-node`, `board-card`, `properties`, `page-icon`, `save-state`,
`settings-content`, `secret`, `empty-state`, `sb-actions`, `sb-pinned`, `sb-notes`, `sb-tags`, `snapshot-status`,
`vault-avatar`, `mobile-title`). The app uses the same names.

## Run it

```sh
pnpm run test:parity:install          # once: Chromium for Playwright
pnpm run test:parity --project=prototype
pnpm run test:parity --grep @ui-redesign-3-app-shell   # one card's items
PARITY_APP_URL=http://127.0.0.1:8788 pnpm run test:parity --project=app
```

The app target locally (what CI does):

```sh
pnpm run parity:vault                                 # writes target/parity-vault
pnpm --filter @fluffmind/web run generate
cargo run -p fluffmind-server -- serve --data-dir target/parity-vault/data   # debug build: serves the SPA folder
PARITY_APP_URL=http://127.0.0.1:8788 pnpm run test:parity --project=app --grep @ui-redesign-1-tokens
```

Screenshot tests run on Linux only (the baselines are rendered there; fonts differ elsewhere). Set
`PARITY_SCREENSHOTS=1` to run them anyway. To re-render the baselines after an owner-approved prototype
change, run `pnpm run test:parity:update` on Linux (or take the `parity-ui-baselines` artifact of the CI
job) and commit `__screenshots__/`.

Screenshots pin one font (`screenshot.css`) and disable animations, so the diff measures layout. On the
`app` target a screen's comparison is reported (annotation + diff images in the report artifact + job
summary) until its card sets the screen `done: true`; then it is required.

## Known prototype gaps

The tests assert these parts on the `app` target only, because the prototype does not model them (each
is marked `Prototype gap` in the test). Next to each, what the same test still checks on the prototype:

| Item | App only | Also checked on the prototype |
| ---- | -------- | ----------------------------- |
| `found.icons` | `i-lucide-*` icons (UnoCSS `preset-icons`) | no Unicode glyph icons; line SVG icons in the sidebar |
| `found.font` | Inter actually loaded | `font-family` starts with Inter; the type scale |
| `found.i18n` | Language → Français, `lang="fr"`, French strings | `lang="en"`, English strings |
| `settings.appearance` | Language row (English / Français) | Theme, Open notes in, Note width |
| `shell.tabs` | tabs survive a reload | tabs kept per vault and across a settings round trip |
| `note.width` | Full width widens the note column | the radio works; Readable gives a 720px column |
| `settings.team-members` | the filter filters the rows | the filter field takes text |
| `note.daily` | — | `journal/YYYY-MM-DD.md` with the journal tag; the Foam template branch is a UI-5 acceptance item (Foam vault fixture) |

## Mobile rule

Owner, 2026-12-07 ("mobile tout en bas"): on mobile, primary controls go at the bottom, near the thumbs
(root `DESIGN.md` § Responsive). The prototype applies it at 375px and these items assert it:
`shell.mobile` (bottom bar, drawer rows), `palette.mobile` (bottom sheet), `note.view-toggle` and
`board.toggle` (switch in the bottom bar), `settings.layout` (section strip), `settings.mobile` (Team tabs,
Invite people / Create token), `graph.mobile` (filters under the graph). `expectNearBottom` in `parity.ts`
checks "in the lowest quarter of the viewport". The list per card is in the epic (§ Mobile rule).

## CI

Job `parity-ui` in `.github/workflows/ci.yml`: installs Chromium, writes the test vault, builds the SPA and
`fluffmind-server`, serves the app (solo, no lock), runs both targets in one run, writes a summary, uploads the HTML report and
the baselines. With no committed baselines, it renders them (`--update-snapshots`) and asks for them to
be committed from the `parity-ui-baselines` artifact.
