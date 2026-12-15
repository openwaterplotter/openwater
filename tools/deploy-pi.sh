#!/usr/bin/env bash
# Copy the cross-built app, its libraries and the map fonts to the Pi (/opt/chartplotter).
# Run from the repo, after tools/build-desktop-pi.sh:
#
#   bash tools/deploy-pi.sh [pi@chartplotter.local] [--test-data]
#
# By default the device gets what a user's would: the app and the fonts for map labels, so with
# no charts installed it shows the built-in world map. --test-data also copies the developer
# maps and test charts from testdata/downloads (the Puget Sound OSM map, which the app shows
# when no charts are installed, for the S1 benchmarks; and compiled cells for --chart).
#
# Under WSL it uses Windows' ssh.exe, so the SSH key set up on Windows works without copying it
# into WSL; elsewhere the system's ssh. Files travel as one compressed tar stream (rsync would need
# ssh inside WSL).
set -euo pipefail

target=pi@chartplotter.local
test_data=false
for arg in "$@"; do
    case "$arg" in
        --test-data) test_data=true ;;
        -*) echo "Unknown option: $arg" >&2; exit 1 ;;
        *) target=$arg ;;
    esac
done
repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
stage="$HOME/build/chartplotter-pi/stage"
data="$repo/testdata/downloads"
if grep -qi microsoft /proc/version 2>/dev/null; then
    ssh=/mnt/c/Windows/System32/OpenSSH/ssh.exe
else
    ssh=ssh
fi

[[ -x "$stage/chartplotter" ]] || { echo "Nothing built: run tools/build-desktop-pi.sh first." >&2; exit 1; }
[[ -d "$data/fonts" ]] || { echo "No map fonts in $data/fonts: python3 tools/fetch-fonts.py fetches them." >&2; exit 1; }
if $test_data; then
    [[ -f "$data/puget-sound.mbtiles" ]] || { echo "No test maps in $data (docs/dev/desktop.md says how to make them)." >&2; exit 1; }
fi

# Assemble what goes to the Pi in one place: app, libs, QML, scripts, data.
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

pkg=$(mktemp -d)
trap 'rm -rf "$pkg"' EXIT
cp -a "$stage"/. "$pkg"/
install -m 755 "$repo/tools/pi/run.sh" "$repo/tools/pi/measure-s1.sh" "$repo/tools/clean.sh" "$pkg"/
install -m 755 "$repo/tools/pi/install-kiosk.sh" "$repo/tools/pi/install-splash.sh" \
    "$repo/tools/pi/speed-up-boot.sh" "$pkg"/
install -D -m 644 -t "$pkg/plymouth" "$repo/tools/pi/plymouth/openwater.plymouth" \
    "$repo/tools/pi/plymouth/openwater.script" "$repo/tools/pi/plymouth/splash-handover.sh" \
    "$repo/tools/pi/plymouth/wait-display.sh"
install -m 644 "$repo/brand/png/openwater-logo-stacked-on-dark-1200.png" "$pkg/plymouth/logo.png"
install -m 644 "$repo/tools/pi/chartplotter.service" "$pkg"/
mkdir -p "$pkg/data"
copy_fonts "$data/fonts" "$pkg/data/fonts"
if $test_data; then
    # Every map and compiled chart (with its generated style) in the data folder.
    cp "$data"/*.mbtiles "$pkg/data/"
    cp "$data"/*.style.json "$pkg/data/" 2>/dev/null || true
fi

echo "Copying $(du -sh "$pkg" | cut -f1) to $target:/opt/chartplotter ..."
# The app may be running from an earlier deploy; stop it first (no error if not).
tar -C "$pkg" -czf - . | "$ssh" "$target" \
    'pkill -x chartplotter; sleep 1; rm -rf /opt/chartplotter/* && tar -C /opt/chartplotter -xzf - && echo deployed
     # Kiosk (install-kiosk.sh): start it again; else it is started by hand.
     if systemctl --user is-enabled chartplotter >/dev/null 2>&1; then systemctl --user restart chartplotter && echo restarted; fi'
