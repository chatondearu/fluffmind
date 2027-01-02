# Install

FluffMind is one program. Pick your system:

- [Homebrew](#homebrew) (macOS, Linux x86-64)
- [macOS](#macos) or [Windows](#windows), from the release archive
- [Linux](#linux) without Homebrew: `.deb`, `.rpm`, AppImage, archives, NixOS
- [Docker](#docker), for a server
- [Android](#android), a test build (APK)

Then [open it and write your first note](./getting-started#_2-open-it).

The commands below download **v2.0.0-rc.4**, a release candidate. There is no stable release yet,
so GitHub's `releases/latest/download/…` links do not work: name the tag. For a newer version,
take its tag from [Releases](https://github.com/chatondearu/fluffmind/releases). The desktop builds
are x86-64, plus Apple silicon on macOS, and are **not signed** yet (the [Android](#android) APK
is).

## Homebrew

With [Homebrew](https://brew.sh):

```sh
brew tap chatondearu/fluffmind https://github.com/chatondearu/fluffmind
brew install fluffmind
```

`brew update && brew upgrade fluffmind` updates it (then `brew services restart fluffmind` if it
runs as a service). If an old `~/.local/bin/fluffmind` from the retired Node CLI is on your
`PATH`, delete it (`which -a fluffmind`).

## macOS

In Terminal. On an Intel Mac, use `fluffmind-darwin-x64.tar.gz`.

```sh
cd ~/Downloads
base=https://github.com/chatondearu/fluffmind/releases/download/v2.0.0-rc.4
file=fluffmind-darwin-arm64.tar.gz
curl -fLO "$base/$file"
curl -fLO "$base/SHA256SUMS"
shasum -a 256 -c SHA256SUMS --ignore-missing
```

Go on only if it prints `OK`:

```sh
tar -xzf "$file"
xattr -dr com.apple.quarantine fluffmind Fluffmind.app
mv Fluffmind.app /Applications/
open /Applications/Fluffmind.app
```

The `xattr` line removes the quarantine mark, without which macOS refuses to open an unsigned
program. The archive also holds `fluffmind`, the same program for the terminal.

## Windows

In PowerShell:

```powershell
cd "$HOME\Downloads"
$base = "https://github.com/chatondearu/fluffmind/releases/download/v2.0.0-rc.4"
curl.exe -fLO "$base/fluffmind-win-x64.zip"
curl.exe -fLO "$base/SHA256SUMS"
$want = ((Select-String -Path SHA256SUMS -Pattern "fluffmind-win-x64.zip").Line -split "\s+")[0]
(Get-FileHash fluffmind-win-x64.zip).Hash -eq $want
```

Go on only if the last line prints `True`:

```powershell
Expand-Archive fluffmind-win-x64.zip -DestinationPath "$env:LOCALAPPDATA\Programs\FluffMind"
& "$env:LOCALAPPDATA\Programs\FluffMind\fluffmind.exe"
```

If Windows SmartScreen warns about the unsigned program, choose **More info → Run anyway**.

## Linux

All builds need x86-64. Except the plain archive (static), they need glibc 2.35 or later
(Ubuntu 22.04, Debian 12, Fedora 36). None updates by itself: install the next release the same
way.

| You want | File |
| -------- | ---- |
| Debian, Ubuntu / Fedora, openSUSE | `fluffmind-linux-x64.deb` / `.rpm` |
| Any desktop, nothing to install | `fluffmind-linux-x64.AppImage` |
| Own window, unpacked in `~/.local` | `fluffmind-linux-x64-desktop.tar.gz` |
| In your browser, any distribution | `fluffmind-linux-x64.tar.gz` |

Download your file and check it (change `file`):

```sh
base=https://github.com/chatondearu/fluffmind/releases/download/v2.0.0-rc.4
file=fluffmind-linux-x64.deb
curl -fLO "$base/$file"
curl -fLO "$base/SHA256SUMS"
sha256sum -c SHA256SUMS --ignore-missing
```

Go on only if it prints `OK`.

### .deb and .rpm

```sh
sudo apt install ./fluffmind-linux-x64.deb    # Debian, Ubuntu
sudo dnf install ./fluffmind-linux-x64.rpm    # Fedora
```

Or open the file. The menu entry and WebKitGTK come with it.

### AppImage

```sh
chmod +x fluffmind-linux-x64.AppImage
./fluffmind-linux-x64.AppImage
```

Run it from where you want to keep it; **Add to the menu** writes a menu entry and icon. It
carries WebKitGTK but uses your graphics libraries, fonts and ALSA (on a minimal system install
what the error names, e.g. `libgles2`). Behind a proxy it follows GNOME's settings, else
`http_proxy`, `https_proxy` and `no_proxy`. Without FUSE, run it with
`--appimage-extract-and-run`. To remove it, delete the file,
`~/.local/share/applications/io.github.chatondearu.fluffmind.desktop` and
`~/.local/share/icons/hicolor/512x512/apps/fluffmind.png`.

### Desktop archive

Needs WebKitGTK 4.1 (2.38 or later), else it does not start (use the plain archive).

```sh
sudo apt install libwebkit2gtk-4.1-0          # Fedora: webkit2gtk4.1, Arch: webkit2gtk-4.1
mkdir -p ~/.local
tar -xzf fluffmind-linux-x64-desktop.tar.gz --no-overwrite-dir -C ~/.local
```

`~/.local/bin` must be on your `PATH`. Start it from the app menu or with `fluffmind`.

### Plain archive

```sh
mkdir -p ~/.local/bin
tar -xzf fluffmind-linux-x64.tar.gz -C ~/.local/bin
~/.local/bin/fluffmind
```

It serves the app and opens your browser.

### NixOS

```sh
nix profile install github:chatondearu/fluffmind#fluffmind-desktop
```

## Docker

The image is `linux/amd64` only. This runs a password-locked instance that only this computer can
reach, at `http://127.0.0.1:8788`. Set your own password (8 characters or more):

```sh
docker run -d --name fluffmind --restart unless-stopped \
  -p 127.0.0.1:8788:8788 \
  -e FLUFFMIND_ADMIN_PASSWORD='change-me-please' \
  -v fluffmind-data:/data \
  -v fluffmind-vaults:/vaults \
  ghcr.io/chatondearu/fluffmind:2.0.0-rc.4
```

Add `-e FLUFFMIND_ADMIN_EMAIL=you@example.com` on the first start for team accounts. Compose,
Coolify, HTTPS and backups: [Self-hosting](./self-hosting).

## Android

A **public test build**, for Android 11 or later on a 64-bit ARM (or x86-64) device: an APK on the
GitHub release, not on Google Play yet. Notes stay on the phone and work offline. Using it:
[FluffMind on Android](./android).

1. On the phone, open [the release](https://github.com/chatondearu/fluffmind/releases/tag/v2.0.0-rc.4)
   and download `fluffmind-android-2.0.0-rc.4.apk`.
2. Open the downloaded file. When Android asks, allow your browser (or file manager) to install
   unknown apps, then install. You can withdraw that permission afterwards.

The APK does not update itself: install a newer release's APK over it, which keeps your notes.

### Check the APK

`SHA256SUMS` does not list the APK. **v2.0.0-rc.4** has no checksum file for it: check its signing
certificate only. Later releases also hold `fluffmind-android-<version>.apk.sha256`; with both
files in one folder, on a computer:

```sh
sha256sum -c fluffmind-android-<version>.apk.sha256    # macOS: shasum -a 256 -c …
```

It must print `OK`. This finds a damaged download; the certificate says who signed the app. With
the Android build tools, `apksigner verify --print-certs <file>` shows a certificate SHA-256 digest
that must match
[`app-signing.sha256`](https://github.com/chatondearu/fluffmind/blob/main/android/signing/app-signing.sha256).

> **Uninstalling the app deletes the vaults on the device**, and Android's backup and device
> transfer do not copy them. Export each vault first (**Settings → Vault → Export**), or
> [sync it](./sync). The export leaves out note history and Recently deleted.

If you have an earlier debug build from CI and Android refuses the APK, export its vaults,
uninstall it, install this one and import the zips.
