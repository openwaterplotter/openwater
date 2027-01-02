# Packages and releases

Windows package (MSIX, for the Microsoft Store; beta testers install from the Store listing):
```
powershell -ExecutionPolicy Bypass -File tools\package-msix.ps1 -Sign [-Install]   # test package, self-signed
powershell -ExecutionPolicy Bypass -File tools\package-msix.ps1 -Store   # Store upload: unsigned, OpenWater's identity from Partner Center
```
It builds into `build\desktop-msix` and writes `build\msix\OpenWaterChartplotter_<version>.msix`. The Store
signs the package. **One version for every platform, set by the git tag:** the
release's version is the tag on the head of `main` (`v<x.y.z>`); the app's About page, the Windows package (`x.y.z.0`,
the Store reserves the last part) and the Pi `.deb` (`x.y.z`) all read it from there. Untagged (test) builds show the latest tag's number as `x.y.z-dev`; `project(ChartPlotter VERSION ...)`
in `app-desktop/CMakeLists.txt` is the last version released before this repository's history begins: a checkout
with no tags shows it, and `tag-release.ps1` tags nothing at or below it. It needn't be raised. A fix for one platform only is tagged `pi-v<x.y.(z+1)>` or `windows-v<x.y.(z+1).0>`, and that
platform's number goes ahead of the other until the next release. Never publish a different file under a version
already uploaded. `-Install` trusts the
test certificate on this PC (UAC prompt) and installs the package; remove it with `Get-AppxPackage OpenWaterDev.Chartplotter | Remove-AppxPackage`.


**Releases are built only from the head of `main`, which is tagged with the version
before building.** Merge first, then `git checkout main && git pull`, then
`powershell -File tools\tag-release.ps1 -Version x.y.z` (tags `v<x.y.z>`, or with `-Platform pi|windows` `pi-v...` /
`windows-v...` for a one-platform fix) and pushes the tag, then build and publish. The packaging scripts read the version
from that tag: `tools\release-check.ps1` is run by `package-msix.ps1` (Store build) and `package-deb.sh` and refuses any
other checkout, uncommitted changes, or a head without a pushed tag (the Pi build, `build-desktop-pi.sh`, must also have
been made from the tagged commit); a test build says so (`-Sign` or `-DevBuild`, `DEV_BUILD=1`) and is `-dev`.
Never publish a build made from a branch.
`tools\tests\release-scripts.ps1` checks both scripts in a throwaway repository (CI runs it too).

Android (the Play Store's bundle, signed with the upload key the maintainer holds):
```
powershell -ExecutionPolicy Bypass -File tools\build-maplibre-android.ps1      # once, and after a patch changes
powershell -ExecutionPolicy Bypass -File tools\package-android.ps1 [-DevBuild]   # build\android\OpenWater_<version>.aab
python tools/make-notices.py           # when dependencies change: the licence notices; commit them
```
A release build stops if MapLibre with our patches isn't built (`docs/dev/android.md`).
The version is the tag's (`v<x.y.z>`, or `android-v<x.y.z>` for Android only), and any other build is `x.y.z-dev`.
It checks the same things as the others (`release-check.ps1 -Platform android`).
Try a release build on the emulator before uploading one (`docs/dev/android.md`, R8): everyday builds don't go through R8.
The bundle carries R8's mapping file, with which Play Console reads a crash report (`check-aab.py` looks for it).

Pi package for testers (ADR-0007): after `build-desktop-pi.sh`, `wsl -d Debian -- bash tools/package-deb.sh` (from a tagged head of `main`; a test package: `DEV_BUILD=1 ... package-deb.sh [version]`)
writes `build/deb/openwater-chartplotter_<version>_arm64.deb`; `scp` it to a Pi and `sudo apt install ./that.deb`. It installs to
`/usr/lib/openwater-chartplotter` and starts through `/usr/bin/openwater-chartplotter`. A second package for Raspberry Pi OS **Bookworm** (OpenPlotter's base; ADR-0007 item 7) is built by the same two scripts run in the `Debian-bookworm` WSL distro (as root; set up once with `tools/bookworm/setup.sh`, then `tools/bookworm/build-qt.sh` builds Qt 6.8 into `/opt/qt-host` and `/opt/qt-arm64`): it carries that Qt, is versioned `x.y.z~deb12` and updates from the `bookworm` suite (`publish.sh` writes both suites). WSL's mirrored networking damages a download now and then (TLS "bad record mac"), so the scripts retry and check checksums. Both packages ship; neither is retired until the Pi community has had its say. Either opens in a window under Wayland/X11 with a Full screen button; `eglfs`
with no desktop. `/opt/chartplotter/run.sh` runs a development deploy in a window when started under the desktop (full screen over SSH or in the kiosk). The kiosk service is not in the package yet. The signed apt repository for updates is `tools/apt/publish.sh` and `upload-r2.sh`, run by the maintainer, who holds the signing key.
