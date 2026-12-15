#!/usr/bin/env bash
# First-boot setup for the Raspberry Pi (docs/setup/raspberry-pi-setup.md, step 3).
# Safe to re-run. It asks for your sudo password once.
#
# From Windows PowerShell:
#   scp tools/setup-pi.sh pi@chartplotter.local:/tmp/
#   ssh -t pi@chartplotter.local bash /tmp/setup-pi.sh
set -euo pipefail

# Builds are cross-compiled in WSL against Debian 13 and arm64 (ADR-0002), so the Pi must
# run the same release, 64-bit.
expected_major=13
major=$(cut -d. -f1 /etc/debian_version)
arch=$(uname -m)
if [[ "$major" != "$expected_major" || "$arch" != "aarch64" ]]; then
    echo "Found Debian $(cat /etc/debian_version) on $arch; need Debian $expected_major on aarch64." >&2
    echo "Reflash with Raspberry Pi OS (64-bit), see the setup guide." >&2
    exit 1
fi
echo "Debian $(cat /etc/debian_version), $arch, $(tr -d '\0' < /proc/device-tree/model) - OK"

echo "== Updating the system (this can take a while) =="
sudo apt-get update
sudo apt-get full-upgrade -y

echo "== Runtime libraries for the desktop app (final list is set in spike S1) =="
sudo apt-get install -y \
    libqt6core6t64 libqt6gui6 libqt6quick6 libqt6positioning6 \
    qml6-module-qtquick qml6-module-qtquick-controls qml6-module-qtquick-window \
    qml6-module-qtlocation qml6-module-qtpositioning qml6-module-qtquick-shapes qml6-module-qtquick-effects \
    libgles2 libegl1 mesa-utils rsync evtest udisks2

echo "== GPU, display and touch access without a desktop (eglfs / KMS) =="
# i2c: the app dims an HDMI monitor over DDC/CI; video: a panel's backlight (FR-CHT-005).
# netdev: may set up Wi-Fi from the app's Settings (FR-UI-011).
sudo usermod -aG video,render,input,i2c,netdev "$USER"

echo "== Wi-Fi from the app (FR-UI-011) =="
# NetworkManager asks polkit who may change networks; the app runs as this user, without
# anyone at a desktop to type a password. The F10R panel PC's card image carries the same rule.
sudo tee /etc/polkit-1/rules.d/50-chartplotter-network.rules >/dev/null <<'EOF'
// ChartPlotter runs as the pi user (the kiosk) and sets up Wi-Fi from its own Settings, so
// members of netdev may manage networks through NetworkManager without a password, as a
// desktop user at the screen could.
polkit.addRule(function(action, subject) {
    if (action.id.indexOf("org.freedesktop.NetworkManager.") == 0 && subject.isInGroup("netdev")) {
        return polkit.Result.YES;
    }
});
EOF

echo "== Time zone from the app (FR-UI-014) =="
# The same rule as the package's (tools/pi/deb/50-openwater-timezone.rules). This script is copied
# to the Pi on its own, so it's written out here, like the Wi-Fi rule above.
sudo tee /etc/polkit-1/rules.d/50-openwater-timezone.rules >/dev/null <<'EOF'
// OpenWater Chartplotter sets the device's time zone from its own Settings (FR-UI-014), with
// nobody at a desktop to type a password on a kiosk, so members of netdev (the same people who
// may set up its Wi-Fi) may change the time zone without one.
polkit.addRule(function(action, subject) {
    if (action.id == "org.freedesktop.timedate1.set-timezone" && subject.isInGroup("netdev")) {
        return polkit.Result.YES;
    }
});
EOF

echo "== USB drives from the app (import and export, ADR-0009 §4) =="
# The same rule as the package's (tools/pi/deb/50-openwater-drives.rules).
sudo usermod -aG plugdev "$USER"
sudo tee /etc/polkit-1/rules.d/50-openwater-drives.rules >/dev/null <<'EOF'
// OpenWater Chartplotter imports and exports GPX files on a USB drive (FR-NAV-007, ADR-0009 §4).
// A desktop's file manager would open the drive; a kiosk has none, and the app runs as a service
// without a seat, which udisks2 asks a password of. So members of plugdev (who may use removable
// drives) may open and close them without one.
polkit.addRule(function(action, subject) {
    if ((action.id == "org.freedesktop.udisks2.filesystem-mount" ||
         action.id == "org.freedesktop.udisks2.filesystem-mount-other-seat" ||
         action.id == "org.freedesktop.udisks2.filesystem-unmount-others") &&
        subject.isInGroup("plugdev")) {
        return polkit.Result.YES;
    }
});
EOF

echo "== Folder for deployed builds =="
sudo mkdir -p /opt/chartplotter
sudo chown "$USER": /opt/chartplotter

echo
echo "Done. Health check:"
vcgencmd measure_temp
echo "$(vcgencmd get_throttled)   (0x0 = never throttled or under-voltage)"
free -h | head -2
echo "Boot target: $(systemctl get-default)   (multi-user.target = no desktop)"
if [[ -f /var/run/reboot-required ]]; then
    echo
    echo "A reboot is needed to finish the update:  sudo reboot"
fi
