# Android app: building and testing

The service (`CoreService`) runs as a connected device (boat data over the network), and as location too
only with that permission: from Android 14, the location type without it crashes the app.
It runs while the app is on screen and off screen only while the core's `state.background` lists a
reason (`core/chartcore/src/background.rs`: anchor, timer, track, and with `alarms.on` ships, beacons,
dangers); otherwise it stops 5 s after the app is left, and `MainActivity.onStart` starts it again
(FR-GPS-003). To test: `dumpsys activity services <package>` after Home.
The Play Store asks for both types to be declared. Releases: `docs/dev/releases.md`.

Debug builds are **OpenWater Dev**, `com.openwaterplotter.chartplotter`; the Play Store's is OpenWater,
`com.openwaterplotter.app`. The activity's class is
`com.openwaterplotter.chartplotter.MainActivity` in both.

**Android app** (`app-android/`, spike S3; Kotlin + Compose + MapLibre Android 13.7, the core over UniFFI from
`core/chartcore-uniffi`; Android 10+, API 29, compiled against 37.2):
```
./gradlew assembleDebug                     # in app-android/, on any system; or Android Studio
powershell -ExecutionPolicy Bypass -File tools\build-android.ps1 [-Emulator] [-Install] [-Device <serial>]
```
Gradle builds everything (`app/build.gradle.kts`), under `app/build/generated/core`: the core with cargo-ndk
(`coreAndroid`; arm64 devices, `-PowAbis=arm64-v8a,x86_64` adds the emulator), its Kotlin bindings (`coreBindings`, read
from the core built for this computer, which has the same interface) and the map's assets (`mapAssets`). It needs Rust
with `cargo install cargo-ndk`, the NDK version named in `build.gradle.kts`, and the map fonts
(`python tools/fetch-fonts.py`). The script sets Windows' paths for it and installs. Test tablet: Dragon Touch MAX_10.
**MapLibre:** the app takes MapLibre Native from `build/maplibre-android` when
`tools\build-maplibre-android.ps1` has built it there: the tag in `tools/patches/android/series` with the patches it lists
(without them the chart goes blank past the most detailed chart, issue #44). Run it once (long; it needs the NDK, CMake and
compileSdk MapLibre names, from the SDK manager), and again after a patch or the tag changes. Without it, Gradle warns and
takes Maven Central's build of the same tag, which is fine for the unit tests and everyday debug builds; a release build stops.
**R8** removes unused code and shortens names in release builds only, as Google Play requires of apps with more than 10 MB
of code (25% or more open to each of shrinking, optimization and obfuscation, from February 15, 2027). What's looked up by
name while the app runs has to be kept in `app/proguard-rules.pro`; a missing rule shows only in a release build, as a crash
or a value that's gone. `./gradlew analyzeReleaseR8Config` writes what each rule costs to
`app/build/reports/r8/r8-config-analyzer-release.html`.
To try one on the emulator: `tools\build-android.ps1 -Release -Emulator`, then sign `app-release-unsigned.apk` with the debug
key (`apksigner sign --ks ~/.android/debug.keystore --ks-pass pass:android`) and install it. It's `com.openwaterplotter.app`,
so not on a device that has the Play Store's: the key is another one.
Unit tests (`./gradlew testDebugUnitTest`) call the core built for this computer (numbers in the user's units come from
it), which `coreBindings` builds; they need neither the NDK nor the fonts.
UI tests (`app/src/androidTest/`) run on the emulator: `ANDROID_SERIAL=emulator-5554 ./gradlew connectedAndroidTest
-PowAbis=x86_64`. Without `ANDROID_SERIAL` they run on every device plugged in. They're built as `uitest`, a debug build
under a package of its own (`...chartplotter.uitest`), because a run installs the app and uninstalls it after: OpenWater
Dev and its charts, settings and recordings are left as they are.
The core's HTTPS (wind forecasts, charts) checks certificates against Android's trusted authorities, read from its files
(`charts::download::root_certs`), not through rustls-platform-verifier: that asks Java's checker, which downloads whole
revocation lists onto the small Java heap (DigiCert's, for charts.noaa.gov, is 10.7 MB) and ran the app out of memory.
The map fonts it carries are the glyphs below U+3000, with the world map (`style/basemap`). Charts come from Settings → Charts (the chart manager). Boat data comes from
Settings → Connections, as on the desktop: the app tells the core its Wi-Fi name (`device_wifi`; the location permission is
needed for it), so network connections open only on the boat's. To use chartsim on the PC: `adb reverse tcp:1457 tcp:1457`,
then Add by address, NMEA 2000 gateway, `localhost`, port 1457 (localhost works on any network). Building a chart set uses
two threads on Android (`enc::compile`): more froze the test tablet.
