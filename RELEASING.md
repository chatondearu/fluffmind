# Releasing

A release is a `v<version>` tag on `main`. The tag runs
[`.github/workflows/release-portable.yml`](.github/workflows/release-portable.yml) (workflow
**Release**); nothing is published by hand, except with an Android APK (§ Android).

## Version

[Semantic Versioning](https://semver.org/). `2.x` is the Rust binary (v1, the Node app, was
never tagged). A `-` suffix (`2.0.0-beta.1`, `2.1.0-rc.1`) makes a pre-release.

The version lives in two files, and the workflow refuses a tag that disagrees with either:

- `crates/fluffmind-server/Cargo.toml` (and its entry in `Cargo.lock`): `fluffmind --version`
  and the MCP server info read it at build time;
- the root `package.json`.

The workspace packages (`apps/*`, `packages/*`) are private and keep `0.0.1`. The frozen
daemon crate keeps its own version.

## Cut a release

1. On a branch, bump the version in `crates/fluffmind-server/Cargo.toml` and `package.json`,
   then refresh both locks, the Android app's too (its build is `--locked`):
   `mise exec -- cargo update -p fluffmind-server --offline` and
   `mise exec -- cargo update -p fluffmind-server --offline --manifest-path android/rust/Cargo.toml`.
   Each should change only `fluffmind-server`'s version: check the diff.
2. In `CHANGELOG.md`, rename `## [Unreleased]` to `## [<version>] - <YYYY-MM-DD>`, add an
   empty `## [Unreleased]` above it and update the link references at the bottom. Build the
   section from the PRs merged since the last tag (`gh pr list --state merged --search
   "merged:>YYYY-MM-DD"`). Its text becomes the GitHub Release notes, as written.
3. Open the PR, wait for CI to be green, merge it.
4. Tag the merge commit on `main` and push the tag:

   ```sh
   git switch main && git pull
   git tag -a v<version> -m "Fluffmind <version>"
   git push origin v<version>
   ```

