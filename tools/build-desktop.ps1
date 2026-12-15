# Build the desktop app (app-desktop) for Windows, and copy in what it needs to run.
# Needs MapLibre Native Qt first: tools\build-maplibre-qt.ps1.
#
#   powershell -ExecutionPolicy Bypass -File tools\build-desktop.ps1
#   build\desktop-win\chartplotter.exe --data testdata\downloads [--bench]
param(
    # Where Qt and MapLibre are (docs/setup/windows-dev-setup.md): the setup's folders, or
    # OPENWATER_QT and OPENWATER_DEPS.
    [string]$QtDir = $(if ($env:OPENWATER_QT) { $env:OPENWATER_QT } else { "C:\Qt\6.8.3\msvc2022_64" }),
    [string]$MapLibreDir = $(if ($env:OPENWATER_DEPS) { Join-Path $env:OPENWATER_DEPS "install\maplibre-qt-win" } else { "C:\dev\deps\install\maplibre-qt-win" }),
    # Another folder, e.g. to build while the app is running from the default one.
    [string]$BuildDir = "",
    # The release's version (x.y.z), from its tag; empty: a development build ("-dev").
    [string]$AppVersion = ""
)
$ErrorActionPreference = "Stop"
$Repo = Split-Path -Parent $PSScriptRoot
$Build = if ($BuildDir) { $BuildDir } else { Join-Path $Repo "build\desktop-win" }

$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
$vcvars = Join-Path $vs "VC\Auxiliary\Build\vcvars64.bat"

$configure = "cmake -S `"$Repo\app-desktop`" -B `"$Build`" -G Ninja -DCMAKE_BUILD_TYPE=Release " +
             "-DOPENWATER_VERSION=`"$AppVersion`" " +
             "-DCMAKE_PREFIX_PATH=`"$QtDir;$MapLibreDir`""
cmd /c "call `"$vcvars`" >nul && $configure && cmake --build `"$Build`""
if ($LASTEXITCODE -ne 0) { throw "build failed ($LASTEXITCODE)" }
# What this build says it is, for package-msix.ps1 -SkipBuild to check against the tag.
Set-Content (Join-Path $Build "built-version") $(if ($AppVersion) { $AppVersion } else { "dev" }) -Encoding ascii

# Windows finds DLLs next to the .exe: copy in Qt (windeployqt) and MapLibre's DLLs.
& "$QtDir\bin\windeployqt.exe" --release --qmldir "$Repo\app-desktop\qml" --no-translations `
    "$Build\chartplotter.exe" | Out-Null
Copy-Item "$MapLibreDir\bin\*.dll" $Build -Force
if (Test-Path "$MapLibreDir\qml") { Copy-Item "$MapLibreDir\qml\*" "$Build\qml" -Recurse -Force }
"Built $Build\chartplotter.exe"
