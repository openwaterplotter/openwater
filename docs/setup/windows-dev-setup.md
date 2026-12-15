# Windows development setup

Goal: build and run the core, the simulator and the desktop app on Windows, the Android app
on a phone or emulator, and cross-build for the Raspberry Pi in WSL2. Done when
`tools/check-env.ps1` reports all green.

You need: Git, Python 3, the MSVC Build Tools, Rust, CMake, Ninja, Qt 6.8, Android Studio with
the NDK (for Android), and WSL2 with Debian (for the Pi).

> Commands below use **winget** in PowerShell. Steps marked 🔐 need admin rights or an interactive login.

---

## 0. Repo location: keep it off OneDrive

Clone the repository to a folder of its own, e.g. **`C:\dev\openwater`**
(`git clone https://github.com/openwaterplotter/openwater.git`; the WSL commands below reach it
as `/mnt/c/dev/openwater`). Don't put it under OneDrive:
- Rust `target/` and C++ build folders reach many GB, and OneDrive would try to upload them.
- OneDrive locks files during sync, which causes random build failures, and can corrupt `.git`.

Optional: a Windows **Dev Drive** (Settings → System → Storage → Advanced storage settings →
Disks & volumes → Create Dev Drive). It's a ReFS volume tuned for builds, which Defender scans in
a faster "performance mode".

## 1. Git identity

```powershell
git config --global user.name  "Your Name"
git config --global user.email "you@example.com"
git config --global init.defaultBranch main
```

## 2. 🔐 Visual Studio 2022 Build Tools (MSVC compiler + Windows SDK)

Needed by Rust (MSVC target), Qt and MapLibre Native. Qt 6.8's prebuilt binaries are built with MSVC 2022.

