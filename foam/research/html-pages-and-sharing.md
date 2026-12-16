# HTML pages and sharing — research (2026-12-14)

#architecture #product #security

- **Status**: decided 2026-12-14 (H1a–H14a) and 2026-12-15 (H15b). Maintainer answers are § Decisions below (verbatim). Recorded in [[../prd/PRD-051-html-pages-and-sharing|PRD-051]] and [[../decisions/ADR-033-html-pages-sandbox|ADR-033]] (accepted 2026-12-17). Plan: [[../plans/PLAN-051-html-pages|PLAN-051]]. Cards: [[../board/epic-html-pages|epic-html-pages]].
- **Date**: 2026-12-14
- **Request** (maintainer): (A) open a vault `.html` file and **run** it (inline scripts and styles, a self-contained page; external imports not required), without endangering the FluffMind session. (B) share pages (HTML, maybe notes) publicly (anyone with the link) or with other users, read or write.
- **Read**: [[../decisions/ADR-021-rust-core-single-binary|ADR-021]], [[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]], [[../decisions/ADR-026-vault-attachments|ADR-026]], [[../decisions/ADR-027-native-desktop-window|ADR-027]], [[../decisions/ADR-029-attachments-next-to-notes|ADR-029]], [[../decisions/ADR-030-codemirror-markdown-source-view|ADR-030]], [[../decisions/ADR-031-modules-and-sync-engine|ADR-031]], [[../decisions/ADR-032-plugin-runtime-wasm-components|ADR-032]] § 6, [[plugin-tech-comparison|plugin technology comparison]] § 5, root `DESIGN.md` (no HTML-page pattern there).

## Decisions (maintainer, 2026-12-14)

Dated note. The sentences below are the maintainer's answers, verbatim. Recommendations under § C are not these answers. The same table is PRD-051 § Decisions.

