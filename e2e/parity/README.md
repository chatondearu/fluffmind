# UI parity suite

Proves that the UI redesign reaches the validated prototype (`prototypes/ui-redesign/`).
Card: [`foam/board/ui-redesign-0-parity-suite.md`](../../foam/board/ui-redesign-0-parity-suite.md).
Checklist: [`foam/board/epic-ui-redesign.md`](../../foam/board/epic-ui-redesign.md) § Definition of done = prototype parity.

## What is here

| File | What it is |
| ---- | ---------- |
| `*.spec.ts` | One test per checklist item. The test title starts with the item id (`shell.tabs …`), the same id the checklist line names. |
| `screens.spec.ts` | Screenshot comparison of 10 key screens at 375 / 768 / 1440. |
| `one-vault.spec.ts` | App only, not an item: a solo and a team-admin instance with Handbook alone (`startInstance({ only })`), whose vault menu still offers Add vault. |
| `welcome.spec.ts` | App only, not an item: a fresh install (`startInstance({ fresh })`, blank data dir, default vault `notes`) shows the welcome banner on the vault home until dismissed (PRD-044 decision 9). |
| `meta.spec.ts` | Fails when the checklist, `status.json` and the tests drift apart. |
| `status.json` | Item → owning card + `done`; screen → owning card + `done`. |
| `parity.ts` | The shared fixture: `ui.open(path, { mode, lock, scheme })`, helpers. Target-specific code lives only here. |
| `__screenshots__/` | Prototype baselines (Linux, rendered in CI). Shared by both targets. |
| `test-vault.mjs` | Writes the prototype's `data.js` out as the test vault the app serves. |
| `instances.mjs` | Starts one app instance (solo, or team mode seeded with data.js's people; both with the prototype's pins); `stop()` kills it. |
| `global-setup.ts` | With `PARITY_APP_BIN`, starts one instance per `app*` project and stops them all after the run. |
| `summary.mjs` | Markdown summary of a CI run for the job summary. |

## Targets

- **`prototype`** — `prototypes/ui-redesign/index.html` over `file://` (hash routes). Every test must pass:
  that is what proves the tests are right.
