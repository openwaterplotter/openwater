# Raspberry Pi setup (Pi 4B 2 GB reference device) ✅ done

Result: Raspberry Pi 4 Model B Rev 1.4 (1.8 GiB usable), Raspberry Pi OS 64-bit on Debian 13.7,
Qt 6.8.2 (same as the arm64 Qt in WSL), reachable as `pi@chartplotter.local` with an SSH key.

Goal: a lean Pi that boots without a desktop, can be reached from Windows over SSH with a key,
and is ready to receive cross-compiled builds. **Nothing is compiled on the Pi** (constraint C-4).

## Hardware checklist
- Raspberry Pi 4B 2 GB
- **Cooling**: heatsink or fan case. The Pi slows itself down at about 80 °C, which ruins performance measurements.
- **Official 5.1 V / 3 A USB-C power supply.** Under-voltage also causes slowdowns.
- **Storage**: a good A2-rated microSD card (32 GB+), or better a USB 3 SSD (the Pi 4 can boot from USB).
- **Official 7" touchscreen** on the DSI connector. An HDMI monitor at 1080p or below is fine for the first tests.

## 1. Flash the OS

Use **Raspberry Pi Imager** on Windows (`winget install --id RaspberryPiFoundation.RaspberryPiImager`):
- Device: **Raspberry Pi 4**
- OS: **Raspberry Pi OS Lite (64-bit)** if Imager offers it (look under "Raspberry Pi OS (other)").
  Otherwise **Raspberry Pi OS (64-bit)**, the desktop version, is fine: step 4 switches it to boot
  without the desktop. Either way it must say **64-bit**.
- Edit settings (customisation):
  - Hostname: `chartplotter` (reachable as `chartplotter.local`)
  - Username/password: your choice (examples below use `pi`)
  - Wi-Fi: your network (for development)
  - Services → **Enable SSH → Allow public-key authentication only**, and paste your Windows public key (step 2)
  - Locale and timezone

> ⚠️ **If writing fails** ("Error writing to storage device"): in Imager choose **Erase** as the
> OS and write that first, then write Raspberry Pi OS again. That fixed a card that had an old
> Pi image on it. If it still fails, the card is probably worn out: use a new 32 GB A1/A2 card.

> ⚠️ **An old card isn't good enough.** A card with an older Raspberry Pi OS on it shows e.g.
> Debian 10 and `armv7l` (32-bit) in `cat /etc/debian_version; uname -m`. That can't be upgraded
> to what we need (Debian 13, `aarch64`); reflash it.

## 2. SSH key on Windows (do this before flashing)

```powershell
ssh-keygen -t ed25519 -C "chartplotter-dev"     # accept the default path
Get-Content $env:USERPROFILE\.ssh\id_ed25519.pub  # paste this into Imager
```
After first boot:
```powershell
ssh pi@chartplotter.local
```

## 3. First-boot setup (script, run from Windows)

`tools/setup-pi.sh` checks the Pi runs Debian 13 on `aarch64` (to match the WSL cross-build),
updates the system, installs the Qt and graphics runtime libraries, adds your user to the
`video`, `render`, `input` and `i2c` groups (GPU, display and touch without a desktop; `video`
and `i2c` also let the app set the screen's brightness: a panel's backlight, or an HDMI
monitor over DDC/CI) and `netdev` with a polkit rule (so the app can set up Wi-Fi from Settings →
Wi-Fi, FR-UI-011; a second rule does the same for the time zone, FR-UI-014), and `plugdev` with
`udisks2` and a third rule (so the app can open a USB drive for import and export, ADR-0009 §4),
and creates `/opt/chartplotter` for deployed builds. It's safe to re-run.
```powershell
scp tools/setup-pi.sh pi@chartplotter.local:/tmp/
ssh -t pi@chartplotter.local bash /tmp/setup-pi.sh
```
It asks for your Pi password once: current Raspberry Pi OS asks for it on `sudo`, also for
the first user. Package names are for Debian 13 (e.g. `libqt6gui6`, but `libqt6core6t64`); if
one isn't found on another release, try `apt search` and update the script.

