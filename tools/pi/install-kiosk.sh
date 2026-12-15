#!/usr/bin/env bash
# Make the Pi start ChartPlotter at power-on (FR-UI-003). Run once on the Pi, as the pi user:
#   /opt/chartplotter/install-kiosk.sh            install and start
#   /opt/chartplotter/install-kiosk.sh --remove   back to starting it by hand
# Afterwards: systemctl --user restart chartplotter   (stop, start, status the same way)
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
units="$HOME/.config/systemd/user"

if [[ "${1:-}" == "--remove" ]]; then
    systemctl --user disable --now chartplotter 2>/dev/null || true
    rm -f "$units/chartplotter.service"
    systemctl --user daemon-reload
    echo "ChartPlotter no longer starts at power-on."
    exit 0
fi

# Only one copy at a time: stop one started by hand.
pkill -x chartplotter 2>/dev/null && sleep 1 || true
mkdir -p "$units"
install -m 644 "$here/chartplotter.service" "$units/chartplotter.service"
systemctl --user daemon-reload
systemctl --user enable --now chartplotter
# Start the user's services at boot, without anyone logging in (already on for the F10R's
# card, where loginctl may not change it).
[[ "$(loginctl show-user "$USER" -p Linger --value 2>/dev/null)" == yes ]] || loginctl enable-linger "$USER"
echo "ChartPlotter now starts at power-on. Status: systemctl --user status chartplotter"
