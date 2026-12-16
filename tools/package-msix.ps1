# Build the Windows app and package it as an MSIX for the Microsoft Store (or for a sideload test).
#
#   # a test package, signed with a throwaway certificate (see -Install below):
#   powershell -ExecutionPolicy Bypass -File tools\package-msix.ps1 -Sign
#   # the Store package, with OpenWater's identity in Partner Center (Product identity).
#   # Unsigned: the Store signs it. Built only from the head of main, which you have tagged first
#   # (tools\tag-release.ps1); the version is the tag's (tools\release-check.ps1), plus .0.
#   powershell -ExecutionPolicy Bypass -File tools\package-msix.ps1 -Store
#   # another Store listing: -IdentityName, -Publisher and -PublisherDisplayName as it shows them.
#
# The package holds the app, Qt's and MapLibre's DLLs (separate files, so users can replace Qt:
# LGPLv3), the Visual C++ runtime, the map fonts and the licence notices. Charts and settings
# are not in it: the app downloads charts and keeps them in its data folder.
param(
    [string]$Version = "",
    [string]$IdentityName = "OpenWaterDev.Chartplotter",
    [string]$Publisher = "CN=OpenWaterDev",
    [string]$PublisherDisplayName = "OpenWater",
    # The product name reserved in Partner Center (Product identity): the Store rejects a
    # package whose Properties/DisplayName is another name. The Start menu keeps the full name.
    [string]$StoreName = "OpenWater",
    # Qt's folder (docs/setup/windows-dev-setup.md), or OPENWATER_QT.
    [string]$QtDir = $(if ($env:OPENWATER_QT) { $env:OPENWATER_QT } else { "C:\Qt\6.8.3\msvc2022_64" }),
    [string]$FontsDir = "",
    [string]$OutDir = "",
    # Sign with a self-signed certificate named like -Publisher (for testing only).
    [switch]$Sign,
    # With -Sign: also trust that certificate on this PC and install the package (needs admin once).
    [switch]$Install,
    # Package what is already in build\desktop-msix instead of building first.
    [switch]$SkipBuild,
    # A Store package is built only from the head of main (release-check.ps1); this skips that
    # check for a test build. -Sign (a sideload test package) skips it too.
    [switch]$DevBuild,
    # OpenWater's identity in the Store (Partner Center, Product identity; ADR-0007), in place of
    # -IdentityName, -Publisher and -PublisherDisplayName. Not secret: every package carries it.
    [switch]$Store
)
$ErrorActionPreference = "Stop"
if ($Store) {
    $IdentityName = "46311Softwell.OpenWater"
    $Publisher = "CN=D6084EBC-B45B-4CC4-8EC6-A3B7C8C9E17F"
    $PublisherDisplayName = "Softwell"
}
$Repo = Split-Path -Parent $PSScriptRoot
$Release = ""
if (-not $Sign -and -not $DevBuild) {
    $Release = & (Join-Path $PSScriptRoot "release-check.ps1") -Platform windows | Select-Object -Last 1
}
if (-not $OutDir) { $OutDir = Join-Path $Repo "build\msix" }
if (-not $FontsDir) { $FontsDir = Join-Path $Repo "testdata\downloads\fonts" }
$Build = Join-Path $Repo "build\desktop-msix"
$Stage = Join-Path $OutDir "stage"

# --- version: a release's is its tag's (x.y.z.0: the Store reserves the last part); a test
# package's is the latest tag's x.y.z plus 0 (with no tags, CMake's), unless -Version says. ---
if ($Release) {
    if ($Version -and $Version -ne $Release) { throw "-Version $Version isn't the tag's ($Release); a release takes its version from the tag." }
    $Version = $Release
}
if (-not $Version) {
    # With no tags git writes "No names found" to stderr, which "Stop" would turn into a
    # terminating error (Windows PowerShell 5.1) before the fallback below is reached.
    $last = & { $ErrorActionPreference = "Continue"; git -C $Repo describe --tags --abbrev=0 --match "*v[0-9]*" 2>$null }
    if ($LASTEXITCODE -eq 0 -and $last -match 'v(\d+\.\d+\.\d+)') {
        $Version = "$($Matches[1]).0"
    } else {
        $cm = Get-Content (Join-Path $Repo "app-desktop\CMakeLists.txt") -Raw
        if ($cm -notmatch 'project\(ChartPlotter VERSION (\d+\.\d+\.\d+)') { throw "no version in CMakeLists.txt" }
        $Version = "$($Matches[1]).0"
    }
}
if ($Version -notmatch '^\d+\.\d+\.\d+\.0$') { throw "Version must look like 0.1.0.0 (the Store needs the last part 0)" }

# --- tools from the Windows SDK -------------------------------------------------------------
$sdk = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" |
    Sort-Object { [version](Split-Path (Split-Path (Split-Path $_.FullName)) -Leaf) } | Select-Object -Last 1