5. Once the GitHub Release is published, point the Homebrew formula (the tap is this
   repository, `Formula/fluffmind.rb`) and the Nix package (`nix/fluffmind-desktop.json`, the
   flake's `fluffmind-desktop`) at it, on a branch, and merge the PR when CI is green:

   ```sh
   git switch -c chore/brew-<version> origin/main
   scripts/bump-formula.sh <version>   # downloads the 3 formula archives + linux-x64-desktop, hashes them, checks SHA256SUMS
   git commit -am "chore(brew): fluffmind <version>"
   ```

   The script stops if a hash disagrees with `SHA256SUMS`. Never push it to `main` directly.
   On a NixOS machine, `nix build .#fluffmind-desktop` then checks the Nix package builds.

## What CI does on the tag

1. **version**: the tag, `Cargo.toml` and `package.json` agree, and `CHANGELOG.md` has a
   `## [<version>]` section. Otherwise the run stops before building anything.
2. **package** (5 runners): builds the SPA and `fluffmind` for `darwin-arm64`, `darwin-x64`,
   `linux-x64` (static musl), `linux-x64-desktop` (glibc on `ubuntu-22.04`, the native window,
   WebKitGTK 4.1) and `win-x64`, checks `fluffmind --version`, smokes the binary
   (`scripts/portable-smoke.mjs`: start → save → snapshot → MCP → stop; `serve`, never a
   window) and packs `fluffmind-<target>.tar.gz` (`.zip` on Windows) with its `SHA256SUMS` line.
   The `linux-x64-desktop` entry also packs `fluffmind-linux-x64.deb`, `.rpm` and `.AppImage`
   (`scripts/linux-packages.mjs`) and starts each on a clean image
   (`scripts/linux-package-smoke.sh`). A pull request touching the packaging runs that entry
   alone and publishes nothing.
3. **image**: `docker compose up --build`, the team-mode smoke (`scripts/image-smoke.mjs`),
   then pushes `ghcr.io/chatondearu/fluffmind:<version>`, plus `:latest` for a stable release
   only: a pre-release publishes its exact version tag alone. linux/amd64 only.
4. **release**: creates the GitHub Release `Fluffmind <version>` as a **draft** (a
   pre-release when the version has a `-` suffix) with the CHANGELOG section as notes, uploads
   the five archives, the three Linux packages and one merged `SHA256SUMS` to it (it stops if one
   is missing), then
   publishes it. It refuses a tag
   whose release is already published, and replaces a draft left by an earlier attempt. With an
   Android app signing key committed, it leaves the draft for the maintainer to publish
   (§ Android).

The repository has [immutable releases](https://docs.github.com/en/code-security/supply-chain-security/understanding-your-software-supply-chain/immutable-releases)
on: once a release is published its assets and tag are locked (only the title, notes and the
pre-release / latest flags stay editable), and a deleted release's tag name can never be used
again. So every asset must be on the draft before it is published, and a published release
that is missing assets cannot be fixed: cut the next version. `v2.0.0-beta.1` is such a case:
it shipped the GHCR image (`ghcr.io/chatondearu/fluffmind:2.0.0-beta.1`) but its release
was published before the uploads and has no binaries.

Nothing is published unless every binary smoked; the GitHub Release comes last, after the
image is pushed.

## Verify

- The release page lists 5 archives, the `.deb`, `.rpm`, `.AppImage` and `SHA256SUMS`, and is
  marked pre-release when it should be.
- On a Linux desktop, double-click the `.deb` or `.rpm` (the software center installs it) and
  run the AppImage: CI installs and starts them in containers, never through a software center.
- Download one archive: `shasum -a 256 -c SHA256SUMS --ignore-missing`, then
  `./fluffmind --version` prints `fluffmind <version>`.
- With the Android key committed: download `fluffmind-android-<version>.apk` and its
  `.apk.sha256` into one folder: `sha256sum -c fluffmind-android-<version>.apk.sha256` prints
  `OK`, and `node scripts/android-signing.mjs check-apk fluffmind-android-<version>.apk`
  (`ANDROID_HOME` set) accepts the certificate. `v2.0.0-rc.4` has no `.apk.sha256`: certificate
  check only.
- `docker pull ghcr.io/chatondearu/fluffmind:<version>` works without logging in (see
  below for the first release).
- After the formula PR (step 5) is merged: `brew update && brew upgrade fluffmind` (or
  `brew install fluffmind` after the `brew tap` of README § Homebrew), then
  `brew test fluffmind` and `fluffmind --version`. With the service on (`brew services
  start fluffmind`), `brew services restart fluffmind` runs the new binary; `brew services
  list` shows it `started`.

**First release only**: GHCR creates the `fluffmind` package **private**, even from a public
repository. Make it public once: GitHub profile → **Packages** → `fluffmind` → **Package
settings** → **Danger Zone** → **Change visibility** → Public. Until then Coolify and
`docker pull` get "unauthorized". The `org.opencontainers.image.source` label in the
`Dockerfile` links the package to the repository (its access, not its visibility).

## Android

Design: [ADR-038](foam/decisions/ADR-038-android-release-signing.md). Two keys, both made by the
maintainer with `scripts/android-signing.mjs`; no agent makes or handles them.

| Key | Signs | Where it is |
| --- | ----- | ----------- |
| App signing (`app-signing`) | What users install: the APK here, and Play's downloads | Encrypted in the private repository `chatondearu/release-keys`, never in CI |
| Upload (`upload`) | The bundle sent to Play | Secrets of the GitHub environment `play-signing`, no other copy |

Both certificates' SHA-256 fingerprints are committed in `android/signing/`. Each command refuses
to overwrite a key, a secret, a fingerprint or an output, and prints no password.

**Versions**: an Android build accepts `X.Y.Z` and `X.Y.Z-rc.N` (N from 1 to 98) only
(`android/version-code.sh`, `MINOR` and `PATCH` at most 99). The tag `v*` starts
[`android-release.yml`](.github/workflows/android-release.yml), separate from **Release**.

### Tools

Linux x86_64 (the NDK's tools): Node 22, pnpm, git, Rust with the targets
`aarch64-linux-android` and `x86_64-linux-android`, JDK 17, Gradle 8.13, the Android SDK (36,
build-tools) with the NDK of `android/gradle.properties`, `sops` and `age` at the versions of
`mise.toml`, and `gh` signed in (for the upload key). `ANDROID_HOME` and `ANDROID_NDK_HOME` must
be set.

On NixOS (x86_64), the flake has them all, with no nix-ld: from an up-to-date checkout of
`main`, put `nix develop .#android -c` before a command of this section, for example:

```sh
nix develop .#android -c node scripts/android-signing.mjs release v<version> ../release-keys
```

The shell ([`nix/android-shell.nix`](nix/android-shell.nix)) **accepts the Android SDK
licence** for you, for this shell only. It points Gradle at the SDK's `aapt2`. Its versions of
Gradle, Rust, `sops` and `age` are pinned by hash there: move them with `mise.toml` and the
**Android** workflow. The first entry downloads several gigabytes. Use `-c` as above: an
interactive shell may put your own tools (mise, for instance) before these on `PATH`.

### Before making keys

- The **Android** run of the release commit is green: it makes keys with post-quantum
  recipients using the pinned `sops` and `age`, and opens the result with each of them. Both
  recipients are post-quantum, because age refuses to mix them with `age1…` ones.
- In the Play Console's help, check the requirements for a key you provide (the scripts make RSA
  4096, valid 30 years).

### Keys (once, in this order)

1. The daily age identity, and the backup one written to an offline medium only:

   ```sh
   mkdir -p ~/.config/sops/age
   (umask 077; age-keygen -pq >> ~/.config/sops/age/keys.txt)
   age-keygen -pq -o /path/to/usb/fluffmind-backup-age.txt
   ```

2. The app signing key, encrypted at once into a checkout of `chatondearu/release-keys`
   (`SOPS_AGE_KEY_FILE` names another identity file than the default one). The organisation name
   goes into the certificate:

   ```sh
   node scripts/android-signing.mjs app-key ../release-keys \
     "$(age-keygen -y ~/.config/sops/age/keys.txt | grep '^age1pq1' | tail -1)" \
     "$(age-keygen -y /path/to/usb/fluffmind-backup-age.txt)" \
     "<organisation>"
   ```

3. Try the backup identity alone before relying on it (`XDG_CONFIG_HOME` hides the daily one,
   `-u` the identities of the environment):

   ```sh
   env -u SOPS_AGE_KEY -u SOPS_AGE_KEY_CMD XDG_CONFIG_HOME=/nonexistent \
     SOPS_AGE_KEY_FILE=/path/to/usb/fluffmind-backup-age.txt \
     sops decrypt ../release-keys/fluffmind/app-signing.sops.yaml > /dev/null && echo restored
   ```

4. Commit and push `fluffmind/app-signing.sops.yaml` in `release-keys`, and commit
   `android/signing/app-signing.sha256` here (branch and PR). Losing every age identity loses the
   key, and with it the updates of the APK.
5. Give the key to Play App Signing. In the Play Console (App signing: use a key from a Java
   keystore), download `encryption_public_key.pem` and `pepk.jar`, then:

   ```sh
   node scripts/android-signing.mjs play-export ../release-keys \
     ~/Downloads/encryption_public_key.pem ~/Downloads/pepk.jar ~/Downloads/fluffmind-signing.zip
   ```

   It runs PEPK with `--rsa-aes-encryption --include-cert`; if the command the Console shows
   uses other flags, stop and compare. Upload the zip, then delete it.
6. On GitHub (Settings → Environments), create `play-signing` with **Required reviewers**
   (yourself) and a deployment rule for **tags** `v*` only. Then make the upload key:

   ```sh
   node scripts/android-signing.mjs upload-key "<organisation>"
   ```

   It refuses an environment with no required reviewer or open to more than the tags `v*`, puts
   `ANDROID_UPLOAD_KEYSTORE_BASE64` and `ANDROID_UPLOAD_KEYSTORE_PASSWORD` in it, and writes
   `android/signing/upload.sha256` and the public certificate `android/signing/upload.pem`:
   commit both before the next tag.

### Each release

1. After the tag is pushed (step 4 of *Cut a release*), open the **Android release** run. Check
   that its commit is the reviewed release commit, then **Review deployments** → `play-signing`
   → approve. Approving covers everything at that commit, the workflow and the script included.
2. Download the artifact `play-bundle`, unzip it (`fluffmind-android-<version>.aab`) and upload
   it in the Play Console by hand.
3. Once `android/signing/app-signing.sha256` is committed, **Release** leaves the GitHub Release
   as a draft. When its run is green, one command on your machine (`gh` signed in) attaches the
   APK and its checksum (`fluffmind-android-<version>.apk.sha256`, `sha256sum` format;
   `SHA256SUMS` does not list the APK) and publishes it:

   ```sh
   git switch main && git pull --tags
   node scripts/android-signing.mjs release v<version> ../release-keys
   ```

   It refuses a local tag that is not origin's or not on origin's `main`, a **Release** run that
   is not green and a release already published without the APK or its checksum. On a published
   release it only checks what is there; `v2.0.0-rc.4`, published before there was a checksum, is
   checked by its certificate only. After the build, and again right
   before publishing, it checks that the tag did not move, that the run is still green and that
   the draft holds the workflow's assets, the APK and its checksum, nothing else. It builds the tag in its own
   checkout under `target/`,
   decrypts the key for the signing step only, checks the APK's certificate, uploads the APK and
   its checksum, downloads both again to compare, then publishes: **publishing locks the assets and cannot be
   undone**. After a failure, run the same command again (it builds again). Re-running the
   release job replaces the draft: run the command after it.
   **The tag's build code runs on your machine, as you** (pnpm scripts, Cargo `build.rs`, Gradle
   plugins, and their dependencies). The build gets no `SOPS_AGE_KEY*`, `GH_TOKEN` or
   `GITHUB_TOKEN` variable, but it can still read your age identity file and the `release-keys`
   checkout and use your `gh` login: only release a commit you reviewed. pnpm also downloads and
   runs the version named by the tag's `packageManager` when it is not the one installed.
4. Then do the formula step (5 of *Cut a release*), which the command prints.

   To have the APK without publishing, `apk v<version> ../release-keys [out folder]` writes
   `fluffmind-android-<version>.apk`, and `check-apk <file>` checks any APK again.

To check in the Console: the fingerprints of *App signing* and *Upload key* match the two files
of `android/signing/`.

**Lost or leaked upload key**: ask for an upload key reset in the Console (App signing), delete
the two secrets, `android/signing/upload.sha256` and `upload.pem`, run `upload-key` again, and
send the Console the new `upload.pem`. Installed apps are not affected.

## Dry run

**Actions → Release → Run workflow** (on any branch) builds, checks and smokes the binaries
and uploads them as workflow artifacts; it publishes no image and no release. Locally, on
the current machine:

```sh
pnpm build && cargo build --release -p fluffmind-server
node scripts/portable-smoke.mjs target/release/fluffmind
node scripts/package-portable.mjs --target darwin-arm64 --bin target/release/fluffmind
```

The image, as CI job `image` and the release's `image` job run it:

```sh
FLUFFMIND_ADMIN_EMAIL=admin@example.com FLUFFMIND_ADMIN_PASSWORD=smoke-password docker compose up -d --build --wait
node scripts/image-smoke.mjs http://127.0.0.1:8788 admin@example.com smoke-password
docker compose down -v
```

## A failed run

- **Before the release job** (a build, a smoke or the image failed): nothing is on the
  release page. Fix on `main`, bump to a new version (`2.0.0-rc.2`), tag again. If the
  image job had already pushed, a stable version's push replaces `:latest`; a pre-release's
  version tag stays on GHCR.
- **Only the release job failed** (e.g. a GitHub hiccup): if the release is still a draft
  (or absent), re-run the failed jobs from the workflow run page; the artifacts are still
  there and the job starts again from a clean draft. If it was published, it is immutable:
  bump to the next version (`2.0.0-rc.2`), tag again, and say at the top of the broken
  release's notes which version replaces it.

## Roll back

Never move or reuse a published tag: people and Coolify resources may already have pulled
it. Fix forward with a new version, and meanwhile:

1. **GitHub Release**: edit it and mark it pre-release (or delete the release; keep the tag),
   and say why at the top of its notes.
2. **Image channel** (stable releases only, a pre-release moves no tag): point `:latest`
   back at the previous good stable version, without rebuilding:

   ```sh
   docker buildx imagetools create -t ghcr.io/chatondearu/fluffmind:latest \
     ghcr.io/chatondearu/fluffmind:<previous version>
   ```

   (needs `docker login ghcr.io` with a token that has `write:packages`).
3. **Deployments**: a Coolify resource on `docker-compose.coolify-image.yml` sets
   `FLUFFMIND_IMAGE_TAG=<previous version>` and redeploys; one built from the repository
   redeploys the previous commit. A laptop downloads the previous archive from its release
   page. `fluffmind.db` schema steps only run forward at start (an older binary does not undo
   them): before going back across a release that added one, restore the `/data` backup
   taken before the upgrade. Notes are plain files and never need a rollback.
   **Device credentials** (RS1, schema steps 20–21): a binary older than RS1 does not know
   session kinds and would take a device credential (`fm_device_…`) as a session cookie on
   every route. Before going back across RS1 without restoring that backup, sign out every
   signed-in app (Settings → Security; `DELETE /api/devices/{id}` solo,
   `DELETE /api/sessions/{id}` team) or run `sqlite3 fluffmind.db "DELETE FROM session WHERE
   kind = 'device'"` with the server stopped.
