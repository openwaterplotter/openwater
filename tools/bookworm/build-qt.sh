#!/usr/bin/env bash
# Builds Qt 6.8 for the Bookworm package, in the Debian 12 build distro (tools/bookworm/setup.sh):
# once for the build machine (/opt/qt-host: the code generators a cross build runs) and once for
# the Pi (/opt/qt-arm64: what the package carries). Bookworm's own Qt is 6.4, older than the
# app needs (6.8, as on Windows and Trixie).
#
# Only the parts the app uses: Qt Base (Core, Gui, Network, OpenGL; Wayland, X11 and KMS
# displays), Shader Tools (build time only), Declarative (QML, Quick, Shapes, Effects) and
# Wayland. All LGPL-3.0, linked dynamically, as on the other platforms (NFR-MNT-006).
#
#   wsl -d Debian-bookworm -- bash tools/bookworm/build-qt.sh
# Long the first time; each part is skipped once it is installed (delete /opt/qt-* to redo).
set -euo pipefail
[[ $(cut -d. -f1 /etc/debian_version) == 12 ]] || { echo "Run this in the Debian 12 (Bookworm) distro." >&2; exit 1; }

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
ver=6.8.3
src="$HOME/src/qt-$ver"
work="$HOME/build/qt-$ver"
host=/opt/qt-host
target=/opt/qt-arm64
modules=(qtbase qtshadertools qtdeclarative qtwayland)
base_url="https://download.qt.io/archive/qt/${ver%.*}/$ver/submodules"

launcher=()
command -v ccache >/dev/null && launcher=(-DCMAKE_C_COMPILER_LAUNCHER=ccache -DCMAKE_CXX_COMPILER_LAUNCHER=ccache)
common=(-G Ninja -DCMAKE_BUILD_TYPE=Release -DQT_BUILD_EXAMPLES=OFF -DQT_BUILD_TESTS=OFF "${launcher[@]}")

# The sources, each checked against its SHA-256 here (they matched Qt's published md5sums.txt
# too). WSL's networking damages a download now and then, so one that doesn't match is fetched
# again.
declare -A sha256=(
    [qtbase]=56001b905601bb9023d399f3ba780d7fa940f3e4861e496a7c490331f49e0b80
    [qtshadertools]=f6ec88bf42deba84d8f6b5d0914636ceed4749ccb51d1945b2f79b322b7ecf47
    [qtdeclarative]=1f03a2b8f5588b4face7da87926e9b2c1372b3a32157c52df07a75067a9db1af
    [qtwayland]=20fe385887d21190165a3180c17dcfc8b9a0e1da4ec76865b6334bdc709994b0
)
mkdir -p "$src"
for m in "${modules[@]}"; do
    file="$m-everywhere-src-$ver.tar.xz"
    want=${sha256[$m]}
    for _ in 1 2 3 4 5 6 7 8 9 10; do
        [[ -f "$src/$file" && $(sha256sum "$src/$file" | cut -d' ' -f1) == "$want" ]] && break
        echo "Downloading $file"
        curl -sSfL -o "$src/$file" "$base_url/$file" || true
    done
    [[ $(sha256sum "$src/$file" | cut -d' ' -f1) == "$want" ]] || { echo "Could not download $file whole." >&2; exit 1; }
    [[ -d "$src/$m" ]] || { tar -xf "$src/$file" -C "$src" && mv "$src/$m-everywhere-src-$ver" "$src/$m"; }
done

# Features the app doesn't use, left out of both builds (smaller, fewer libraries to depend on).
# (Qt Test stays: MapLibre Native Qt always builds its tests, which need it. Not shipped.)
lean=(-DFEATURE_sql=OFF -DFEATURE_printsupport=OFF -DFEATURE_widgets=OFF
    -DFEATURE_icu=OFF -DFEATURE_glib=OFF)

build() {  # <module> <host|target>
    local m=$1 kind=$2 prefix dir
    if [[ $kind == host ]]; then prefix=$host; else prefix=$target; fi
    dir="$work/$kind-$m"
    [[ -f "$dir/.installed" ]] && { echo "== $m for the $kind: installed"; return; }
    echo "== $m for the $kind =="
    rm -rf "$dir"
    if [[ $m == qtbase ]]; then
        if [[ $kind == host ]]; then
            cmake -S "$src/qtbase" -B "$dir" "${common[@]}" "${lean[@]}" -DCMAKE_INSTALL_PREFIX="$host" \
                -DFEATURE_xcb=OFF
        else
            # The Pi's displays: Wayland (Pi OS's desktop), X11 (a desktop set to it, VNC) and KMS
            # (no desktop, eglfs). Desktop OpenGL through EGL, as Debian's arm64 Qt. Libraries
            # Bookworm has but in older versions (HarfBuzz, PCRE2...) are Qt's own copies.
            cmake -S "$src/qtbase" -B "$dir" "${common[@]}" "${lean[@]}" \
                -DCMAKE_TOOLCHAIN_FILE="$repo/tools/bookworm/aarch64-bookworm.cmake" \
                -DCMAKE_INSTALL_PREFIX="$target" -DQT_HOST_PATH="$host" \
                -DINPUT_opengl=desktop -DFEATURE_egl=ON -DFEATURE_eglfs=ON -DFEATURE_kms=ON \
                -DFEATURE_gbm=ON -DFEATURE_xcb=ON -DFEATURE_xcb_xlib=ON -DFEATURE_libinput=ON \
                -DFEATURE_system_harfbuzz=OFF -DFEATURE_system_pcre2=OFF \
                -DFEATURE_system_doubleconversion=OFF -DFEATURE_system_libb2=OFF \
                -DFEATURE_system_png=OFF -DFEATURE_system_jpeg=OFF -DFEATURE_openssl_runtime=ON
        fi
    else
        "$prefix/bin/qt-cmake" -S "$src/$m" -B "$dir" "${common[@]}"
    fi
    cmake --build "$dir"
    cmake --install "$dir" >/dev/null
    touch "$dir/.installed"
}

for m in "${modules[@]}"; do build "$m" host; done
for m in "${modules[@]}"; do build "$m" target; done

echo
echo "Qt $ver: $host (build machine), $target (Pi, $(du -sh "$target" | cut -f1))"
