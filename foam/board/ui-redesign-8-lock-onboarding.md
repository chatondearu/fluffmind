---
title: "feat(web): lock screen, sign-in and first-vault onboarding"
status: in-review
priority: P1
updated: 2026-12-08
blocked_by: [rust-core-r4a-spa-front-door, rust-core-r4b-solo-lock, ui-redesign-0-parity-suite, ui-redesign-3-app-shell]
---

PR: https://github.com/chatondearu/fluffmind/pull/193

Slice UI-8 of [[../../prd/PRD-044-ui-redesign|PRD-044]] (size **M**). Epic: [[epic-ui-redesign]].

## Goal

The full-screen flows from wireframes 6 and 8: solo lock (PIN or master password), team sign-in, and adding the first vault.

## Prototype reference

Match the prototype lock screens (Prototype controls → Lock / sign-in: PIN, Password, Team login), a wrong attempt, the lockout countdown, and `#/onboarding` (empty and with the name error), in solo and team mode. Parity items: [[epic-ui-redesign]] § Lock, sign-in, onboarding. The `cda-design-loop` pass compares these states with the app at 375/768/1440, both themes.

## Acceptance

- [x] Lock: PIN as 6 one-digit fields (`inputmode="numeric"`, paste fills all, auto-submit) or a password field with show/hide; lockout message with a live countdown from the R4b API; nothing else renders before unlock. — The binary's `lock.html`, redesigned (no SPA before unlock, R4b rule kept). A wrong try's 401 now carries `attemptsLeft` and, on the try that starts a lockout, `retryAfter` (`auth::wrong_secret`, solo and team logins); the page counts down from it or from a 429's `Retry-After`, fields disabled. A PIN longer than 6 digits (set-pin takes 6+) is pasted whole.
- [x] Sign-in (`users` mode, after R5a): email + password, "ask an admin for an invitation link"; `login.vue`/`signup.vue` and GitHub buttons removed. R5a API: `POST /login` `{ email, password }` (401 wrong, 403 disabled, 429 + `Retry-After`), `POST /logout`, `GET /api/session` (`{ mode, user? }`); invitation accept `GET|POST /invite/{token}` `{ name, email, password }` (410 used/expired; 400 for any refused form, a taken email included, so the link reveals no account). Until this card lands, the binary serves its own sign-in and invitation pages (`lock.html`); no SPA renders before auth, and that rule stays. — Sign-in, invitation and set-password pages share the lock card (the location line is the browser's own address, filled by the page: nothing from the request is echoed; tokens stay in the path, never in the page). The v1 pages were already gone; their `auth.*` and `workspaceCreate.*` messages are removed.
- [x] Forward-auth refusal (R5b): behind an SSO proxy, a page request whose proxy identity matches no account, cannot be auto-created, or is disabled gets a 403 JSON `{ error }` from the gate today; serve a readable page for it (binary-side, like `lock.html`, since the SPA never renders before auth). — `Prompt::Refused`: one page for every reason (it names no account); API calls keep the JSON 403 (`tests/forward_auth.rs`).
- [x] Onboarding in team mode adds the vault through `PUT /api/admin/vaults/{id}` `{ path, contentRoots?, git?, gitInit? }` (admins; the folder is created, served at once). — Plus `name`. The vault routes now serve every mode (`team::vault_routes`): the solo owner adds vaults too (PRD-044 § Vault switcher: "Add vault… (solo owner, admins)"); an open instance with `FLUFFMIND_ALLOW_OPEN=1` gets 403 (`tests/solo_lock.rs`).
- [x] Onboarding: existing folder / new empty folder / Git remote, name, path, snapshot mode (options disabled with a reason when no `git`); opens the new vault. Replaces the auto-opening `WorkspaceCreateDialog`. — `pages/onboarding.vue`; `/` with no vault opens it. An empty path means next to the first vault (shown as the placeholder). `GET /api/session` says `git`; without it the snapshot options are disabled and the help line says why. **Git remote is disabled** ("Cloning a repository: not available yet"): the binary cannot clone, [[ui-redesign-onboarding-git-clone]].
- [x] A11y: labels on every field, errors linked with `aria-describedby` + `aria-invalid`, focus on the first field (no other autofocus), lockout message `aria-live="polite"`, `autocomplete` set (`current-password`, `new-password`, `username`).
- [x] `cda-design-loop` at 375/768/1440 on the PIN lock, password lock, a lockout state, sign-in and onboarding, both themes: PASS or PASS_WITH_NITS. — PASS_WITH_NITS (Playwright captures; layout box-for-box equal to the prototype at the three widths, pixel diff 0.15–0.81 %). Nits: the Git remote card is dimmed (deferred), the location line and the forgot-it caption say real things instead of the prototype's sample text.
- [x] Starts only after owner checkpoints 1 and 2 ([[epic-ui-redesign]] § Owner checkpoints).
- [x] **Parity tests**: this card's items and the `lock` and `onboarding` screens in `e2e/parity/status.json` set `done: true` and pass on the `app` target (`pnpm run test:parity --grep @ui-redesign-8-lock-onboarding`, with app instances in the lock modes the tests need: `PARITY_APP_LOCK`); each ticked epic checklist line names its passing test id. Includes `found.fields`, moved here from UI-2 (its test uses the onboarding form and the graph filters of UI-6, merged before this card): build the form from the UI-2 `TextField`, `RadioGroup` and `Checkbox`. `lock.lockout` uses `page.clock`, which fakes the browser's time only: the R4b lockout is counted by the server, so the app target needs a server-time hook (test-only clock or a short lockout setting) or real waits for that test. — Projects `app-pin` and `app-password` (folds in [[ui-redesign-shell-footer-lock-test]]: `shell.footer` done, `palette.commands` part `pin`). `lock.lockout` waits the 30 s for real on its own PIN instance (`@mutates`); it now asserts the binary's limits (30 s, then each further failure doubles it), and the prototype follows them (it had 15 s, then 5 more tries).
- [x] **No silent deferral**: anything in this card's prototype reference that is not shipped has a new card linked from [[epic-ui-redesign]] § Deferred work; review blocks otherwise. — [[ui-redesign-onboarding-git-clone]]; the PIN length note for UI-9 in § Deferred work.

Also folded in (UI-7 review nits): a board move is said in a live region and a card moved from its menu keeps the focus on its own `⋯`; leaving a board whose Markdown YAML does not parse asks first (in-app dialog; the browser's prompt on tab close).
