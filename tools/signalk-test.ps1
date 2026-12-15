# Runs a real Signal K server (the Signal K project's Node server, Apache-2.0; a test tool,
# never shipped) fed by chartsim, to test OpenWater's Signal K client against what boats run
# (FR-DAT-003). Its settings live in build\signalk-test; -Reset starts them again.
#
#   chartsim (Signal K on 3001) --> Signal K server (3000, security on) --> OpenWater
#
# Start chartsim first: cd sim; cargo run -- --local --signalk-port 3001
# Needs Node.js LTS and `npm install -g signalk-server` (docs/setup/windows-dev-setup.md).
#
#   powershell -ExecutionPolicy Bypass -File tools\signalk-test.ps1 [-Reset] [-ReadOnly] [-Nmea] [-Ssl]
#
# -ReadOnly  lets anyone read without a token (the server's "Allow Readonly Access"), so no
#            access request is needed.
# -Nmea      takes chartsim's NMEA 0183 (TCP 10110) instead of its Signal K, as most boats do;
#            fewer values come through.
# -Ssl       encrypted, as the server's "SSL" setting: HTTPS and WSS on 3443, and 3000 only
#            sends there. It makes its own certificate (self-signed, for "localhost") the first
#            time, as ssl-cert.pem and ssl-key.pem next to its settings; delete those to get a
#            new one (to see the app notice a changed certificate).
# The admin user is "admin"; its password is in build\signalk-test\admin-password.txt.
param(
    [switch]$Reset,
    [switch]$ReadOnly,
    [switch]$Nmea,
    [switch]$Ssl
)
$ErrorActionPreference = 'Stop'

# The server's JSON reader refuses a byte order mark, which PowerShell 5.1's UTF-8 adds.
function Write-Json($value, $path) {
    $json = $value | ConvertTo-Json -Depth 10
    [IO.File]::WriteAllText($path, $json, (New-Object Text.UTF8Encoding $false))
}

$root = Split-Path -Parent $PSScriptRoot
$dir = Join-Path $root 'build\signalk-test'
$server = Join-Path $env:APPDATA 'npm\node_modules\signalk-server'
if (-not (Test-Path (Join-Path $server 'bin\signalk-server'))) {
    throw "The Signal K server isn't installed: npm install -g signalk-server"
}
if ($Reset -and (Test-Path $dir)) { Remove-Item -Recurse -Force $dir }
New-Item -ItemType Directory -Force $dir | Out-Null

# chartsim's own boat, so the server takes it as its own (else it's just another vessel).
$chartsimSelf = 'vessels.urn:mrn:signalk:uuid:5c7b2e1a-8f3d-4c69-9a4e-0d6b1f2e7a90'

$fromSignalK = @{
    id = 'chartsim'; enabled = (-not $Nmea)
    pipeElements = @(@{
        type = 'providers/simple'
        options = @{
            logging = $false; type = 'SignalK'
            subOptions = @{
                type = 'ws'; host = '127.0.0.1'; port = 3001
                selfHandling = 'manualSelf'; remoteSelf = $chartsimSelf
            }
        }
    })
}
$fromNmea = @{
    id = 'chartsim-nmea0183'; enabled = [bool]$Nmea
    pipeElements = @(@{
        type = 'providers/simple'
        options = @{
            logging = $false; type = 'NMEA0183'
            subOptions = @{ type = 'tcp'; host = '127.0.0.1'; port = 10110; suppress0183event = $true }
        }
    })
}
$settings = @{
    vessel = @{ name = 'Test boat'; uuid = 'urn:mrn:signalk:uuid:0b9f1d2c-3a4e-4f5a-8b6c-7d8e9f0a1b2c' }
    mdns = $true
    ssl = [bool]$Ssl
    pipedProviders = @($fromSignalK, $fromNmea)
    security = @{ strategy = './tokensecurity' }
    # The server sends NMEA 0183 out on TCP 10110 itself, chartsim's port: off, or its own
    # connection to "localhost:10110" (and OpenWater's) reaches the server instead of chartsim.
    # chartsim (--local) is on 127.0.0.1, so it's named by address, not "localhost" (::1 first).
    interfaces = @{ 'nmea-tcp' = $false }
}
# Rewritten each start, so the switches above take effect.
Write-Json $settings (Join-Path $dir 'settings.json')

# Security: made once (the server keeps approved devices in it); -ReadOnly is set each start.
$securityFile = Join-Path $dir 'security.json'
$passwordFile = Join-Path $dir 'admin-password.txt'
if (-not (Test-Path $securityFile)) {
    $bytes = New-Object byte[] 12
    [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($bytes)
    $password = ([BitConverter]::ToString($bytes) -replace '-', '').ToLower()
    Set-Content -Encoding ascii $passwordFile $password
    $bcrypt = (Join-Path $server 'node_modules\bcryptjs') -replace '\\', '/'
    $hash = node -e "process.stdout.write(require('$bcrypt').hashSync(process.argv[1], 10))" $password
    $secret = New-Object byte[] 256
    [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($secret)
    $security = @{
        users = @(@{ username = 'admin'; type = 'admin'; password = $hash })
        devices = @()
        secretKey = ([BitConverter]::ToString($secret) -replace '-', '').ToLower()
        expiration = 'NEVER'
        allow_readonly = $false
        allowDeviceAccessRequests = $true
        allowNewUserRegistration = $false
        acls = @()
    }
    Write-Json $security $securityFile
}
$security = Get-Content -Raw $securityFile | ConvertFrom-Json
$security.allow_readonly = [bool]$ReadOnly
Write-Json $security $securityFile

$page = if ($Ssl) { 'https://localhost:3443 (http://localhost:3000 sends there)' } else { 'http://localhost:3000' }
Write-Host "Signal K server: $page (admin / $(Get-Content $passwordFile))"
Write-Host "Data from chartsim's $(if ($Nmea) { 'NMEA 0183 on TCP 10110' } else { 'Signal K on port 3001' })."
Write-Host 'Stop it with Ctrl+C.'
node (Join-Path $server 'bin\signalk-server') -c $dir
