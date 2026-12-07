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
- **`app`** — the running SPA, enabled by `PARITY_APP_URL` (for example `http://127.0.0.1:8788`). An item
  is `fixme` on `app` until its card sets `done: true` in `status.json`; from then on its test must pass.
  The app must serve the prototype's fake data (`data.js` written out as Markdown files: Handbook,
  neomind, Archive) so both targets show the same notes; UI-1, the first card to flip an item, adds that
  fixture and the CI step that starts the binary on it. One instance has one shape: `PARITY_APP_MODE` (`solo`, default, or
  `team`) and `PARITY_APP_LOCK` (`none`, default, `pin`, `password`, `users`); a test that needs another
  shape skips with that reason. Run one instance per shape the cards need.

Tests use only what both targets share: roles, accessible names, the `--fm-*` tokens, and a few
`data-testid`s added to the prototype (`page`, `breadcrumb`, `block-<type>`, `block-text`, `tag-chip`,
`wikilink`, `wikilink-unresolved`, `graph-node`, `board-card`, `properties`, `page-icon`, `save-state`,
`settings-content`, `secret`, `empty-state`, `sb-pinned`, `sb-notes`, `sb-tags`, `snapshot-status`,
`vault-avatar`, `mobile-title`). The app uses the same names.

## Run it

```sh
pnpm run test:parity:install          # once: Chromium for Playwright
pnpm run test:parity --project=prototype
pnpm run test:parity --grep @ui-redesign-3-app-shell   # one card's items
PARITY_APP_URL=http://127.0.0.1:8788 pnpm run test:parity --project=app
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
is marked `Prototype gap` in the test):

- `found.icons`: the app's icons come from UnoCSS `preset-icons` (`i-lucide-*`), the prototype inlines SVGs.
- `found.font`: Inter loaded (the prototype falls back to the system font).
- `found.i18n` / `settings.appearance`: Language setting and French strings (the prototype is English only
  and has no Language row, although the checklist lists one).
- `shell.tabs`: tabs survive a reload (the prototype keeps them in memory).
- `note.width`: the Note width setting changes the note column (the prototype's radio is not wired).
- `settings.team-members`: the people filter filters (the prototype's field does nothing).
- `note.daily`: the Foam template branch (`.foam/templates/daily-note.md`) needs a Foam vault fixture: UI-5 adds it.

One checklist line disagrees with the prototype: `graph.mobile` says the filters panel stacks **above** the
graph, the prototype stacks it **below**. The test only requires stacking until the owner settles it.

## CI

Job `parity-ui` in `.github/workflows/ci.yml`: installs Chromium, runs both targets in one run (only the
prototype until `PARITY_APP_URL` is set; a notice says so), writes a summary, uploads the HTML report and
the baselines. With no committed baselines, it renders them (`--update-snapshots`) and asks for them to
be committed from the `parity-ui-baselines` artifact.
