# PRD-045 — Remote servers in the local app

- **Status**: shipped (RS1–RS6, 2026-12-09; approved by the owner's decisions R1–R4 and Q1–Q8, 2026-12-08: § 2 and § 9)
- **GitHub**: none (board: [[../board/epic-remote-servers|epic-remote-servers]])
- **Date**: 2026-12-08
- **Tags**: #product #auth #desktop #remote

## 1. Problem

The same `fluffmind` binary runs in two places: on a laptop (solo, `127.0.0.1`, the "desktop light
mode" of the in-flight desktop work) and on a server (the owner's Dedibox, Docker image on Coolify,
solo password or team mode). Today they are two separate web apps in two tabs, with two sign-ins,
and the laptop cannot show the server's vaults at all. The owner wants one window: local vaults and
the vaults of one or more remote FluffMind servers in the same vault switcher, read and written
live.

## 2. Owner decisions (2026-12-08)

| # | Question | Answer |
| - | -------- | ------ |
| R1 | How do remote vaults reach the local UI? | **a.** The local app (solo, loopback) lists the vaults of one or more remote servers in the **same vault switcher** as local vaults, labelled per server, read + write live. The **local server proxies** to the remote: no cross-origin call from the browser, no remote cookie in the browser. |
| R2 | How does the user authenticate to a remote? | **b.** Sign in with the user's **password on the remote server**, from the app (not a pasted token). |
| R3 | What when a server is unreachable? | **a.** Its vaults show **"offline"**. **No local cache** of notes in v1. |
| R4 | How many servers? | **Several.** |

**Amended for the Android app only** (maintainer, 2026-12-30, [[PRD-055-android-app|PRD-055]] O28; R3 and § 4 are
unchanged on desktop): the text of an unsaved edit of a remote note is kept on the phone until it is saved or
discarded. It is not an offline copy of the server's notes.

Constraint: the desktop-mode PR (no-args run opens a browser, single instance, PWA) is in flight.
This PRD does not depend on its code: everything here works with `fluffmind serve` on loopback.

## 3. Goals

- [x] A local solo instance on loopback can **add a remote server** by URL + password (+ email for a
      team server), and remove it; several servers at once.
- [x] The vault switcher shows **every vault the account can read on each server**, grouped and
      labelled per server, next to the local vaults.
- [x] A remote vault **works like a local one** for notes, folders, tree, search, graph, tags,
      boards, daily notes, pins and live updates (SSE), within the role the remote grants.
      Attachments (PRD-046, later) are read-only there: upload and delete are not relayed yet
      (`foam/board/remote-servers-attachment-writes.md`).
- [x] An unreachable server shows its vaults as **offline**; nothing is lost while editing when the
      connection drops (an unsaved edit stays in the editor and is never silently discarded).
- [x] The **password is never stored**; the local app keeps one revocable per-device credential per
      server.
- [x] The remote keeps **all its own rules**: roles, grants, login rate limits and lockouts, guards,
      the 409 on a stale save.

## 4. Non-goals (v1)

- Offline cache, local copy or sync of remote notes (R3a). Mesh sync stays frozen (ADR-021 § 8).
- MCP and the agent API on remote vaults through the local binary (§ 7 f). Agents use the remote's
  own `/api/mcp` with a remote agent token.
- Managing a remote vault from the local app: grants, invitations, agent tokens, GitHub remote,
  snapshot settings, vault entries. Those stay on the remote's own web UI ("Manage on <server>"
  link).
- Remote servers on a team-mode, non-loopback or `FLUFFMIND_ALLOW_OPEN=1` local instance (a
  public server must not become a relay to other servers; an open instance has no Host check, so
  a DNS-rebinding page could reach the stored credentials).
- Sign-in through forward-auth / SSO proxies (§ 7 b), OIDC, OS keychain storage (later).
- Cross-server links, search, graph or moves (a wikilink resolves inside its own vault only).
- A native GUI shell (vision non-goal stays).

## 5. Users & scenarios

