#!/bin/sh
# The end of the boot (plymouth-quit.service, installed by install-splash.sh): hand the screen
# from the splash to the app without a black gap (FR-UI-003).
#
# Plymouth lets go of the display but leaves the splash on it ("deactivate"; with the text
# console kept off the screen, fbcon=map:10, nothing draws over it). The app takes the display
# and marks its first picture ($XDG_RUNTIME_DIR/chartplotter-drawn, app-desktop/src/main.cpp);
# then Plymouth quits. Quitting earlier leaves the screen black until the app draws, ~3-6 s at
# boot. Without the app (kiosk off, or it fails), it quits after 30 s.
/usr/bin/plymouth deactivate
i=0
while [ "$i" -lt 120 ]; do
    for mark in /run/user/*/chartplotter-drawn; do
        [ -e "$mark" ] && exec /usr/bin/plymouth quit --retain-splash
    done
    i=$((i + 1))
    sleep 0.25
done
exec /usr/bin/plymouth quit --retain-splash
