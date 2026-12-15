#!/usr/bin/env bash
# A picture of what the app on a Pi or F10R shows right now, without disturbing it: the kiosk draws
# straight to the display, so nothing outside the app can see the screen. A second copy, started
# with the offscreen platform so it doesn't touch the display, asks the running one to save its
# window (--grab), and the file is copied here.
#
#   tools/pi/grab.sh pi@f10r.local [out.png]      (default grab.png)
#
# The app must have been deployed from a build with --grab, and be running as the same user.
set -euo pipefail
host=${1:?usage: grab.sh user@host [out.png]}
out=${2:-grab.png}
remote=/tmp/chartplotter-grab.png
ssh "$host" "rm -f $remote; QT_QPA_PLATFORM=offscreen /opt/chartplotter/run.sh --grab $remote"
scp -q "$host:$remote" "$out"
echo "saved $out"