| Persona | Scenario |
| ------- | -------- |
| Owner, laptop + Dedibox | Runs the laptop app, adds `https://notes.example.org` with the server password. The switcher shows "This computer" (2 vaults) and "Dedibox" (3 vaults). Edits a Dedibox note; the browser tab on the Dedibox updates live. |
| Team member | Adds the team server with email + password. Sees only the vaults granted to them; a `read` vault opens read-only. |
| Owner on a train | Dedibox unreachable: its vaults show "offline", local vaults work. An edit in progress keeps its text and says "Offline — not saved"; it saves when the server is back (or answers the usual conflict if the note changed meanwhile). |
| Owner, lost laptop | Signs out "Laptop (FluffMind app)" from the server's Settings → Sessions (team), or from Settings → Security → Devices (solo, Q6): the laptop's credential stops working at once, open live streams included. |

## 6. Requirements

### Functional

- [ ] **Remote side (any v2 server that ships RS1):** `POST /login` accepts an optional `device`
      name and answers a bearer **device credential** in the JSON body instead of a cookie. Same
      limiter, lockouts and global ceilings as the browser login. A device credential is a
      session row (kind `device`): listed in a member's sessions, ended by sign-out, revoke-all,
      admin sign-out, a disabled account, a password or lock change. It is accepted only as
      `Authorization: Bearer fm_device_…` and only on the UI vault routes (allowlist), never on
      admin, account, lock, session, agent-token or `/core/v1` routes. A revoke also closes the
      device's open event streams at once.
- [ ] `/health` answers `{ ok, api, signIn }` (`api`: remote API version; `signIn`:
      `email-password` | `password` | `pin` | `none`) so the app knows what to ask.
- [ ] **Local side:** a server registry (`/api/remotes`): add (probe, sign in, store), rename,
      sign in again, remove (best-effort `POST /logout` on the remote, then forget it).
- [ ] Remote vaults appear in the local `GET /api/vaults` with an id `<server>~<vault>`, the
      server's id and name, the remote role and a status (`online`, `offline`, `signed-out`,
      `incompatible`).
- [ ] The local server forwards every UI vault call (`/api/<path>?vault=<server>~<vault>` and
      `/api/vaults/<server>~<vault>/prefs/pins`) to `<origin>/api/<path>?vault=<vault>` with the
      device credential, and relays `/api/events` with the vault id rewritten. Live updates
      resume by themselves after the remote (or the connection) comes back.
- [ ] `/api/remotes*` and every proxied call answer 403 to a non-loopback `Host` (whatever the
      lock) and to `Sec-Fetch-Site: cross-site`.
- [ ] A remote `401` never reaches the SPA as a `401` (that would look like the local lock): it
      becomes `502 { reason: "signed-out" }`; an unreachable server `502 { reason: "offline" }`.
- [ ] UI: switcher grouped per server with status; Settings → Servers (add, rename, sign in
      again, remove); an offline page for an offline vault; editor and board banners for an
      unsaved offline edit; i18n EN/FR; `DESIGN.md` tokens.

### Non-functional

