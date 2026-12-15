# Checks the Windows development environment for ChartPlotter.
# Usage: powershell -ExecutionPolicy Bypass -File tools\check-env.ps1
# Compatible with Windows PowerShell 5.1.

$script:failures = 0

function Report($name, $ok, $detail, $hint) {
    if ($ok) {
        Write-Host ("  [ OK ] {0,-22} {1}" -f $name, $detail) -ForegroundColor Green
    } else {
        Write-Host ("  [MISS] {0,-22} {1}" -f $name, $hint) -ForegroundColor Yellow
        $script:failures++
    }
}

function CmdVersion($cmd, $arg) {
    $c = Get-Command $cmd -ErrorAction SilentlyContinue
    if ($null -eq $c) { return $null }
    try { return (& $cmd $arg 2>$null | Select-Object -First 1) } catch { return "found" }
}

Write-Host "ChartPlotter environment check" -ForegroundColor Cyan

Write-Host "`nGeneral"
$v = CmdVersion git --version
Report "git" ($null -ne $v) $v "install Git"
$name = git config --global user.name
$mail = git config --global user.email
Report "git identity" ($name -and $mail) "$name <$mail>" "git config --global user.name / user.email (setup step 1)"

$repo = Split-Path -Parent $PSScriptRoot
$onOneDrive = $repo -like "*OneDrive*"
Report "repo location" (-not $onOneDrive) $repo "repo is inside OneDrive - move it to a Dev Drive or C:\dev (setup step 0)"

Write-Host "`nC++ / Qt"
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$msvc = $null
if (Test-Path $vswhere) {
    $msvc = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property displayName
}
Report "MSVC Build Tools" ($null -ne $msvc -and $msvc -ne "") $msvc "setup step 2"
$v = CmdVersion cmake --version
Report "cmake" ($null -ne $v) $v "setup step 4"
$v = CmdVersion ninja --version
Report "ninja" ($null -ne $v) $v "setup step 4"
$qt = Get-ChildItem "C:\Qt" -Directory -Filter "6.*" -ErrorAction SilentlyContinue | Sort-Object Name -Descending | Select-Object -First 1
$qtMsvc = $null
if ($qt) { $qtMsvc = Get-ChildItem $qt.FullName -Directory -Filter "msvc*_64" -ErrorAction SilentlyContinue | Select-Object -First 1 }
Report "Qt 6 (MSVC 64-bit)" ($null -ne $qtMsvc) $(if ($qtMsvc) { $qtMsvc.FullName } else { "" }) "setup step 5"
if ($qtMsvc) {
    $loc = Test-Path (Join-Path $qtMsvc.FullName "lib\cmake\Qt6Location")
    Report "Qt Location" $loc "installed" "re-run the Qt Maintenance Tool and add Qt Location"
}

Write-Host "`nRust"
$v = CmdVersion rustc --version
Report "rustc" ($null -ne $v) $v "setup step 3"
$v = CmdVersion cargo --version
Report "cargo" ($null -ne $v) $v "setup step 3"
if (Get-Command rustup -ErrorAction SilentlyContinue) {
    $targets = rustup target list --installed
    Report "android targets" (($targets -contains "aarch64-linux-android") -and ($targets -contains "x86_64-linux-android")) "installed" "rustup target add aarch64-linux-android x86_64-linux-android"
}
# cargo-ndk only runs as a cargo subcommand; calling cargo-ndk.exe directly fails.
if (Get-Command cargo-ndk -ErrorAction SilentlyContinue) { $v = (& cargo ndk --version 2>$null | Select-Object -First 1) } else { $v = $null }
Report "cargo-ndk" ($null -ne $v) $v "cargo install cargo-ndk"

Write-Host "`nAndroid"
$sdk = $env:ANDROID_HOME
if (-not $sdk) { $sdk = Join-Path $env:LOCALAPPDATA "Android\Sdk" }
Report "Android SDK" (Test-Path $sdk) $sdk "install via Android Studio"
$ndk = Get-ChildItem (Join-Path $sdk "ndk") -Directory -ErrorAction SilentlyContinue | Sort-Object Name -Descending | Select-Object -First 1
Report "Android NDK" ($null -ne $ndk) $(if ($ndk) { $ndk.Name } else { "" }) "Android Studio > SDK Tools > NDK (setup step 6)"
Report "ANDROID_NDK_HOME" ([bool]$env:ANDROID_NDK_HOME) $env:ANDROID_NDK_HOME "set user env var (setup step 6)"
$v = CmdVersion adb --version
Report "adb on PATH" ($null -ne $v) $v "add platform-tools to PATH (setup step 6)"

Write-Host "`nRaspberry Pi cross-build (WSL2)"
$distros = (wsl.exe -l -q 2>$null) -replace "`0", "" | Where-Object { $_ -ne "" }
$debian = $distros | Where-Object { $_ -match "Debian" }
Report "WSL Debian" ($null -ne $debian) "$debian" "wsl --install -d Debian (setup step 7)"

Write-Host ""
if ($script:failures -eq 0) {
    Write-Host "All checks passed." -ForegroundColor Green
} else {
    Write-Host ("{0} item(s) missing - see docs\setup\windows-dev-setup.md" -f $script:failures) -ForegroundColor Yellow
}
