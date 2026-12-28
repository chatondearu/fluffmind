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
    # No WebKitGTK and no GTK here: only what the AppImage leaves to the machine (the
    # graphics and font libraries a desktop always has).
    apt-get update
    apt-get install -y --no-install-recommends xvfb xauth x11-utils dbus fonts-dejavu-core \
      libgl1 libegl1 libgles2 libgbm1 libfontconfig1 libharfbuzz0b libfribidi0 libthai0 libwayland-client0 libx11-xcb1
    # Renamed by the 64-bit time_t transition (Debian 13).
    apt-get install -y --no-install-recommends libasound2t64 || apt-get install -y --no-install-recommends libasound2
    cd /tmp
    # No FUSE in a container: run the file once through its runtime, then the unpacked app.
    "$pkg.AppImage" --appimage-extract-and-run --version
    "$pkg.AppImage" --appimage-extract >/dev/null
    bin=/tmp/squashfs-root/AppRun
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
