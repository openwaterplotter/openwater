# Builds the signed Android App Bundle for the Play Store, with the maintainer's upload key:
# build\android\OpenWater_<version>.aab.
#
#   powershell -ExecutionPolicy Bypass -File tools\package-android.ps1             # a release: the tagged head of main
#   powershell -ExecutionPolicy Bypass -File tools\package-android.ps1 -DevBuild   # a test of this, never uploaded
#
# The version is the tag's (release-check.ps1); Android's own number for it (versionCode) is worked
# out from that in app-android\app\build.gradle.kts. It's signed with the upload key, whose
# properties file is outside the repository (OPENWATER_ANDROID_KEY, else
# %USERPROFILE%\OpenWater-keys\android-upload.properties): storeFile, storePassword, keyAlias,
# keyPassword. Google signs what people install with its own key.
param([switch]$DevBuild)
$ErrorActionPreference = "Stop"
$Repo = Split-Path -Parent $PSScriptRoot

$Keys = if ($env:OPENWATER_ANDROID_KEY) { $env:OPENWATER_ANDROID_KEY } else { Join-Path $env:USERPROFILE "OpenWater-keys\android-upload.properties" }
if (-not (Test-Path $Keys)) { throw "No upload key at $Keys." }

if ($DevBuild) {
    $version = ""
    Write-Host "A TEST build: not for the Play Store."
} else {
    $version = (& (Join-Path $PSScriptRoot "release-check.ps1") -Platform android | Select-Object -Last 1)
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw "No version from release-check.ps1: '$version'" }
}

if (-not $env:JAVA_HOME) { $env:JAVA_HOME = "C:\Program Files\Android\Android Studio\jbr" }
if (-not $env:ANDROID_HOME) { $env:ANDROID_HOME = Join-Path $env:LOCALAPPDATA "Android\Sdk" }
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"

# The notices have to be of what's in it.
& python (Join-Path $PSScriptRoot "make-notices.py") android --check
if ($LASTEXITCODE -ne 0) { throw "The licence notices aren't right." }

# Nothing left from an earlier build (an old core for one kind of processor, say).
$App = Join-Path $Repo "app-android\app"
foreach ($old in (Join-Path $App "build\generated\core"), (Join-Path $App "build\outputs\bundle")) {
    if (Test-Path $old) { Remove-Item $old -Recurse -Force -Confirm:$false }
}
$env:OPENWATER_ANDROID_KEY = $Keys
& (Join-Path $PSScriptRoot "build-android.ps1") -Emulator -Bundle -Version $version
if ($LASTEXITCODE -ne 0) { throw "The build failed." }

$aab = Join-Path $App "build\outputs\bundle\release\app-release.aab"
& python (Join-Path $PSScriptRoot "check-aab.py") $aab
if ($LASTEXITCODE -ne 0) { throw "The bundle isn't right." }
$signed = & (Join-Path $env:JAVA_HOME "bin\jarsigner.exe") -verify $aab
if ($LASTEXITCODE -ne 0 -or -not ($signed -match "jar verified")) { throw "The bundle isn't signed." }

# The build may have changed something that's kept (a lock file): then it isn't the tagged source.
if (-not $DevBuild) { & (Join-Path $PSScriptRoot "release-check.ps1") -Platform android | Out-Null }

$out = Join-Path $Repo "build\android"
New-Item -ItemType Directory -Force $out | Out-Null
$name = if ($DevBuild) { "OpenWater_TEST.aab" } else { "OpenWater_$version.aab" }
$to = Join-Path $out $name
# A version is uploaded once: a file that's there already may be the one that was.
if (-not $DevBuild -and (Test-Path $to)) { throw "$to is there already. Never upload a different file under a version already used." }
Copy-Item $aab $to -Force
Write-Host ("Wrote {0} ({1:N1} MB)" -f $to, ((Get-Item $to).Length / 1MB))
