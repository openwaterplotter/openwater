#!/usr/bin/env bash
# Show the OpenWater splash on the Pi from power-on until the app draws, with no boot messages
# (FR-UI-003). Run once on the Pi, as root (it changes the boot files):
#   sudo /opt/chartplotter/install-splash.sh            install
#   sudo /opt/chartplotter/install-splash.sh --remove   back to Raspberry Pi OS's own splash
# Takes effect at the next start.
#
# - Plymouth (Raspberry Pi OS's boot splash) shows our theme (plymouth/).
# - At the end of the boot Plymouth lets go of the display but leaves the splash on it, and
#   quits once the app has drawn (plymouth/splash-handover.sh): no black gap.
# - Plymouth starts on the real display: vc4 loads early (in the initramfs, and without one,
#   speed-up-boot.sh, from modules-load.d), Plymouth waits for its outputs
#   (plymouth/wait-display.sh), and the firmware's framebuffer is left out
#   (initcall_blacklist=simplefb_driver_init). Otherwise Plymouth drew on that framebuffer,
#   which doesn't drive HDMI, and the screen stays black.
# - The kernel's text console stays off the screen (console=tty3, and fbcon=map:10 so it isn't
#   drawn over the splash when Plymouth lets go), with no logo and no cursor; the firmware's
#   rainbow square is turned off.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
theme=/usr/share/plymouth/themes/openwater
dropin=/etc/systemd/system/plymouth-quit.service.d/retain-splash.conf
start_dropin=/etc/systemd/system/plymouth-start.service.d/after-vc4.conf
handover=/usr/local/sbin/openwater-splash-handover
wait_display=/usr/local/sbin/openwater-wait-display
modules_load=/etc/modules-load.d/vc4.conf
cmdline=/boot/firmware/cmdline.txt
config=/boot/firmware/config.txt
modules=/etc/initramfs-tools/modules

[[ $EUID -eq 0 ]] || { echo "Run it with sudo." >&2; exit 1; }
# The F10R panel PC gets the same files, but its splash is in its boot image.
[[ -f "$cmdline" && -f "$config" ]] || { echo "Only for a Raspberry Pi (no $cmdline)." >&2; exit 1; }

# One kernel option in or out of the (single-line) cmdline.txt.
has() { grep -qE "(^| )$1( |$)" "$cmdline"; }
add() { has "$1" || sed -i "1s|\$| $1|" "$cmdline"; }
drop() { sed -i -E "1s/(^| )$1( |\$)/\\1/; 1s/  +/ /g; 1s/ \$//" "$cmdline"; }

if [[ "${1:-}" == "--remove" ]]; then
    rm -f "$dropin" "$start_dropin" "$handover" "$wait_display" "$modules_load"
    rm -rf "$theme"
    systemctl daemon-reload
    for o in logo.nologo vt.global_cursor_default=0 console=tty3 fbcon=map:10 \
        initcall_blacklist=simplefb_driver_init; do
        drop "$o"
    done
    add console=tty1
    sed -i '/^disable_splash=1$/d' "$config"
    sed -i '/^vc4$/d' "$modules"
    plymouth-set-default-theme -R pix
    sync
    echo "Back to Raspberry Pi OS's splash from the next start."
    exit 0
fi

install -d "$theme"
install -m 644 "$here/plymouth/openwater.plymouth" "$here/plymouth/openwater.script" "$theme"/
install -m 644 "$here/plymouth/logo.png" "$theme/logo.png"

install -m 755 "$here/plymouth/splash-handover.sh" "$handover"
install -m 755 "$here/plymouth/wait-display.sh" "$wait_display"
install -d "$(dirname "$dropin")"
cat >"$dropin" <<EOF
# The OpenWater splash stays until the app draws (/opt/chartplotter/install-splash.sh).
[Service]
ExecStart=
ExecStart=-$handover
TimeoutStartSec=45
EOF
echo vc4 >"$modules_load"
install -d "$(dirname "$start_dropin")"
cat >"$start_dropin" <<EOF
# Plymouth on the real display, not the firmware's framebuffer (/opt/chartplotter/install-splash.sh).
[Unit]
After=systemd-modules-load.service
[Service]
ExecStartPre=$wait_display
EOF
systemctl daemon-reload

cp -n "$cmdline" "$cmdline.before-splash" 2>/dev/null || true
drop console=tty1
drop 'plymouth\.debug[^ ]*'  # left from finding out why the splash didn't show
for o in quiet splash plymouth.ignore-serial-consoles console=tty3 logo.nologo \
    vt.global_cursor_default=0 fbcon=map:10 initcall_blacklist=simplefb_driver_init; do
    add "$o"
done
# config.txt ends in [all] on Raspberry Pi OS: a line added at the end applies to every Pi.
grep -qx 'disable_splash=1' "$config" || echo 'disable_splash=1' >>"$config"
grep -qx 'vc4' "$modules" || echo 'vc4' >>"$modules"

plymouth-set-default-theme openwater
# The splash in the initramfs, unless speed-up-boot.sh turned the initramfs off (then it can't
# be built: without one, the root shows as /dev/root, which mkinitramfs can't follow).
grep -qx 'auto_initramfs=0' "$config" || update-initramfs -u
# The boot partition is FAT: a power cut before its writes reach the card can leave a file
# empty, so write them out now.
sync
echo "The OpenWater splash shows from the next start: sudo reboot"
