---
title: "feat(web): lock screen, sign-in and first-vault onboarding"
status: in-progress
priority: P1
updated: 2026-12-08
blocked_by: [rust-core-r4a-spa-front-door, rust-core-r4b-solo-lock, ui-redesign-0-parity-suite, ui-redesign-3-app-shell]
---

Slice UI-8 of [[../../prd/PRD-044-ui-redesign|PRD-044]] (size **M**). Epic: [[epic-ui-redesign]].

## Goal

The full-screen flows from wireframes 6 and 8: solo lock (PIN or master password), team sign-in, and adding the first vault.

## Prototype reference

Match the prototype lock screens (Prototype controls → Lock / sign-in: PIN, Password, Team login), a wrong attempt, the lockout countdown, and `#/onboarding` (empty and with the name error), in solo and team mode. Parity items: [[epic-ui-redesign]] § Lock, sign-in, onboarding. The `cda-design-loop` pass compares these states with the app at 375/768/1440, both themes.

## Acceptance

- [ ] Lock: PIN as 6 one-digit fields (`inputmode="numeric"`, paste fills all, auto-submit) or a password field with show/hide; lockout message with a live countdown from the R4b API; nothing else renders before unlock.
- [ ] Sign-in (`users` mode, after R5a): email + password, "ask an admin for an invitation link"; `login.vue`/`signup.vue` and GitHub buttons removed. R5a API: `POST /login` `{ email, password }` (401 wrong, 403 disabled, 429 + `Retry-After`), `POST /logout`, `GET /api/session` (`{ mode, user? }`); invitation accept `GET|POST /invite/{token}` `{ name, email, password }` (410 used/expired; 400 for any refused form, a taken email included, so the link reveals no account). Until this card lands, the binary serves its own sign-in and invitation pages (`lock.html`); no SPA renders before auth, and that rule stays.
- [ ] Forward-auth refusal (R5b): behind an SSO proxy, a page request whose proxy identity matches no account, cannot be auto-created, or is disabled gets a 403 JSON `{ error }` from the gate today; serve a readable page for it (binary-side, like `lock.html`, since the SPA never renders before auth).
- [ ] Onboarding in team mode adds the vault through `PUT /api/admin/vaults/{id}` `{ path, contentRoots?, git?, gitInit? }` (admins; the folder is created, served at once).
- [ ] Onboarding: existing folder / new empty folder / Git remote, name, path, snapshot mode (options disabled with a reason when no `git`); opens the new vault. Replaces the auto-opening `WorkspaceCreateDialog`.
- [ ] A11y: labels on every field, errors linked with `aria-describedby` + `aria-invalid`, focus on the first field (no other autofocus), lockout message `aria-live="polite"`, `autocomplete` set (`current-password`, `new-password`, `username`).
- [ ] `cda-design-loop` at 375/768/1440 on the PIN lock, password lock, a lockout state, sign-in and onboarding, both themes: PASS or PASS_WITH_NITS.
- [ ] Starts only after owner checkpoints 1 and 2 ([[epic-ui-redesign]] § Owner checkpoints).
- [ ] **Parity tests**: this card's items and the `lock` and `onboarding` screens in `e2e/parity/status.json` set `done: true` and pass on the `app` target (`pnpm run test:parity --grep @ui-redesign-8-lock-onboarding`, with app instances in the lock modes the tests need: `PARITY_APP_LOCK`); each ticked epic checklist line names its passing test id. Includes `found.fields`, moved here from UI-2 (its test uses the onboarding form and the graph filters of UI-6, merged before this card): build the form from the UI-2 `TextField`, `RadioGroup` and `Checkbox`. `lock.lockout` uses `page.clock`, which fakes the browser's time only: the R4b lockout is counted by the server, so the app target needs a server-time hook (test-only clock or a short lockout setting) or real waits for that test.
- [ ] **No silent deferral**: anything in this card's prototype reference that is not shipped has a new card linked from [[epic-ui-redesign]] § Deferred work; review blocks otherwise.
