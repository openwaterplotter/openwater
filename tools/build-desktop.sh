#!/usr/bin/env bash
# Build the desktop app on Linux, for the machine it runs on (the Pi's build is cross-compiled:
# tools/build-desktop-pi.sh): MapLibre Native Qt (Core and Quick, BSD-2-Clause) the first time,
# then the app. CI builds this way too (.github/workflows/ci.yml).
#
#   tools/build-desktop.sh [build folder]          (default: build/desktop-linux)
#
# Needs Qt 6.8 or later with Qt Quick, CMake, Ninja, a C++20 compiler, git and Rust (rustup).
# On Debian 13:
#   sudo apt-get install build-essential cmake ninja-build git pkg-config zlib1g-dev \
#       qt6-base-dev qt6-declarative-dev qt6-declarative-dev-tools qml6-module-qttest
# Then:
#   <build folder>/app/chartplotter --data testdata/downloads
#   ctest --test-dir <build folder>/app            (the QML tests)
#
# MapLibre is built once into $OPENWATER_DEPS (default ~/.cache/openwater) and again only when
# tools/patches/series changes. OPENWATER_DEPS_TIDY=1 deletes its source and build folders (several
# GB) once it's installed, for a machine short of space (CI); a later rebuild then starts over.
set -euo pipefail
[[ -f "$HOME/.cargo/env" ]] && source "$HOME/.cargo/env"

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
out=$(realpath -m "${1:-$repo/build/desktop-linux}")
deps="${OPENWATER_DEPS:-$HOME/.cache/openwater}"
mln_src="$deps/maplibre-native-qt"
mln_build="$deps/maplibre-build"
mln_install="$deps/maplibre-install"
source "$repo/tools/maplibre-source.sh"

launcher=()
command -v ccache >/dev/null && launcher=(-DCMAKE_C_COMPILER_LAUNCHER=ccache -DCMAKE_CXX_COMPILER_LAUNCHER=ccache)

if cmp -s "$MAPLIBRE_SERIES" "$mln_install/series"; then
    echo "== MapLibre Native Qt: already built ($mln_install) =="
else
    echo "== MapLibre Native Qt (the first time is long) =="
    maplibre_source "$mln_src"
    cmake -S "$mln_src" -B "$mln_build" -G Ninja \
        -DCMAKE_BUILD_TYPE=Release \
        -DCMAKE_INSTALL_PREFIX="$mln_install" \
        -DMLN_WITH_OPENGL=ON \
        -DMLN_QT_WITH_LOCATION=OFF \
        -DMLN_QT_WITH_WIDGETS=OFF \
        -DMLN_QT_WITH_INTERNAL_ICU=ON \
        -DMLN_QT_WITH_INTERNAL_SQLITE=ON \
        "${launcher[@]}"
    cmake --build "$mln_build"
    cmake --install "$mln_build" >/dev/null
    cp "$MAPLIBRE_SERIES" "$mln_install/series"
    if [[ "${OPENWATER_DEPS_TIDY:-}" == 1 ]]; then
        rm -rf "$mln_build" "$mln_src"
    fi
fi

echo "== OpenWater Chartplotter =="
cmake -S "$repo/app-desktop" -B "$out/app" -G Ninja \
    -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_PREFIX_PATH="$mln_install" \
    "${launcher[@]}"
cmake --build "$out/app"
echo "Built $out/app/chartplotter"
