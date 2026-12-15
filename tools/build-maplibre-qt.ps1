# Build MapLibre Native Qt for Windows (MSVC, Qt 6.8, OpenGL) into C:\dev\deps\install.
# Used by app-desktop (ADR-0002, spike S1). Safe to re-run; the first build is long.
#
#   powershell -ExecutionPolicy Bypass -File tools\build-maplibre-qt.ps1
#
# Only the Core and Quick parts are built: both BSD-2-Clause (NFR-MNT-006). The Qt
# Location plugin (LGPL-3.0/GPL) and the Widgets part are switched off; we don't use them.
param(
    # Where Qt and MapLibre are (docs/setup/windows-dev-setup.md): the setup's folders, or
    # OPENWATER_QT and OPENWATER_DEPS.
    [string]$QtDir = $(if ($env:OPENWATER_QT) { $env:OPENWATER_QT } else { "C:\Qt\6.8.3\msvc2022_64" }),
    [string]$DepsDir = $(if ($env:OPENWATER_DEPS) { $env:OPENWATER_DEPS } else { "C:\dev\deps" })
)
$ErrorActionPreference = "Stop"

# Pinned and patched as tools/patches/series says, so every build (Windows, Linux, the Pi) uses
# the same MapLibre.
$Src = Join-Path $DepsDir "maplibre-native-qt"
$series = Get-Content (Join-Path $PSScriptRoot "patches\series") | Where-Object { $_ -notmatch '^\s*(#|$)' }
$Commit = ($series | Where-Object { $_ -match '^commit\s' }) -replace '^commit\s+', ''
$Patches = @($series | Where-Object { $_ -notmatch '^commit\s' } | ForEach-Object {
    $dir, $file = -split $_
    @{ Dir = (Join-Path $Src $dir); File = $file }
})
$Build = Join-Path $DepsDir "build\maplibre-qt-win"
$Install = Join-Path $DepsDir "install\maplibre-qt-win"

if (-not (Test-Path $Src)) {
    git -c core.longpaths=true clone https://github.com/maplibre/maplibre-native-qt.git $Src
    git -C $Src config core.longpaths true
}
git -C $Src -c advice.detachedHead=false checkout $Commit
git -C $Src -c core.longpaths=true submodule update --init --recursive
# Our changes to MapLibre, each applied once (tools/patches/series: also why each is there).
foreach ($p in $Patches) {
    $Patch = Join-Path $PSScriptRoot ("patches\" + $p.File)
    cmd /c "git -C `"$($p.Dir)`" apply --ignore-whitespace --reverse --check `"$Patch`" 2>nul"
    if ($LASTEXITCODE -ne 0) {
        git -C $p.Dir apply --ignore-whitespace $Patch
        if ($LASTEXITCODE -ne 0) { throw "Couldn't apply $Patch" }
    }
}

# MSVC's compiler only works inside the environment vcvars64.bat sets up.
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
$vcvars = Join-Path $vs "VC\Auxiliary\Build\vcvars64.bat"

$configure = @(
    "cmake -S `"$Src`" -B `"$Build`" -G Ninja",
    "-DCMAKE_BUILD_TYPE=Release",
    "-DCMAKE_PREFIX_PATH=`"$QtDir`"",
    "-DCMAKE_INSTALL_PREFIX=`"$Install`"",
    "-DMLN_WITH_OPENGL=ON",
    "-DMLN_QT_WITH_LOCATION=OFF",
    "-DMLN_QT_WITH_WIDGETS=OFF"
) -join " "
cmd /c "call `"$vcvars`" >nul && $configure && cmake --build `"$Build`" && cmake --install `"$Build`""
if ($LASTEXITCODE -ne 0) { throw "MapLibre Native Qt build failed ($LASTEXITCODE)" }
"Installed to $Install"