- [ ] HTTPS only, except a literal loopback IP origin (`127.0.0.0/8`, `::1`: an SSH tunnel;
      the name `localhost` is refused, its resolution is not ours). Certificates validated by
      the OS trust store (`rustls-platform-verifier`, reqwest 0.13's default), no "accept
      invalid" switch. No redirect followed.
- [ ] Only registered origins are ever contacted; upstream paths come from an allowlist, never
      from the client.
- [ ] Limits: request body ≤ 16 MiB (the server's own `BODY_LIMIT`), response ≤ 32 MiB, connect
      5 s, call 30 s, login 10 s; ≤ 8 calls in flight per server, **event streams not
      counted**; ≤ 16 event streams per server, SSE idle 90 s, event ≤ 64 KiB.
- [ ] `GET /api/vaults` never waits more than 2 s on remotes (cached status, refreshed in the
      background).
- [ ] The credential is stored in the local `fluffmind.db` (0600, data dir 0700), never logged,
      never sent to the browser.

## 7. Topics the owner asked to settle (with the recommendation taken)

**a. What R2b stores locally.** The password goes once from the browser to the local server
(loopback) and from there once over HTTPS to the remote's `/login`; it is never written anywhere.
The remote answers a long-lived, revocable **per-device credential** (a session row of kind
`device`, 90 days idle expiry, renewed on use, and at most 1 year from sign-in: Q4, Q7). The local
server stores it in `fluffmind.db` (0600), plain because it must present it (a hash would be
useless). That breaks a property the file has today ("a copy of the database opens nothing",
`auth.rs` `token_key`): a copy or backup of the local data dir now carries a live credential for
each remote. The docs say so, and the cure is the remote's revoke (Settings → Sessions in team
mode, the device list of Q6 in solo mode). OS keychain: later, behind the same store interface.

**b. Which remote modes.**

| Remote mode | v1 | Sign-in |
| ----------- | -- | ------- |
| Team (`users`) | yes | email + password; the device credential is that account, its grants apply |
| Solo password | yes | password; the device credential is the owner |
| Solo PIN | yes, loopback IP origin only | a PIN server binds loopback only, so this is the SSH-tunnel case |
| Open (`none`) | no | the app says "this server has no lock: set a password on it first" |
| Forward-auth (SSO proxy in front) | no | the proxy redirects the app's calls to the SSO page; the app detects the redirect or HTML and says so (Q2) |
| Accounts created by forward-auth (`auto_create`) | no password | an admin sends a set-password link, then they sign in as a team account |

**c. Transport safety.** HTTPS required except a literal loopback IP (`127.0.0.0/8`, `::1`;
not `localhost`); certificates checked against the OS trust store (a certificate the user
installed there is trusted, nothing else; no in-app exception); no redirect (a 3xx is an error
naming the target host);
only registered origins (scheme + host + port, no path, no user info); upstream URL built from
validated segments (vault ids pass `is_valid_id`); local `Cookie`, `Authorization`, `Host` and
`X-Forwarded-*` never forwarded, remote `Set-Cookie` never returned; limits as in § 6. On the
local side, `/api/remotes*` and the proxy require a loopback `Host` even on a locked instance,
refuse `Sec-Fetch-Site: cross-site`, and the feature is off on an `ALLOW_OPEN` instance (Q8).

**d. What the remote must allow.** No CORS change (the browser never calls it). The device login
goes through the remote's `/login` code path, so its per-account, per-client and global limits and
lockouts apply unchanged; the local app never retries a failed sign-in by itself and stops using a
credential at the first `401`. The remote must run a version that ships RS1 (API version 1).

**e. Ids and collisions.** A remote vault's id in the local app is `<server>~<vault>`. `~` is not
allowed in a vault id (`config::is_valid_id`) nor encoded by `encodeURIComponent`, so it never
collides with a local id and keeps clean URLs: `/v/dedibox~notes/n/ideas`. Server ids follow the
vault id rules. `useVaultRoute`, pins and the "last vault" memory work unchanged on that string.

**f. MCP and agents.** Out of v1. The local MCP (`/api/mcp`, `fluffmind mcp`) and agent API see
local vaults only. Proxying would let a local token act on a remote vault outside the remote's
token management and its per-issuer cap. Agents that need a remote vault use the remote's MCP
with a remote agent token.

**g. Version compatibility.** `/health` and the device login answer `api` (starts at `1`). The
local app accepts the same `api` only; otherwise the server shows `incompatible` with "Update
<server>" or "Update this app". Any breaking change to a proxied route's shape bumps `api`
(the proxied route allowlist and the constant sit together, with a test).

## 8. Related project memory

- ADRs: [[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]] (this feature),
  [[../decisions/ADR-021-rust-core-single-binary|ADR-021]] (auth modes, storage split),
  [[../decisions/ADR-011-agent-tokens-and-cli|ADR-011]] (agent tokens stay per server)
- PRDs: [[PRD-043-rust-core|PRD-043]] (binary, modes), [[PRD-044-ui-redesign|PRD-044]] (switcher,
  `/v/<vault>/…` URLs, Settings)
- Product: [[../product/vision|Vision]] (no native GUI), [[../architecture/refactor-direction-2026-12|Refactor direction 2026-12]]
- Code: `crates/fluffmind-server/src/server.rs` (`gate`, `need`, `requested_vault`), `auth.rs`
  / `team.rs` (`login`, session table, limiter), `apps/web/app/composables/useVaults.ts`,
  `useVaultRoute.ts`, `useVaultInvalidate.ts`, `useNoteAutosave.ts`

## 9. Follow-up decisions (owner, 2026-12-08: Q1–Q8 = yes, every recommendation taken)

| # | Question | Decision |
| - | -------- | -------- |
| Q1 | Remember a server's vault list while offline? | **Yes.** Id, name and role per vault in the local `fluffmind.db` (metadata only, no note content), so each vault of an unreachable server shows "offline". |
| Q2 | Forward-auth (SSO proxy) servers? | **Unsupported in v1**, with a clear message. The owner's own server does not use forward-auth. Revisit only on a real need (a proxy bypass rule for `/health`, `/login` and bearer calls, or a "device link" made on the remote's web UI). |
| Q3 | `http://` to a LAN address, or a self-signed certificate? | **No `http://`** except a literal loopback IP, **no in-app certificate exception.** A certificate the OS trusts is trusted (a self-signed one works once the user installs it in the OS store); otherwise HTTPS with a public certificate or an SSH tunnel. |
| Q4 | Device credential idle expiry? | **90 days without use**, renewed on each use, ended by every revoke path of § 6. |
| Q5 | Require a local lock before adding a server? | **No.** Settings → Servers shows a hint to set a PIN. |
| Q6 | A device list on solo servers? | **Yes.** RS1 adds `GET /api/devices` and `DELETE /api/devices/{id}` for the solo owner (device rows only) and a list in the remote's Settings → Security, so one laptop is revoked without changing the password. |
| Q7 | An absolute lifetime on top of the idle expiry? | **Yes, 1 year from sign-in**; then the app shows "signed out" and asks for the password again. |
| Q8 | Refuse remotes on a `FLUFFMIND_ALLOW_OPEN=1` instance? | **Yes.** The feature is off there (404), on top of the loopback-`Host` rule of § 7 c. |

