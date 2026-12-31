# Android app — prototype (2026-12)

#architecture #android #research

- **Status**: prototype; on 2026-12-30 the maintainer tried the APK (it works) and chose to publish on Google Play:
  [[../prd/PRD-055-android-app|PRD-055]], [[../decisions/ADR-037-android-library-over-jni|ADR-037]]
- **Date**: 2026-12-29
- **Asked by**: maintainer: a self-contained Android app (not a client of a remote server), notes on the device,
  the existing SPA as its UI, first as a debug APK that opens, edits and saves a note offline
- **Decided by the maintainer (2026-12-29)**: name FluffMind, id `net.neomatix.fluffmind` (changed by the maintainer on 2026-12-31);
  notes in the app's private storage; permission `INTERNET` only, Android backup off (2026-12-30: `FOREGROUND_SERVICE`
  added, [[../prd/PRD-055-android-app|PRD-055]] O1)
- **Constraints**: [[../decisions/ADR-021-rust-core-single-binary|ADR-021]] (one Rust server, SPA embedded),
  [[../decisions/ADR-027-native-desktop-window|ADR-027]] (a system WebView on the loopback server)
- **Code**: `prototypes/android/` (its own Cargo workspace and Gradle project; `crates/` is unchanged), since
  [[../board/android-1-product-project|android-1]] the product project `android/`; the rest of this note describes the
  prototype

## TL;DR

1. The Rust server runs **inside the app's process**, as a library with one JNI function. The WebView shows the
   embedded SPA from `127.0.0.1`.
2. Any app on the phone can reach `127.0.0.1`, so the server is always locked. The app hands its WebView a session
   cookie; no password opens it.
3. **Git is the gap**: Android has no `git`, so snapshots and GitHub vaults are off. Notes, search, note history and
   Recently deleted do not need it.
4. For sync, WebDAV and S3 come first: they are already Rust, and need one TLS setup step on Android. Git needs a
   `git` and an `ssh` shipped in the APK (§ 4).

## 1. How the server runs: library, not binary

| | Library over JNI (chosen) | The `fluffmind` binary as a child process |
| --- | --- | --- |
| Android's rules | An ordinary app thread | Only runs from the app's native library folder, under a `lib*.so` name; Android 12+ may kill child processes |
| Session | Created in-process, handed to the WebView | Needs a password passed to the child, then a login call |
| HTTPS (sync, remote servers) | The certificate check can be set up: it needs the app's Java context | Cannot: a child process has no Java VM, so it would need its own list of certificate authorities |
| Failure | A start error comes back as an exception and is shown | Exit code and log to collect |
| Cost | About 100 lines of Rust; no change in `crates/` | No Rust; more Kotlin to supervise the child |

**JNI by hand, not UniFFI**: the interface is one function, `start(filesDir)`, answering a URL and a cookie. UniFFI adds a
code generator and the JNA library, worth it once Kotlin calls a real typed API (native screens, a share target, a
widget).

**wry / tao** (the desktop window) also target Android, but bring their own activity and build tooling. A WebView
activity is one short Kotlin file.

## 2. What the prototype does

```
 MainActivity (Kotlin)            libfluffmind_android.so (Rust)
 ┌────────────────────┐  start()  ┌──────────────────────────────────┐
 │ thread ────────────┼──────────►│ fluffmind-server, unchanged       │
 │ cookie + loadUrl ◄─┼───────────│ 127.0.0.1:8788, locked            │
 │ WebView ───────────┼── HTTP ──►│ SPA + /api/*                      │
 └────────────────────┘           └───────────────┬──────────────────┘
                                   files/fluffmind/      fluffmind.toml, *.db
                                   files/vaults/notes/   the Markdown files
```

- **Port**: 8788, so the page keeps its local storage (theme, open tabs); any free port when another app holds it.
- **Lock**: a password lock with an empty hash, never written to `fluffmind.toml`: every login is refused. "Lock" in the
  app signs in again by itself. The lock cannot be changed from Settings → Security.
- **Leaving the app**: `onPause` calls the desktop window's save hook (`__fluffmindClose`), so an edit is saved before
  the autosave pause ends. The server stops with the process; note writes are atomic.
