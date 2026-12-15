#!/usr/bin/env bash
# Start the app sooner after power-on (FR-UI-003). Run once on the Pi, as root:
#   sudo /opt/chartplotter/speed-up-boot.sh            apply
#   sudo /opt/chartplotter/speed-up-boot.sh --remove   undo
# Takes effect at the next start. Measured on a Pi 4B: the app started 17.5 s into
# the kernel's boot, waiting for:
# - cloud-init (2.3 s, more later): the Raspberry Pi Imager's first-boot setup, which runs at every
#   boot but has nothing left to do. Turned off the documented way (cloud-init.disabled).
# - the network (6 s): user sessions, and with them the pi user's services (the kiosk), wait for
#   network.target, and NetworkManager starts slowly (netplan regenerates the Wi-Fi settings,
#   reloading systemd three times). The app doesn't need the network to start: it connects to
#   its data sources when they appear. So user sessions no longer wait for it; SSH still does.
# And before the kernel starts (the firmware's log, `vclog -m`), 3.7 s reading the initramfs
# (18.5 MB at the SD card's ~5 MB/s). The kernel has the SD card and ext4 drivers built in and
# Raspberry Pi OS needs the initramfs only for the splash, which install-splash.sh starts from
# the root file system instead; so the firmware no longer loads it (auto_initramfs=0), and it
# isn't rebuilt (update_initramfs=no). Without one the root shows as /dev/root in /proc/mounts,
# which mkinitramfs's MODULES=dep can't follow ("failed to determine device for /"). A kernel
# update still builds one for the new kernel (update_initramfs=no doesn't cover that), and
# would fail, leaving the update half installed. So it's built with
# MODULES=most, which needs no root device: bigger, but never loaded.
modules_conf=/etc/initramfs-tools/conf.d/chartplotter-modules
set -euo pipefail
cloud_off=/etc/cloud/cloud-init.disabled
sessions=/etc/systemd/system/systemd-user-sessions.service
config=/boot/firmware/config.txt
update_conf=/etc/initramfs-tools/update-initramfs.conf

[[ $EUID -eq 0 ]] || { echo "Run it with sudo." >&2; exit 1; }
[[ -f "$config" ]] || { echo "Only for a Raspberry Pi." >&2; exit 1; }

if [[ "${1:-}" == "--remove" ]]; then
    rm -f "$cloud_off" "$sessions"
    sed -i 's/^auto_initramfs=0$/auto_initramfs=1/' "$config"
    sed -i 's/^update_initramfs=no$/update_initramfs=yes/' "$update_conf"
    rm -f "$modules_conf"
    sync
    systemctl daemon-reload
    echo "Undone from the next start."
    exit 0
fi

[[ -d /etc/cloud ]] && touch "$cloud_off"

# A copy of the unit without the network (and network file systems) in its After=; a drop-in
# can't remove an ordering.
sed -E '/^After=/{s/(network|remote-fs)\.target ?//g; s/ +$//}' \
    /usr/lib/systemd/system/systemd-user-sessions.service >"$sessions.new"
sed -i '1i # Changed by /opt/chartplotter/speed-up-boot.sh: user sessions (the kiosk) start\n# without waiting for the network.' "$sessions.new"
mv "$sessions.new" "$sessions"

# The splash needs vc4 loaded before Plymouth, which install-splash.sh arranges.
[[ -f /etc/modules-load.d/vc4.conf ]] ||
    { echo "Run install-splash.sh first (the splash needs it without an initramfs)." >&2; exit 1; }
sed -i 's/^auto_initramfs=1$/auto_initramfs=0/' "$config"
grep -qx 'auto_initramfs=0' "$config" || echo 'auto_initramfs=0' >>"$config"
sed -i 's/^update_initramfs=.*/update_initramfs=no/' "$update_conf"
printf '# By /opt/chartplotter/speed-up-boot.sh: kernel updates can build an initramfs\n# without the root device (shown as /dev/root with no initramfs).\nMODULES=most\n' >"$modules_conf"
# A kernel update left half installed by the failure above: finish it.
if dpkg --audit 2>/dev/null | grep -q linux-image; then
    dpkg --configure -a
fi
# The boot partition is FAT: a power cut before its writes reach the card can leave a file
# empty, so write them out now.
sync
systemctl daemon-reload
echo "Applied from the next start: sudo reboot"
