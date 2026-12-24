# ADR-033 — Vault HTML runs sandboxed on the app origin

- **Status**: accepted (maintainer 2026-12-17)
- **Date**: 2026-12-14 (H15b added 2026-12-15)
- **Plan**: [[../plans/PLAN-051-html-pages|PLAN-051]]
- **Tags**: #architecture #security
- **PRD**: [[../prd/PRD-051-html-pages-and-sharing|PRD-051]] · Board: [[../board/epic-html-pages|epic-html-pages]]
- **Research**: [[../research/html-pages-and-sharing|HTML pages and sharing]] § A.3, § A.5, § Decisions (maintainer H1a–H14a, 2026-12-14; H15b, 2026-12-15)

## Context

The maintainer wants a vault `.html` file to run (inline script and style) without the page
taking the FluffMind session, and later a public read link. ADR-026 already serves seven passive
types with `Content-Security-Policy: … sandbox` and no `allow-scripts`. That route must not grow
HTML. ADR-021 is one binary and one port. ADR-027 loads only the app origin in the desktop
window, in any frame.

The maintainer chose the app-origin double sandbox (H1a) on 2026-12-14. A second origin is not
this decision.

## Decision

### Isolation (H1a, H5b)

Serve the file from the app origin (`Need::Ui(Read)` for the signed-in viewer). The SPA shows it
in an iframe. The iframe attribute and the response CSP name the same sandbox, so forgetting one
of them still leaves the other:

```
sandbox="allow-scripts allow-forms allow-downloads"
```

`allow-same-origin` is absent from both. Also absent: `allow-popups`,
`allow-popups-to-escape-sandbox`, `allow-top-navigation`,
`allow-top-navigation-by-user-activation`, `allow-modals`. The iframe sets `allow=""` so camera,
microphone, geolocation and payment stay off.

The document origin is opaque (`"null"`). The session cookie is `HttpOnly; SameSite=Strict` and
host-only. Script cannot read it. A fetch the page starts does not send it: an opaque origin is
not same-origin with the app, and that check comes before SameSite. `credentials: "include"` is
also cookieless, because `SameSite=Strict` treats an opaque initiator as cross-site. The
navigation that loads the frame, started by the parent, is same-site and can send `fm_session`;
the page still cannot read it.

### Response CSP

The directive list is research § A.3, with two adjustments: H4b replaces `connect-src 'none'`
with `connect-src https:`, and H5b adds `allow-downloads` to the sandbox token. Nothing else in
that list changes. `img-src` stays `data: blob:` (a remote image does not load). `script-src`
stays `'unsafe-inline'` (no external script). `form-action` stays `'none'` (script may read
fields; a native POST does not navigate).

```
Content-Security-Policy: sandbox allow-scripts allow-forms allow-downloads; default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; connect-src https:; form-action 'none'; base-uri 'none'; object-src 'none'; worker-src 'none'; frame-ancestors 'self'
```

Same response, from research § A.5 (not overridden): `Content-Type: text/html; charset=utf-8`,
`X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, `Cross-Origin-Resource-Policy: same-origin`.

`connect-src https:` allows `fetch` to any `https:` URL, including this server when the app is
served over `https`. It does not allow `http:` (so on `http://127.0.0.1` the CSP does block the
app host). It does not grant the session. An opaque-origin fetch to the app carries no cookie
(opaque origin, before SameSite). CORS only hides the body: this server sends no
`Access-Control-Allow-Origin`, so script cannot read the response, and the request is still sent,
unauthenticated. Anything already open on that server is reachable — `/health`, the PWA files,
public links. A credentialed vault API call is not: no `allow-same-origin`, no cookie on that
fetch, no bearer in the URL, no bridge in the viewer slice. A JSON POST needs a preflight this
server never grants, so that POST is not sent. H4b's recorded consequence, which stands: a page
can send its own text, and later bridge-granted data, to any `https:` host. H4b stays on public
pages too.

A meta CSP in the file can only add restrictions.

### What the page can reach

- Its own inline script and style, canvas, and form fields read by script.
- Images that are `data:` or `blob:`.
- `fetch` / XHR to `https:` URLs. When the app is `https`, that includes this server, without the
  cookie. Open routes answer. A credentialed vault route does not.
- A download the page starts (`allow-downloads`). A download is not a network send.

### What the page cannot reach

- The parent DOM, `fm_session`, or the app's `localStorage`. `parent` access throws. Browser
  `localStorage` in the opaque document does not work. Later storage is H6b, not this.
