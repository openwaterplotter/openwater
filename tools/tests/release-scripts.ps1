# Tests for the release guards, tools/release-check.ps1 and tools/tag-release.ps1
# (docs/dev/releases.md): a release only from the pushed head of main, with nothing uncommitted,
# tagged with a version that is new and higher than every one before. Each case runs in a
# throwaway repository with a throwaway origin in the temp folder, never this one. Runs under
# Windows PowerShell and pwsh (CI), with no test framework:
#
#   powershell -ExecutionPolicy Bypass -File tools\tests\release-scripts.ps1
$ErrorActionPreference = "Stop"
$tools = Split-Path -Parent $PSScriptRoot
$root = Join-Path ([IO.Path]::GetTempPath()) ("openwater-release-test-" + [guid]::NewGuid().ToString("N"))
$origin = Join-Path $root "origin.git"
$work = Join-Path $root "work"
$script:failures = 0

# Git with its messages dropped: Windows PowerShell turns a native program's redirected stderr
# into errors, which stop the script. (Not named Git: PowerShell names ignore case, so it would
# stand in for git itself.)
function Invoke-Native {
    $ErrorActionPreference = "Continue"
    $out = & git @args 2> $null
    if ($LASTEXITCODE -ne 0) { throw "git $args failed" }
    $out
}
function Invoke-Work { Invoke-Native -C $work @args }
function Commit([string]$file, [string]$text) {
    Set-Content -Path (Join-Path $work $file) -Value $text
    Invoke-Work add $file
    Invoke-Work commit -q -m "change $file"
}
function Check([string]$name, [scriptblock]$test) {
    try { & $test; Write-Host "ok    $name" }
    catch { $script:failures++; Write-Host "FAIL  $name`n      $($_.Exception.Message)" }
}
# Runs a script expecting it to refuse with a message matching `$reason`.
function Refuses([scriptblock]$run, [string]$reason) {
    $refused = $null
    try { & $run *> $null } catch { $refused = $_.Exception.Message }
    if ($null -eq $refused) { throw "went ahead; expected a refusal matching '$reason'" }
    if ($refused -notmatch $reason) { throw "refused with '$refused'; expected '$reason'" }
}
function Equal($actual, $expected) {
    if ("$actual" -ne "$expected") { throw "got '$actual', expected '$expected'" }
}
function ReleaseCheck { & (Join-Path $work "tools/release-check.ps1") @args 6> $null }
function TagRelease { & (Join-Path $work "tools/tag-release.ps1") @args 6> $null }

try {
    New-Item -ItemType Directory -Path $root | Out-Null
    Invoke-Native init -q --bare --initial-branch=main $origin
    Invoke-Native clone -q $origin $work
    Invoke-Work config user.name "Release test"
    Invoke-Work config user.email "release-test@example.invalid"
    Invoke-Work config commit.gpgsign false
    Invoke-Work config tag.gpgSign false
    New-Item -ItemType Directory -Path (Join-Path $work "tools"), (Join-Path $work ".vscode") | Out-Null
    Copy-Item (Join-Path $tools "release-check.ps1"), (Join-Path $tools "tag-release.ps1") (Join-Path $work "tools")
    Set-Content -Path (Join-Path $work ".vscode/settings.json") -Value "{}"
    # The last version released before the repository's history: the floor tag-release.ps1 keeps.
    New-Item -ItemType Directory -Path (Join-Path $work "app-desktop") | Out-Null
    Set-Content -Path (Join-Path $work "app-desktop/CMakeLists.txt") -Value "project(ChartPlotter VERSION 0.0.5 LANGUAGES CXX)"
    Invoke-Work add tools .vscode app-desktop
    Commit "README" "first"
    Invoke-Work push -q origin main

    Check "the pushed head of main passes, but has no version yet" {
        ReleaseCheck -NoTag
        Refuses { ReleaseCheck -Platform pi } "no version tag for pi"
    }
    Check "an uncommitted change is refused; the editor's settings aren't counted" {
        Set-Content -Path (Join-Path $work "README") -Value "changed"
        Refuses { ReleaseCheck -NoTag } "Uncommitted changes"
        Invoke-Work checkout -q -- README
        Set-Content -Path (Join-Path $work ".vscode/settings.json") -Value "{ }"
        ReleaseCheck -NoTag
        Invoke-Work checkout -q -- .vscode/settings.json
    }
    Check "a commit not on origin's main is refused" {
        Commit "README" "second"
        Refuses { ReleaseCheck -NoTag } "head of main"
        Refuses { TagRelease -Version 0.1.0 } "head of main"
        Invoke-Work push -q origin main
    }
    Check "a version released before the repository's history is never tagged again" {
        Refuses { TagRelease -Version 0.0.5 } "isn't above 0.0.5"
        Refuses { TagRelease -Platform pi -Version 0.0.4 } "isn't above 0.0.5"
    }
    Check "a version for every platform: tagged, pushed, and read back" {
        TagRelease -Version 0.1.0 | Out-Null
        if (-not (Invoke-Work ls-remote --tags origin refs/tags/v0.1.0)) { throw "v0.1.0 not on origin" }
        Equal (ReleaseCheck -Platform windows) "0.1.0.0"
        Equal (ReleaseCheck -Platform pi) "0.1.0"
        Equal (ReleaseCheck -Platform android) "0.1.0"
        Equal (ReleaseCheck) "0.1.0"
    }
    Check "a version is never reused or lowered, on any platform" {
        Refuses { TagRelease -Version 0.1.0 } "exists already"
        Commit "README" "third"
        Invoke-Work push -q origin main
        Refuses { TagRelease -Platform pi -Version 0.1.0 } "used already"
        Refuses { TagRelease -Platform windows -Version 0.1.0.0 } "used already"
        Refuses { TagRelease -Version 0.0.9 } "lower than"
    }
    Check "Windows' version ends in .0 and the others' don't" {
        Refuses { TagRelease -Platform windows -Version 0.2.0 } "must look like 0.1.7.0"
        Refuses { TagRelease -Platform pi -Version 0.2.0.0 } "must look like 0.1.6"
    }
    Check "one platform's tag is that platform's only" {
        TagRelease -Platform pi -Version 0.2.0 | Out-Null
        Equal (ReleaseCheck -Platform pi) "0.2.0"
        Refuses { ReleaseCheck -Platform android } "no version tag for android"
        Refuses { ReleaseCheck } "no version tag for both"
    }
    Check "a tag that isn't pushed is refused" {
        Commit "README" "fourth"
        Invoke-Work push -q origin main
        Invoke-Work tag -a android-v0.3.0 -m "not pushed"
        Refuses { ReleaseCheck -Platform android } "isn't on origin"
    }
}
finally {
    Set-Location $PSScriptRoot
    Remove-Item -Recurse -Force $root -ErrorAction SilentlyContinue
}
if ($script:failures -gt 0) { Write-Host "$script:failures failed"; exit 1 }
Write-Host "All passed"
