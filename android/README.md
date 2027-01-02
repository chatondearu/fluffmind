# FluffMind for Android

The Rust server and the web app inside one Android app: notes stay on the phone, no network needed
([ADR-037](../foam/decisions/ADR-037-android-library-over-jni.md)). A public test build: the APK is on the
[GitHub releases](https://github.com/chatondearu/fluffmind/releases), not on Google Play yet.
[PRD-055](../foam/prd/PRD-055-android-app.md) and its cards
([epic](../foam/board/epic-android.md)) say what is missing before Google Play.

## Install a test build

Android 11 or later.

### From a release

1. On the phone, open [Releases](https://github.com/chatondearu/fluffmind/releases) and, in the newest one that has it,
   download `fluffmind-android-<version>.apk` (the first is in
   [v2.0.0-rc.4](https://github.com/chatondearu/fluffmind/releases/tag/v2.0.0-rc.4)).
2. Open it and allow your browser or file manager to install unknown apps when Android asks.

A newer release's APK installs over it and keeps the notes. How to check the download:
[Install § Android](../apps/docs/guide/install.md#android).

### A debug build from CI

To try a change that is not released. A debug build is signed with another key, so it does not install over the release
APK: uninstall that one first, which **deletes its notes** (export them before).

1. Open the latest run of the **Android** workflow on GitHub (signed in) and download the artifact
   `fluffmind-debug-apk`.
2. Unzip it: it holds `fluffmind.apk`.
3. Open the APK on the phone and allow your browser or file manager to install unknown apps when Android asks. Or, with
   USB debugging on: `adb install fluffmind.apk`.

> **Uninstalling the app deletes its notes**, and so does updating a debug build: each one is signed with a new debug
> key, so Android asks you to uninstall the old one first. Use it with notes you can lose.

A debug build lets a computer you allowed over USB copy the notes out:

```sh
adb exec-out run-as net.neomatix.fluffmind tar -c -C files/vaults . > notes.tar
```

The application id changed to `net.neomatix.fluffmind` on 2026-12-31. A test build installed before that is a separate
app for Android: its notes are not carried over. Export them from it (Settings → Vault) before you uninstall it, then
import the zip in the new app.

If the app does not start, the screen says why and **Copy logs** puts the versions, the reason and the server's log
lines on the clipboard. The app sends nothing.

## Privacy and licences

The [privacy policy](../apps/docs/privacy.md) (and [its French](../apps/docs/fr/privacy.md)) says what the app keeps and
sends: change it with any change to that. **Settings → About** links it and lists the licences of the build, which
`build-rust.sh` writes with `scripts/licences.mjs` (after the SPA is built). A new Gradle library goes in that script's
`GRADLE` list; CI fails otherwise.

## Files

"Attach file", `/image` and `/media` offer **Take a photo** (through the camera app; FluffMind holds no camera
permission), **Photos** (the system's photo picker, where the phone has it) and **Files**. "Open in new tab" and a
PDF's "Open" offer **Open in…** (another app gets a copy of that one file, not the address of the app's server) and
**Save to…**. The 25 MiB cap and the accepted types are those of the desktop: a HEIC photo is refused.

## HTTPS and sync

WebDAV and S3 targets work as on desktop, encrypted ones included. Both modules are allowed on a fresh install; switch
them on per vault (Settings → Vault → Modules). Targets run while the app is open, when it comes to the foreground and
when it is left: `SyncService`, a `shortService` foreground service, waits for the page's saves, runs them and stops,
after 170 s at most.

The server checks certificates with Android's own verifier: the system's authorities, and those you installed on the
phone (Android's Settings → Security → Install a certificate → CA certificate). Its Kotlin half comes from the
[rustls-platform-verifier](https://github.com/rustls/rustls-platform-verifier) authors' Maven repository, at the version
`rust/Cargo.lock` names, with its SHA-256 in `gradle/verification-metadata.xml`. When that version changes, the build
fails. The **Android** run's "Hashes of the certificate verifier's files" step prints what CI just downloaded: do not
pin that on its own word. Download the `.aar` and the `.pom` yourself, on another machine, from the repository
`settings.gradle.kts` names, and copy the hashes only when both sides agree:

```sh
v=<version>
base=https://github.com/rustls/rustls-platform-verifier/raw/maven-archive/android-release-support/maven
for f in aar pom; do
  file="rustls-platform-verifier-$v.$f"
  # Hashed only once downloaded: a failed download must print no hash.
  curl -fsSL -o "$file" "$base/org/rustls/rustls-platform-verifier/$v/$file" && sha256sum "$file"
done
```

The files of a released version do not change: a difference, or a new hash for a version already pinned, stops the
update.

## Backup and device transfer

Nothing of the app's data leaves the phone through Android: no cloud backup (`allowBackup="false"`) and no
device-to-device transfer (`res/xml/data_extraction_rules.xml`, needed from Android 12, which copies the app despite
`allowBackup`). `fluffmind.db` holds sync passwords, the age key and device credentials in plain; the vault notes are
left out too. To move notes to a new phone, export each vault (Settings → Vault) and import the zip there, or add the
same sync target on both.

## Build it

CI does it (`.github/workflows/android.yml`). By hand: Rust with the two Android targets, an Android SDK (36), the NDK
pinned in `gradle.properties`, JDK 17 and Gradle 8.13, then from the repository root:

```sh
pnpm install && pnpm --filter @fluffmind/web run generate
ANDROID_NDK_HOME=<ndk> bash android/build-rust.sh arm64-v8a
cd android && gradle assembleDebug
```

The release APK and bundle come out unsigned. Signing them: [RELEASING.md](../RELEASING.md)
§ Android.

## Layout

- `rust/`: the server as a library (`start(files)`), its logs sent to logcat, with tests on the host:
  `cargo test --locked`. Its own Cargo workspace; `RELEASING.md` refreshes its lock with each version.
- `app/`: the activity, its WebView, the sync service and the JNI declarations.
- `check-16kb.sh`: every native library and the package are aligned for 16 KB memory pages.
- `e2e/smoke.mjs`: the offline check on an emulator; it needs `adb` and one device. It ends by
  exporting the vault through "Save to…", uninstalling, and importing the zip back: run it on a
  throwaway device, it removes `notes*.zip` from Downloads and the app's data.
- `e2e/attachments.mjs`: the sources of "Attach file", a picked file's bytes in `attachments/`, "Open in…" and
  "Save to…". It clears the app's data and removes `ff-doc*.pdf` from Downloads.
- `e2e/sync.mjs`: HTTPS (a CA installed as a user CA, and one that is not) and WebDAV, S3 and encrypted targets. It
  needs `openssl`, `aws`, `age`, a WebDAV and an S3 server (variables as in `.github/workflows/android.yml`) and an
  emulator that allows `adb root`; it uninstalls the app first.
- `e2e/leave.mjs`: the sync on open and on leave with two vaults, a process killed mid-run and a run held past the
  service's limit (about 5 minutes). WebDAV variables only; it uninstalls the app first.
- `e2e/backup.mjs`: a device transfer and a cloud backup, through Android's local transport, copy no file of the
  app. It needs the APK built without the rules too (`-Pfluffmind.testNoExtractionRules=true`); it uninstalls the app.
- CI runs these scripts on the `minified` build type: the release build (R8), debuggable by its manifest
  (`src/minified`); CI checks its code is the release's, byte for byte.
