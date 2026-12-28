#!/usr/bin/env bash
# Smoke of one Linux package on a clean distribution image (the release's linux-x64-desktop
# entry): install it, then start the app under Xvfb (window-smoke.mjs). The repository is
# mounted at /repo, the packages in /repo/dist/portable, and a Node 22 binary at
# /usr/local/bin/node (window-smoke.mjs needs more than some distributions ship).
#
# Usage (inside the container, as root): linux-package-smoke.sh deb|rpm|appimage
set -euo pipefail

kind="$1"
pkg="/repo/dist/portable/fluffmind-linux-x64"
export DEBIAN_FRONTEND=noninteractive

case "$kind" in
  deb)
    apt-get update
    apt-get install -y "$pkg.deb" xvfb xauth x11-utils dbus
    bin=/usr/bin/fluffmind
    ;;
  rpm)
    dnf install -y "$pkg.rpm" xorg-x11-server-Xvfb xorg-x11-xauth xwininfo dbus-daemon util-linux which
    bin=/usr/bin/fluffmind
    ;;
  appimage)
    # No WebKitGTK and no GTK here: only what the AppImage leaves to the machine, one package
    # per library of EXCLUDE (linux-packages.mjs) that the base image may lack, as a desktop
    # has them all.
    if command -v dnf >/dev/null; then
      dnf install -y xorg-x11-server-Xvfb xorg-x11-xauth xwininfo dbus-daemon util-linux which python3 \
        dejavu-sans-fonts mesa-libGL mesa-libgbm libglvnd-egl libglvnd-gles libglvnd-glx libglvnd-opengl \
        libdrm libX11 libX11-xcb libxcb libwayland-client fontconfig freetype harfbuzz fribidi libthai \
        expat zlib-ng-compat libcom_err libgpg-error gmp libuuid libICE libSM alsa-lib
    else
      apt-get update
      apt-get install -y --no-install-recommends xvfb xauth x11-utils dbus fonts-dejavu-core \
        python3 ca-certificates \
        libgl1 libegl1 libglx0 libopengl0 libgles2 libgbm1 libdrm2 \
        libx11-6 libx11-xcb1 libxcb1 libxcb-dri2-0 libxcb-dri3-0 libwayland-client0 \
        libfontconfig1 libfreetype6 libharfbuzz0b libfribidi0 libthai0 libexpat1 zlib1g \
        libcom-err2 libgpg-error0 libgmp10 libuuid1 libice6 libsm6
      # Renamed by the 64-bit time_t transition (Debian 13).
      apt-get install -y --no-install-recommends libasound2t64 || apt-get install -y --no-install-recommends libasound2
    fi
    cd /tmp
    # No FUSE in a container: run the file once through its runtime, then the unpacked app.
    "$pkg.AppImage" --appimage-extract-and-run --version
    "$pkg.AppImage" --appimage-extract >/dev/null
    bin=/tmp/squashfs-root/AppRun
    # Every library the app and WebKit's helpers link to, all the missing ones at once.
    missing="$(find squashfs-root/usr -type f \( -name '*.so*' -o -name 'fluffmind' -o -name 'WebKit*' \) \
      -exec ldd {} + 2>/dev/null | grep 'not found' | sort -u || true)"
    if [[ -n "$missing" ]]; then
      printf 'libraries neither bundled nor on this system:\n%s\n' "$missing" >&2
      exit 1
    fi
    test -f squashfs-root/usr/share/doc/SOURCES
    python3 /repo/scripts/linux-tls-smoke.py squashfs-root
    ;;
  *)
    echo "unknown package kind: $kind" >&2
    exit 2
    ;;
esac

if [[ "$kind" != appimage ]]; then
  test -f /usr/share/applications/io.github.chatondearu.fluffmind.desktop
  test -f /usr/share/icons/hicolor/512x512/apps/fluffmind.png
fi
"$bin" --version
# The app refuses to open a window in a container; this throwaway one stands for a desktop.
rm -f /.dockerenv
dbus-run-session -- xvfb-run -a node /repo/scripts/window-smoke.mjs "$bin"
