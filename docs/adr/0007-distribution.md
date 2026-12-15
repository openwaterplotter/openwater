# ADR-0007: Distribution and install: Microsoft Store (Windows), apt repository (Pi), boot-to-app opt-in

- **Status:** Accepted 2026-10-28. Windows: built and submitted. Raspberry Pi: `.deb` and Full screen built and tried on a Pi 4 (2026-10-28); the signed apt repository is live at apt.openwaterplotter.com; the autostart setting is still to do.
- **Related:** NFR-USE-007 (install), FR-UI-003 (Pi kiosk), FR-UI-012 (full screen), NFR-MNT-006
  (licences), Q5 (distribution channels), Q20, Q21, hard rules 3 and 7.

## Context

- **Easy install is part of the promise.** The first beta testers are
  sailors, not developers. Almost every other way of putting a program on Windows (a zip, an
  installer from our site) raises SmartScreen or "unknown publisher" warnings, which is a bad
  first minute.
- The Pi today is installed by a developer: `deploy-pi.sh` over SSH, and a kiosk service that
  starts the app at power-on (`install-kiosk.sh`). Testers will want to start OpenWater on
  demand from a desktop, not boot into it.
- Hard rule 7 (no compiling on the Pi) stays: packages are built on a PC and installed as binaries.

## Decision

### Windows: an MSIX in the Microsoft Store
1. **Package type:** MSIX app, full trust (`runFullTrust`), the way a Qt/C++ desktop program is
   packaged. Not a PWA, not an EXE/MSI (which we would have to sign with our own certificate and
   host), not a game type. **The Store signs the package**, so no code-signing certificate is needed.
2. **Built by `tools/package-msix.ps1`:** the app, Qt's and MapLibre's DLLs as separate files
   (LGPLv3), the Visual C++ runtime, the map fonts, `resources.pri` (without it Windows ignores
   the size-specific icons and draws a coloured plate behind the taskbar icon), the logos from
   `brand/`, and the licence notices. A `-Sign -Install` mode makes a self-signed test package.
   Its `-Store` switch uses the Partner Center identity below.
3. **Identity** (Partner Center, Product identity): Name `46311Softwell.OpenWater`, Publisher
   `CN=D6084EBC-B45B-4CC4-8EC6-A3B7C8C9E17F`, publisher display name `Softwell`. The manifest's
   `Properties/DisplayName` must be a name **reserved** for the product: "OpenWater" is reserved
   (`-StoreName`); the Start menu tile still reads "OpenWater Chartplotter".
4. **Versions** are `x.y.z.0`: the Store reserves the last part, and it rejects a version it has
   already accepted. **Windows and Pi share one version:** `x.y.z` is the Pi
   package's number and, with a `.0`, the Windows one (0.1.5 and 0.1.5.0). **It is the git tag on the
   head of `main`** (`v0.1.6`, made by `tools/tag-release.ps1` before building), and
   the build and packaging scripts read it from there. A fix for one platform only is tagged
   `pi-v<x.y.z>` or `windows-v<x.y.z.0>`, past the other's number.
5. **Checks before upload:** the Windows App Certification Kit (WACK) passes. Its optional
   "Blocked executables" check fails on references inside Qt, D3D and Mesa (`cmd`,
   `CreateProcessW`); it does not block certification. The exe declares per-monitor DPI
   awareness in its manifest (the kit reads only that). Upload warns that `runFullTrust` is a
   restricted capability: expected for desktop apps; a note for the certification team says why
   (serial/USB GPS, local network, files).
6. **Beta audience:** a listing hidden from search and shared by its link, or a private
   audience, so only testers install it.
7. **The app, for the Store:** it runs once per settings file (a second start brings the first
   window forward onto a visible screen); no console window; the app icon is a round badge with
   transparent corners (a detailed and a bolder drawing for 32 px and below); and **Settings →
   About → Open-source software** shows the notices and the LGPL/GPL/BSD/MIT texts, built in
   (`app-desktop/licences/`, made by `tools/make-notices.py`, which refuses licences outside NFR-MNT-006).

