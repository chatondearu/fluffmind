---
title: "build(android): release signing, version code, Play bundle and GitHub APK"
status: in-review
priority: P2
updated: 2026-12-31
blocked_by: [android-1-product-project]
---

Epic: [[epic-android]] · Plan [[../plans/PLAN-055-android-app|PLAN-055]] · decisions O15, O18–O21,
O29–O31 ([[../decisions/ADR-038-android-release-signing|ADR-038]]).

## Goal

An update installs over the previous build, CI produces the bundle Play accepts, and the maintainer produces the APK
with the same app signature.

## Scope

- Release build type: minified; ABIs `arm64-v8a` and `x86_64` (O15); `versionCode` per O21, `versionName` = the release
  version. The Play bundle and the APK of one version share both.
- CI, on a version tag: a job with no secret builds the unsigned bundle; a job in a protected environment, after the
  maintainer's approval, signs it with the upload key and checks the signer's certificate fingerprint. The signing job
  builds no project code; its actions are pinned. No key, keystore or password in this repository; pull requests from
  forks get no secret. The app signing key is never a CI input. The upload keystore and its password are secrets of
  the protected environment (O30): CI has no access to the private repository.
- No stable debug key (O31): CI debug APKs keep a new key each run; lasting tests use Play internal testing or an APK
  the maintainer signs.
- A script the maintainer runs on their machine: builds the APK from the tag, decrypts the app signing key only for the
  signing step, leaves no clear copy behind, checks the certificate fingerprint of the result.
- Both certificates' SHA-256 fingerprints committed (public values).
- A minified but debuggable variant for the emulator, so R8 cannot break JNI unnoticed.
- `RELEASING.md`: approve, download the bundle, upload by hand (O19), build the APK, attach it to the GitHub Release
  (O20). A release before 2.1 is not blocked by any of this.

## Acceptance

CI:

- [ ] The unsigned bundle builds in a job that declares no secret and no environment; a fork PR builds and never fails
      for lack of a key.
- [ ] The signing step and the fingerprint check run in a test with a throwaway key generated in the job: a wrong
      certificate fails.
- [ ] The APK script runs with a throwaway key and rejects an APK signed by another.
- [ ] The version code computed for successive versions strictly increases (test on a table: rc → final → patch).
- [ ] Install version N on the emulator, write a note, install N+1 over it (same throwaway key): the note is there.
- [ ] The minified variant passes the offline smoke.

Maintainer:

- [ ] Before making keys: the checks of ADR-038 § Consequences (post-quantum sops / age, backup recipient, Play's key
      requirements).
- [x] A new private repository of the organisation created, for release keys only (O29): `chatondearu/release-keys`
      (maintainer, 2026-12-30; empty but for its README). Agents do not touch it.
- [ ] App signing key made, encrypted (sops / age, offline backup key) into that repository; a restore with the backup
      key tried; given to Play App Signing with PEPK.
- [ ] Upload key made; protected environment with required approval and tag rule; its secrets set (never in chat).
- [ ] The bundle of a test tag is accepted by the Console; the fingerprints the Console shows match the committed ones.
- [ ] The APK built by the script is attached to a test release.

Phone:

- [ ] A newer signed build installs over an older one and keeps the notes. (Prototype installs are uninstalled once;
      export their notes first. A build from before the id became `net.neomatix.fluffmind`, 2026-12-31, is a separate
      app: export its notes, then import them into the new one.)
- [ ] The APK from GitHub installs, then the Play internal version installs over it (and the reverse with a higher
      version), notes kept.