- **`app`** — the SPA served by `fluffmind serve` (R4a), enabled by `PARITY_APP_BIN` (a `fluffmind`
  binary: the suite starts and stops its own instances) or by `PARITY_APP_URL` / `PARITY_APP_TEAM_URL`
  (instances you run yourself). An item is `fixme` on `app` until its card sets `done: true` in `status.json`;
  from then on its test must pass. The app serves the **test vault**: `test-vault.mjs` writes the
  prototype's `data.js` out as Markdown files (Handbook, neomind, Archive, so both targets show the same
  notes) plus the `fluffmind.toml` declaring them (Handbook first: a solo instance serves the first vault).
  Each running instance is one Playwright project of one shape (its `metadata`, `playwright.config.ts`):

  | Project | Instance | Shape | URL |
  | ------- | -------- | ----- | --- |
  | `app` | `fluffmind serve` on the test vault (UI-1), in `target/parity-app` | `PARITY_APP_MODE` (`solo`, default) / `PARITY_APP_LOCK` (`none`, default; or `pin`, `password`, which `PARITY_APP_BIN` does not start) | `PARITY_APP_URL`, else `127.0.0.1:8788` with `PARITY_APP_BIN` |
  | `app-team` | team mode on its own copy of the test vault (`target/parity-app-team`), with data.js's users, teams and grants set through the R5a API (Archive `read` for `core`, neomind owned by Ada, Bob disabled; every password `fluffmind-parity`) | `team` / `users` | `PARITY_APP_TEAM_URL`, else `127.0.0.1:8789` with `PARITY_APP_BIN` |
  | `app-mutates` | a third solo instance on its own copy (`target/parity-app-mutates`), for the tests that change the vault for good: `item(id, title, { mutates: true })` (tag `@mutates`: a create, a delete, an edit the note saves). The other projects leave them out, so no other test sees the change; without this instance (`PARITY_APP_URL` alone) they run on `app`. With `PARITY_APP_BIN`, each `@mutates` test also gets a **fresh solo instance of its own** (`target/parity-test-<id>`, a free port; the `ui` fixture starts it and stops it after the test), since edits persist and two editing tests on one instance would see each other's notes (UI-5). A `@mutates` test is solo-shaped (`open()` refuses a team one); its own instance takes the lock of its first `open()` (UI-8: `lock.lockout` locks a PIN instance out, which would stop every other PIN test). | `solo` / `none` | `PARITY_APP_MUTATES_URL`, else `127.0.0.1:8790` with `PARITY_APP_BIN` |
  | `app-pin` | a solo instance on its own copy (`target/parity-app-pin`), locked with `fluffmind set-pin` (one stdin line: the prototype's `123456`) before it starts (UI-8) | `solo` / `pin` | `PARITY_APP_PIN_URL`, else `127.0.0.1:8791` with `PARITY_APP_BIN` |
  | `app-password` | the same, locked with `fluffmind set-password` (the prototype's `fluffmind`) | `solo` / `password` | `PARITY_APP_PASSWORD_URL`, else `127.0.0.1:8792` with `PARITY_APP_BIN` |

  Settings seeds (UI-9): the test vault's Handbook is its own Git repository with
  `git = "commit"` (`test-vault.mjs`), every solo instance gets data.js's two agent tokens on
  Handbook (agent access on), and the team instance gets the prototype's pending invitation
  (team core · Handbook write, 144 h) and a second Ada session signed in with a Firefox on
  Linux User-Agent. A PIN typed on the lock page waits `UNLOCK_TIMEOUT` for the app (argon2id
  in the debug binary is slow when several tests unlock at once).

  Every instance starts like the prototype (UI-3): the prototype's pinned notes (index, roadmap,
  memory/index) are set through the per-user preferences API (R5c) for the solo owner, Ada and
  Linus, and `open()` opens the prototype's initial folders (guides, memory) in the app's
  localStorage on the first load. The browser context may write the clipboard (copy buttons
  say "Copied" only when it took the text).

  With `PARITY_APP_BIN`, `global-setup.ts` writes a fresh test vault per instance, starts the servers as
  children of the runner, seeds the team one, and its teardown stops them after the run, also when a start
  or the seed fails (`instances.mjs`). Nothing to stop by hand. A port that already answers `/health`
  (an instance you started yourself, or left from a killed run) fails the run before anything starts.
  Server logs: `target/parity-app*/fluffmind.log`.

  A test runs on the instance of its shape and skips on the others. On `app-team`, a `{ mode: 'team' }`
  test is a signed-in member: `open()` signs in first, as `OpenOptions.user` (below);
  `{ mode: 'team', lock: 'users' }` gets the sign-in page.

  **Who the team tests are.** The prototype has one viewer: data.js `users[0]`, Ada, an admin who also
  sees Archive as read-only. On the binary admins own every vault (R5a), so the app splits that viewer:

  | `user` | Account | Vault roles on the app | Items |
  | ------ | ------- | ---------------------- | ----- |
  | `ada` (default) | `ada@example.org`, admin | owner of every vault | every other team-shape item (`palette.commands`, `settings.layout`, `settings.container`, `settings.security-team`, `settings.team-*`, `settings.invite-dialog`, `settings.mobile`, screen `settings-team`), and the admin part of `shell.vault-menu` and `settings.vault` |
  | `linus` | `linus@example.org`, `core` + `ops` member | Handbook owner, Archive read, no neomind | `shell.sidebar-rows`, `shell.pane-header`, `note.read-only`, and the member part of `shell.vault-menu` (Archive "read-only" hint) and `settings.vault` (owner-only notice on Archive) |

  An item whose prototype viewer is both an admin and a non-owner of some vault is one test in two parts
  (owner decision, 2026-12-08): an admin part as Ada, then `open(…, { mode: 'team', user: 'linus' })` for
  the member part. The second `open()` signs in again on the same page; the prototype ignores `user`, so
  the same test passes there. A test whose shape **no instance of the run**
  has skips only while its item is not done; a done item (or done screen) **fails** instead, so "done"
  always means "ran and passed on the app" (`shapeGate` in `parity.ts`, proven by `meta.spec.ts`). The
  first `open()` of a test picks its instance; a later `open()` of another shape (a test with a solo page and
  a team page, e.g. `settings.layout`, `palette.commands`) fails once its item is done, since no single
  instance runs it whole: split the test or its shapes before setting it done (one test per
shape under the same id, `item(id, title, { part: 'solo' })` / `{ part: 'team' }`, as
`palette.commands` does; `meta.spec.ts` allows two or more distinct parts instead of one test). Add an
  instance (a project) when a done item needs a new shape. The `parity-ui` job builds the SPA and the
  server and runs the suite with `PARITY_APP_BIN`.
- **Clock**: `page.clock` fakes the browser's time only. On the app, the lockout (`lock.lockout`) is
  counted by the server (R4b), so that test waits the 30 s lockout out for real on the app (UI-8; no
  test-only clock in the binary).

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
```

On the NixOS dev host, Chromium needs the host's `browser-qa.nix` (nix-ld libraries and the two
`PLAYWRIGHT_*` variables, in a login shell started after it: `printenv
PLAYWRIGHT_HOST_PLATFORM_OVERRIDE` must print `ubuntu24.04-x64`); details in the root `AGENTS.md` § Toolchain.

The app target locally (what CI does); the suite starts and stops its instances itself:

```sh
pnpm run web:generate                                 # the SPA (a debug build serves the folder)
cargo build -p fluffmind-server
pnpm run test:parity:app                              # prototype + app (8788) + app-team (8789) + app-mutates (8790) + app-pin (8791) + app-password (8792)
pnpm run test:parity:app --grep @ui-redesign-1-tokens
pnpm run test:parity:app:alt-ports                    # the same on 18788–18792 (another run holds 8788)
```

`pnpm run parity:vault` writes the test vault alone (`target/parity-vault`), to browse it with your own
`fluffmind serve --data-dir target/parity-vault/data`.

Screenshot tests run on Linux only (the baselines are rendered there; fonts differ elsewhere). Set
`PARITY_SCREENSHOTS=1` to run them anyway. On the NixOS dev host they run but may differ (fonts):
that is expected, CI's `parity-ui` is the reference, never re-render baselines from there. To re-render the baselines after an owner-approved prototype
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
| `settings.team-invites` | no "Copy link" on a pending row (links stay hashed, owner decision 2026-12-08) | "Copy link" toasts the link |
| `note.daily` | — | `journal/YYYY-MM-DD.md` with the journal tag; the Foam template branch is tested outside the suite, against the binary on a Foam vault fixture (`apps/web/app/utils/daily-note.core.test.ts`, CI job `parity`) |

## Mobile rule

Owner, 2026-12-07 ("mobile tout en bas"): on mobile, primary controls go at the bottom, near the thumbs
(root `DESIGN.md` § Responsive). The prototype applies it at 375px and these items assert it:
`shell.mobile` (bottom bar, drawer rows), `palette.mobile` (bottom sheet), `note.view-toggle` and
`board.toggle` (switch in the bottom bar), `settings.layout` (section strip), `settings.mobile` (Team tabs,
Invite people / Create token), `graph.mobile` (filters under the graph). `expectNearBottom` in `parity.ts`
checks "in the lowest quarter of the viewport". The list per card is in the epic (§ Mobile rule).

## CI

Job `parity-ui` in `.github/workflows/ci.yml`: installs Chromium, builds the SPA and `fluffmind-server`,
runs every target in one run with `PARITY_APP_BIN` (the suite starts and stops the solo, team and
mutates instances), writes a summary, uploads the HTML report (with the servers' logs) and the baselines. With no committed baselines, it renders them (`--update-snapshots`) and asks for them to
be committed from the `parity-ui-baselines` artifact.
