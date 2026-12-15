# MapLibre Native Qt's source, pinned and patched as tools/patches/series says. Sourced by the
# Linux build scripts (build-desktop.sh, build-desktop-pi.sh):
#
#   source "$repo/tools/maplibre-source.sh"
#   maplibre_source <checkout folder>     # clones it the first time
#
# MAPLIBRE_SERIES is the series file, to tell whether an installed build is of this source.

MAPLIBRE_SERIES="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/patches/series"

maplibre_source() {
    local src=$1 patches commit dir patch
    patches=$(dirname "$MAPLIBRE_SERIES")
    commit=$(awk '$1 == "commit" { print $2 }' "$MAPLIBRE_SERIES")
    [[ -d "$src" ]] || git clone https://github.com/maplibre/maplibre-native-qt.git "$src"
    git -C "$src" -c advice.detachedHead=false checkout -q "$commit"
    git -C "$src" submodule update -q --init --recursive
    # Each patch once: one already in is left alone.
    while read -r dir patch; do
        git -C "$src/$dir" apply --ignore-whitespace --reverse --check "$patches/$patch" 2>/dev/null ||
            git -C "$src/$dir" apply --ignore-whitespace "$patches/$patch"
    done < <(awk '!/^[[:space:]]*(#|$)/ && $1 != "commit" { print $1, $2 }' "$MAPLIBRE_SERIES")
}
