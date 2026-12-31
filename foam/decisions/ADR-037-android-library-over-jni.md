# ADR-037 — Android: the Rust server as a library in the app, the SPA in a WebView on loopback

- **Status**: proposed
- **Date**: 2026-12-30
- **Tags**: #architecture #android #security
- **PRD**: [[../prd/PRD-055-android-app|PRD-055]] · Research: [[../research/android-app|Android app]] §§ 1–2
- **Builds on**: [[ADR-021-rust-core-single-binary|ADR-021]], [[ADR-025-remote-servers-local-proxy|ADR-025]],
  [[ADR-027-native-desktop-window|ADR-027]] · Signing: [[ADR-038-android-release-signing|ADR-038]]
- **Amends**: [[ADR-031-modules-and-sync-engine|ADR-031]] § 1.2 and [[ADR-025-remote-servers-local-proxy|ADR-025]] § 7
  (Android only)

## Context

FluffMind for Android keeps notes on the phone and reuses the server and the SPA. ADR-021 ships one program, which
Android does not allow as such: a program only runs from the app's native library folder, and Android 12+ may kill
child processes. The prototype ran the server inside the app's process and was tried on a phone.

## Decision

1. `fluffmind-server` is built as a library (`cdylib`) and runs in the app's process. A thin adapter crate is the only
   code that knows JNI.
2. The UI is the embedded SPA in a system WebView on `http://127.0.0.1`. No native re-implementation of screens or
   vault rules.
3. Any app on the phone can reach loopback, so the instance is **always locked** with a lock no secret opens. The
   session is created in-process and handed to the WebView as a cookie.
4. The JNI surface stays small and hand-written: start, TLS set-up with the app context, the device's name, lifecycle
   signals. Data goes over HTTP. UniFFI is reconsidered when Kotlin needs a typed API (share target, widget, native
   screens).
5. No Git on the phone: no shipped `git` or `ssh`, no Git library. Sync is the WebDAV / S3 engine of
   [[ADR-031-modules-and-sync-engine|ADR-031]].
6. Reusable behaviour goes into `fluffmind-server`, not into Kotlin.

Added 2026-12-30 (maintainer's decisions, [[../prd/PRD-055-android-app|PRD-055]]):

7. **Permissions** are `INTERNET` and `FOREGROUND_SERVICE` (was: `INTERNET` only). The second is for one short service
   (`shortService`) that lets the work started on leave finish. Nothing else runs while the app is away.
8. **Several vaults**, each a folder of the app's private storage that the app chooses.
9. **Remote servers** are offered through the same local proxy as on desktop
   ([[ADR-025-remote-servers-local-proxy|ADR-025]]): online only, no cached note, the device credential in the
   private database. One difference from desktop: § 12.
10. Certificates: the system's authorities and those the user installed on the phone, for sync and remote servers.
11. The WebDAV and S3 modules are allowed for the instance on a fresh install (ADR-031 § 1.2 amended).
12. **Unsaved remote text** (O28): the text of an edit of a remote note that the server has not saved is kept in the
    app's private storage until it is saved or discarded, with what a later save needs to stay conditional. Nothing
    else of a remote note is kept: this is not an offline copy. Android may end the app at any time, and memory alone
    would lose the edit (ADR-025 § 7 and PRD-045 R3a amended for the phone).

Added 2026-12-31 (card [[../board/android-5-sync-tls|android-5]], maintainer's choice). § 10 is Android's own
verifier (`rustls-platform-verifier`). Its Kotlin half is published only in its authors' Maven repository on GitHub:
Gradle asks it for the group `org.rustls` alone and checks the AAR and POM against the SHA-256 of
`android/gradle/verification-metadata.xml`. Not chosen: a copy of the source in `android/`; the repository unchecked.

Added 2026-12-30 (card [[../board/android-12-loopback-cookie|android-12]], maintainer chose the WebKit rule).
Cookies ignore the port, so § 3's session would follow a note's request to another program's port. **Every
instance**, desktop and server included:

13. The SPA never shows an image or media whose address is another loopback port.
14. The page is served with `Cross-Origin-Embedder-Policy: credentialless` (no cookie on a cross-origin load,
    redirects included; also on every document the page frames) and frames only its own origin.
15. WebKit ignores § 14's first header, so a WebKit user agent also gets `img-src` / `media-src 'self' data:
    blob: https:`: an `http://` web image does not show there.
16. The activity refuses the WebView any request to another loopback port.
17. HTML drawn from note content drops `crossorigin`: `use-credentials` sends the cookie despite § 14 (proven
    with a Mermaid label in Chromium, CI of 2026-12-30).
18. An HTML page answers `Cross-Origin-Resource-Policy: cross-origin` to a frame of the app or of a page
    (`Sec-Fetch-Dest: iframe` and `Sec-Fetch-Site: same-origin` or `cross-site`), else `same-origin`:
    Firefox blocked the sandboxed page under § 14 (maintainer, 2026-12-30). Another loopback port is
    `same-site`; another website stays out by `frame-ancestors 'self'`. The relay still refuses a `cross-site` request
    (ADR-025 § 5): a link inside a remote page does not load.

Not covered: a link the user follows in a desktop browser (a navigation, not a load):
[[../board/android-13-clicked-loopback-link|android-13]].


## Alternatives considered

| Alternative | Why rejected |
| ----------- | ------------ |
| The `fluffmind` binary as a child process | May be killed; needs a password passed around; no Java context for certificate checks |
| wry / tao on Android | Its own activity and build tooling for what one short Kotlin file does |
| Native UI (Compose) over UniFFI | A second UI and editor to keep in step |
| A client of a remote server only | The maintainer asked for a self-contained app; remote vaults come beside the local ones |
| Offline copies of remote notes | Out of scope (maintainer 2026-12-30); ADR-025 § 7 caches no note |
| Unsaved remote text in memory only, as desktop | Android ending the app is ordinary: a silent loss (O28) |
| No editing of a remote note while its server is unreachable | A connection can drop in the middle of an edit (O28) |
| WorkManager for the sync on leave; no service at all | More permissions and AndroidX; a likely network cut (maintainer chose the short service) |
| Git shipped in the APK, or a Git library | Out of scope for the first version (maintainer 2026-12-30); research § 4 |

## Consequences

- **Positive**: one server and one UI for desktop, server and phone; sync, history and trash work unchanged.
- **Negative**: the server lives only as long as the app's process, so nothing runs while the app is closed; the UI's
  quality on a phone depends on the system WebView and `contenteditable`.
- **Constraint**: server code must build for `*-linux-android`; a change to `fluffmind-server` can break the app, so
  Android CI runs on those paths too; every new feature needs a phone answer (works, or hidden).

## References

- `android/` (was `prototypes/android/`), `.github/workflows/android.yml`