- **Links** to other sites open in the browser. Plain HTTP is allowed to `127.0.0.1` only.
- **Android 11 or later** (API 30), arm64 for phones and x86-64 for the emulator, no AndroidX dependency.

## 3. What does not work yet

- **Git** snapshots and GitHub vaults (§ 4).
- **HTTPS from the server**: WebDAV, S3 and remote servers fail. `rustls-platform-verifier` must be initialised with the
  app's Java context (one JNI call, plus its small Android component in Gradle). The sync scheduler is off too.
- **Attach file** and downloads: the WebView needs a file chooser and a download handler.
- **Getting notes out**: private storage is invisible to file managers, and **uninstalling the app deletes the notes**.
- **Updates**: each CI run signs the debug APK with a new key, so a newer build does not install over an older one:
  uninstall first, which deletes the notes. The same holds for a future release-signed app with this id.
- **Moves without replacing**: `fsio.rs` uses `renameat2(RENAME_NOREPLACE)` on Linux and macOS only. On Android a move
  checks the target, then renames. In private storage nobody else writes there, so the race is theoretical; adding
  `target_os = "android"` closes it (API 30 has the call).
- **Server logs** go nowhere: they are written to stderr, which Android drops.

## 4. The main risk: Git

Every Git call goes through `snapshot::git_command` with the path in `Config.git`. Without one, a snapshot answers
`unavailable`, `/api/session` says `git: false`, and no save depends on it.

| Way | What it takes | Verdict |
| --- | --- | --- |
| A. Ship `git` and an SSH client in the APK | Cross-compile both with the NDK, name them `lib*.so` (only the native library folder may hold programs), link their helpers from the app's data folder, pass `Config.git` and `Config.ssh`. No change to the snapshot code. Git is GPLv2: its source must be offered. Android 12+ may kill child processes, though these are short | First choice if Git is wanted |
| B. A Git library (gitoxide or libgit2) | Rewrite commits, the in-memory replay, fetch, upload, the marker and the clone (about 3 000 lines across `snapshot*` and `github.rs`), and keep both versions correct | No, unless the server drops the host `git` everywhere |
| C. No Git on the phone | Sync with WebDAV or S3; a computer or a server with the same vault does the Git snapshots | Recommended |

C works with today's rules: a vault has one two-way sync, and the phone's vault uses the WebDAV or S3 one. The computer's
vault must then use that same target, with Git as commit-only there. Note history and Recently deleted
([[../decisions/ADR-036-version-store|ADR-036]]) need no Git and run on the phone.

Sync also needs a decision on **when** it runs: Android freezes an app in the background, so the server's timer stops with
it. Syncing on open and on leave is simple; syncing while closed needs WorkManager.

## 5. Verified

See the pull request for the run, the APK and the screenshots.

- On Linux (`cargo test` in `prototypes/android/rust`): the library starts, saves a note to the vault folder and reads it
  back with its session; without it, or with an older one, 401; no login is accepted.
- On an emulator in CI (`prototypes/android/e2e/smoke.mjs`, Android 15, x86-64, airplane mode): create a note, find it in
  the app's folder, end the app, read it again, edit it, leave the app, find the edit in the file; a request from
  outside the app gets 401.
- **Not verified**: a real phone, the arm64 library (built, never run), whether an edit survives closing the app from the
  recents within the 1.5 s autosave pause (the emulator check does not tell the two saves apart), typing with an Android keyboard (the editor is
  `contenteditable`, where keyboards with suggestions often misbehave), a long background stay, a large vault, battery.

## 6. Recommendation

Keep the library design. Next, in order:

1. Try the APK on the phone, the keyboard above all: it decides whether the SPA editor is good enough on Android.
2. A stable debug signing key, so that an update keeps the notes.
3. Export and import (a share or "Save to…" of the vault), before real notes go in.
4. TLS setup, then WebDAV / S3 sync on open and on leave (way C).
5. File chooser for attachments, a share target.

An ADR should record the library design once the maintainer keeps the direction.
