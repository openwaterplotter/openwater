#!/usr/bin/env bash
# Build the Raspberry Pi package (arm64 .deb) from what tools/build-desktop-pi.sh staged, in WSL
# Debian. No compiling here, only packing (hard rule 7). ADR-0007.
#
#   bash tools/package-deb.sh                     # a release: its tag's version
#   DEV_BUILD=1 bash tools/package-deb.sh [version]   # a test package
# The default version is the app's, from app-desktop/CMakeLists.txt, the same number as the
# Windows package (x.y.z and x.y.z.0). A fix for the Pi only goes ahead of it with its own tag,
# pi-v<x.y.(z+1)> (docs/dev/releases.md).
#
# Result: build/deb/openwater-chartplotter_<version>_arm64.deb in the repo. Run after
# tools/build-desktop-pi.sh from the head of main, tagged first with tools/tag-release.ps1
# (DEV_BUILD=1 for a test build).
# APT_URL (default https://apt.openwaterplotter.com) is the repository the package adds to the
# Pi's software sources, with our public key (tools/apt); the
# updates then arrive through the Pi's normal software updater.
# It installs to /usr/lib/openwater-chartplotter, with /usr/bin/openwater-chartplotter, an app
# menu entry and icons, and a udev rule so a USB GPS needs no group membership. The Qt it uses is
# Debian's own (the Depends line), so it follows the Pi OS's updates.
#
# Run in the Debian-bookworm distro (tools/bookworm/), after build-desktop-pi.sh there, it makes
# the package for Raspberry Pi OS Bookworm (OpenPlotter's base): Qt 6.8 inside,
# its other libraries Bookworm's (worked out from what the program links), version x.y.z~deb12
# (below x.y.z, so a Pi moved on to Trixie takes that package), updates from the "bookworm" suite.
set -euo pipefail

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
# A release is built only from the head of main, with nothing uncommitted, and tagged first;
# its version is the tag's (tools/tag-release.ps1). A test build
# says so with DEV_BUILD=1 and gets the argument's version, or the latest tag's plus "-dev". (Under
# WSL, checked with Windows' git: a checkout with Windows' line endings reads as changed to WSL's
# git. Elsewhere with pwsh, PowerShell for Linux.)
if [[ "${DEV_BUILD:-0}" != 1 ]]; then
    [[ $# -eq 0 ]] || { echo "A release takes its version from its tag; no argument (DEV_BUILD=1 for a test build)." >&2; exit 1; }
    if grep -qi microsoft /proc/version 2>/dev/null; then
        check=(powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$(wslpath -w "$repo/tools/release-check.ps1")")
    else
        check=(pwsh -NoProfile -File "$repo/tools/release-check.ps1")
    fi
    out=$("${check[@]}" -Platform pi) ||
        { echo "Not a release source: build from the head of main, tagged (tools\\tag-release.ps1), or set DEV_BUILD=1 for a test build." >&2; exit 1; }
    version=$(tail -n 1 <<<"$out" | tr -d '\r')
    built=$(cat "$HOME/build/chartplotter-pi/built-version" 2>/dev/null || echo none)
    [[ "$built" == "$version" ]] ||
        { echo "The app in the stage folder is '$built', not $version: run tools/build-desktop-pi.sh again (from this tagged commit)." >&2; exit 1; }
else
    last=$(git -c safe.directory="$repo" -C "$repo" describe --tags --abbrev=0 --match '*v[0-9]*' 2>/dev/null | sed -E 's/^.*v([0-9]+\.[0-9]+\.[0-9]+).*$/\1/' || true)
    [[ -n "$last" ]] || last=$(sed -n 's/^project(ChartPlotter VERSION \([0-9][0-9.]*\).*/\1/p' "$repo/app-desktop/CMakeLists.txt")
    version=${1:-$last-dev}
    # Debian orders "0.1.5-dev" after "0.1.5"; a test package says so and is never published.
fi
[[ -n "$version" ]] || { echo "No version: pass one, or set it in app-desktop/CMakeLists.txt." >&2; exit 1; }
apt_url=${APT_URL:-https://apt.openwaterplotter.com}
stage="$HOME/build/chartplotter-pi/stage"
built_for=$(cat "$HOME/build/chartplotter-pi/built-for" 2>/dev/null || echo trixie)
if [[ $(cut -d. -f1 /etc/debian_version) == 12 ]]; then
    [[ $built_for == bookworm ]] || { echo "The stage folder isn't a Bookworm build: run tools/build-desktop-pi.sh here first." >&2; exit 1; }
    pi_os=bookworm suite=bookworm version="$version~deb12"
else
    pi_os=trixie suite=stable
fi
data="$repo/testdata/downloads"
out="$repo/build/deb"
name=openwater-chartplotter
lib=usr/lib/$name

[[ -x "$stage/chartplotter" ]] || { echo "Nothing built: run tools/build-desktop-pi.sh first." >&2; exit 1; }
[[ -d "$data/fonts" ]] || { echo "No map fonts in $data/fonts: python3 tools/fetch-fonts.py fetches them." >&2; exit 1; }
[[ -d "$repo/app-desktop/licences" ]] || { echo "No notices: run python tools/make-notices.py desktop first." >&2; exit 1; }

# Only glyph ranges below U+3000 (Latin, Greek, Cyrillic, Arabic, Hebrew, symbols): NOAA's charts are
# all Latin script, and the ranges above (CJK and the rest) were 90 of the 100 MB.
copy_fonts() {  # <from fonts dir> <to fonts dir>
    local font f n
    for font in "$1"/*/; do
        mkdir -p "$2/$(basename "$font")"
        for f in "$font"*.pbf; do
            n=$(basename "$f" .pbf); n=${n%%-*}
            [[ $n =~ ^[0-9]+$ ]] && (( n < 0x3000 )) && cp "$f" "$2/$(basename "$font")/"
        done
    done
    return 0
}

root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT

# The program, MapLibre and its QML module, the map fonts.
install -d "$root/$lib/lib" "$root/$lib/data"
install -m 755 "$stage/chartplotter" "$root/$lib/"
cp -a "$stage"/lib/*.so* "$root/$lib/lib/"
cp -a "$stage/qml" "$root/$lib/"
[[ -d "$stage/plugins" ]] && cp -a "$stage/plugins" "$root/$lib/"
copy_fonts "$data/fonts" "$root/$lib/data/fonts"

# Start-up script, menu entry, icons, USB GPS rule.
install -D -m 755 "$repo/tools/pi/deb/$name" "$root/usr/bin/$name"
install -D -m 644 "$repo/tools/pi/deb/$name.desktop" "$root/usr/share/applications/$name.desktop"
for px in 16 24 32 48 64 128 256; do
    install -D -m 644 "$repo/brand/app-icon/png/openwater-app-icon-$px.png" \
        "$root/usr/share/icons/hicolor/${px}x${px}/apps/$name.png"
done
install -D -m 644 "$repo/tools/pi/deb/60-openwater-gps.rules" "$root/usr/lib/udev/rules.d/60-openwater-gps.rules"
# Time zone from the app's Settings, with nobody at a desktop to type a password (FR-UI-014).
install -D -m 644 "$repo/tools/pi/deb/50-openwater-timezone.rules" "$root/usr/share/polkit-1/rules.d/50-openwater-timezone.rules"
# USB drives opened by the app for import and export, likewise (ADR-0009 §4).
install -D -m 644 "$repo/tools/pi/deb/50-openwater-drives.rules" "$root/usr/share/polkit-1/rules.d/50-openwater-drives.rules"

# Updates: our signing key, and the source entry as a template; the postinst puts it in
# /etc/apt/sources.list.d when it is missing (not a conffile: dpkg would stop at a prompt when a
# removed package is installed again).
install -D -m 644 "$repo/tools/apt/openwater-archive-keyring.gpg" "$root/usr/share/keyrings/openwater-archive-keyring.gpg"
cat >"$root/$lib/openwater.sources" <<SOURCES
# OpenWater Chartplotter updates. Removing the package removes this file too.
Types: deb
URIs: $apt_url
Suites: $suite
Components: main
Architectures: arm64
Signed-By: /usr/share/keyrings/openwater-archive-keyring.gpg
SOURCES
chmod 644 "$root/$lib/openwater.sources"

# Licences (NFR-MNT-006): the notices of everything inside, and the texts they refer to.
doc="$root/usr/share/doc/$name"
install -d "$doc"
cp "$repo"/app-desktop/licences/*.txt "$doc/"
cat >"$doc/copyright" <<COPYRIGHT
OpenWater Chartplotter
Copyright 2026 The OpenWater Chartplotter authors.
Licensed under the Mozilla Public License 2.0: https://mozilla.org/MPL/2.0/ (MPL-2.0.txt in this
folder). The OpenWater name and logo are not covered by the licence.

This program also contains software from others, under their own licences (Qt under the
LGPL-3.0, linked dynamically; MapLibre Native; Rust libraries; map fonts). THIRD-PARTY-NOTICES.txt
in this folder lists them, and the licence texts are beside it.
COPYRIGHT
chmod 644 "$doc"/*

# What it needs from the system. Trixie: Debian's Qt and the rest, by name. Bookworm: the
# packages holding each library the program, its libraries and Qt's plugins link and the package
# doesn't carry (found in this build distro, which has Bookworm's arm64 libraries).
if [[ $pi_os == bookworm ]]; then
    # (readelf complains about files that aren't programs; that's no reason to stop.)
    needed=$(find "$root/$lib" -type f \( -name chartplotter -o -name '*.so*' \) -exec aarch64-linux-gnu-readelf -d {} + 2>/dev/null |
        sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' | sort -u || true)
    pkgs=()
    for so in $needed; do
        [[ -e "$root/$lib/lib/$so" ]] && continue
        path=
        for d in /usr/lib/aarch64-linux-gnu /lib/aarch64-linux-gnu /usr/lib /lib; do
            [[ -e $d/$so ]] && { path=$d/$so; break; }
        done
        [[ -n $path ]] || { echo "No Bookworm package has $so" >&2; exit 1; }
        # By name, not path: with /usr merged, dpkg may know a file as /lib/... or /usr/lib/....
        pkg=$({ dpkg -S "*/$so" 2>/dev/null || true; } | grep ':arm64: ' | head -1 | cut -d: -f1 || true)
        [[ -n $pkg ]] || { echo "No Bookworm package has $so" >&2; exit 1; }
        pkgs+=("$pkg")
    done
    # Qt loads these by name rather than linking them: OpenSSL (Network), the X11 cursor library.
    pkgs+=(libssl3 libxcb-cursor0 fonts-dejavu-core udisks2)
    depends=$(printf '%s\n' "${pkgs[@]}" | sort -u | paste -sd, | sed 's/,/, /g')
else
    depends="libc6, libstdc++6, libgcc-s1, libegl1, libopengl0, libqt6core6t64, libqt6gui6, libqt6network6, libqt6opengl6, libqt6qml6, libqt6quick6, qml6-module-qtquick, qml6-module-qtquick-window, qml6-module-qtquick-shapes, qml6-module-qtquick-effects, qml6-module-qtqml-workerscript, qt6-wayland, fonts-dejavu-core, udisks2"
fi

mkdir -p "$root/DEBIAN"
size=$(du -sk --exclude=DEBIAN "$root" | cut -f1)
cat >"$root/DEBIAN/control" <<CONTROL
Package: $name
Version: $version
Architecture: arm64
Maintainer: Softwell <info@openwaterplotter.com>
Section: utils
Priority: optional
Installed-Size: $size
Homepage: https://openwaterplotter.com
Depends: $depends
Description: Chartplotter for recreational sailors
 OpenWater Chartplotter shows nautical charts and your boat's position, from a USB GPS or your
 boat's network. It works without an internet connection.
 .
 Not a certified navigation system: don't rely on it as your only means of navigation.
CONTROL
install -m 755 "$repo/tools/pi/deb/postinst" "$repo/tools/pi/deb/postrm" "$root/DEBIAN/"

mkdir -p "$out"
dpkg-deb --root-owner-group -Zxz --build "$root" "$out/${name}_${version}_arm64.deb" >/dev/null
ls -l "$out/${name}_${version}_arm64.deb"
dpkg-deb -I "$out/${name}_${version}_arm64.deb" | sed -n 1,12p
