# FluffMind for Android

The Rust server and the web app inside one Android app: notes stay on the phone, no network needed
([ADR-037](../foam/decisions/ADR-037-android-library-over-jni.md)). Not published yet:
[PRD-055](../foam/prd/PRD-055-android-app.md) and its cards
([epic](../foam/board/epic-android.md)) say what is missing before Google Play.

## Install a test build

Android 11 or later.

1. Open the latest run of the **Android** workflow on GitHub (signed in) and download the artifact
   `fluffmind-debug-apk`.
2. Unzip it: it holds `fluffmind.apk`.
3. Open the APK on the phone and allow your browser or file manager to install unknown apps when Android asks. Or, with
   USB debugging on: `adb install fluffmind.apk`.

> **Uninstalling the app deletes its notes**, and so does updating a test build: each one is signed with a new debug
> key, so Android asks you to uninstall the old one first. Use it with notes you can lose.

A debug build lets a computer you allowed over USB copy the notes out:

```sh
adb exec-out run-as io.github.chatondearu.fluffmind tar -c -C files/vaults . > notes.tar
```

If the app does not start, the screen says why and **Copy logs** puts the versions, the reason and the server's log
lines on the clipboard. The app sends nothing.

## Build it

CI does it (`.github/workflows/android.yml`). By hand: Rust with the two Android targets, an Android SDK (36), the NDK
pinned in `gradle.properties`, JDK 17 and Gradle 8.13, then from the repository root:

```sh
pnpm install && pnpm --filter @fluffmind/web run generate
ANDROID_NDK_HOME=<ndk> bash android/build-rust.sh arm64-v8a
cd android && gradle assembleDebug
```

## Layout

- `rust/`: the server as a library (`start(files)`), its logs sent to logcat, with tests on the host:
  `cargo test --locked`. Its own Cargo workspace; `RELEASING.md` refreshes its lock with each version.
- `app/`: the activity, its WebView and the JNI declaration.
- `check-16kb.sh`: every native library and the package are aligned for 16 KB memory pages.
- `e2e/smoke.mjs`: the offline check on an emulator; it needs `adb` and one device. It ends by
  exporting the vault through "Save to…", uninstalling, and importing the zip back: run it on a
  throwaway device, it removes `notes*.zip` from Downloads and the app's data.
