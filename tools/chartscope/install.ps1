# Builds chartscope and puts it in the Start menu, for this Windows user. Run again to update it.
#
#   powershell -ExecutionPolicy Bypass -File tools\chartscope\install.ps1
#   powershell -ExecutionPolicy Bypass -File tools\chartscope\install.ps1 -Remove
#
# A copy, so building doesn't trip over the one that's running (Windows locks its file).
param([switch]$Remove)
$ErrorActionPreference = 'Stop'

$folder = Join-Path $env:LOCALAPPDATA 'chartscope'   # its window's profile is in there too (src/window.rs)
$exe = Join-Path $folder 'chartscope.exe'
$link = Join-Path ([Environment]::GetFolderPath('Programs')) 'chartscope.lnk'

if (Get-Process chartscope -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }) {
    throw 'chartscope is running: close its window first.'
}
if ($Remove) {
    foreach ($p in $link, $folder) { if (Test-Path $p) { Remove-Item $p -Recurse -Force } }
    Write-Output 'chartscope removed.'
    return
}

cargo build --release --locked --manifest-path (Join-Path $PSScriptRoot 'Cargo.toml')
if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }
New-Item -ItemType Directory -Force $folder | Out-Null
Copy-Item (Join-Path $PSScriptRoot 'target\release\chartscope.exe') $exe -Force
Copy-Item (Join-Path $PSScriptRoot 'web\icon.ico') $folder -Force

$shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
$shortcut.TargetPath = $exe
$shortcut.WorkingDirectory = $folder
$shortcut.IconLocation = Join-Path $folder 'icon.ico'
$shortcut.Description = 'Look inside chart files'
$shortcut.Save()
Write-Output 'chartscope is in the Start menu.'
