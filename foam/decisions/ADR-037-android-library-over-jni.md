# ADR-037 — Android: the Rust server as a library in the app, the SPA in a WebView on loopback

- **Status**: proposed
- **Date**: 2026-12-30
- **Tags**: #architecture #android #security
- **PRD**: [[../prd/PRD-055-android-app|PRD-055]] · Research: [[../research/android-app|Android app]] §§ 1–2
- **Builds on**: [[ADR-021-rust-core-single-binary|ADR-021]], [[ADR-027-native-desktop-window|ADR-027]]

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
4. The JNI surface stays small and hand-written: start, TLS set-up with the app context, lifecycle signals. Data goes
   over HTTP. UniFFI is reconsidered when Kotlin needs a typed API (share target, widget, native screens).
5. No Git on the phone: no shipped `git` or `ssh`, no Git library. Sync is the WebDAV / S3 engine of
   [[ADR-031-modules-and-sync-engine|ADR-031]].
6. Reusable behaviour goes into `fluffmind-server`, not into Kotlin.

## Alternatives considered

| Alternative | Why rejected |
| ----------- | ------------ |
| The `fluffmind` binary as a child process | May be killed; needs a password passed around; no Java context for certificate checks |
| wry / tao on Android | Its own activity and build tooling for what one short Kotlin file does |
| Native UI (Compose) over UniFFI | A second UI and editor to keep in step |
| A client of a remote server only | The maintainer asked for a self-contained app |
| Git shipped in the APK, or a Git library | Out of scope for the first version (maintainer 2026-12-30); research § 4 |

## Consequences

- **Positive**: one server and one UI for desktop, server and phone; sync, history and trash work unchanged.
- **Negative**: the server lives only as long as the app's process, so nothing runs while the app is closed; the UI's
  quality on a phone depends on the system WebView and `contenteditable`.
- **Constraint**: server code must build for `*-linux-android`; a change to `fluffmind-server` can break the app, so
  Android CI runs on those paths too; every new feature needs a phone answer (works, or hidden).

## References

- `prototypes/android/`, `.github/workflows/android.yml`