## 10. Success metrics

- Add a server in ≤ 3 steps (URL, password, Add) and see its vaults in the switcher.
- A note saved on the laptop shows in an open browser on the server in ≤ 2 s (SSE).
- Revoking the device on the server stops the laptop's next call (`signed-out`), no retry loop.
- An offline server never blocks the local vaults (switcher answers in ≤ 2 s).

**Measured (RS6, 2026-12-09)** by `e2e/parity/remote.spec.ts` (CI job `parity-ui`, app target),
two debug binaries on loopback (the remote origin is `http://127.0.0.1:<port>`, the SSH-tunnel case),
three runs each:

| Metric | Result |
| ------ | ------ |
| Add a server | 3 steps: address, password (plus the email a team server asks for), Add; its vaults then list under its name (RS5 test). |
| Laptop save → server's open page | 5–10 ms from the laptop's "Saved" to the server tab's sidebar showing the new title; the test fails past 2 s. The way back (server save → laptop) is held to 2 s too. |
| Device revoked on the server | the laptop's next save is `signed-out`: the edit stays, "Signed out of Dedibox — not saved", no request retries it (a focus only asks `GET /api/remotes`); Sign in again, then it saves. |
| Offline server | `GET /api/vaults` answers in < 2 s with the remote stopped (asserted), local vaults keep working; an edit made meanwhile saves once the server is back, or is the usual 409 if the note changed there. |

Not measured here: a WAN link and a real certificate (the owner's laptop against the Dedibox,
epic acceptance).

## 11. Implementation pointer

Slices on the board: [[../board/epic-remote-servers|epic-remote-servers]] — RS1 device login
(remote side) → RS2 server registry (local) → RS3 proxy of vault calls → RS4 event relay and SSE
reconnect → RS5 switcher and Settings UI → RS6 offline edits, e2e and docs. No separate plan file:
each card carries its acceptance and guard tests.