- The vault API with the user's credential.
- External scripts, plugins (`object-src`), workers, and a `<base href>`.
- Popups, top navigation, and modals.
- A service worker on the app origin (`worker-src 'none'`; an opaque document cannot take the
  app's scope).

Runnable HTML is not an attachment. Do not add `.html` to the attachment allowlist and do not
reuse `attachments::CSP`. Containment matches the attachment open path: no symlink, no dot
segment, inside the content roots, `O_NOFOLLOW`, size cap 25 MiB (H8b) counted before the body
is sent. Over the cap: 413, nothing rendered.

The viewer is always on, like attachments. It is not a module (H14a).

### Threats

| Threat | Control | Residual |
| ------ | ------- | -------- |
| Script reads the session or the parent DOM | No `allow-same-origin` on the iframe or the CSP. Opaque origin. HttpOnly cookie. | A change that adds `allow-same-origin` on the app origin removes the sandbox ([HTML spec](https://html.spec.whatwg.org/multipage/iframe-embed-object.html)). A browser test asserts `parent` throws and that the token is absent. A browser bug is a session compromise. Accepted (H1a). A second origin would contain it; it is a non-goal now. |
| Script calls the vault API with the cookie | A fetch the page starts carries no cookie: the origin is opaque, so it is not same-origin with the app, before SameSite. `credentials: "include"` is also cookieless (`SameSite=Strict`, opaque initiator is cross-site). No bearer in the frame URL. No bridge in the viewer. The parent-initiated iframe navigation can send `fm_session`; `HttpOnly` plus the opaque origin means script cannot read it. | CORS only hides the body (no `Access-Control-Allow-Origin`). The request to the app is sent, unauthenticated. Anything open on that server is reachable: `/health`, the PWA files, public links. A JSON POST is not sent (preflight is never granted). On `http://127.0.0.1`, `connect-src https:` blocks the app host. |
| Page sends its own text and, later, bridge-granted data to any `https:` host | Accepted (H4b). `connect-src https:` stays on public pages. | Any `https:` host. CSP has no `navigate-to`; the iframe can also navigate itself. The long-lived public token is not in that data (H15b). |
| Public page runs on the URL that holds the long-lived token | H15b. The page runs at `/s/v/<view id>`, never at `/s/<token>`. The wrapper has no script of the page. Both responses send `Referrer-Policy: no-referrer`. | The wrapper address bar still shows the token, so a visitor can copy it. The spent view id is visible in `location` and can be sent to any `https:` host; it does not open the page again (404). |
| Frame replaces the app or draws a fake lock screen | No top-navigation token. `frame-ancestors 'self'`. A label in the app chrome sits outside the iframe. On a public link the label is the wrapper, and the page is not at `/s/<token>`. | The file URL's address bar is the remaining signal in a normal browser. The public wrapper's address bar holds the long-lived token (H15b). |
| "Open in a new tab" drops the sandbox | The response CSP repeats the sandbox. | None from a missing iframe attribute. |
| Service worker on the app origin | `worker-src 'none'`. Opaque origin cannot claim the app scope. | A document we forgot to sandbox could. The header is the belt. |
| Remote answers a weaker CSP | The local proxy sets this CSP (H13a), as `attachments::safe_headers` does. | The laptop does not trust the remote's headers. |
| Stranger replaces the file | No anonymous write (H11a). | Authenticated write stays the vault `write` role. |

### Why not a second origin now

ADR-026 rejected `files.<host>`: a second hostname on every install (laptop, Coolify, the image)
for files that a `sandbox` CSP can hold. ADR-027 § 4 loads only the app origin, in any frame
(`desktop::route`); another host or port is dropped, so a framed second origin would not load in
the window. ADR-021 is one listen port. This ADR does not amend ADR-026 or ADR-027. Option 1 of
the research does not change `desktop::route`.

### Bridge, later (H2b, H6b)

Not in the viewer slice (H9a). When the bridge card is built:

- The page asks. The parent holds the cookie, checks the grant, reads the vault, and posts the
  result back. The page never sees the cookie.
- Grants are per file (one file the page may read). They are not account ACLs. H12a stands:
  accounts use vault roles; strangers use the public link.
- Public pages (`/s/…`) get no bridge. A visitor must not be able to ask the parent's session
  for notes.
- Reuse the ADR-032 § 6 sketch and the comparison's § 5. Do not invent a second protocol. The
  origin of a sandboxed frame serializes as `"null"`, so the parent accepts a message only when
  `event.source` is that iframe's `contentWindow`. Plugin methods (`fm.call`, WASM exports) are
  not this feature.
- H6b: key-value storage is a bridge method, with a quota in `fluffmind.db`. It is not
  `allow-same-origin` and not the app's `localStorage`.
- Whatever the bridge grants can leave the machine (H4b): the page can `fetch` any `https:` URL,
  or navigate the frame. Say that next to the grant.

### Public link (H10 a+b, H11a, H13a, H15b)

Not in the first slice (H9a). When the share card is built:

- 32-byte random token (`random_token`), SHA-256 at rest (`token_key`). Not the file path.
- Read-only. HTML files only. The owner creates it (solo: the owner). No cookie on the response
  (`no Set-Cookie`). `X-Robots-Tag: noindex`. `Cache-Control: private, no-store`. Failed lookups
  have their own rate limit, not the login counter.
- Unknown, expired and revoked answer 404. A spent or expired view id answers 404 too.
- Rate limits (maintainer, 2026-12-23): per client address (as the login limiter computes it,
  trusted proxies included), 30 views per minute and 10 failed lookups per minute. Over either:
  429 with `Retry-After`. Neither touches the login counters.
- Decided 2026-12-23 (maintainer):
  - Q1: a team link answers 404 while its creator is not an active owner of the vault.
  - Q2: moving, renaming or deleting the page, or a folder that holds it, in the app revokes its
    links. Git, sync and disk changes leave the link on its path.
  - Q3: over the failed-lookup limit the client is blocked entirely, valid links included.
- The owner chooses the expiry: default 7 days, up to 30 days, or "until revoked" (no expiry) as
  an explicit choice. "Until revoked" is not the default.
- H15b (2026-12-15): a public page never runs at a URL that holds the long-lived token.
  `GET /s/<token>` is a wrapper and does not include the page's script. It mints a single-use
  view id, valid 5 minutes: random, stored hashed, bound to that link, consumed on the first
  GET, and dropped when the link is revoked or expires. The wrapper frames `/s/v/<view id>`.
- The page's script can read only that spent id via `location`. H4b stays on the frame
  (`connect-src https:`), so a fetch to any `https:` host cannot leak a working link. Reload is
  a new view from the wrapper. A direct GET of a spent or expired view id is 404. Revoking the
  link kills view ids that are still pending.
- The frame response keeps the full sandbox CSP of this ADR and `Referrer-Policy: no-referrer`.
  The wrapper sends `Referrer-Policy: no-referrer` too, so the token is not sent as `Referer`.
  Both send `noindex` and `no-store`. Minting has a rate limit.
- Tests that card must include: a spent view id is 404; revoking the link drops pending views;
  a browser test reads `location` and `document.referrer` and the frame never contains the token.
- H10 (a) also: `need()` is `Public` for `/s/<token>` and `/s/v/<view id>` only, and `gate`
  marks those two paths public on a solo lock as well as in team mode. Copying the invitation
  exception would 401 a solo lock. Any other path under `/s/` does not fall through to the SPA.
- Never anonymous write (H11a). No bridge on `/s/…`.
- H13a: a remote file is viewed through the local proxy with this CSP. Link creation is not
  relayed and is not available to a device credential. The stranger opens the storing server.
  The app opens a public URL in the system browser, not as the WebView's top frame (ADR-027
  already sends `http(s)` new windows to the system browser).

The research model (§ B.1) is several links per file, so revoking one does not rotate the
others. H10 says "revocable" and does not require a single link. The row lives in
`fluffmind.db` and does not follow a Git or sync copy of the file.

## Amends (when the edit card lands)

This ADR does not amend [[ADR-030-codemirror-markdown-source-view|ADR-030]]. The
`html-pages-edit` PR does (H7b): CodeMirror is no longer "Markdown source view only", and the
ESLint exception list gains that HTML component. The editor stays out of
`packages/editor-blocks`.

## Alternatives considered

| Alternative | Why rejected |
| ----------- | ------------ |
| `srcdoc` only (research option 2) | No response CSP. The SPA sends no CSP today. `desktop::route` does not list `about:srcdoc`. |
| `blob:` URL (option 3) | A blob inherits the creator's origin unless sandboxed. Outside the iframe it runs as the app. The SPA has no CSP. |
| Second port or second hostname now (options 4 and 5) | ADR-026 rejected `files.<host>`. ADR-027 drops any frame that is not the app origin. A second port breaks the one-port image and Coolify. |
| `allow-same-origin` so `localStorage` works | On the app origin that pair removes the sandbox. Storage, if it comes, is the bridge (H6b). |
| Widen ADR-026 so attachments run scripts | That CSP's `sandbox` has no `allow-scripts`, and the sniffer's job is to refuse HTML. |
| Anonymous write | The owner later runs the file (H11a). |
| Folder or file ACLs | H12a. Every vault read would grow a second check. |

## Consequences

- **Positive**: One port, the window, and the remote proxy stay as they are. Forgetting the
  iframe attribute still sandboxes a top-level open. The viewer is useful before any link exists.
- **Negative**: `connect-src https:` makes every page an exfiltration channel for its own text
  and for anything a later bridge grants. A public page can send that text, not a working link
  (H15b): `location` is only the spent view id. A sandbox regression that adds
  `allow-same-origin` is the session. `localStorage` does not work until the bridge card.
- **Constraint**: New routes take a class in `server.rs::need` and rows in `tests/solo_lock.rs`
  and `tests/team_mode.rs`, including the device-route rows. The viewer is `Need::Ui`. Creating
  a link is not `Need::Ui` and is not on `device_route`. A public GET is not a device route.
  Off means a module is absent; this feature is not a module (H14a), so it has no module gate.

## References

- [[../prd/PRD-051-html-pages-and-sharing|PRD-051]] § Decisions
- [[../research/html-pages-and-sharing|Research]] § A.3, § A.5, § B, § Decisions
- [[ADR-026-vault-attachments|ADR-026]] (separate file origin rejected; attachment CSP is not this CSP)
- [[ADR-027-native-desktop-window|ADR-027]] § 4 (`desktop::route`)
- [[ADR-032-plugin-runtime-wasm-components|ADR-032]] § 6 and [[../research/plugin-tech-comparison|plugin technology comparison]] § 5 (bridge sketch, later)
- HTML sandbox escape: <https://html.spec.whatwg.org/multipage/iframe-embed-object.html>