if (-not $sdk) { throw "Windows SDK (makeappx) not found" }
$makeappx = $sdk.FullName
$signtool = Join-Path $sdk.DirectoryName "signtool.exe"
$makepri = Join-Path $sdk.DirectoryName "makepri.exe"

# --- licence notices (built into the app: Settings -> About -> Licences) ---------------------
# They have to be of what's in it, as committed: this only compares (tools/make-notices.py).
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
& python (Join-Path $PSScriptRoot "make-notices.py") desktop --check
if ($LASTEXITCODE -ne 0) { throw "The licence notices aren't right." }

# --- build ----------------------------------------------------------------------------------
if (-not $SkipBuild) {
    # The app's own version (About page): the release's, else a development build's.
    $appVersion = if ($Release) { $Version -replace '\.0$', '' } else { "" }
    & (Join-Path $PSScriptRoot "build-desktop.ps1") -QtDir $QtDir -BuildDir $Build -AppVersion $appVersion
    if ($LASTEXITCODE -ne 0) { throw "build failed" }
}
if (-not (Test-Path "$Build\chartplotter.exe")) { throw "no $Build\chartplotter.exe (run without -SkipBuild)" }
if ($Release -and $SkipBuild) {
    # A release must hold what its tag says, not whatever was built here last (as package-deb.sh checks).
    $want = $Version -replace '\.0$', ''
    $built = if (Test-Path "$Build\built-version") { (Get-Content "$Build\built-version" -TotalCount 1).Trim() } else { "unknown" }
    if ($built -ne $want) { throw "The app in $Build is '$built', not ${want}: run without -SkipBuild." }
}

# --- stage the files ------------------------------------------------------------------------
if (Test-Path $Stage) { Remove-Item $Stage -Recurse -Force }
New-Item -ItemType Directory -Force "$Stage\Assets", "$Stage\Licenses", "$Stage\data" | Out-Null
Copy-Item "$Build\chartplotter.exe", "$Build\*.dll" $Stage
foreach ($d in "platforms", "imageformats", "iconengines", "networkinformation", "tls", "generic", "qml") {
    if (Test-Path "$Build\$d") { Copy-Item "$Build\$d" $Stage -Recurse }
}
# Not needed at run time: debug info and QML type descriptions.
Get-ChildItem $Stage -Recurse -Include *.pdb, *.qmltypes, *.lib, *.exp | Remove-Item -Force
# Qt Quick Controls styles the app never uses (~7 MB, FluentWinUI3 most of it). Controls
# come in only through QtQuick.Dialogs, whose file dialogs are Windows' own; main.cpp pins Basic.
foreach ($s in "FluentWinUI3", "Imagine", "Material", "Universal", "Fusion") {
    $p = "$Stage\qml\QtQuick\Controls\$s"
    if (Test-Path $p) { Remove-Item $p -Recurse -Force }
    Get-ChildItem $Stage -Filter "Qt6QuickControls2$s*.dll" | Remove-Item -Force   # and their DLLs
}

# The Visual C++ runtime next to the exe, so the package needs nothing installed.
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products * -property installationPath
$crt = Get-ChildItem "$vs\VC\Redist\MSVC\*\x64\Microsoft.VC143.CRT" -Directory | Sort-Object FullName | Select-Object -Last 1
if (-not $crt) { throw "Visual C++ redistributable DLLs not found" }
Copy-Item "$($crt.FullName)\*.dll" $Stage

# Map fonts (glyphs for labels) where the app looks: <exe folder>\data\fonts.
if (-not (Test-Path $FontsDir)) { throw "no map fonts in ${FontsDir}: python tools\fetch-fonts.py fetches them" }
# Only glyph ranges below U+3000 (Latin, Greek, Cyrillic, Arabic, Hebrew, symbols): NOAA's charts
# are all Latin script, and the ranges above (CJK and the rest) were 90 of the 100 MB.
foreach ($font in Get-ChildItem $FontsDir -Directory) {
    $to = New-Item -ItemType Directory -Force "$Stage\data\fonts\$($font.Name)"
    Get-ChildItem $font.FullName -Filter *.pbf |
        Where-Object { $_.BaseName -match '^(\d+)-\d+$' -and [int]$Matches[1] -lt 0x3000 } |
        Copy-Item -Destination $to
}

# --- logos: brand\msix\Assets, made by tools\brand\make-app-icons.py ----------------------
Copy-Item "$Repo\brand\msix\Assets\*.png" "$Stage\Assets"

# --- licence notices: made before the build (built into the app) and put in the package -----
Copy-Item "$Repo\app-desktop\licences\THIRD-PARTY-NOTICES.txt" $Stage
Copy-Item "$Repo\app-desktop\licences\*.txt" "$Stage\Licenses" -Exclude THIRD-PARTY-NOTICES.txt

