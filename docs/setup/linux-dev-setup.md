# Linux development setup

Building and running the core, the simulator and the desktop app on Linux, the Android app, and
the Raspberry Pi's build. Written for Debian 13; Ubuntu 24.04 has the same packages. On Windows,
see [windows-dev-setup.md](windows-dev-setup.md).

## The core and chartsim

[rustup](https://rustup.rs), then in `core/` (and the same in `sim/`):

```
cargo test
cargo clippy --all-targets -- -D warnings
cargo run -- --local          # in sim/: chartsim, its page on http://localhost:8180
```

## The desktop app

```
sudo apt-get install build-essential cmake ninja-build git pkg-config zlib1g-dev python3 \
    qt6-base-dev qt6-declarative-dev qt6-declarative-dev-tools qml6-module-qttest \
    qml6-module-qtquick qml6-module-qtquick-window qml6-module-qtqml-workerscript
python3 tools/fetch-fonts.py                  # the map's label fonts, into testdata/downloads/fonts
tools/build-desktop.sh                        # MapLibre Native Qt the first time (long), then the app
build/desktop-linux/app/chartplotter --data testdata/downloads
ctest --test-dir build/desktop-linux/app      # the QML tests and qmllint
```

MapLibre is built once into `$OPENWATER_DEPS` (default `~/.cache/openwater`), and again only when
`tools/patches/series` changes. The test hooks (screenshots, test connections) are in
[docs/dev/desktop.md](../dev/desktop.md).

## The Android app

Android Studio (or the command-line tools) with the SDK, and the NDK version named in
`app-android/app/build.gradle.kts` (SDK Manager, "NDK (Side by side)"). Then:

```
rustup target add aarch64-linux-android x86_64-linux-android
cargo install cargo-ndk
python3 tools/fetch-fonts.py
cd app-android && ./gradlew assembleDebug     # -PowAbis=arm64-v8a,x86_64 for the emulator too
adb install -r app/build/outputs/apk/debug/app-debug.apk
./gradlew testDebugUnitTest                   # needs only Rust
```

Gradle builds the core, its Kotlin bindings and the map's assets itself, so opening `app-android/`
in Android Studio works too. More in [docs/dev/android.md](../dev/android.md).

## The Raspberry Pi

The Pi's build is cross-compiled on Debian 13 (no compiling on the Pi):

```
bash tools/setup-wsl-cross.sh                 # arm64 Qt, the cross compiler, Rust's target
bash tools/build-desktop-pi.sh                # into ~/build/chartplotter-pi/stage
bash tools/deploy-pi.sh pi@chartplotter.local # over ssh, into /opt/chartplotter
```

A Pi package (`tools/package-deb.sh`) checks a release with `pwsh` (PowerShell for Linux). The Pi's
own setup is in [raspberry-pi-setup.md](raspberry-pi-setup.md), and measuring and deploying in
[docs/dev/pi.md](../dev/pi.md).
