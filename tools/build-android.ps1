# Builds the Android app (ADR-0002) with Gradle, which also builds the Rust core for Android
# (cargo-ndk, API 29), its Kotlin bindings (UniFFI) and the map's assets (app/build.gradle.kts);
# this script sets up Windows' paths for it, and optionally installs the app on a device.
# Elsewhere, `./gradlew assembleDebug` in app-android does the same (docs/dev/android.md).
#
#   powershell -ExecutionPolicy Bypass -File tools\build-android.ps1 [-Emulator] [-Install] [-Device <serial>] [-Release]
#
# (package-android.ps1 makes the Play Store's bundle with it: -Bundle, and -Version for a release.)
# -Emulator also builds the core for the x86_64 emulator (arm64 devices only otherwise).
param(
    [switch]$Emulator,
    [switch]$Install,
    [string]$Device = "",
    [switch]$Release,
    [switch]$Bundle,
    [string]$Version = ""
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$app = Join-Path $root "app-android"

if (-not $env:ANDROID_HOME) { $env:ANDROID_HOME = Join-Path $env:LOCALAPPDATA "Android\Sdk" }
# Gradle runs on Android Studio's Java.
if (-not $env:JAVA_HOME) { $env:JAVA_HOME = "C:\Program Files\Android\Android Studio\jbr" }
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"

# Gradle builds the core, its Kotlin bindings and the map's assets itself (app/build.gradle.kts).
# Older builds wrote them into src/main, where they'd now be there twice.
foreach ($old in "java\uniffi", "jniLibs", "assets") {
    $path = Join-Path $app "app\src\main\$old"
    if (Test-Path $path) { Remove-Item -Recurse -Force $path }
}

# The APK, or the bundle.
Push-Location $app
try {
    $task = if ($Bundle) { "bundleRelease" } elseif ($Release) { "assembleRelease" } else { "assembleDebug" }
    $abis = if ($Emulator) { "arm64-v8a,x86_64" } else { "arm64-v8a" }
    $gradle = @("--no-daemon", $task, "-PowAbis=$abis")
    if ($Version) { $gradle += "-PowVersion=$Version" }
    & .\gradlew.bat @gradle
    if ($LASTEXITCODE -ne 0) { throw "gradle $task failed" }
} finally {
    Pop-Location
}
if ($Bundle) { return }
$kind = if ($Release) { "release" } else { "debug" }
$apk = Join-Path $app "app\build\outputs\apk\$kind\app-$kind.apk"
# (A release build without the upload key isn't signed.)
if (-not (Test-Path $apk)) { $apk = $apk -replace "-release.apk", "-release-unsigned.apk" }
Write-Host "Built $apk"

if ($Install) {
    $adb = Join-Path $env:ANDROID_HOME "platform-tools\adb.exe"
    $serial = if ($Device) { @("-s", $Device) } else { @() }
    & $adb @serial install -r $apk
    if ($LASTEXITCODE -ne 0) { throw "adb install failed" }
    # Debug and release builds have different IDs (build.gradle.kts); the class is the same.
    $id = if ($Release) { "com.openwaterplotter.app" } else { "com.openwaterplotter.chartplotter" }
    & $adb @serial shell am start -n "$id/com.openwaterplotter.chartplotter.MainActivity"
}
