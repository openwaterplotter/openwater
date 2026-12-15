#!/usr/bin/env bash
# Sets up Debian 13 for cross-building the Raspberry Pi (aarch64) app: WSL2's Debian on Windows
# (docs/setup/windows-dev-setup.md, step 7), or a Debian machine (docs/setup/linux-dev-setup.md).
# Safe to re-run.
#
# Run inside Debian:  bash tools/setup-wsl-cross.sh
set -euo pipefail

# The Pi runs Raspberry Pi OS on Debian 13 (Trixie). Building against the same
# release means the arm64 Qt we link against is the Qt the Pi has (ADR-0002).
expected_major=13
major=$(cut -d. -f1 /etc/debian_version)
if [[ "$major" != "$expected_major" ]]; then
    echo "Debian $(cat /etc/debian_version) found, expected $expected_major.x (to match the Pi)." >&2
    exit 1
fi
echo "Debian $(cat /etc/debian_version) - OK"

echo "== Enabling arm64 packages (multiarch) =="
sudo dpkg --add-architecture arm64
sudo apt-get update

echo "== Installing host build tools, cross compiler and arm64 Qt =="
sudo apt-get install -y \
    build-essential crossbuild-essential-arm64 cmake ninja-build pkg-config git curl rsync \
    qt6-base-dev-tools qt6-declarative-dev-tools \
    qt6-base-dev:arm64 qt6-declarative-dev:arm64 \
    qt6-positioning-dev:arm64 qt6-location-dev:arm64
# A Qt cross-build also needs the *host* (amd64) Qt CMake packages, so it can find moc,
# qmlcachegen and friends (QT_HOST_PATH in tools/cmake/aarch64-debian.cmake). Debian
# allows these side by side with the arm64 ones (Multi-Arch: same).
sudo apt-get install -y qt6-base-dev qt6-declarative-dev ccache
# MapLibre Native reads compressed tiles (MBTiles, PMTiles) with zlib.
sudo apt-get install -y zlib1g-dev:arm64

echo "== Rust =="
if ! command -v rustup >/dev/null 2>&1 && [[ ! -x "$HOME/.cargo/bin/rustup" ]]; then
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
fi
# shellcheck source=/dev/null
source "$HOME/.cargo/env"
rustup default stable
rustup component add rustfmt clippy
rustup target add aarch64-unknown-linux-gnu

echo
echo "Done:"
aarch64-linux-gnu-gcc --version | head -1
rustc --version
echo "arm64 Qt: $(dpkg-query -W -f='${Version}' qt6-base-dev:arm64)"