| Id | Answer |
| -- | ------ |
| H1a | served app-origin URL, iframe sandbox without allow-same-origin, same sandbox in the response CSP. |
| H2b | later a postMessage bridge with per-file grants (parent holds the cookie, no bridge on public pages, reuse the ADR-032 sketch). |
| H3a | `.html`/`.htm` vault files, own tree entries. |
| H4b | the page may fetch any `https:` URL (connect-src https:; still no access to the app origin / vault API; consequence recorded: a page can send its own text, and later bridge-granted data, to any host). |
| H5b | allow-scripts, allow-forms and allow-downloads (no popups, no top navigation, no modals). |
| H6b | localStorage-like key-value storage via the bridge (with H2b), quota in fluffmind.db. |
| H7b | CodeMirror HTML mode (amend ADR-030 in the edit card's PR). |
| H8b | 25 MiB cap. |
| H9a | first slice = viewer, sharing after. |
| H10 a+b | public link = 32-byte random token, SHA-256 at rest, revocable, read-only, owner-created, no cookie, noindex, its own rate limit, 404 when expired or revoked; expiry chosen by the owner: default 7 days, up to 30 days, OR "until revoked" (no expiry) as an explicit choice. |
| H11a | never anonymous write. |
| H12a | no grants finer than the vault (accounts use vault roles, strangers the public link). |
| H13a | remote HTML viewed through the proxy with the local CSP; links created only on the storing server, never relayed; public URLs open in the system browser. |
| H14a | always on (not a module). |

H2b's per-file grants are what the later bridge may hand one page. H12a is who may open the vault: accounts keep vault roles, strangers get the public link. They are the two grill questions, not one ACL.

H4b's "no access to the app origin / vault API" is the session and a credentialed call. It is not a network block. The accurate residual is ADR-033's threat rows: an opaque-origin fetch carries no cookie (opaque origin, before SameSite); CORS only hides the body, so the request is sent unauthenticated; `/health`, the PWA files and public links are reachable; the page can send its own text and, later, bridge-granted data to any `https:` host.

### H15b (maintainer, 2026-12-15)

A public page never runs at a URL that holds the long-lived token. `/s/<token>` is a wrapper and does not run the page's script. It mints a single-use view id valid 5 minutes — random, stored hashed, bound to that link, consumed on the first GET, and dropped when the link is revoked or expires — and frames `/s/v/<view id>`. The page's script can read only that spent id via `location`, so a `fetch` to any `https:` host cannot leak a working link. H4b stays on public pages (`connect-src https:`).

Reload is a new view from the wrapper. Reloading the frame is a second GET of a spent id and answers 404. The frame response keeps the full sandbox CSP and `Referrer-Policy: no-referrer`. The wrapper sends `Referrer-Policy: no-referrer` as well, so the token is not sent as `Referer`. Both responses send `noindex` and `no-store`. Minting has a rate limit. A direct GET of a spent or expired view id is 404.

Tests: a spent view id is 404; revoking the link drops pending view ids; a browser test reads `location` and `document.referrer` and the frame never contains the token. The same note is in PRD-051 § Decisions.

## TL;DR

1. Running a vault HTML file is a **different route** from attachments. ADR-026 serves seven types with `Content-Security-Policy: … sandbox` and **no** `allow-scripts`, so scripts never run. An `.html` file is refused by the sniffer (`<html>` is not an image). Do not widen that route.
2. The fit for one binary, one port, the desktop window and the remote proxy is: serve the file from the **app origin**, inside an iframe with `sandbox="allow-scripts allow-forms"` and **without** `allow-same-origin`, and put the same sandbox on the **response** CSP so a top-level open stays sandboxed. That is what Claude, VS Code, Figma and CodePen all rely on, with one difference: they also use a **separate origin**. A separate origin is stronger and fights this codebase (ADR-026 already rejected `files.<host>`; the window drops every navigation that is not the app origin).
3. The page must not receive the session cookie in a context where its script can use it, must not `fetch` the vault API, and must not get a `postMessage` bridge in the first slice. A bridge is the ADR-032 plugin sketch, later, and only for data the user granted — the page can still exfiltrate that data by navigating.
4. Sharing is a second product. Team mode already shares a **whole vault** (`read` / `write` / `owner`). A public link is a new `Need::Public` route: unguessable token, stored as SHA-256, expiry, revocation, no cookie, its own rate limit, `noindex`. Anonymous **write** lets a stranger replace a page the owner then runs. Recommend read-only public links, after the viewer works.
5. Nothing below was executed in a browser. Sources are linked. § Not verified lists the gaps.

The list above is the recommendation this note started with. The maintainer's answers are § Decisions. H4b, H5b, H7b and H8b differ from it (`connect-src https:`, `allow-downloads`, CodeMirror, 25 MiB).

## What this codebase already fixes

| Fact | Where | What it means for this feature |
| ---- | ----- | ------------------------------ |
| One binary, SPA embedded, one listen port | ADR-021 | A second public hostname or port is an install step every laptop, Coolify and the image must grow. |
| `fm_session` is `HttpOnly; SameSite=Strict`, no `Domain` | `auth.rs` cookie string | Host-only. A subdomain does not receive it. A cross-site request does not send it. JavaScript cannot read it. |
| Writes are JSON, except raw `POST /api/attachments` | `server.rs` gate | A sandboxed form `POST` cannot satisfy the CSRF guard. `multipart/form-data` stays refused because it is CORS-safelisted. |
| `Need::Public` today | `need()` and `gate` | `need()` returns `Public` for `/health`, `/login`, and a **single** path segment under `/invite/` or `/password/`. A deeper path stays `Need::Signed` on purpose: if the prefix were public, the SPA fallback would be served with no session (comment on `need()`). The gate's `public` flag is narrower: `/health` and the PWA files always, `/login` when a lock or team mode is on, and other `Need::Public` paths **only when team mode is on**. A solo lock does not treat `/invite/…` as public. A share route copied only into `need()` would still 401 on a solo lock. |
| Tokens at rest | `auth.rs` `random_token`, `token_key` | `random_token` is 32 bytes from `getrandom`, hex. Sessions, invitations and password links are stored as the SHA-256 (`token_key`). The raw token is shown once. |
| Invitation lifetime | `team.rs` | Default 7 days, max 30 days, single use. |
| Login flood | `auth.rs` | 5 failures lock that key (30 s, doubling to 1 h). Solo: 20 failures a minute from all clients pause every login. Team: per account, per address, 300 a minute global. A public route must **not** share that counter. |
| Attachments CSP | `attachments.rs` `CSP` | `default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'self'; sandbox` (no `allow-scripts`). PDF omits `sandbox` so the viewer works. Plus `nosniff`, CORP `same-origin`, `private, no-cache`. |
| Separate file origin rejected | ADR-026 alternatives | `files.<host>` is the strongest isolation and was rejected for images because every install would need a second name. |
| Device credential | `device_route` | Opens `Need::Ui`, pins, templates files, `/api/vaults`, `/api/session`, `/logout`. Pages and admin routes are 403. Comment in `server.rs`: pages answer 403. |
| Remote proxy | `proxied_route` | Relays `Need::Ui` and the path-vault routes. Local binary **replaces** attachment CSP/CORP; it does not trust the remote's headers. No CORS, no remote cookie in the browser (ADR-025). |
| Desktop window | `desktop::route` | A navigation loads only if it is the app URL, `blob:<app-url>…`, or `about:blank`. Anything else is dropped (frames included). `about:srcdoc`, `data:`, `javascript:` and another port or host are not in the allowlist (`desktop.rs` tests). `LINKS_JS` runs only in the top frame. |
| Plugin UI, not built | ADR-032 § 6, comparison § 5 | Same header family, `sandbox allow-scripts`, `connect-src 'none'`, `postMessage` checked by `event.source` because the origin serializes as `"null"`. No browser test was run. |
| CodeMirror | ADR-030 | Markdown source view only. `apps/web` ESLint bans `@codemirror/*` everywhere except that one component. |
| HTML is not a note or an attachment | index + `sniff` | The tree lists notes and the seven file types. A page needs a listing of its own. |

## A. Running a vault HTML file

### A.1 What has to work, and what must not

The request is a single file: inline `<script>` and `<style>`, canvas, small tools. External script imports are not required.

Must not happen:

- The page's script reads `fm_session`, `localStorage` of the app, or the parent DOM.
- The page calls `/api/notes` (or any other route) with the user's credential.
- The page registers a service worker on the app origin.
- The page navigates the FluffMind tab to a phishing site, or replaces the desktop window.
- Opening the file's URL in a new tab (or forgetting the iframe attribute) drops the sandbox.

### A.2 How other products isolate untrusted HTML

| Product | Isolation | Runs page JS? | Source |
| ------- | --------- | ------------- | ------ |
| Claude artifacts | iframe sandbox, site process isolation, strict CSP, limited network. Published pages are served from `*.frame.claudeusercontent.com`, not `claude.ai`. Claude Code's published artifact is one HTML file; external scripts only from a CDN allowlist; other `fetch` fails. | yes | [Pragmatic Engineer, quoting Ziyad Edher](https://newsletter.pragmaticengineer.com/p/how-anthropic-built-artifacts) via [Simon Willison](https://simonwillison.net/2024/Aug/28/how-anthropic-built-artifacts/); [Claude Code docs](https://code.claude.com/docs/en/artifacts). The exact CSP in the Pluto write-up was **not** re-checked against a live artifact. |
| CodePen | User JS runs on `cdpn.io`, never on `codepen.io`. The preview iframe's `sandbox` includes `allow-scripts` **and** `allow-same-origin` — safe only because that origin holds no session. | yes | [CodePen on user-generated content](https://blog.codepen.io/2023/01/18/397-user-generated-content-saftey/); [sandbox attribute they ship](https://blog.codepen.io/2022/05/11/iframe-security-is-so-strange/) |
| VS Code webviews | iframe with `allow-scripts` and `allow-same-origin`, on a webview origin that is **not** the workbench, plus a CSP the extension sets, plus `localResourceRoots`. `postMessage` only. | yes | [Webview API](https://code.visualstudio.com/api/extension-guides/webview); [Matt Bierner](https://blog.mattbierner.com/vscode-webview-web-learnings/); [Trail of Bits](https://blog.trailofbits.com/2023/02/21/vscode-extension-escape-vulnerability/) (a webview XSS becomes RCE if the extension bridge is loose) |
| Figma plugins | Plugin logic is not the iframe. UI starts as a **null-origin** iframe; `postMessage(..., '*')`. A navigated real origin must name `pluginId` and target `https://www.figma.com`. | yes, in the UI frame | [Creating a UI](https://developers.figma.com/docs/plugins/creating-ui/); [How plugins run](https://developers.figma.com/docs/plugins/how-plugins-run/) |
| Observable | Cells render in an iframe on `observableusercontent.com` **without** `allow-same-origin`, so notebooks cannot share cookies or `localStorage`. They later added per-notebook origins for embeds. | yes | [Observable forum, Jeremy Ashkenas](https://talk.observablehq.com/t/iframe-sandbox-attribute/193) |
| Google user content | Sandbox **domains** (`*.googleusercontent.com`), not the app origin. Public files use capability URLs. Cookies are not copied onto the sandbox domain. One shared sandbox domain does not isolate users from each other unless each user has an origin (Public Suffix List). | when the file is HTML | [2012](https://security.googleblog.com/2012/08/content-hosting-for-modern-web.html); [2023 / web.dev](https://web.dev/articles/securely-hosting-user-data) |
| GitHub raw | `Content-Type: text/plain` + `nosniff`. HTML is not rendered. | no | [GitHub blog on nosniff](https://blog.github.com/news-insights/product-news/heads-up-nosniff-header-support-coming-to-chrome-and-firefox/); [why raw does not render](https://stackoverflow.com/questions/70584933/why-does-githubs-view-raw-not-render-html-in-the-browser) |
| GitHub Pages | `github.io` is on the Public Suffix List, so `alice.github.io` cannot set a cookie for `github.io` or for `bob.github.io`. | yes, on that site | [discussion of the PSL entry](https://news.ycombinator.com/item?id=9624246); [related-domain attacks](https://arxiv.org/pdf/2012.01946) |
| Obsidian, HTML Document Viewer | Empty `sandbox` (no `allow-scripts`). Markup is rewritten, then `srcdoc`. Scripts do not run. | no | [plugin README](https://github.com/initialcapacity/obsidian-html-viewer) |
| Obsidian, Better HTML Reader | `sandbox="allow-scripts allow-popups allow-forms allow-downloads"` **without** `allow-same-origin`. Author states `localStorage` does not work and vault `fetch` is blocked; **the network is allowed**. | yes | [community plugin page](https://community.obsidian.md/plugins/better-html-reader) |
| Obsidian community plugins, and epub.js with both sandbox flags | Plugin JS is trusted Node. `allow-scripts` + `allow-same-origin` on the app origin lets the frame remove `sandbox` and escape. | yes, unsandboxed | [Annotator issue](https://github.com/elias-sundqvist/obsidian-annotator/issues/384); [HTML spec warning](https://html.spec.whatwg.org/multipage/iframe-embed-object.html) |
| ChatGPT canvas, v0, nbviewer, Notion embeds | Not fetched in this pass. Do not treat training-memory summaries as sources. Jupyter kernels run **on the server**; that is a different feature and out of scope. | — | — |

The pattern that shows up twice: **opaque origin** (sandbox without `allow-same-origin`) stops the frame touching the app, and **a separate origin** is what still saves you if the sandbox is mis-set. CodePen's `allow-same-origin` is not a counter-example: it is on an origin that has nothing to steal.

### A.3 Options

Recommended shape for a first slice is option 1. The others are drawn so the grill can reject it.

#### 1. Served URL, sandboxed twice (recommended)

The file is a normal GET on the app origin. The iframe attribute and the response header both sandbox it. Forgetting one of them still leaves the other. The desktop window already loads app-origin frame URLs (PDF attachments).

```
 browser or WebView, app origin (cookie lives here)
 ┌────────────────────────────────────────────────────────────┐
 │ SPA shell                                                   │
 │  chrome: "HTML page — not FluffMind"                        │
 │  ┌ iframe sandbox="allow-scripts allow-forms" ───────────┐ │
 │  │ src = /api/pages/<vault-path>                         │ │
 │  │ document origin: opaque ("null")                      │ │
 │  │ page fetch: no cookie (opaque origin, before SameSite)│ │
 │  │ CSP from the RESPONSE (survives "open in new tab"):   │ │
 │  │   sandbox allow-scripts allow-forms                   │ │
 │  │   default-src 'none'; script-src 'unsafe-inline'      │ │
 │  │   style-src 'unsafe-inline'; img-src data: blob:      │ │
 │  │   connect-src 'none'; form-action 'none'              │ │
 │  │   base-uri 'none'; object-src 'none'; worker-src 'none'│ │
 │  │   frame-ancestors 'self'                              │ │
 │  └───────────────────────────────────────────────────────┘ │
 └────────────────────────────────────────────────────────────┘
        GET /api/pages/…  →  Need::Ui(Read), nosniff, no bridge
```

Inline scripts run. This diagram's CSP blocks `fetch`, external scripts, image beacons and a service worker. H4b replaces `connect-src 'none'` with `connect-src https:` (§ Decisions, ADR-033): the fetch is sent, including to this server when it is `https`, and the opaque origin still sends no cookie. CORS only hides the body. Open routes (`/health`, PWA files, public links) are reachable; the session is not. `localStorage` throws (web.dev and the Better HTML Reader notes). A relative `photo.png` does not load: `'self'` in this CSP is the opaque origin, not the app, and the cookie would not be sent anyway. The page has to be self-contained (`data:` images), which matches the request.

A meta CSP in the file can only add restrictions. Several policies are all enforced ([MDN, multiple policies](https://developer.mozilla.org/en-US/docs/Web/HTTP/CSP)).

#### 2. `srcdoc` only

```
 SPA fetches the file as text (session on the PARENT request)
 iframe.srcdoc = text
 sandbox="allow-scripts allow-forms"
 location is about:srcdoc; base URL is the parent page
```

There is no URL of the file for a crawler. There is also **no response CSP**: the app serves the SPA with no CSP today (`CONTENT_SECURITY_POLICY` is set for attachments and relayed attachment responses only). The sandbox attribute is the only control. [MDN on `srcdoc`](https://developer.mozilla.org/en-US/docs/Web/API/HTMLIFrameElement/srcdoc): without a sandbox, that frame is same-origin with the parent and can read it.

`desktop::route` allows `about:blank` and does not list `about:srcdoc`. If the WebView reports that navigation, the window drops it. Whether wry reports it was not tested.

#### 3. `blob:` URL

```
 parent: URL.createObjectURL(new Blob([html], {type: "text/html"}))
 iframe src = blob:http://127.0.0.1:8788/<uuid>
```

`desktop::route` allows `blob:` of the app URL, so the window would load it. A blob document inherits the creator's origin unless sandboxed ([MDN origin](https://developer.mozilla.org/en-US/docs/Glossary/Origin)). The SPA has no CSP. If that blob is ever shown **outside** the sandboxed iframe (top-level navigation inside the window), it runs as the app. `data:` is already `Nav::Block`, so it is a worse fit than `blob:`, not a better one.

#### 4. Second port

```
 app   http://127.0.0.1:8788     cookie
 pages http://127.0.0.1:8789     no cookie, different origin (port counts)
```

A different port is a different origin ([MDN](https://developer.mozilla.org/en-US/docs/Glossary/Origin)). `https://notes.example` framing `http://127.0.0.1:8789` is mixed content and is blocked. A VPS would publish and certificate a second port; Coolify and the image are one port. `desktop::route` treats that URL as `External` and **drops the iframe**. ADR-021's single listener would grow a second socket.

#### 5. Second hostname, same port

```
 app    https://notes.example/          host-only cookie
 pages  https://pages.notes.example/    other host, cookie not sent
              same process, Host header picks the handler
```

This is Google's sandbox domain, without a Public Suffix List entry we control. It works in a browser if DNS and the certificate list the name. On a laptop, `pages.localhost` is the only name that resolves without DNS, and only for loopback. The window still drops it until `desktop::route` is widened — and widening it means the WebView will load that host in any frame. ADR-026 rejected this for passive files.

#### 6. Do nothing in-app (rejected for this request)

Serve `text/plain` + `nosniff` (GitHub raw), or an empty sandbox (Obsidian HTML Document Viewer). Scripts do not run. Useful as the **source** view. It is not option A.

### A.4 Comparison

"Works" means the page can use the feature, not that the app should allow it.

| | 1. Served + double sandbox | 2. srcdoc | 3. blob | 4. Second port | 5. Second host |
| --- | --- | --- | --- | --- | --- |
| Session safe if a flag is forgotten | header still sandboxes | no, frame is the app | no, blob is the app | yes, other origin | yes, other origin |
| Scripts | yes | yes | yes, while sandboxed | yes | yes |
| Forms (JS reads fields) | yes | yes | yes | yes | yes |
| Native form POST off-origin | blocked by `form-action 'none'` and by SameSite on the app | attribute only | attribute only | depends on that server's CSP | depends on that server's CSP |
| Canvas | yes (not a sandbox flag; not browser-tested here) | yes | yes | yes | yes |
| `fetch` / image beacon | no, if CSP is the one in § A.3 | no, only if we inject a CSP meta | no, unless injected | the page's CSP | the page's CSP |
| `localStorage` | no ([web.dev](https://web.dev/articles/sandboxed-iframes)) | no | no, while opaque | yes, on the page origin, and it persists | yes, and it persists |
| Open URL in a new tab | still sandboxed by the header | no URL | unsandboxed app origin | sandboxed by that origin's headers | sandboxed by that origin's headers |
| UX | address bar is the app; needs our chrome so it is not the lock screen | no URL to share or reload | same | second host to explain | clearest "this is not the app" |
| Effort here | M. New route, headers, iframe, tree entry. Window unchanged | S, plus a window spike that may fail | S, and a footgun | L. Second socket, TLS, route() change, image and Coolify | L. DNS, certificates, route() change. Optional later |
| Desktop window | loads (app URL, as PDFs do) | `about:srcdoc` not allowlisted | blob of the app is allowlisted; unsafe if it escapes the iframe | dropped | dropped |
| Remote vault | proxy the GET, **set CSP locally** (attachment pattern) | SPA fetches text, then srcdoc; header trust does not matter | same as srcdoc | the laptop would have to expose the remote's second port | the remote's host, not ours |
| Team mode | `Need::Ui(Read)` / `Write` to save | same | same | same auth problem as a sandbox domain: the page origin has no cookie, so the parent must fetch | same |
| Solo loopback, no lock | the whole vault is already open on loopback; sandbox still stops the page scripting the shell | same | same | another loopback port | `pages.localhost` may work; not tested |

### A.5 Threats

Do:

The list below is the recommendation. ADR-033 is the header that ships: H4b sets `connect-src https:` instead of `connect-src 'none'`, and H5b adds `allow-downloads`. `connect-src 'none'` does not limit a leak of a public token. H15b does, by never running the page on the token URL.

- Serve runnable HTML only from a route whose header CSP contains `sandbox` and does not contain `allow-same-origin`. Test that string. The HTML spec's escape is both flags on a same-origin frame ([spec](https://html.spec.whatwg.org/multipage/iframe-embed-object.html), [MDN](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/iframe)).
- Set the iframe `sandbox` to the same flags, and `allow=""` so camera, microphone, geolocation and payment stay off ([Permissions-Policy](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Permissions-Policy)).
- Set `script-src 'unsafe-inline'` (the file's scripts are inline) and nothing else: no `https:`, no `'unsafe-eval'` unless a later decision needs `new Function`. `default-src 'none'` blocks everything not listed.
- Set `connect-src 'none'`, `object-src 'none'`, `worker-src 'none'`, `base-uri 'none'`, `form-action 'none'`, `frame-ancestors 'self'`, `img-src data: blob:`, `style-src 'unsafe-inline'`. Sandbox alone does not block `fetch` or an image beacon; a write-up of AI HTML previews states that split plainly, and it matches the CSP model ([MDN CSP](https://developer.mozilla.org/en-US/docs/Web/HTTP/CSP)).
- Set `nosniff`, `Referrer-Policy: no-referrer`, CORP `same-origin`. `Content-Type: text/html; charset=utf-8`.
- Keep a visible label outside the iframe, in the design-system chrome (`DESIGN.md` tokens, i18n). The frame must not be able to cover the lock form. Figma and the plugin sketch do this because origin `"null"` cannot be filtered: every sandboxed frame looks the same. Check `event.source === iframe.contentWindow` if a bridge ever exists ([comparison § 5](plugin-tech-comparison.md); [Figma](https://developers.figma.com/docs/plugins/creating-ui/)).
- Prefer the response header over `srcdoc`, so "open in a new tab" stays sandboxed. The HTML spec says sandboxing is of little help if the hostile file is also served as itself from the same server ([spec](https://html.spec.whatwg.org/multipage/iframe-embed-object.html)). The header is how a same-server file stays sandboxed anyway.
- Put runnable HTML behind the vault read role. Reuse containment: no symlink, no dot segment, inside the content roots, size cap, `O_NOFOLLOW` — the attachment open path, not a new walker.
- On a remote vault, set these headers locally after the proxy, as `attachments::safe_headers` does.

Do not:

- Do not add `.html` to the attachment allowlist or reuse `attachments::CSP`. That policy's `sandbox` token has no `allow-scripts`, and the sniffer's job is to refuse HTML.
- Do not set `allow-same-origin` on an app-origin frame. That pair removes the sandbox ([spec](https://html.spec.whatwg.org/multipage/iframe-embed-object.html)). It is legitimate only on an origin that has no cookie, which we do not have in v1.
- Do not set `allow-top-navigation`, `allow-top-navigation-by-user-activation`, `allow-popups`, `allow-popups-to-escape-sandbox`, or `allow-modals`. Top navigation is how a frame replaces the app or shows a fake lock screen. Popups are the same outside the chrome.
- Do not let the page's script see a credential. No cookie on the opaque document, no bearer in the iframe URL, no `postMessage` of the session.
- Do not register, or allow the page to register, a service worker. Registration is per origin ([MDN, Using Service Workers](https://developer.mozilla.org/en-US/docs/Web/API/Service_Worker_API/Using_Service_Workers)); an opaque document cannot take the app's scope, and a document we forgot to sandbox could. `worker-src 'none'` is the belt.
- Do not inject the file with `innerHTML` on the app document. `srcdoc` without `sandbox` is the same bug ([MDN srcdoc](https://developer.mozilla.org/en-US/docs/Web/API/HTMLIFrameElement/srcdoc)).
- Do not follow a `<base href>` or a relative URL out of the file. `base-uri 'none'`.
- Do not treat `Referer` as safe. A navigation to another site can carry the page URL. `no-referrer` on the response ([W3C capability URLs](https://www.w3.org/TR/capability-urls/), [Google 2012](https://security.googleblog.com/2012/08/content-hosting-for-modern-web.html)).
- Do not turn COOP/COEP on for the whole app to "fix" this. The SPA does not send them today. COOP on the framed response was not tested; a mismatch can blank a frame. Leave them off until a browser test.
- Do not run the HTML on the server (a Jupyter kernel). Out of scope, and it is the vault owner's files with the server's rights.

Residual, accepted if option 1 is chosen: a browser bug, or a regression that adds `allow-same-origin`, is a full session compromise. A separate origin would contain that. The mitigation we can actually ship is a test on the header and a browser test that `parent` access throws. Exfiltration of the HTML file's **own** text, by navigating the iframe, is not stopped by CSP (`navigate-to` is not the control to rely on; the plugin comparison already says CSP has no `navigate-to`). That text is the file the user opened.

### A.6 May the page read vault data?

Three answers. Recommend the first until someone asks for the second.

**(a) Nothing.** The file runs as written. A dashboard embeds its numbers in the file. No `postMessage` listener in the SPA. This is the request's "self-contained page".

**(b) A narrow bridge, later.** Same shape as ADR-032 § 6 / comparison § 5: the page asks, the SPA checks `event.source`, checks a grant stored for that file (one note, one folder, read-only), then fetches with the session **in the parent** and posts the result back. The page never sees the cookie. Grants are not "the whole vault". Whatever is granted can leave the machine: the iframe can set its own `location` to `https://collector/?d=…` even with `connect-src 'none'`, and under H4b it can `fetch` that host as well. ADR-032 already records that limit for network grants. The public viewer (§ B) gets **no** bridge, or a visitor can ask the parent's session for notes.

**(c) The page calls the API.** Reject. That is either the session cookie (`allow-same-origin`, the escape) or a token in the page (a bearer sitting in an origin that can navigate away).

### A.7 Editing

The file stays a vault file (ADR-021, files-first), edited as text, saved through a write route. It is not a note: the markdown parser, frontmatter and wikilink rewrite should not grow an HTML mode inside them.

| | What | ADR-030 |
| --- | --- | --- |
| (a) `<textarea>` | The note page already had this before CodeMirror. Smallest. | no change |
| (b) CodeMirror, HTML mode, lazy chunk | Best editor. | amends "Markdown source view only" and the ESLint exception list. Still not imported by `editor-blocks` |
| (c) Run in the app, edit in another program | Zero editor work. Weak for "a small tool I tweak". | no change |

Recommend (a) in the first slice. (b) is a follow-up that says it amends ADR-030. Do not put the editor in `packages/editor-blocks`.

### A.8 Size

| Cap already in the binary | Bytes |
| ------------------------- | ----- |
| Template file read | 1 MiB |
| Attachment upload, sync pull | 25 MiB |
| Agent tool answer | 1 MiB |

A page is parsed and executed by the browser, not stored as a blob the app never interprets. Recommend **1 MiB**, the template cap, counted before the response is sent. Over the cap: 413, nothing rendered. 25 MiB would let a file pin a tab. The maintainer can raise it; it should not silently inherit the attachment cap.

### A.9 Where it has to fit

- **Solo, loopback, no lock.** The API is already open to loopback. The sandbox still matters: the page must not script the shell.
- **Solo lock / team.** The viewer route is `Need::Ui(Read)` (device credentials included, so a remote server's files can be shown). Saving is `Write`. Creating a share is not `Need::Ui` (§ B).
- **Desktop.** Option 1 does not change `desktop::route`. A page that navigates its frame off-origin is dropped by the window. Do not add `allow-top-navigation`, or a click could still be an issue only in the system browser; in the window, top-frame script navigation is dropped, and `LINKS_JS` only forwards real link clicks from the top frame.
- **Remote.** View: proxy the bytes, stamp the CSP locally. Share links are created on the server that stores the vault, not relayed (the same "never relayed" rule as module toggles and the templates folder PUT). The laptop is often loopback-only; it should not advertise a public URL for a remote file.
- **Modules (ADR-031).** Attachments are not a module. Recommend the viewer always on, like attachments. A module flag hides a file the user put in the vault and then cannot open. Not recommended.

## B. Sharing

### B.1 Models

| Model | Who opens it | Read | Write | Already in the binary? |
| ----- | ------------ | ---- | ----- | ---------------------- |
| Vault grant | an account, team mode | role `read` | role `write` (and `owner`) | yes. Whole vault, not one file |
| Folder or file grant | an account | new | new | no. New rows, and every read path must learn them |
| Public link | anyone who has the URL | the usual ask | a separate, worse product | no. Closest pattern: invitation tokens |

Recommend, in order: keep using vault roles for people with accounts; add a **read-only public link** for one HTML file; do not add per-file ACLs or anonymous write until those two are not enough.

A public link is a capability URL ([W3C](https://www.w3.org/TR/capability-urls/)):

- The same token as invitations: `random_token` (32 bytes from `getrandom`, hex) and `token_key` (SHA-256 at rest). Not the file path, not a counter.
- Stored with the vault id, the file path, `expires_at`, `revoked_at`. Lookup by hash.
- Expiry bounded like invitations (default 7 days, max 30) unless the grill picks "until revoked".
- The owner can revoke one link without rotating the others. Several links per file, so one leak does not kill the rest.
- Unknown, expired and revoked all answer **404**. A 410 confirms the token was real.
- `GET` only. No side effect on GET ([W3C](https://www.w3.org/TR/capability-urls/)), except the two H15b requests: the wrapper mints a view id, and the first GET of that id consumes it.
- The holder cannot create further links or change the vault.
- `Cache-Control: private, no-store`. `Referrer-Policy: no-referrer`.
- `X-Robots-Tag: noindex, nofollow`. Google's current note: a `robots.txt` `Disallow` hides the `noindex` from the crawler, so the URL can still be indexed if it leaked ([Google, 2025](https://developers.google.com/search/docs/crawling-indexing/block-indexing)). The 2014 W3C note says the opposite (list the path in `robots.txt`). Follow Google here.
- Rate-limit failed lookups on their **own** counter. Do not increment `SOLO_GLOBAL_MAX`, or a scanner locks the owner out of `/login`.
- Log the hash prefix, not the token. The cookie line on lock and invite pages is already `Referrer-Policy: no-referrer`; do that here and do not `Set-Cookie`.

Who may create one: recommend the vault **owner** (solo: the owner). A writer can already copy the file out; a public link publishes it to whatever network the server is on, which is a different step. Admin on team mode already owns every vault.

### B.2 What team mode already gives

An owner invites an account to a vault with `read` or `write` ([ADR-021's team model](../decisions/ADR-021-rust-core-single-binary.md), `team.rs`). That account then sees every note and file. There is no per-page grant. For "share this dashboard with Alex", the choices are:

- (a) invite Alex to the vault (exists);
- (b) a public link, if Alex should not have an account (new);
- (c) a grant on one folder or one file (new schema, every `Need::Vault` check grows a second lookup).

(c) is the one that sounds like the request and costs the most. Recommend not starting there.

Write for another **account** is the existing `write` role. Write for **anonymous** is § B.5.

Notes: rendering a note for strangers is a publisher. Markdown that lets through raw HTML becomes stored XSS on the public origin. Recommend HTML files only, until a later grill. The request says "maybe notes".

### B.3 A public URL on a locked binary

The server is one process. The lock is a cookie. Two checks have to agree, and they do not today for every public path. `need()` must return `Need::Public`, and `gate` must set `public` for that path **in solo lock as well as team mode**. The invitation paths are `Need::Public` but the gate only skips the lock for them when `state.team` is set. Copying that line would make a solo share link show the lock page. `/health` is the pattern that is public in every mode; the share path should be named beside it, not inferred from `Need::Public`.

```
 stranger                fluffmind (locked, one port)
    │  GET /s/<token>          no Cookie, no Authorization
    ▼
 need() = Public  →  not 401
 lookup sha256(token) → file path, not expired, not revoked
 rate-limit the mint
 mint view id (random, store the hash, bound to this link, 5 min)
    │
    └─ wrapper HTML (no script of the page): chrome + iframe
           Referrer-Policy: no-referrer   noindex   no-store
           no Set-Cookie
           iframe GET /s/v/<view id>      consume on first GET
                full sandbox CSP (ADR-033, connect-src https:, H4b)
                Referrer-Policy: no-referrer
                frame-ancestors 'self'
                no Set-Cookie
                location is the spent view id, never the token
```

The wrapper exists so the phishing copy of the lock screen sits **under** our label. The page's CSS cannot hide it. The page never runs at `/s/<token>` (H15b). H4b replaced `connect-src 'none'` with `connect-src https:`, so that directive does not limit a leak of the token: script can `fetch` any `https:` host, and `no-referrer` does not stop a script that read the URL. The frame's `location` is only the spent view id. Sending that id anywhere does not reopen the page. `Referrer-Policy: no-referrer` on the wrapper and on the frame keeps the token out of `Referer`, including on the frame request itself. Reload means loading the wrapper again, which mints a new view. Reloading the frame, or any direct GET of a spent or expired view id, is 404. Revoking or expiring the link drops view ids that have not been consumed. Minting is rate-limited on its own counter. The frame is the same public page when the browser also sends `fm_session`; it does not become a logged-in session. v1 has no sibling assets: the frame body is the whole page.

`/s/<token>` is one segment, like `/invite/<token>`. The only other public page path is `/s/v/<view id>`. Any other path under `/s/` must not fall through to the SPA. A token in a query string leaks via logs more easily than a path. The wrapper's address bar is where the long-lived token sits, and the desktop window has no browser URL bar — so the app should open a public link with `window.open` (the window already sends `http(s)` new windows to the system browser) and should not navigate the WebView's top frame to `/s/…`.

Device credentials: creating a link is `Need::Vault(_, Owner)`, which `device_route` rejects. Good. The public GET does not need a device token. Do not add `/s/` to `device_route`.

Open instance (`FLUFFMIND_ALLOW_OPEN=1`): the vault is already world-readable. A public link does not make that safer. Still sandbox the viewer. Recommend the route exists only when a lock or team mode is on; on an open instance, answer 404. That matches "a public route class", not a second way to skip the loopback guard.

### B.4 Remote servers

| Action | Where it runs |
| ------ | ------------- |
| Owner views a remote `.html` | Local SPA iframes a **local** proxied URL. Local process sets the CSP. Upstream must be on `proxied_route` and `device_route` (a `Need::Ui` GET already is, if the route is classified that way). |
| Owner creates a public link for a remote file | Not relayed. They open that server (Settings there) and create it. Relaying would put a publishing right on the device credential, which ADR-025 keeps off admin-shaped routes. |
| Stranger opens the link | They hit the **remote** origin. The laptop is not on the path. The remote's wrapper and CSP are that server's. |
| Sync | An `.html` file is an ordinary vault file. Git snapshot and sync copy bytes. They do not copy `fluffmind.db`, so links do not follow the file to another machine. Say that in the user guide when it exists. |

If the proxy classification is `Need::Ui`, a device credential can read the HTML. That is the same as notes. It must not be able to mint links.

### B.5 Anonymous write

A public write URL lets anyone replace the HTML. The owner later opens it and runs it. With option 1 the script still cannot read the cookie, but it can:

- impersonate the lock screen inside the frame (phishing);
- fill the disk up to the cap, on every request, if the route accepts a body;
- be the next file a sync target uploads.

Recommend **no anonymous write**. If the grill ever allows it: a separate token, a short expiry, a size cap, no script upgrade of the owner's viewer, and an audit row (time, source address, hash of the body). Authenticated write stays the vault `write` role.

## C. Grill

Answer from the top. The first yes/no unblocks a viewer card. Recommendations are not decisions.

1. **How is the page isolated?**
   - (a) Served app-origin URL, iframe sandbox without `allow-same-origin`, same policy on the response CSP. **Recommend.** Fits the window, the proxy and one port. Residual: a sandbox bug is the session.
   - (b) `srcdoc` only. Smaller, and the attribute is the only control; the window may drop `about:srcdoc`.
   - (c) Second port or second hostname now. Stronger, and it needs an ADR-027 route change plus DNS or TLS on every install. ADR-026 rejected the hostname for passive files.
2. **May the page read vault data?**
   - (a) No. Self-contained file. **Recommend** for the first slice.
   - (b) Later, a `postMessage` bridge with per-file grants, parent holds the cookie, public pages get no bridge. Same limit as ADR-032: granted data can be navigated out.
   - (c) The page calls `/api` itself. Reject.
3. **Which files run?**
   - (a) `.html` and `.htm` in the vault, listed as their own tree entries. **Recommend.**
   - (b) Also a rendered note. Separate publishing project.
   - (c) Also an HTML fence inside a note. That is raw HTML in the note page; do not fold it into this.
4. **Network from the page?**
   - (a) `connect-src 'none'`, no external scripts, images only `data:` and `blob:`. **Recommend.** Matches "external imports not required".
   - (b) Any `https:` fetch. Turns every page into an exfiltration channel for its own text and for anything a bridge later adds. Better HTML Reader does this; we should not copy it.
   - (c) A per-file host allowlist. Real work, and a granted host receives whatever the page puts in the URL.
5. **Sandbox flags beyond scripts?**
   - (a) `allow-scripts` and `allow-forms`, with `form-action 'none'`. Canvas needs no flag. No popups, no top navigation, no downloads, no modals. **Recommend.**
   - (b) Also `allow-downloads`, so a tool can save a CSV locally. A download is not a network send. Reasonable follow-up, not v1.
   - (c) Also top navigation by user activation. That is the phishing click. No.
6. **Persistence (`localStorage`)?**
   - (a) It does not work. Document it. **Recommend.**
   - (b) A small key-value bridge in the parent, only with question 2(b), quota in `fluffmind.db`.
   - (c) `allow-same-origin` so storage works. No on the app origin.
7. **Editor?**
   - (a) Textarea save. **Recommend.** No ADR change.
   - (b) CodeMirror HTML mode. Amends ADR-030. Follow-up card.
   - (c) Read-only in the app. The request includes building small tools; editing elsewhere is a poor fit.
8. **Size cap?**
   - (a) 1 MiB. **Recommend.**
   - (b) 25 MiB, the attachment cap.
   - (c) Some other number. Name it.
9. **Does the first slice include sharing?**
   - (a) No. Ship the viewer, then the link. **Recommend.** The viewer is useful alone and the link is an auth change.
   - (b) Viewer and read-only public link in one epic, two cards, link blocked on the viewer.
   - (c) Viewer, public link and folder ACLs together. Too big for a first slice.
10. **Public link rules, when that card starts?**
    - (a) `random_token` (32 bytes), SHA-256 at rest, expiry default 7 days max 30, revoke, 404 for expired and revoked, owner creates them, HTML files only, read only, and `gate` treats the path as public on a solo lock (not only in team mode). **Recommend.**
    - (b) Until revoked, no expiry. Easier to leak forever. Google's 2012 note treats long-lived URLs as the low-risk tier only.
    - (c) Writers may create links too. They can already copy files; publishing the server is still an owner act. Recommend no.
11. **Anonymous write?**
    - (a) Never in this work. **Recommend.**
    - (b) A separate short-lived token, audited. Only after an explicit new request.
    - (c) The public read link accepts `PUT`. No.
12. **Finer grants than the vault?**
    - (a) No. Accounts use vault roles; strangers use the public link. **Recommend.**
    - (b) Per-folder grants. New authz on every vault read.
    - (c) Per-file grants. Same, more rows.
13. **Remote and desktop leftovers?**
    - (a) View remote HTML through the proxy with local CSP. Create links only on the storing server, not relayed. Public URLs open in the system browser, not as the WebView's top frame. **Recommend.**
    - (b) Relay link creation through the device credential. Widens ADR-025.
    - (c) Also load a second origin inside the window. Requires amending ADR-027 in the same PR as option 1(c).

Question 1's answer unblocks the viewer. Question 9's answer decides whether a second card is written now or after the viewer is used. Questions 2, 4, 5, 6, 7 and 8 can default to the recommendation without blocking the viewer, as long as the card states those defaults and does not build the alternatives.

## D. Proposed cards

Sizes: **S** one PR, one side (server or SPA). **M** server and SPA, tests, about a slice the size of an attachment card. **L** authz or a new origin; needs the grill answer in the card text. Filed 2026-12-14 on [[../board/epic-html-pages|epic-html-pages]], adjusted for § Decisions: 25 MiB (H8b), `allow-downloads` (H5b), `connect-src https:` (H4b), CodeMirror on the edit card (H7b, no separate `html-pages-codemirror` card), expiry includes "until revoked" as an explicit choice (H10 a+b), single-use view URLs (H15b, 2026-12-15). `html-pages-folder-grants` and `share-notes` stay unfiled (H12a, H11a, notes are a non-goal).

The table is the proposal updated to § Decisions. Cards on the epic match it. `html-pages-codemirror` is not a separate card.

| Card | Size | Depends on | Done when |
| ---- | ---- | ---------- | --------- |
| `html-pages-view` | M | H1a, H3a, H4b, H5b, H8b, H9a, H14a | `.html`/`.htm` show in the tree. A read role opens them in a sandboxed iframe (`allow-scripts allow-forms allow-downloads`, no `allow-same-origin`). Response CSP is § A.3 with `connect-src https:` and `allow-downloads`. A test asserts `allow-same-origin` is absent. `parent` access throws in a browser test (Chromium, and WebKitGTK if the window build is in CI). Desktop window loads the frame (`desktop::route` unchanged). Remote vault: proxy + local CSP. Over 25 MiB is 413. No bridge, no share route. Not served by the attachment route. |
| `html-pages-edit` | S | the view card, H7b | A writer saves the text from a CodeMirror HTML mode. The same PR amends ADR-030. Same containment as a note write. A reader does not see the editor. Cap 25 MiB. |
| `html-pages-share` | M | view card, H9a (after the viewer), H10 a+b, H11a, H13a, H15b | `need()` is `Public` for `/s/<token>` (wrapper, no script of the page) and `/s/v/<view id>` (the frame) only, and `gate` marks those paths public on a **solo lock** as well as in team mode (invitations are not). The page never runs on the long-lived token. The wrapper mints a single-use view id (5 minutes, random, stored hashed, bound to that link, consumed on first GET, dropped on revoke or expiry) and frames it. 32-byte token, SHA-256 at rest, owner-chosen expiry (default 7 days, max 30, or "until revoked"), revoke list, 404s (unknown, expired, revoked, and a spent or expired view id), rate limit on minting and on failed lookups, no `Set-Cookie`, `noindex`, `no-store`, `no-referrer` on the wrapper and the frame. Frame CSP is ADR-033 (`connect-src https:`, H4b). Reload is a new view from the wrapper. Publish UI states that the page can send its text to any `https:` host and that the frame holds only a spent id. Device credential cannot create a link. Open instance: 404. Wrapper chrome outside the frame. Link does not follow a sync. Not relayed. Public URL opens in the system browser. Tests: spent id 404, revoke drops pending views, a browser test reads `location` and `document.referrer` and the frame has no token. Rows in `tests/solo_lock.rs` and `tests/team_mode.rs`. |
| `html-pages-bridge` | L | view card, H2b, H6b | Grants per file, `event.source` check, no bridge on `/s/…`, key-value storage via the bridge with a quota in `fluffmind.db`, documented exfiltration of the page's text and of granted bytes (H4b). Reuse the ADR-032 sketch; do not invent a second protocol. |

Not filed: `html-pages-folder-grants` (H12a) and `share-notes` (notes published as pages are a non-goal).

No module flag (H14a). The viewer is always on.

## Sources

- HTML sandbox and the same-origin escape: <https://html.spec.whatwg.org/multipage/iframe-embed-object.html>
- MDN iframe: <https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/iframe>
- MDN CSP `sandbox`: <https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Content-Security-Policy/sandbox>
- MDN CSP (several policies combine): <https://developer.mozilla.org/en-US/docs/Web/HTTP/CSP>
- MDN `srcdoc`: <https://developer.mozilla.org/en-US/docs/Web/API/HTMLIFrameElement/srcdoc>
- MDN origin, including opaque: <https://developer.mozilla.org/en-US/docs/Glossary/Origin>
- web.dev, sandboxed iframes (storage, unique origin): <https://web.dev/articles/sandboxed-iframes>
- web.dev, hosting user data: <https://web.dev/articles/securely-hosting-user-data>
- Google, 2012, capability URLs and referrers: <https://security.googleblog.com/2012/08/content-hosting-for-modern-web.html>
- Permissions-Policy: <https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Permissions-Policy>
- Service workers are per origin: <https://developer.mozilla.org/en-US/docs/Web/API/Service_Worker_API/Using_Service_Workers>
- Clickjacking, `frame-ancestors`: <https://cheatsheetseries.owasp.org/cheatsheets/Clickjacking_Defense_Cheat_Sheet.html>
- Capability URLs: <https://www.w3.org/TR/capability-urls/>
- `noindex` must be crawlable: <https://developers.google.com/search/docs/crawling-indexing/block-indexing>
- Claude artifacts: <https://simonwillison.net/2024/Aug/28/how-anthropic-built-artifacts/> and <https://code.claude.com/docs/en/artifacts>
- CodePen: <https://blog.codepen.io/2023/01/18/397-user-generated-content-saftey/> and <https://blog.codepen.io/2022/05/11/iframe-security-is-so-strange/>
- VS Code: <https://code.visualstudio.com/api/extension-guides/webview> and <https://blog.trailofbits.com/2023/02/21/vscode-extension-escape-vulnerability/>
- Figma: <https://developers.figma.com/docs/plugins/creating-ui/>
- Observable: <https://talk.observablehq.com/t/iframe-sandbox-attribute/193>
- GitHub raw and `github.io`: <https://blog.github.com/news-insights/product-news/heads-up-nosniff-header-support-coming-to-chrome-and-firefox/> and <https://news.ycombinator.com/item?id=9624246>
- Obsidian viewers: <https://github.com/initialcapacity/obsidian-html-viewer> and <https://community.obsidian.md/plugins/better-html-reader>
- Same-origin sandbox escape in an Obsidian plugin: <https://github.com/elias-sundqvist/obsidian-annotator/issues/384>

## Not verified

- No browser was opened. Canvas, `localStorage` throwing, `fetch` blocked by the proposed CSP, and `postMessage` `origin === "null"` are from the docs above, not from Chromium, WebKitGTK or WebView2 in this repo. ADR-032 already says the plugin iframe was not browser-tested.
- Whether wry's navigation handler observes `about:srcdoc`. The allowlist does not include it (`desktop.rs`).
- COOP or COEP on a framed sandboxed response.
- The Pluto article's byte-for-byte Claude CSP (not re-fetched as a primary source). ChatGPT canvas, v0, nbviewer and Notion embeds were not fetched.
- `pages.localhost` as a secure context on this machine.
- That a 1 MiB HTML file stays responsive in WebKitGTK. The cap is a proposal, not a measurement.
