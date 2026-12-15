# A release is built only from the head of main, with nothing uncommitted, and from a commit that
# carries its version as a tag you have pushed: tag the head of
# main first (tools\tag-release.ps1), then build. The scripts read the version from that tag, so
# it is set in one place and every published build can be found again by it.
#
#   powershell -ExecutionPolicy Bypass -File tools\release-check.ps1 -Platform windows
#
# The tag is v<x.y.z> for a release of every platform, or windows-v<x.y.z.0> / pi-v<x.y.z> /
# android-v<x.y.z> for one platform only. The last line printed is the version for the platform
# asked for: x.y.z.0 for windows (the Store reserves the last part), x.y.z for the others and both.
#
# Run by the packaging scripts (package-msix.ps1 without -Sign, package-deb.sh,
# package-android.ps1) before they build;
# they skip it for test builds (-DevBuild, DEV_BUILD=1). Exits with an error if this checkout
# isn't the head of origin/main, has uncommitted changes to tracked files (the editor's .vscode
# folder is ignored), or the head has no pushed version tag. -NoTag skips the tag check (used
# by tag-release.ps1, which makes the tag).
param(
    [ValidateSet("both", "pi", "windows", "android")][string]$Platform = "both",
    [switch]$NoTag
)
$ErrorActionPreference = "Stop"
$Repo = Split-Path -Parent $PSScriptRoot

git -C $Repo fetch -q origin main
if ($LASTEXITCODE -ne 0) { throw "Can't reach origin to check the head of main." }
$head = (git -C $Repo rev-parse HEAD).Trim()
$main = (git -C $Repo rev-parse origin/main).Trim()
if ($head -ne $main) {
    $branch = (git -C $Repo branch --show-current).Trim()
    throw ("Releases are built from the head of main. This checkout is on '$branch' at " +
           $head.Substring(0, 7) + "; origin/main is at " + $main.Substring(0, 7) +
           ". Merge, then 'git checkout main' and 'git pull'. (A test build skips this check.)")
}
$dirty = @(git -C $Repo status --porcelain --untracked-files=no | Where-Object { $_ -notmatch '\.vscode/' })
if ($dirty.Count -gt 0) {
    throw ("Uncommitted changes to tracked files, so the build couldn't be found again by its tag:`n" +
           ($dirty -join "`n"))
}
Write-Host "Release source OK: the head of main, $($head.Substring(0, 7))."
if ($NoTag) { return }

# The version from the tag on this commit: the platform's own tag first, then the shared one.
$tags = @(git -C $Repo tag --points-at HEAD)
$tag = $null
$version = $null
$patterns = switch ($Platform) {
    "windows" { @('^windows-v(\d+\.\d+\.\d+)\.0$', '^v(\d+\.\d+\.\d+)$') }
    "pi"      { @('^pi-v(\d+\.\d+\.\d+)$', '^v(\d+\.\d+\.\d+)$') }
    "android" { @('^android-v(\d+\.\d+\.\d+)$', '^v(\d+\.\d+\.\d+)$') }
    default   { @('^v(\d+\.\d+\.\d+)$') }
}
foreach ($pattern in $patterns) {
    foreach ($t in $tags) {
        if (-not $tag -and $t -match $pattern) { $tag = $t; $version = $Matches[1] }
    }
    if ($tag) { break }
}
if (-not $tag) {
    $found = if ($tags.Count) { "It has: " + ($tags -join ", ") + "." } else { "It has no tag." }
    throw ("The head of main ($($head.Substring(0, 7))) has no version tag for $Platform. $found " +
           "Tag it first: powershell -File tools\tag-release.ps1 -Version x.y.z. (A test build skips this check.)")
}
if (-not (git -C $Repo ls-remote --tags origin "refs/tags/$tag")) {
    throw "Tag $tag isn't on origin yet: git push origin $tag (tools\tag-release.ps1 does it)."
}
Write-Host "Version tag $tag."
if ($Platform -eq "windows") { $version = "$version.0" }
$version
