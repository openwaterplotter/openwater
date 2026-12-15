# Reset the app on Windows to first use: no settings (so the first-use notice shows again), no
# charts, no cache, and no saved window position. Saved routes, markers and tracks (saved\) and
# pictures added to dashboards (pictures\) are kept unless -All is given. Stops the app if it's
# running. The Pi and F10R: tools/clean.sh.
#
#   powershell -ExecutionPolicy Bypass -File tools\clean.ps1                reset
#   powershell -ExecutionPolicy Bypass -File tools\clean.ps1 -KeepCharts    keep the installed charts
#   powershell -ExecutionPolicy Bypass -File tools\clean.ps1 -All           also delete saved routes,
#                                                                           markers, tracks, pictures
#
# Runs with --settings/--charts pointing elsewhere (tests) aren't touched: only the app's own
# folders, where it keeps everything by default.
param([switch]$KeepCharts, [switch]$All)
$ErrorActionPreference = 'Stop'

# Stopped first, so it can't write its settings back as it closes.
Get-Process chartplotter -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 500

$data = Join-Path $env:LOCALAPPDATA 'ChartPlotter'
if (Test-Path $data) {
    if ($KeepCharts) {
        Get-ChildItem $data -Filter 'settings.db*' | Remove-Item -Force
        foreach ($sub in 'reports', 'cache') {
            $p = Join-Path $data $sub
            if (Test-Path $p) { Remove-Item $p -Recurse -Force }
        }
    } elseif ($All) {
        Remove-Item $data -Recurse -Force
    } else {
        Get-ChildItem $data -Force | Where-Object { $_.Name -notin 'saved', 'pictures' } |
            Remove-Item -Recurse -Force
    }
}
# The window's size and place (QSettings, in the registry).
$key = 'HKCU:\Software\ChartPlotter'
if (Test-Path $key) { Remove-Item $key -Recurse -Force }
Get-ChildItem $env:TEMP -Filter 'chartplotter-*' -ErrorAction SilentlyContinue | Remove-Item -Force -Recurse

$kept = @()
if ($KeepCharts) { $kept += 'charts' }
if (-not $All) { $kept += 'saved routes, markers, tracks and pictures' }
if ($kept) { Write-Output "Reset to first use ($($kept -join ' and ') kept)." } else { Write-Output 'Reset to first use.' }
