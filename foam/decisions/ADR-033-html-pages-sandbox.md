# ADR-033 — Vault HTML runs sandboxed on the app origin

- **Status**: proposed
- **Date**: 2026-12-14
- **Tags**: #architecture #security
- **PRD**: [[../prd/PRD-051-html-pages-and-sharing|PRD-051]] · Board: [[../board/epic-html-pages|epic-html-pages]]
- **Research**: [[../research/html-pages-and-sharing|HTML pages and sharing]] § A.3, § A.5, § Decisions (maintainer H1a–H14a, 2026-12-14)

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
host-only. It is not sent on the frame's subresources, and script cannot read it.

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

`connect-src https:` allows `fetch` to any `https:` URL. It does not allow `http:`. It does not
grant the session. The page still has no access to the vault API: no `allow-same-origin`, no
cookie on the opaque document, no bearer in the URL, no bridge in the viewer slice. When the app
itself is served over `https`, this CSP does not block an unauthenticated request to that host;
the request still does not carry the session. H4b's recorded consequence: a page can send its own
text, and later bridge-granted data, to any host.

A meta CSP in the file can only add restrictions.

### What the page can reach

- Its own inline script and style, canvas, and form fields read by script.
- Images that are `data:` or `blob:`.
- `fetch` / XHR to `https:` URLs.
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
| Script calls the vault API with the cookie | Cookie is not sent from the opaque document. No bearer in the frame URL. No bridge in the viewer. | An unauthenticated `https` request to the app host is allowed by `connect-src https:` when the app is `https`. It does not carry the session. |
| Page sends its text, or later granted bytes, to another host | Accepted (H4b). | Any `https:` host. CSP has no `navigate-to`; the iframe can also navigate itself. |
| Frame replaces the app or draws a fake lock screen | No top-navigation token. `frame-ancestors 'self'`. A label in the app chrome sits outside the iframe. | The raw URL's address bar is the remaining signal in a normal browser. |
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

### Public link (H10 a+b, H11a, H13a)

Not in the first slice (H9a). When the share card is built:

- 32-byte random token (`random_token`), SHA-256 at rest (`token_key`). Not the file path.
- Read-only. HTML files only. The owner creates it (solo: the owner). No cookie on the response
  (`no Set-Cookie`). `X-Robots-Tag: noindex`. Its own rate limit, not the login counter.
- Unknown, expired and revoked answer 404.
- The owner chooses the expiry: default 7 days, up to 30 days, or "until revoked" (no expiry) as
  an explicit choice. "Until revoked" is not the default.
- H10 (a) also: `need()` is `Public` for the link path only, and `gate` marks that path public on
  a solo lock as well as in team mode. Copying the invitation exception would 401 a solo lock.
- Never anonymous write (H11a).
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
  and for anything a later bridge grants. A sandbox regression that adds `allow-same-origin` is
  the session. `localStorage` does not work until the bridge card.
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
