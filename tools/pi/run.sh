#!/usr/bin/env bash
# Start ChartPlotter on the Pi: full screen through the GPU (eglfs/KMS) with no desktop, or in a
# window under one.
# Installed to /opt/chartplotter by tools/deploy-pi.sh. Arguments go to the app, e.g.
#   /opt/chartplotter/run.sh --bench
# CHARTPLOTTER_MODE=1280x720 picks a screen mode other than the display's preferred one
# (see /sys/class/drm/card1-HDMI-A-1/modes).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)

export LD_LIBRARY_PATH="$here/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
# The F10R panel PC (RK3399): its GPU's driver library (Rockchip's libmali) in place of
# Mesa. Found by file name here only: the library cache files it under one name.
mali=/usr/lib/aarch64-linux-gnu/mali
[[ -d "$mali" ]] && export LD_LIBRARY_PATH="$mali:$LD_LIBRARY_PATH"
export QML_IMPORT_PATH="$here/qml"
# Under a desktop it runs in a window (Wayland, else X11), as the package's start script does;
# full screen through KMS would fight the desktop for the display. QT_QPA_PLATFORM set by the
# caller wins (the kiosk service sets eglfs). ADR-0007.
if [[ -z "${QT_QPA_PLATFORM:-}" ]]; then
    if [[ -n "${WAYLAND_DISPLAY:-}" ]]; then
        export QT_QPA_PLATFORM=wayland
    elif [[ -n "${DISPLAY:-}" ]]; then
        export QT_QPA_PLATFORM=xcb
    else
        export QT_QPA_PLATFORM=eglfs
    fi
fi
export QT_QPA_EGLFS_INTEGRATION=eglfs_kms
# eglfs takes keyboard, mouse and touch straight from the kernel (needs the `input` group).
export QT_QPA_EGLFS_ALWAYS_SET_MODE=1

if [[ -n "${CHARTPLOTTER_MODE:-}" ]]; then
    kms_config=$(mktemp --suffix=.json)
    printf '{ "device": "/dev/dri/card1", "outputs": [ { "name": "HDMI1", "mode": "%s" } ] }\n' \
        "$CHARTPLOTTER_MODE" >"$kms_config"
    export QT_QPA_EGLFS_KMS_CONFIG="$kms_config"
fi

exec "$here/chartplotter" --data "$here/data" "$@"
