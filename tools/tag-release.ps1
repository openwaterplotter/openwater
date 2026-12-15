# Tag the head of main with the release's version and push the tag. This comes FIRST: the packaging scripts read the version from the tag and refuse
# a commit that hasn't one (tools\release-check.ps1).
#
#   powershell -ExecutionPolicy Bypass -File tools\tag-release.ps1 -Version 0.1.6        # every platform: v0.1.6
#   powershell -ExecutionPolicy Bypass -File tools\tag-release.ps1 -Platform pi -Version 0.1.7
#   powershell -ExecutionPolicy Bypass -File tools\tag-release.ps1 -Platform windows -Version 0.1.7.0
#   powershell -ExecutionPolicy Bypass -File tools\tag-release.ps1 -Platform android -Version 0.1.7
#
# A release of every platform from the same commit is tagged v<x.y.z>; one for a single platform
# is tagged pi-v<x.y.z>, windows-v<x.y.z.0> or android-v<x.y.z> (its number goes ahead of the others' until
# the next release). Run it from the head of main with nothing uncommitted. An existing tag is
# never moved, and a version is never reused, on any platform (after pi-v0.1.7 there is no v0.1.7): raise it.
param(
    [ValidateSet("both", "pi", "windows", "android")][string]$Platform = "both",
    [Parameter(Mandatory = $true)][string]$Version
)
$ErrorActionPreference = "Stop"
$Repo = Split-Path -Parent $PSScriptRoot

& (Join-Path $PSScriptRoot "release-check.ps1") -NoTag | Out-Null

$pattern = if ($Platform -eq "windows") { '^\d+\.\d+\.\d+\.0$' } else { '^\d+\.\d+\.\d+$' }
if ($Version -notmatch $pattern) {
    throw "Version must look like $(if ($Platform -eq 'windows') { '0.1.7.0 (the Store needs the last part 0)' } else { '0.1.6' })."
}
$tag = switch ($Platform) { "both" { "v$Version" } "pi" { "pi-v$Version" } "windows" { "windows-v$Version" } "android" { "android-v$Version" } }

git -C $Repo rev-parse -q --verify "refs/tags/$tag" 2>$null | Out-Null
if ($LASTEXITCODE -eq 0) { throw "Tag $tag exists already; a version is never reused. Raise the version." }
git -C $Repo ls-remote --exit-code --tags origin "refs/tags/$tag" 2>$null | Out-Null
if ($LASTEXITCODE -eq 0) { throw "Tag $tag is on origin already; a version is never reused. Raise the version." }
# A version is used once, whichever platform it was for: after pi-v0.1.7, a v0.1.7 would be a
# different 0.1.7 package (apt would see a hash mismatch). And it must be higher than every one
# before: apt never goes back by itself and the Store rejects a lower one, so a slip here would
# only show after the build. Local and origin tags are both looked at.
$number = if ($Platform -eq "windows") { $Version -replace '\.0$', '' } else { $Version }
$all = @(git -C $Repo tag) + @(git -C $Repo ls-remote --tags origin | ForEach-Object { ($_ -split "`t")[1] -replace '^refs/tags/', '' -replace '\^\{\}$', '' })
foreach ($t in ($all | Sort-Object -Unique)) {
    if ($t -match '^(?:pi-|windows-|android-)?v(\d+\.\d+\.\d+)(?:\.0)?$') {
        if ($Matches[1] -eq $number) {
            throw "Version $number was used already, by the tag $t. A version is never reused, on any platform: raise it."
        }
        if ([version]$Matches[1] -gt [version]$number) {
            throw "Version $number is lower than the tag $t. Each release must be higher than the last: raise it."
        }
    }
}
# Releases were published before this repository's history begins, so its tags alone don't
# know the last one: CMakeLists.txt's number does.
$cm = Get-Content (Join-Path $Repo "app-desktop\CMakeLists.txt") -Raw
if ($cm -notmatch 'project\(ChartPlotter VERSION (\d+\.\d+\.\d+)') { throw "no version in app-desktop\CMakeLists.txt" }
if ([version]$number -le [version]$Matches[1]) {
    throw "Version $number isn't above $($Matches[1]), released before this repository began: raise it."
}
$existing = @(git -C $Repo tag --points-at HEAD)
if ($existing.Count -gt 0) { Write-Warning "This commit already has: $($existing -join ', ')." }
git -C $Repo tag -a $tag -m "OpenWater Chartplotter $Version ($Platform)"
if ($LASTEXITCODE -ne 0) { throw "git tag failed" }
git -C $Repo push origin $tag
if ($LASTEXITCODE -ne 0) { throw "git push of the tag failed" }
"Tagged $tag at $((git -C $Repo rev-parse --short HEAD).Trim()) and pushed it. Now build and package."
