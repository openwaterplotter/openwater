# Build MapLibre Native for Android with our patches (tools/patches/android/series) into a Maven
# folder the app takes it from, build\maplibre-android. Safe to re-run; the first build is long.
#
#   powershell -ExecutionPolicy Bypass -File tools\build-maplibre-android.ps1
#
# The source is checked out in OPENWATER_DEPS (C:\dev\deps), as the desktop's MapLibre is. Built
# for the ABIs the app has (arm64-v8a, x86_64), with the Vulkan renderer: what Maven Central's
# org.maplibre.gl:android-sdk is. Needs the NDK and CMake MapLibre names
# (platform/android/buildSrc/src/main/kotlin/Versions.kt) and its compileSdk, from the SDK manager.
param(
    [string]$DepsDir = $(if ($env:OPENWATER_DEPS) { $env:OPENWATER_DEPS } else { "C:\dev\deps" })
)
$ErrorActionPreference = "Stop"

$Repo = Split-Path $PSScriptRoot -Parent
$Dir = Join-Path $PSScriptRoot "patches\android"
$series = Get-Content (Join-Path $Dir "series") | Where-Object { $_ -notmatch '^\s*(#|$)' }
$Tag = ($series | Where-Object { $_ -match '^tag\s' }) -replace '^tag\s+', ''
$Version = ($series | Where-Object { $_ -match '^version\s' }) -replace '^version\s+', ''
$Patches = @($series | Where-Object { $_ -notmatch '^(tag|version)\s' } | ForEach-Object { $_.Trim() })
$Src = Join-Path $DepsDir "maplibre-native-android"
$Out = Join-Path $Repo "build\maplibre-android"

function Invoke-Git { git @args; if ($LASTEXITCODE -ne 0) { throw "git $args failed" } }

if (-not (Test-Path $Src)) {
    Invoke-Git -c core.longpaths=true clone --depth 1 --branch $Tag https://github.com/maplibre/maplibre-native.git $Src
    Invoke-Git -C $Src config core.longpaths true
} else {
    Invoke-Git -C $Src fetch -q --depth 1 origin tag $Tag
}
# From the tag's own files each time, so a changed or removed patch leaves nothing behind.
Invoke-Git -C $Src -c advice.detachedHead=false checkout -q -f $Tag
Invoke-Git -C $Src -c core.longpaths=true submodule update -q --init --recursive --depth 1
foreach ($p in $Patches) {
    Invoke-Git -C $Src apply --ignore-whitespace (Join-Path $Dir $p)
}
# The version the app asks for (build.gradle.kts reads the same series file).
Set-Content -Path (Join-Path $Src "platform\android\VERSION") -Value $Version -Encoding ascii

if (-not $env:ANDROID_HOME) { $env:ANDROID_HOME = Join-Path $env:LOCALAPPDATA "Android\Sdk" }
if (-not $env:JAVA_HOME) { $env:JAVA_HOME = "C:\Program Files\Android\Android Studio\jbr" }
$url = "file:///" + ($Out -replace '\\', '/')
Push-Location (Join-Path $Src "platform\android")
try {
    # "Configured" is the repository MapLibre's publish script makes of publicationRepositoryUrl;
    # given one and no signing key, it publishes unsigned. "default" is the Vulkan build.
    .\gradlew.bat --no-daemon :MapLibreAndroid:publishDefaultReleasePublicationToConfiguredRepository `
        "-PpublicationRepositoryUrl=$url" "-Pmaplibre.abis=arm64-v8a x86_64"
    if ($LASTEXITCODE -ne 0) { throw "MapLibre Android build failed ($LASTEXITCODE)" }
} finally {
    Pop-Location
}
"Published org.maplibre.gl:android-sdk:$Version to $Out"
