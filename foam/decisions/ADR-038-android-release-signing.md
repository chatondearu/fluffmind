# ADR-038 — Android release signing: the maintainer holds the app signing key, CI holds only an upload key

- **Status**: proposed (maintainer's decisions O17–O20 and O29–O31 of 2026-12-30)
- **Date**: 2026-12-30
- **Tags**: #architecture #android #security #release
- **PRD**: [[../prd/PRD-055-android-app|PRD-055]]
- **Builds on**: [[ADR-037-android-library-over-jni|ADR-037]]

## Context

Android installs an update only over the same signature, so losing or leaking the key that signs installed apps cannot
be undone by us. The app is published on Google Play and also as an APK on GitHub Releases, with one signature. This
repository is public. The method follows the maintainer's nomorecallcenter project.

## Decision

1. **App signing key**: made by the maintainer, on their machine. It signs what users install. It is stored encrypted
   with sops to age recipients, post-quantum from the start, plus an offline backup key. The encrypted file lives in a
   **new private repository of the organisation, for release keys only**, which the maintainer creates (O29), never in
   this one.
2. **Play App Signing** gets that key from the maintainer, wrapped with Google's PEPK tool; Google does not generate
   one.
3. **Upload key**: a separate key. CI signs the Play bundle with it and with nothing else. Its keystore and password
   are secrets of the protected environment (O30); CI has no access to the private repository.
4. **CI**: a job **without secrets** builds the unsigned bundle; a second job, in a protected environment that waits
   for the maintainer's approval, signs that artifact and builds nothing. It runs for version tags only; a pull request
   or a fork gets no secret.
5. **APK**: built and signed with the app signing key on the maintainer's machine only, and attached to the GitHub
   Release by the maintainer. CI never builds the released APK.
6. **The app signing key never enters CI**, in any form, encrypted included.
7. **Fingerprints**: the SHA-256 fingerprints of both certificates (public values) are committed here. The signing job
   checks the bundle's signer, and the maintainer's script checks the APK's, against them; a mismatch fails.
8. **Upload to Play** is by hand in the Console.
9. **Test builds** (O31): there is no stable debug key. CI debug APKs keep a new key each run, so one does not install
   over another; a test that must keep its notes uses Play internal testing or an APK the maintainer signs.

Settled while building it (maintainer, 2026-12-31, [[../board/android-2-signing-bundle|android-2]]):

- **Recipients**: two post-quantum ones, the maintainer's daily identity and an offline backup one. The encrypted file
  is `fluffmind/app-signing.sops.yaml` of `chatondearu/release-keys`.
- **Keys**: both RSA 4096, valid 10950 days, `CN=FluffMind, O=<organisation>`, aliases `app-signing` and `upload`. The
  upload key has no copy outside the environment's secrets.
- **Names**: environment `play-signing`; secrets `ANDROID_UPLOAD_KEYSTORE_BASE64` and
  `ANDROID_UPLOAD_KEYSTORE_PASSWORD`; fingerprints in `android/signing/`.
- **Versions**: an Android build takes `X.Y.Z` and `X.Y.Z-rc.N` (N 1 to 98) only (O21).
- **GitHub Release**: releases are immutable, so once `android/signing/app-signing.sha256` is committed the release
  workflow leaves a draft; the maintainer attaches the APK and publishes.
- **Tools**: `sops` 3.13.3 and `age` 1.3.2 (`mise.toml`).

## Alternatives considered

| Alternative | Why rejected |
| ----------- | ------------ |
| Google generates the app signing key | The APK on GitHub could not carry the same signature |
| CI builds and signs the APK | The app signing key would have to enter CI |
| One key for upload and app signing | A CI leak would leak the key that signs installed apps; an upload key can be reset |
| The encrypted key in this repository | It is public: the file would be open to anyone for ever |
| Play only, no APK | Maintainer chose an APK too (O20) |
| An existing private repository for the encrypted key | More people and tools with access (O29) |
| The upload key as a sops file, CI holding a deploy key and an age key | CI would have a way into the repository of the app signing key (O30) |
| A stable debug key in repository secrets | One more key to hold, for a tester who is the maintainer (O31) |

## Consequences

- **Positive**: a CI compromise costs an upload key, which Play lets the organisation reset; one signature for Play and
  GitHub, so a user can move between them.
- **Negative**: each release has manual steps (approve, upload, build and attach the APK); the APK is only as
  reproducible as the maintainer's machine; losing every copy of the app signing key and its age recipients ends
  updates of the APK.
- **Accepted risk**: building the APK runs the tag's build code and dependencies on the maintainer's machine, as the
  user who can read the age identity and use their `gh` login. Removing the secret variables from the build does not
  sandbox it ([[../board/android-19-signing-ci-or-dedicated|android-19]]).
- **Constraint**: the maintainer makes and handles every key; no agent does. Before the first key is made: check that
  the sops and age versions support post-quantum recipients, that age accepts the backup recipient beside them (to the
  author's knowledge it refuses to mix post-quantum and classic recipients in one file), and Play's requirements for a
  key the developer provides.

## References

- [[../board/android-2-signing-bundle|android-2]], [[../board/android-0-play-console|android-0]], `RELEASING.md`