# --- manifest -------------------------------------------------------------------------------
@"
<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
         xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
         xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
         xmlns:desktop2="http://schemas.microsoft.com/appx/manifest/desktop/windows10/2"
         IgnorableNamespaces="uap rescap desktop2">
  <Identity Name="$IdentityName" Publisher="$Publisher" Version="$Version" ProcessorArchitecture="x64" />
  <Properties>
    <DisplayName>$StoreName</DisplayName>
    <PublisherDisplayName>$PublisherDisplayName</PublisherDisplayName>
    <Logo>Assets\StoreLogo.png</Logo>
  </Properties>
  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.17763.0" MaxVersionTested="10.0.26100.0" />
  </Dependencies>
  <Resources>
    <Resource Language="en-us" />
  </Resources>
  <Applications>
    <Application Id="OpenWater" Executable="chartplotter.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements DisplayName="OpenWater Chartplotter"
          Description="Marine chart plotter for recreational sailors"
          BackgroundColor="transparent"
          Square150x150Logo="Assets\Square150x150Logo.png"
          Square44x44Logo="Assets\Square44x44Logo.png">
        <uap:DefaultTile Wide310x150Logo="Assets\Wide310x150Logo.png"
            Square71x71Logo="Assets\Square71x71Logo.png"
            Square310x310Logo="Assets\Square310x310Logo.png" />
      </uap:VisualElements>
    </Application>
  </Applications>
  <!-- Gateways' broadcasts come in on UDP 10110, 1456-1457 and 2000 (ADR-0008 §3; NMEA 0183 and
       NMEA 2000, FR-DAT-002), and Signal K servers' mDNS
       answers on UDP 5353 (FR-DAT-003). Declared here, Windows allows them at install instead of
       asking "allow this app?" the first time. All profiles: a boat's Wi-Fi is often a "public"
       network to Windows; the app only listens on the boat network. -->
  <Extensions>
    <desktop2:Extension Category="windows.firewallRules">
      <desktop2:FirewallRules Executable="chartplotter.exe">
        <desktop2:Rule Direction="in" IPProtocol="UDP" Profile="all" LocalPortMin="10110" LocalPortMax="10110" />
        <desktop2:Rule Direction="in" IPProtocol="UDP" Profile="all" LocalPortMin="1456" LocalPortMax="1457" />
        <desktop2:Rule Direction="in" IPProtocol="UDP" Profile="all" LocalPortMin="2000" LocalPortMax="2000" />
        <desktop2:Rule Direction="in" IPProtocol="UDP" Profile="all" LocalPortMin="5353" LocalPortMax="5353" />
      </desktop2:FirewallRules>
    </desktop2:Extension>
  </Extensions>
  <Capabilities>
    <rescap:Capability Name="runFullTrust" />
  </Capabilities>
</Package>
"@ | Set-Content "$Stage\AppxManifest.xml" -Encoding utf8

# --- resource index: without resources.pri Windows does not find the logos named for a size
# (targetsize-N, _altform-unplated), so the taskbar draws a coloured plate behind the icon.
$priConfig = Join-Path $OutDir "priconfig.xml"
& $makepri createconfig /cf $priConfig /dq en-US /pv 10.0.0 /o | Out-Null
if ($LASTEXITCODE -ne 0) { throw "makepri createconfig failed" }
& $makepri new /pr $Stage /cf $priConfig /mn "$Stage\AppxManifest.xml" /of "$Stage\resources.pri" /o | Out-Null
if ($LASTEXITCODE -ne 0) { throw "makepri new failed" }

# --- pack (and sign) ------------------------------------------------------------------------
$msix = Join-Path $OutDir "OpenWaterChartplotter_$Version.msix"
if (Test-Path $msix) { Remove-Item $msix -Force }
& $makeappx pack /d $Stage /p $msix /o | Out-Null
if ($LASTEXITCODE -ne 0) { throw "makeappx failed" }

if ($Sign) {
    $cert = Get-ChildItem Cert:\CurrentUser\My | Where-Object Subject -eq $Publisher | Select-Object -First 1
    if (-not $cert) {
        $cert = New-SelfSignedCertificate -Type Custom -Subject $Publisher -KeyUsage DigitalSignature `
            -FriendlyName "OpenWater test signing" -CertStoreLocation Cert:\CurrentUser\My `
            -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}")
    }
    & $signtool sign /fd SHA256 /sha1 $cert.Thumbprint $msix | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "signtool failed" }
    $cer = Join-Path $OutDir "OpenWaterTest.cer"
    Export-Certificate -Cert $cert -FilePath $cer | Out-Null
    if ($Install) {
        # Trusting the certificate and installing both need admin rights.
        $cmd = "Import-Certificate -FilePath '$cer' -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null"
        Start-Process powershell -Verb RunAs -Wait -ArgumentList "-NoProfile", "-Command", $cmd
        Add-AppxPackage -Path $msix
        "Installed. Start 'OpenWater Chartplotter' from the Start menu."
    }
}
$mb = [Math]::Round((Get-Item $msix).Length / 1MB)
"Built $msix ($mb MB)" + $(if ($Sign) { ", signed for testing" } else { ", unsigned (for the Store)" })
