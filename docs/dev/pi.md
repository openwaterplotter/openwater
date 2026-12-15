# Raspberry Pi and F10R: building, deploying, measuring

Pi (cross-built in WSL; run from Git Bash with `MSYS_NO_PATHCONV=1`, or from PowerShell):
```
wsl -d Debian -- bash tools/build-desktop-pi.sh   # MapLibre + app, arm64
wsl -d Debian -- bash tools/deploy-pi.sh          # to /opt/chartplotter [--test-data]
ssh pi@chartplotter.local /opt/chartplotter/measure-s1.sh 60 0 [--bench-mode pan] [--hide labels...]
```

The Pi starts the app at power-on as a user service (`/opt/chartplotter/install-kiosk.sh`,
FR-UI-003): restart it with `systemctl --user restart chartplotter`, not by starting `run.sh`
by hand (that would run a second copy); `deploy-pi.sh` restarts it by itself.
Map data (`testdata/downloads/`, gitignored): Noto Sans glyphs, and the Puget Sound MBTiles from
Planetiler for `--test-data` (how to make it: [desktop.md](desktop.md)).
A deploy ships only the glyphs (as a user's device would have, so first use shows the world map);
`--test-data` adds the Puget Sound map (shown when no charts are installed; S1 benchmarks) and test charts.
First use again (settings, charts, cache and test maps gone; `--keep-charts` keeps the charts):
`ssh pi@<device> /opt/chartplotter/clean.sh` on the Pi/F10R, `tools\clean.ps1` on Windows.

The Pi user may run `apt-get`, `systemctl` and `reboot` with `sudo -n`; anything else needs the device's owner.

**F10R panel PC** (RK3399, Q18): Debian 13 from a microSD card, set up like the Pi, so
`deploy-pi.sh pi@f10r.local` and the kiosk work the same. Its card image (kernel, GPU driver) is
built by tools that aren't in this repository, so it can't be made from here. The GPU is Rockchip's libmali, not Mesa (`run.sh`
adds it to the library path).
Without the card, the device starts Android, untouched; `adb` reaches it there (rooted, `su`).
