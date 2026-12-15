#!/usr/bin/env bash
# Sets up the Bookworm build machine: a second WSL distro, Debian 12, for the package that runs
# on Raspberry Pi OS Bookworm (OpenPlotter's base). Its Qt (6.4) is too old for the app, so
# tools/bookworm/build-qt.sh builds Qt 6.8 here and the package carries it. Everything is built
# with Bookworm's own compilers and libraries, so the program needs no newer system library than
# Bookworm has. Hard rule 7: nothing is compiled on the Pi.
#
# Once, from Windows (no root needed; mmdebstrap runs as the normal user in the Trixie distro):
#   wsl -d Debian -- bash -c 'mkdir -p ~/bookworm && cd ~/bookworm && mmdebstrap --mode=unshare --variant=minbase \
#       --include=ca-certificates,sudo bookworm bookworm.tar.gz "deb https://deb.debian.org/debian bookworm main" \
#       "deb https://deb.debian.org/debian bookworm-updates main" "deb https://security.debian.org/debian-security bookworm-security main"'
#   wsl --import Debian-bookworm C:\wsl\Debian-bookworm \\wsl.localhost\Debian\home\<you>\bookworm\bookworm.tar.gz
# (HTTPS: plain-HTTP downloads can arrive corrupted through WSL.) Then, as root in it:
#   wsl -d Debian-bookworm -- bash tools/bookworm/setup.sh
# Safe to re-run.
set -euo pipefail
[[ $(cut -d. -f1 /etc/debian_version) == 12 ]] || { echo "Run this in the Debian 12 (Bookworm) distro." >&2; exit 1; }
[[ $(id -u) == 0 ]] || { echo "Run as root (the imported distro's default user)." >&2; exit 1; }

cat >/etc/apt/sources.list <<'SOURCES'
deb https://deb.debian.org/debian bookworm main
deb https://deb.debian.org/debian bookworm-updates main
deb https://security.debian.org/debian-security bookworm-security main
SOURCES
# Downloads here break off now and then: try each again.
echo 'Acquire::Retries "5";' >/etc/apt/apt.conf.d/80-retries
dpkg --add-architecture arm64
apt-get update

# Tools, and what the build machine's own Qt (its code generators: moc, qmlcachegen, qsb,
# qtwaylandscanner) needs.
apt-get install -y --no-install-recommends \
    build-essential crossbuild-essential-arm64 cmake ninja-build pkg-config git curl xz-utils \
    python3 perl rsync file ccache dpkg-dev gettext-base \
    libgl-dev libegl-dev libfontconfig-dev libfreetype-dev libxkbcommon-dev \
    libwayland-dev libwayland-bin wayland-protocols libssl-dev zlib1g-dev

# The Pi's libraries the Qt build links against (Bookworm's arm64 packages): OpenGL and EGL,
# KMS for no desktop (eglfs), Wayland and X11 for a desktop, fonts, input, D-Bus.
arm=(libgl-dev libegl-dev libgles-dev libdrm-dev libgbm-dev libwayland-dev libxkbcommon-dev
    libxkbcommon-x11-dev libx11-dev libx11-xcb-dev libxext-dev libxrender-dev libxi-dev
    libxcb1-dev libxcb-cursor-dev libxcb-glx0-dev libxcb-icccm4-dev libxcb-image0-dev
    libxcb-keysyms1-dev libxcb-randr0-dev libxcb-render0-dev libxcb-render-util0-dev
    libxcb-shape0-dev libxcb-shm0-dev libxcb-sync-dev libxcb-util-dev libxcb-xfixes0-dev
    libxcb-xinerama0-dev libxcb-xinput-dev libxcb-xkb-dev
    libfontconfig-dev libfreetype-dev libdbus-1-dev libinput-dev libudev-dev libmtdev-dev
    libssl-dev zlib1g-dev)
apt-get install -y --no-install-recommends "${arm[@]/%/:arm64}"

echo "== Rust =="
# WSL's mirrored networking damages a download now and then (bad record mac): each
# one is tried again until it arrives whole.
export RUSTUP_MAX_RETRIES=20
if [[ ! -x "$HOME/.cargo/bin/rustup" ]]; then
    for _ in 1 2 3 4 5 6 7 8; do
        curl -sSf -o /tmp/rustup-init https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init && break
    done
    chmod +x /tmp/rustup-init
    /tmp/rustup-init -y --profile minimal
fi
# shellcheck source=/dev/null
source "$HOME/.cargo/env"
rustup default stable
rustup target add aarch64-unknown-linux-gnu

echo
echo "Done: $(aarch64-linux-gnu-gcc --version | head -1); $(rustc --version); cmake $(cmake --version | head -1 | cut -d' ' -f3)"
