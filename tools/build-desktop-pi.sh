#!/usr/bin/env bash
# Cross-build the desktop app (app-desktop) for the Raspberry Pi in Debian (WSL's or a machine's), including
# MapLibre Native Qt (Core + Quick only, BSD-2-Clause). Hard rule 7: no compiling on the Pi.
# Needs tools/setup-wsl-cross.sh first. Safe to re-run; the first MapLibre build is long.
#
#   bash tools/build-desktop-pi.sh
#
# Build trees live in ~/build: under WSL, Linux's own filesystem, much faster than /mnt/c.
# Result: ~/build/chartplotter-pi/stage, ready for tools/deploy-pi.sh.
set -euo pipefail
# cargo (run by Corrosion) lives here; a non-login shell may not have it on PATH.
[[ -f "$HOME/.cargo/env" ]] && source "$HOME/.cargo/env"

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
# Two Pi packages: for Raspberry Pi OS Trixie (Debian 13), with the Pi's own
# Qt, built in the Debian distro; and for Bookworm (Debian 12, what OpenPlotter runs on), whose
# Qt is too old, built in the Debian-bookworm distro (tools/bookworm/) and carrying Qt 6.8 inside.
# The distro this runs in decides which.
if [[ $(cut -d. -f1 /etc/debian_version) == 12 ]]; then
    pi_os=bookworm
    toolchain="$repo/tools/bookworm/aarch64-bookworm.cmake"
    qt=/opt/qt-arm64
    [[ -d $qt/lib ]] || { echo "No Qt for Bookworm in $qt: run tools/bookworm/build-qt.sh first." >&2; exit 1; }
    # Bookworm's GCC 12 reports false alarms in the standard library's string copies (-Wrestrict
    # and its kin), which MapLibre's -Werror would stop on; they stay warnings.
    mln_flags=(-DCMAKE_CXX_FLAGS="-Wno-error=restrict -Wno-error=array-bounds -Wno-error=stringop-overflow -Wno-error=stringop-overread")
    # WSL's networking damages a download now and then: cargo tries each crate more often.
    export CARGO_NET_RETRY=10
else
    pi_os=trixie
    toolchain="$repo/tools/cmake/aarch64-debian.cmake"
    mln_flags=()
fi
work="$HOME/build/chartplotter-pi"
mln_src="$HOME/src/maplibre-native-qt"
mln_build="$work/maplibre-build"
mln_install="$work/maplibre-install"
app_build="$work/app-build"
stage="$work/stage"
# MapLibre, pinned and patched as tools/patches/series says (as on Windows and Linux).
source "$repo/tools/maplibre-source.sh"
maplibre_source "$mln_src"

launcher=()
command -v ccache >/dev/null && launcher=(-DCMAKE_C_COMPILER_LAUNCHER=ccache -DCMAKE_CXX_COMPILER_LAUNCHER=ccache)

echo "== MapLibre Native Qt for arm64 =="
cmake -S "$mln_src" -B "$mln_build" -G Ninja \
    -DCMAKE_TOOLCHAIN_FILE="$toolchain" \
    -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_INSTALL_PREFIX="$mln_install" \
    -DMLN_WITH_OPENGL=ON \
    -DMLN_QT_WITH_LOCATION=OFF \
    -DMLN_QT_WITH_WIDGETS=OFF \
    -DMLN_QT_WITH_INTERNAL_ICU=ON \
    -DMLN_QT_WITH_INTERNAL_SQLITE=ON \
    "${mln_flags[@]}" "${launcher[@]}"
cmake --build "$mln_build"
cmake --install "$mln_build" >/dev/null

# The version comes from a tag on the commit (tools/tag-release.ps1): pi-v<x.y.z>, else v<x.y.z>;
# none: a development build ("-dev"). package-deb.sh checks it against the tag.
tags=$(git -c safe.directory="$repo" -C "$repo" tag --points-at HEAD || true)
app_version=$(grep -E '^pi-v[0-9]+\.[0-9]+\.[0-9]+$' <<<"$tags" | head -1 | sed 's/^pi-v//' || true)
[[ -n "$app_version" ]] || app_version=$(grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' <<<"$tags" | head -1 | sed 's/^v//' || true)
mkdir -p "$work"
echo "${app_version:-dev}" >"$work/built-version"
echo "$pi_os" >"$work/built-for"

echo "== ChartPlotter for arm64 ${app_version:-(development build)} =="
cmake -S "$repo/app-desktop" -B "$app_build" -G Ninja \
    -DOPENWATER_VERSION="$app_version" \
    -DCMAKE_TOOLCHAIN_FILE="$toolchain" \
    -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_PREFIX_PATH="$mln_install" \
    -DRust_CARGO_TARGET=aarch64-unknown-linux-gnu \
    "${launcher[@]}"
cmake --build "$app_build"

echo "== Staging =="
rm -rf "$stage"
mkdir -p "$stage/lib"
cp "$app_build/chartplotter" "$stage/"
cp -a "$mln_install"/lib/*.so* "$stage/lib/"
[[ -d "$mln_install/qml" ]] && cp -a "$mln_install/qml" "$stage/"
if [[ $pi_os == bookworm ]]; then
    # Qt 6.8 inside the package (dynamically linked, LGPL-3.0): the libraries, the plugins for
    # displays, input and pictures, and the QML modules the app imports (as the Trixie package's
    # Depends line names them; QtQuick.Dialogs is only used on Windows).
    for l in Core Gui Network OpenGL DBus Qml QmlModels QmlMeta QmlWorkerScript Quick QuickShapes \
        QuickEffects XcbQpa EglFSDeviceIntegration EglFsKmsSupport EglFsKmsGbmSupport \
        KmsSupport WaylandClient WaylandEglClientHwIntegration WlShellIntegration; do
        for f in "$qt/lib/libQt6$l.so"*; do [[ -e $f ]] && cp -a "$f" "$stage/lib/"; done
    done
    mkdir -p "$stage/plugins"
    for d in platforms egldeviceintegrations xcbglintegrations wayland-decoration-client \
        wayland-graphics-integration-client wayland-shell-integration imageformats \
        platforminputcontexts generic tls networkinformation; do
        [[ -d "$qt/plugins/$d" ]] && cp -a "$qt/plugins/$d" "$stage/plugins/"
    done
    mkdir -p "$stage/qml/QtQuick"
    cp -a "$qt/qml/QtQml" "$qt/qml/QML" "$stage/qml/"
    rm -rf "$stage/qml/QtQml/XmlListModel"   # not used, and its library isn't carried
    find "$qt/qml/QtQuick" -maxdepth 1 -type f -exec cp -a {} "$stage/qml/QtQuick/" \;
    for d in Window Shapes Effects; do cp -a "$qt/qml/QtQuick/$d" "$stage/qml/QtQuick/"; done
    find "$stage/plugins" "$stage/qml" -name '*.so' -exec aarch64-linux-gnu-strip {} + 2>/dev/null || true
    aarch64-linux-gnu-strip "$stage"/lib/libQt6*.so.*.* 2>/dev/null || true
fi
aarch64-linux-gnu-strip "$stage/chartplotter" "$stage"/lib/*.so.*.* 2>/dev/null || true
du -sh "$stage"
echo "Staged in $stage (Raspberry Pi OS $pi_os)"