```powershell
winget install --id Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

## 3. Rust

```powershell
winget install --id Rustlang.Rustup
# open a NEW terminal, then:
rustup default stable
rustup component add rustfmt clippy rust-analyzer
rustup target add aarch64-linux-android x86_64-linux-android   # Android device + emulator
cargo install cargo-ndk                                          # builds Rust libs for Android
```

Editor for Rust: **VS Code** + the *rust-analyzer* extension, which shows inferred types and
borrow errors inline.
```powershell
winget install --id Microsoft.VisualStudioCode
code --install-extension rust-lang.rust-analyzer   # new terminal first, so `code` is on PATH
```

## 4. CMake and Ninja

```powershell
winget install --id Kitware.CMake
winget install --id Ninja-build.Ninja
```

## 5. 🔐 Qt 6.8 LTS

Use the **Qt Online Installer** (https://www.qt.io/download-qt-installer). It needs a free Qt
account. Choose the **open-source (LGPL)** option. Install to `C:\Qt` (the build scripts expect
`C:\Qt\6.8.3\msvc2022_64`; their `-QtDir` parameter or `OPENWATER_QT` takes another, and
`OPENWATER_DEPS` another folder than `C:\dev\deps` for MapLibre).

On **Installation options**, untick the "Qt 6.x for desktop/mobile development" presets (they
install the newest Qt, not 6.8) and keep only **Custom Installation**. On **Customize**, set
**Show → LTS** (or Archive) so 6.8 appears, and leave everything under *Preview* unticked.

Select:
- **Qt for Development → Qt 6.8.x** (LTS; matches Raspberry Pi OS's Qt so desktop and Pi behave alike, see ADR-0002)
  - ✅ MSVC 2022 64-bit
  - ✅ Additional Libraries → **Qt Positioning**, **Qt Location (TP)**, **Qt Shader Tools**. The app uses neither Positioning nor Location (MapLibre Native Qt is built with its Location plugin off), but `tools/check-env.ps1` checks for Qt Location.
  - ⬜ Qt Debug Information Files (~3 GB; only to step into Qt's source)
- **Developer Tools** → ✅ **Qt Creator** (the stable one; a good QML editor with live preview), ✅ Debugging Tools for Windows

Expect about 3–4 GB. MapLibre Native Qt is built from source by `tools/build-maplibre-qt.ps1`
(see [docs/dev/desktop.md](../dev/desktop.md)).

## 6. Android

Install **Android Studio**. In **Settings → Languages & Frameworks → Android SDK → SDK Tools**:
- ✅ **NDK (Side by side)**: the version pinned as `ndkVersion` in `app-android/app/build.gradle.kts`
- ✅ Android SDK Command-line Tools
- ✅ Android SDK Platform-Tools (`adb`)

The SDK platform the build compiles against is `compileSdk` in the same file (the app runs on
Android 10, API 29, and later). Install it with the SDK manager, e.g.
`sdkmanager.bat "platforms/android-37.2"` (the new SDK manager names packages with slashes).

Then add to your user environment variables:
```
ANDROID_HOME     = %LOCALAPPDATA%\Android\Sdk
ANDROID_NDK_HOME = %ANDROID_HOME%\ndk\<version>
PATH            += %ANDROID_HOME%\platform-tools
```
Gradle runs from the project's wrapper (`app-android\gradlew.bat`) on Android Studio's Java
(`JAVA_HOME` = `C:\Program Files\Android\Android Studio\jbr`). Build everything with
`tools\build-android.ps1` (see [docs/dev/android.md](../dev/android.md)). On a phone: Developer
options → USB debugging.

## 7. 🔐 WSL2 + Debian, for cross-building the Raspberry Pi version

The Pi runs **Raspberry Pi OS, based on Debian**. Pi binaries are built in a Debian WSL2
environment of the **same Debian release**, using Debian's multiarch `arm64` packages as the
target libraries, so they match what's on the Pi.

```powershell
wsl --install -d Debian
```
Reboot if asked, and create a Linux user and a password for `sudo`. Then inside Debian
(`wsl -d Debian`) run the setup script. It checks the Debian release matches the Pi's (13
"Trixie"), enables `arm64` packages, installs the cross compiler and arm64 Qt, and installs Rust
with the `aarch64-unknown-linux-gnu` target. It's safe to re-run.
```bash
cd /mnt/c/dev/openwater      # the repository's folder, as WSL sees it
bash tools/setup-wsl-cross.sh
```
Keep build trees **inside the WSL filesystem** (`~/build/...`) for speed. Build tools in WSL
read the repo through `/mnt/c/...`, and find it from where their script is. Building and deploying: [docs/dev/pi.md](../dev/pi.md).

> **If large HTTPS downloads fail inside WSL** (`bad record mac` or `cannot decrypt peer's
> message` partway through, while Windows downloads the same files fine), try, each followed by
> `wsl --shutdown`:
> 1. In `%UserProfile%\.wslconfig`, under `[wsl2]`, add `networkingMode=mirrored`.
> 2. Or lower the MTU inside Debian: `sudo ip link set eth0 mtu 1400` (resets on restart).
>
> For nightly Rust, `tools/mirror-rust-nightly.py` downloads it on Windows instead (instructions
> in the script).

### 7b. Fuzzing the parsers

Parsers must never panic on untrusted input, and `cargo-fuzz` is how we look for inputs that make
them. It needs the **nightly** Rust compiler and works best on Linux, so it runs in the same
Debian. Nightly is only used for fuzzing; everything else stays on stable.
```bash
bash tools/setup-wsl-fuzz.sh   # once, in the repository's folder: nightly Rust + cargo-fuzz
bash tools/fuzz.sh             # list fuzz targets
bash tools/fuzz.sh parse 600   # fuzz for 10 minutes
```
More in [docs/dev/fuzzing.md](../dev/fuzzing.md).

### 7c. A real Signal K server, for testing (optional)

The Signal K project's own server (Node.js, Apache-2.0; a test tool, never shipped), fed by
chartsim, checks OpenWater's Signal K client against what boats run (FR-DAT-003):

```powershell
winget install --id OpenJS.NodeJS.LTS -e
npm install -g signalk-server
```
Then `tools\signalk-test.ps1` (chartsim first, on port 3001: `cargo run -- --local --signalk-port 3001`).
Windows Firewall asks about `node.exe` the first time. More in [docs/dev/chartsim.md](../dev/chartsim.md).

## 8. GitHub CLI

Pull requests and releases use the GitHub CLI:
```powershell
winget install --id GitHub.cli
gh auth login
```

## 9. Verify

```powershell
powershell -ExecutionPolicy Bypass -File tools\check-env.ps1
```