## 4. Boot without the desktop

Only needed if you installed the desktop version. The app draws straight to the screen
through the GPU (eglfs), which only works when no desktop holds the screen, and the desktop
uses about 1 GB of the 2 GB. Nothing is uninstalled:
```powershell
ssh -t pi@chartplotter.local "sudo systemctl set-default multi-user.target && sudo reboot"
```
To get the desktop back: the same with `graphical.target`, or once: log in on the Pi and run
`startx`.

## 5. Health checks (run these during performance tests too)

```bash
vcgencmd measure_temp          # keep below ~75 °C under load
vcgencmd get_throttled         # 0x0 = never throttled or under-voltage; anything else = fix cooling/power
free -h                        # baseline memory use without our app
```

## 6. Display

- **Original 7" display (800×480):** detected automatically on current Raspberry Pi OS.
- **Touch Display 2 (720×1280):** follow Raspberry Pi's documentation for that model (it may need a `dtoverlay` line in `/boot/firmware/config.txt` and a rotation setting for landscape).
- Test touch input: `sudo apt install -y evtest && sudo evtest` (pick the touchscreen and tap).

## 7. Later (not needed for Phase 0 step 1)
- GPS HAT on the UART: disable the serial console in `raspi-config` (FR-GPS-007).
- PiCAN / CAN HAT for NMEA 2000: `dtoverlay` for the MCP2515 and `can0` setup (FR-DAT-002).
- Read-only root / overlay filesystem to protect the SD card (NFR-REL-003).

(Kiosk autostart is done: see "Start at power-on" below.)

## Deploying builds
`tools/deploy-pi.sh` (run in WSL after `tools/build-desktop-pi.sh`) copies the app, its
libraries, scripts and map fonts to `/opt/chartplotter`, and restarts the kiosk service if it's
installed. That's what a user's device has: with no charts installed it shows the world map.
`--test-data` also copies the developer maps and test charts (the Puget Sound map, shown when no
charts are installed, for the S1 benchmarks; compiled cells for `--chart`).

## Start at power-on (kiosk, FR-UI-003)
Once, on the Pi:
```
/opt/chartplotter/install-kiosk.sh
```
ChartPlotter then starts by itself at every boot, full screen, without a desktop or a login,
and starts again by itself if it crashes. It's a user service of the `pi` user (no root needed):
```
systemctl --user restart chartplotter     # also stop, start, status
journalctl --user -u chartplotter         # its output
/opt/chartplotter/install-kiosk.sh --remove   # back to starting it by hand
```
Don't also start it by hand while the service runs: two copies would share the screen.

The OpenWater splash (a quiet boot): the logo on navy
from power-on until the chart appears, in place of Pi OS's "Welcome to the Raspberry Pi
Desktop" splash, with no boot messages, Raspberry logo, cursor or login prompt on the screen.
SSH logins are unaffected. Once, on the Pi, then restart:
```
sudo /opt/chartplotter/install-splash.sh      # --remove: back to Pi OS's splash
sudo systemctl disable getty@tty1             # no login prompt behind the app
```
It installs a Plymouth theme (`tools/pi/plymouth/`), makes Plymouth leave the splash on the
screen when the boot ends (`plymouth quit --retain-splash`) for the app to draw over, and moves
the kernel's console off the screen (`cmdline.txt`; the original is kept as
`cmdline.txt.before-splash`). Don't mask the Plymouth services instead: the splash is started
from the boot image by the `splash` kernel option, and with them masked it never closes,
staying over the app (tried). It also loads the display driver (`vc4`) in the initramfs before
Plymouth: without that, Plymouth drew on the firmware's framebuffer, which doesn't drive HDMI,
and the screen stayed black until the end of the boot.

A faster start (the app started 17.5 s into the boot, after cloud-init and the
network):
```
sudo /opt/chartplotter/speed-up-boot.sh       # --remove: undo
```
It turns off cloud-init (the Imager's first-boot setup, which ran at every boot) and lets user
sessions, and with them the kiosk, start without waiting for the network (NetworkManager takes
about 6 s; the app connects to its data sources when they appear).
