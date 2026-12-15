#!/bin/sh
# Before Plymouth starts (plymouth-start.service, installed by install-splash.sh): wait until the
# display driver (vc4) has its outputs (HDMI, or the touchscreen's DSI), up to 5 s. vc4 is loaded early but takes ~1.3 s more
# to come up; a splash started before that draws where nobody can see it.
i=0
while [ "$i" -lt 50 ]; do
    for c in /sys/class/drm/card*-HDMI-A-* /sys/class/drm/card*-DSI-*; do
        [ -e "$c" ] && exit 0
    done
    i=$((i + 1))
    sleep 0.1
done
exit 0
