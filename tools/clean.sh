#!/usr/bin/env bash
# Reset the app on a Pi or the F10R (or any Linux) to first use: no settings (so the first-use
# notice shows again), no charts, no cache, and no developer test maps. Saved routes, markers and
# tracks (saved/) and pictures added to dashboards (pictures/) are kept unless --all is given.
# Stops the app. Run on the device as the user the app runs as (deploy-pi.sh puts it in
# /opt/chartplotter):
#
#   /opt/chartplotter/clean.sh                  reset; the app stays stopped
#   /opt/chartplotter/clean.sh --keep-charts    keep the installed charts (a quicker first use)
#   /opt/chartplotter/clean.sh --all            also delete saved routes, markers, tracks, pictures
#   /opt/chartplotter/clean.sh --start          reset, then start the app again
#
# From the PC: ssh pi@<device> /opt/chartplotter/clean.sh
# To record from power-on: run it, then `sudo poweroff` (it has already written everything to the
# card), and power on. Windows: tools/clean.ps1.
set -euo pipefail

keep_charts=false
all=false
start=false
for arg in "$@"; do
    case "$arg" in
        --keep-charts) keep_charts=true ;;
        --all) all=true ;;
        --start) start=true ;;
        *) echo "Unknown option: $arg" >&2; exit 1 ;;
    esac
done

here=$(cd "$(dirname "$0")" && pwd)
data=${XDG_DATA_HOME:-$HOME/.local/share}/ChartPlotter
kiosk=false
systemctl --user is-enabled chartplotter >/dev/null 2>&1 && kiosk=true

# Stopped first, so it can't write its settings back as it closes.
if $kiosk; then
    systemctl --user stop chartplotter
else
    pkill -x chartplotter && sleep 1 || true
fi

if $keep_charts; then
    rm -rf "$data"/settings.db* "$data/reports"
elif $all; then
    rm -rf "$data"
elif [[ -d "$data" ]]; then
    find "$data" -mindepth 1 -maxdepth 1 ! -name saved ! -name pictures -exec rm -rf {} +
fi
rm -rf "${XDG_CACHE_HOME:-$HOME/.cache}/ChartPlotter" "${XDG_CONFIG_HOME:-$HOME/.config}/ChartPlotter"
rm -f /tmp/chartplotter-* "${XDG_RUNTIME_DIR:-/nonexistent}/chartplotter-drawn"
# Developer maps and test charts from a deploy with --test-data (the Puget Sound map would show in
# place of the world map); the fonts stay: the app needs them.
if [[ -d "$here/data" ]]; then
    rm -f "$here"/data/*.mbtiles "$here"/data/*.style.json
fi
sync
kept=()
$keep_charts && kept+=("charts")
$all || kept+=("saved routes, markers, tracks and pictures")
if (( ${#kept[@]} )); then
    echo "Reset to first use ($(IFS=@; echo "${kept[*]}" | sed 's/@/ and /g') kept)."
else
    echo "Reset to first use."
fi

if $start; then
    if $kiosk; then systemctl --user start chartplotter; else echo "Start it with $here/run.sh"; fi
else
    echo "The app is stopped. To record from power-on: sudo poweroff, then power on."
fi
