# ADR-025 — Remote servers through the local binary (proxy + per-device credential)

- **Status**: accepted (owner, 2026-12-08: decisions R1–R4 and Q1–Q8 in [[../prd/PRD-045-remote-servers|PRD-045]] § 2 and § 9)
- **Date**: 2026-12-08
- **Tags**: #architecture #auth #desktop #security
- **PRD**: [[../prd/PRD-045-remote-servers|PRD-045]] · Board: [[../board/epic-remote-servers|epic-remote-servers]]
- **Amends**: [[ADR-021-rust-core-single-binary|ADR-021]] § 5 (a session can also be a per-device bearer credential; a solo instance can hold credentials for other servers)
- **Amended by**: [[ADR-034-agents-through-fluffmind-single-git-writer|ADR-034]] § 6 (owner D5, 2026-12-15; card A10): § 3 (the device credential also opens the agent routes of a vault whose agent access is on), § 8 (`api` 2) and § 9 (the desktop relays its agents' calls to a remote vault)
- **Amended for the Android app only by** (proposed): [[ADR-037-android-library-over-jni|ADR-037]] § 12 (maintainer
  2026-12-30, PRD-055 O28): § 7's "no note content is cached" admits one thing there, the text of an unsaved edit
- **Unaffected**: [[ADR-011-agent-tokens-and-cli|ADR-011]] (agent tokens and MCP stay per server), [[ADR-024-github-vault-deploy-keys|ADR-024]]

## Context

ADR-021 made one binary for the laptop (solo, loopback) and the server (solo password or team,
behind HTTPS). The owner wants the laptop app to show the vaults of one or more remote FluffMind
servers in the same vault switcher, read and write live, signed in with the remote password, with
no offline cache (R1a, R2b, R3a, R4). What exists:

- The SPA names the vault of every UI call: `/api/<path>?vault=<id>` (`vaultApi`,
  `useVaultRoute.ts`), plus `/api/vaults/<id>/prefs/pins`; live updates come from
  `GET /api/events?vault=<id>` (SSE). Saves carry `expectedContentHash`; a stale save is a 409.
- The server's `gate` (`server.rs`) accepts a session cookie, the `FLUFFMIND_CORE_TOKEN` bearer
  or (agent routes only) an agent token. It never grants CORS; every write must be JSON.
- Sessions live in table `session` of `fluffmind.db` (30-day TTL, `public_id`, user agent,
  `last_seen_at`); every revoke path (sign-out, revoke-all, admin sign-out, password or lock
  change, disabled account) ends rows there. Logins go through per-account, per-client and
  global limiters.
- The server crate has no HTTP client yet; `reqwest` 0.13 with rustls is already in `Cargo.lock`
  (through the frozen daemon's dependencies).

## Decision

1. **The local server is the only client of a remote.** The browser talks to the local binary
   (loopback) only. The local binary forwards a fixed allowlist of UI vault routes to a
   registered remote origin. No CORS, no remote cookie, no remote origin in the browser.
2. **A remote vault's local id is `<server>~<vault>`.** `~` is outside the vault id alphabet
   (`config::is_valid_id`) and unencoded by `encodeURIComponent`: no collision with a local id,
   no SPA routing change (`/v/dedibox~notes/n/…`). The local server splits on the first `~`,
   validates both halves, and rewrites `?vault=` (and the pins path, and `workspaceId` in relayed
   SSE events).
3. **Sign-in = the remote's own `/login`, asking for a device credential.** `POST /login` with an
   extra `device` name answers `{ token, api, version }` in the body instead of a cookie. The
   token (`fm_device_…`) is a `session` row of kind `device` (90 days idle expiry, renewed on use,
   and at most 1 year from sign-in (PRD-045 Q4, Q7); label = device name; a solo server lists and
   revokes them one by one, Q6), so every existing revoke path and the member's session list cover it, and
   the browser login's limiters and lockouts apply unchanged. The remote accepts it only as
   `Authorization: Bearer` and only on the proxied allowlist (+ `/api/vaults`, `/api/session`,
   `/logout`): admin, account, lock, session-management, agent-token and `/core/v1` routes answer
   403 to a device credential, whatever the account's role. **Amended (ADR-034 § 6, card A10):**
   it also opens `/api/agent/*` (never `/api/mcp`, never the agent-token routes) with
   `?vault=<id>` while that vault's agent access is on there (`agent_vault`), as its account: the
   solo owner writes, a team member gets their role on the vault, at most `write`; agent access
   off is `403 agent-off`, a revoked device `401`. Writes made through it are agent writes (a
   log line, SSE `agent: true`). This scoping is new code in solo mode:
   today the solo gate never classifies routes (`need` only feeds team `authorize`), so the gate
   applies the device allowlist in both modes. A revoke ends the device's open event streams at
   once (today `delivery` never ends a solo stream, and a team stream only through its member
   lookup).
4. **The password is never stored.** It passes browser → local (loopback) → remote (HTTPS) once.
   The local binary stores the device credential, the origin, the account email, the API version
   and the last vault list (metadata only, PRD-045 Q1) in its own `fluffmind.db` (0600; ADR-021 § 6:
   what the app writes, not the hand-edited `fluffmind.toml`, which people copy and commit). Never
   logged, never sent to the browser. The credential is stored **in plain** (the local binary must
   present it), which breaks a property `fluffmind.db` has today: "a copy of the database opens
   nothing" (`auth.rs` `token_key`, every session, invitation and agent token stored as SHA-256).
   A copy or backup of the local data dir now opens each remote until the device is revoked there;
   the docs say so. OS keychain storage later removes it from the file.
5. **Only a solo instance bound to loopback, without `FLUFFMIND_ALLOW_OPEN=1`, can register
   remotes** (`/api/remotes`, owner only). A team, network-bound or `ALLOW_OPEN` instance answers
   404: a public server must not relay to other servers, and `ALLOW_OPEN` turns the loopback
   `Host` check off (`gate`), so a DNS-rebinding page could reach the stored credentials. On top
   of that, `/api/remotes*` and every proxied call require a loopback `Host` whatever the lock,
   and answer 403 to `Sec-Fetch-Site: cross-site`.
6. **Transport rules** (one `reqwest` 0.13 client per remote; certificates checked by
   `rustls-platform-verifier`, reqwest's default, i.e. the OS trust store — chosen over bundled
   web PKI roots so a CA the user installed in the OS on purpose works, consistent with PRD-045 Q3;
   there is no in-app exception):
   - HTTPS required, except a literal loopback IP (`127.0.0.0/8`, `::1`: an SSH tunnel). The name
     `localhost` is refused (its resolution belongs to the hosts file). No invalid-certificate
     switch.
   - Redirects never followed (a 3xx is an error naming the target host): this also detects an SSO
     proxy in front of the remote.
   - Only registered origins (scheme, host, port; no path, user info or query). Upstream URLs are
     built from validated segments; note ids keep the remote's own path guards.
   - Never forward the local `Cookie`, `Authorization`, `Host`, `X-Forwarded-*`; never return a
     remote `Set-Cookie`.
   - Limits: body ≤ 16 MiB (`BODY_LIMIT`), response ≤ 32 MiB, connect 5 s, call 30 s, login 10 s,
     ≤ 8 calls in flight per remote (event streams not counted); ≤ 16 event streams per remote,
     SSE idle 90 s, SSE event ≤ 64 KiB.
7. **Status, not cache.** Each remote is `online`, `offline` (connect error, timeout, 5xx from a
   proxy), `signed-out` (a remote 401: the credential is dropped, no retry) or `incompatible`
   (API version). Any `401` to a probe drops the local credential, including one from a
   basic-auth proxy in front of the remote: the remote's device row then stays live until its
   idle expiry (90 days) or a revoke there, since a dropped credential cannot sign itself out.
   A remote `401` is answered to the SPA as `502 { reason: "signed-out" }` (a 401
   would look like the local lock); an unreachable remote as `502 { reason: "offline" }`. Remote
   403 and 409 pass through. No note content is cached (R3a). Live updates must survive an
   outage: an HTTP error ends an `EventSource` for good (it only retries a dropped 200 stream),
   so the SPA's `useVaultInvalidate` reconnects itself with backoff once the source is closed.
8. **API version handshake.** `/health` answers `{ ok, api, signIn }`; the device login and the
   status probe answer `api`. The local binary proxies only to the same `api` (starts at 1). A
   breaking change to a proxied route bumps it; the allowlist and the constant live together.
   `api` is 2 since card A10 (the device allowlist gained the agent routes): a remote at 1 is
   `incompatible`, never relayed to.
9. **MCP stays per server; agents reach a remote vault through the desktop** (amended by
   ADR-034 § 6, owner D5, card A10; was "MCP and agents stay per server"). The local MCP never
   sees remote vaults. A local agent token may name `<server>~<vault>` when that vault is in the
   server's stored list; Settings → Agents' switch on that row mints it (never an agent's call).
   Its `/api/agent/*` calls are relayed like UI calls (§ 6–7: the device credential, `?vault=`
   from the token, never from the caller's query; a read token's changes stop locally, the only
   place its scope is enforced: the remote sees the device's role, not the token's; the
   remote's 401 is `502 signed-out`, no answer `502 offline`), and the relayed `workspace` names
   the local id. Removing the server revokes its vaults' local agent tokens and access rows and
   their command-line entries (a server added again under the same id revives none). So the user
   keeps one secret per server and revoking the laptop revokes its
   agents.

## Alternatives considered

| Alternative | Why rejected |
| ----------- | ------------ |
| Browser calls the remote directly (CORS + remote cookie) | Needs CORS on every server, third-party cookies (`SameSite=Strict` today), and a second origin's session in the browser. Owner chose R1a. |
| Paste a token created on the remote's web UI | Owner chose R2b (password from the app). Kept as a possible later path for SSO servers. |
| Store the password (keychain or file) and log in again on expiry | A stolen laptop would leak the server password; a device credential is revocable and scoped. |
| Reuse the 30-day browser session cookie as-is | Expires under a regularly used app; gives admin and account routes; cannot be told apart from a browser for scoping. |
| Reuse agent tokens (`fm_agent_…`) | Per-vault, made for MCP/REST tools, capped differently; the UI routes do not accept them. |
| A new `device` table instead of a session kind | Every revoke path and the session list would need a second copy. |
| Remote list in `fluffmind.toml` (`[[remotes]]`) | The credential cannot live there, and splitting one record across two files adds a sync problem for no hand-edit need. |
| Prefix ids with `:`, `@` or `/` | `:` and `@` are percent-encoded by `encodeURIComponent` (noisy URLs); `/` breaks `/v/<vault>/…` routing. |
| Local cache / offline copy of remote notes | Owner R3a; it is the mesh's job, frozen (ADR-021 § 8). |
| Proxy MCP to remotes | Bypasses the remote's agent-token management and its issuer cap. |

## Consequences

- **Positive**: one window for local and remote vaults; no server-side CORS or cookie change; the
  remote keeps sole authority over roles, guards and limits; revoking a laptop is the existing
  "sign out session" action.
- **Negative**: every remote call costs a loopback hop plus the WAN; the local binary gains an
  HTTP client (binary size) and a streaming proxy; remote vault settings stay on the remote's
  own web UI; forward-auth servers are not reachable in v1; the local `fluffmind.db` (and its
  backups) now holds live credentials in plain.
- **Constraint**: a remote must run a release with RS1 before the laptop can add it. The proxied
  route allowlist is a contract: shapes change only with an `api` bump. `tests/solo_lock.rs` and
  `tests/team_mode.rs` list the new routes and the device-credential refusals.

## References

- `crates/fluffmind-server/src/server.rs` (`gate`, `need`, `requested_vault`, `BODY_LIMIT`),
  `auth.rs` (`Store::create_session_if`, `SESSION_TTL`, limiter), `team.rs` (`login`,
  `change_password` → `end_sessions`), `api.rs` (`events`)
- `apps/web/app/composables/{useVaultRoute,useVaults,useVaultInvalidate,useNoteAutosave}.ts`
- [[../board/epic-remote-servers|epic-remote-servers]] (slices RS1–RS6)