### Raspberry Pi: a `.deb` and a signed apt repository (planned)
1. **A `.deb`** (arm64) that installs the app, adds an "OpenWater Chartplotter" entry with the
   badge icon to the app menu, and a udev rule so a USB GPS needs no group membership. A tester
   downloads one file and right-clicks it, **Package Install** (a double-click only opens it as an archive; or `sudo apt install ./openwater.deb`).
2. **An apt repository** on Cloudflare R2 (static files; a subdomain of openwaterplotter.com),
   signed with our key. The first `.deb` also installs the source entry and the key (as
   Microsoft's VS Code package does), so every later beta arrives through the Pi's normal
   software updater. A loose `.deb` has no signature to check; the repository gives integrity.
   Key custody and the host name are Q20 (the maintainer holds the key, with an encrypted backup; `apt.openwaterplotter.com`).
3. **Run modes.** On a desktop the app runs in a normal window (Wayland or X11) and offers a
   **Full screen** toggle (FR-UI-012), on by default on small screens: it looks like the kiosk and
   needs no special mode. The `eglfs` kiosk needs the display to itself, so it only runs
   without a desktop (the F10R, dedicated panels, a later SD-card image).
4. **Boot to OpenWater is a setting, off by default** ("Start OpenWater when this device turns
   on"; on a desktop an autostart entry that opens it full screen). Appliance installs without
   a desktop ship with it on, as today.
5. **Target:** 64-bit Raspberry Pi OS (Debian 13, and Debian 12 by item 7) with the desktop, on a Pi 4 or 5 (Q21).
   Dependencies: Debian's Qt 6 packages, or separate bundled libraries (LGPL); to be decided
   when the package is built, from what the Pi build uses now.
6. **Tested 2026-10-28** (Pi 4B, Pi OS Debian 13, Wayland/labwc; run with
   `QT_QPA_PLATFORM=wayland tools/pi/run.sh`): the map draws in a window once Qt is asked for
   an **OpenGL ES** context (`main.cpp`, Linux only). Without that Qt picks desktop GL 3.1 under a
   desktop, MapLibre's ES shaders don't compile there, and the map layer stays blank without an
   error (the kiosk is ES already). S1 pan benchmark (`measure-s1.sh 60 0 --bench-mode pan`, the
   built-in test map, 1920x1080):

   | Mode | fps avg (min) | CPU, all cores | Memory |
   |---|---|---|---|
   | `eglfs` kiosk | 32.5 (25.2) | 12.7 % | 231 MB |
   | Wayland window | 28.4 (24.6) | 11.1 % | 219 MB |
   | Wayland window, 1280x800 | 50.0 (42.5) | 13.8 % | 208 MB |

   The window costs about 13 % of the frame rate at 1080p; memory is the same. This benchmark
   pans flat out, which is far more than following a boat (about 5 frames a second), so it
   is no worry on the 2 GB Pi 4. Not yet measured: idle CPU in a window, X11 (Xwayland), a
   full-screen window (no title bar), the Pi 5.

   Found by the first tester run on a Pi desktop: under Wayland Qt gives a **mouse wheel's events
   to a "touchpad" (finger) device**, and the map's `WheelHandler` declined them (zoom by wheel did
   nothing; scroll containers were unaffected). Fixed with `acceptedDevices: PointerDevice.AllDevices`.
   A test with `wlrctl pointer scroll` sends touchpad-style events, not a wheel: use the real mouse.

7. **Two Pi packages: Trixie and Bookworm.** OpenPlotter, the likely home
   of many Pi users, runs on Raspberry Pi OS **Bookworm** (Debian 12). On Bookworm the Trixie package gets
   "failed to install file" from Package Install with no password prompt: the Trixie package names
   Debian 13's Qt packages (`libqt6core6t64`...), and Bookworm has Qt 6.4 under other names, older
   than the app needs. So there is a second package, beside the first; neither is retired until
   the Pi community has had its say:
   - **Built in a Debian 12 WSL distro** (`Debian-bookworm`, `tools/bookworm/setup.sh`) with
     Bookworm's own compilers and arm64 libraries, so it needs no newer C library than Bookworm
     has (a Trixie-built program would).
   - **Carries Qt 6.8** (`tools/bookworm/build-qt.sh`: Base, Shader Tools at build time only,
     Declarative, Wayland; LGPL-3.0, dynamically linked) in `/usr/lib/openwater-chartplotter`,
     with its plugins (`QT_PLUGIN_PATH`, set by the launcher). Its other dependencies are the
     Bookworm packages holding the libraries it links, worked out when it is packed.
   - **Version `x.y.z~deb12`** (same app, same number; the `~` sorts it below `x.y.z`, so a Pi
     moved on to Trixie and its suite takes the Trixie package), from the repository's
     **`bookworm` suite**, which the package adds to the Pi's sources; Trixie's stays `stable`.
   The same build-your-own-Qt approach is what Q23 proposes for Linux on x86_64.

### Linux on x86_64 (Mint, Ubuntu, Debian): planned
Sailors run Linux Mint and similar on ordinary Intel laptops and mini PCs. The Pi `.deb` can't be
installed there: it depends on Debian 13's own Qt 6.8, but Mint 22 (Ubuntu 24.04) ships Qt 6.4,
and it is arm64. Proposed (Q23): an **`amd64` `.deb` that bundles its own Qt** (LGPL, linked
dynamically, in `/usr/lib/openwater-chartplotter`), built on an old base (Ubuntu 22.04) so it runs on
anything newer, published in the same signed apt repository. That should cover Mint 21+, Ubuntu
22.04+, Debian 12+ and, as a plain `.deb`'s limit, the `apt` family only; Fedora and others would
need the Flatpak or AppImage below. Windowed app only (no kiosk). MapLibre Native Qt is built for
x86_64 Linux the same way as for Windows and the Pi. First step: a throwaway build in WSL to see
whether it launches; then a real Intel machine for OpenGL and touch.

### Order of work
Pi `.deb` with windowed and full-screen modes on a real Pi (and the frame-rate comparison), then
the apt repository on R2, then the autostart switch, then an SD-card image for dedicated
devices (Raspberry Pi Imager can list a custom image). Android: on Google Play (Q5).

## Hosting costs (checked 2026-10-28)
- Cloudflare Pages (the website) serves files up to 25 MiB each, so installers and packages
  can't live there; Cloudflare's advice is R2.
- **R2:** free each month: 10 GB storage, 1 million write/list and 10 million read operations,
  and **no charge for downloads (egress)**. Beyond that $0.015 per GB-month, $4.50 per million
  writes, $0.36 per million reads. A Pi package with the fonts is perhaps 100-150 MB; old
  versions are pruned. About 100 GB stored would be about $1.50 a month. A payment method must
  be on the account to enable R2. Re-check the pricing page when setting it up.

## Alternatives
- **Windows EXE/MSI or zip from our site:** needs our own code-signing certificate and still
  tends to warn; we host and update it ourselves.
- **Pi AppImage:** one file, but no updates, and it leans on the Pi's graphics libraries and FUSE.
- **Linux x86_64 Flatpak or AppImage:** Flatpak runs on every distribution with its own Qt but is
  a second packaging path; an AppImage has no updates. Kept for distributions outside the `apt`
  family, after the `.deb`.
- **Pi Flatpak:** a large runtime, and the sandbox makes serial/USB GPS access harder.
- **Only an SD-card image:** the easiest for a dedicated device, no use to a tester with an
  existing Pi OS. Kept for later, built from the same `.deb`.
- **A separate "kiosk for desktop users":** dropped; a full-screen window looks the same.

## Consequences
- ✅ Windows testers click Get; no warnings; Store-managed updates; no certificate to buy.
- ✅ Pi testers get an app-menu entry, and updates through the normal updater once the repo exists.
- ⚠️ We take on a signing key for the apt repository (Q20) and the Store submission routine
  (version bump, WACK, the certification note).
- ⚠️ The Pi desktop mode needs an OpenGL ES context (see Decision, Pi item 6); the window runs about 13 % slower than the kiosk at 1080p.
- ⚠️ Two install shapes on the Pi (desktop app, kiosk appliance) share one `.deb`: the `eglfs`
  service must not start next to a desktop session, and the run-once check covers a second copy.
