# FluffMind for Android — prototype

The Rust server and the web app inside one Android app: notes stay on the phone, no network needed. Why it is built this
way, and what is missing: [`foam/research/android-app.md`](../../foam/research/android-app.md).

## Install it on a phone

Android 11 or later.

1. Open the latest run of the **Android prototype** workflow on GitHub (signed in) and download the artifact
   `fluffmind-prototype-apk`.
2. Unzip it: it holds `fluffmind-prototype.apk`.
3. Open the APK on the phone and allow your browser or file manager to install unknown apps when Android asks. Or, with
   USB debugging on: `adb install fluffmind-prototype.apk`.

> **Uninstalling the app deletes its notes**, and so does updating it: each build is signed with a new debug key, so
> Android asks you to uninstall the old one first. Use it with notes you can lose.

A debug build lets a computer you allowed over USB copy the notes out:

```sh
adb exec-out run-as io.github.chatondearu.fluffmind tar -c -C files/vaults . > notes.tar
```

## Build it

CI does it (`.github/workflows/android.yml`). By hand: Rust with the two Android targets, an Android SDK (35) and NDK,
JDK 17 and Gradle 8.11, then from the repository root:

```sh
pnpm install && pnpm --filter @fluffmind/web run generate
ANDROID_NDK_HOME=<ndk> bash prototypes/android/build-rust.sh arm64-v8a
cd prototypes/android && gradle assembleDebug
```

## Layout

- `rust/`: the server as a library (`start(files)`), with its test on the host: `cargo test`.
- `app/`: the activity, its WebView and the JNI declaration.
- `e2e/smoke.mjs`: the offline check on an emulator; it needs `adb` and one device.
