#!/usr/bin/env bash
# Build and sign the apt repository from the .deb files in build/deb (WSL Debian). ADR-0007, Q20.
#
#   bash tools/apt/publish.sh
#
# Result: build/apt-repo, a plain folder of static files:
#   pool/main/o/openwater-chartplotter/*.deb      every package version kept here
#   dists/<suite>/main/binary-arm64/Packages(.gz)  the list of them, with SHA-256 of each file
#   dists/<suite>/Release, InRelease, Release.gpg  the list's hashes, signed
# Two suites, one per Raspberry Pi OS: "stable" for Trixie and "bookworm" for
# Bookworm (OpenPlotter), whose packages are the versions ending in ~deb12 (tools/package-deb.sh).
# Each package adds its own suite to the Pi's sources.
# Upload it with tools/apt/upload-r2.sh. Old versions: delete them from build/apt-repo/pool
# before running (apt only needs the newest, and the pool counts against the 10 GB free on R2).
#
# The signing key is the maintainer's, in its own GnuPG folder (OPENWATER_GNUPGHOME).
set -euo pipefail

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
out="$repo/build/apt-repo"
key=76912CCA6285CC8C8E8820D4FF0B812D5ACC8E31
export GNUPGHOME=${OPENWATER_GNUPGHOME:-$HOME/.openwater/gnupg}

gpg --list-secret-keys "$key" >/dev/null 2>&1 || {
    echo "The signing key is not in $GNUPGHOME." >&2; exit 1; }
pool="$out/pool/main/o/openwater-chartplotter"
mkdir -p "$pool"

# Only releases go out. A test package (DEV_BUILD=1, version x.y.z-dev) may sit in build/deb,
# so it's left there; one already in the pool would be uploaded, so that stops the run.
is_test() { [[ $(dpkg-deb -f "$1" Version) == *-dev* ]]; }
for f in "$pool"/*.deb; do
    [[ -e $f ]] || continue
    if is_test "$f"; then
        echo "A test package is in the pool: $f. Delete it, then run this again." >&2; exit 1
    fi
done
copied=0
for f in "$repo"/build/deb/*.deb; do
    [[ -e $f ]] || continue
    if is_test "$f"; then
        echo "Skipping a test package: $(basename "$f")"
    else
        cp "$f" "$pool/"; copied=$((copied + 1))
    fi
done
((copied > 0)) || { echo "No release package: run tools/package-deb.sh first." >&2; exit 1; }
cp "$repo/tools/apt/openwater-archive-keyring.gpg" "$out/"

cd "$out"
all=$(apt-ftparchive --arch arm64 packages pool)
for suite in stable bookworm; do
    index="dists/$suite/main/binary-arm64"
    mkdir -p "$index"
    # This suite's packages: Bookworm's versions end in ~deb12, the others are Trixie's.
    if [[ $suite == bookworm ]]; then want=1; else want=0; fi
    awk -v want=$want 'BEGIN { RS = ""; ORS = "\n\n" } { b = ($0 ~ /\nVersion: [^\n]*~deb12/) } b == want' <<<"$all" >"$index/Packages"
    gzip -9kf "$index/Packages"

    apt-ftparchive \
        -o APT::FTPArchive::Release::Origin=OpenWater \
        -o APT::FTPArchive::Release::Label=OpenWater \
        -o APT::FTPArchive::Release::Suite=$suite \
        -o APT::FTPArchive::Release::Codename=$suite \
        -o APT::FTPArchive::Release::Architectures=arm64 \
        -o APT::FTPArchive::Release::Components=main \
        -o "APT::FTPArchive::Release::Description=OpenWater Chartplotter for Raspberry Pi" \
        release "dists/$suite" >"dists/$suite/Release"

    gpg --batch --yes --local-user "$key" --clearsign -o "dists/$suite/InRelease" "dists/$suite/Release"
    gpg --batch --yes --local-user "$key" --armor --detach-sign -o "dists/$suite/Release.gpg" "dists/$suite/Release"
done

echo "Repository in $out:"
find . -type f | sort | sed 's/^/  /'
