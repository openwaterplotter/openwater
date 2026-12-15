#!/usr/bin/env bash
# Spike S1 measurements on the Pi (docs/05-roadmap.md):
#   ≥ 30 fps at 1080p while moving (NFR-PERF-001); idle CPU ≤ 5 %; app memory ≤ 600 MB
#   with no swapping; never throttled (vcgencmd get_throttled = 0x0).
# Runs on the Pi; tools/deploy-pi.sh installs it to /opt/chartplotter.
#
#   /opt/chartplotter/measure-s1.sh [moving-seconds] [idle-seconds] [app options...]
# e.g. measure-s1.sh 60 0 --bench-mode pan     (idle 0 = skip the idle run)
#      CHARTPLOTTER_MODE=1280x720 measure-s1.sh 60 0
set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
moving=${1:-120}
idle=${2:-60}
shift $(( $# < 2 ? $# : 2 ))
app_args=("$@")
log=$(mktemp)

pid_of_app() { pgrep -n -x chartplotter; }
rss_mb() { awk '/VmRSS/ { printf "%d", $2 / 1024 }' "/proc/$1/status" 2>/dev/null; }
hwm_mb() { awk '/VmHWM/ { printf "%d", $2 / 1024 }' "/proc/$1/status" 2>/dev/null; }
cpu_ticks() { awk '{ print $14 + $15 }' "/proc/$1/stat" 2>/dev/null; }
swap_used_mb() { free -m | awk '/Swap/ { print $3 }'; }

# CPU use of the app over `secs`, as % of one core averaged over all four
# (so 100 % = all cores busy, like the top summary line).
cpu_percent() {
    local pid=$1 secs=$2 hz t0 t1
    hz=$(getconf CLK_TCK)
    t0=$(cpu_ticks "$pid")
    sleep "$secs"
    t1=$(cpu_ticks "$pid")
    awk -v d=$((t1 - t0)) -v hz="$hz" -v s="$secs" -v n="$(nproc)" 'BEGIN { printf "%.1f", d / hz / s / n * 100 }'
}

mode=${CHARTPLOTTER_MODE:-$(head -1 /sys/class/drm/card*-HDMI-A-1/modes 2>/dev/null)}
echo "Display mode: ${mode:-unknown}; app options: ${app_args[*]:-(none)}"
echo "Swap in use before: $(swap_used_mb) MB; $(vcgencmd measure_temp); $(vcgencmd get_throttled)"
echo

echo "== Moving: --bench for ${moving}s =="
"$here/run.sh" --bench "${app_args[@]}" >"$log" 2>&1 &
sleep 5
pid=$(pid_of_app) || { echo "app did not start:"; cat "$log"; exit 1; }
cpu_moving=$(cpu_percent "$pid" $((moving - 5)))
rss_moving=$(rss_mb "$pid"); peak_moving=$(hwm_mb "$pid")
temp_moving=$(vcgencmd measure_temp)
kill "$pid"; wait 2>/dev/null
# Skip the first two reports (start-up, first tiles).
fps=$(grep '^fps' "$log" | tail -n +3 | awk '{ s += $2; n++; if (min == "" || $2 < min) min = $2 } END { if (n) printf "avg %.1f, min %.1f over %d samples", s / n, min, n }')
echo "fps: ${fps:-none reported}"
echo "CPU: ${cpu_moving} % of all cores; memory: ${rss_moving} MB now, ${peak_moving} MB peak; ${temp_moving}"
grep -i -E "error|warn" "$log" | sort | uniq -c | head -5

if (( idle > 0 )); then
echo
echo "== Idle: map still, ${idle}s (after 15 s to settle) =="
"$here/run.sh" "${app_args[@]}" >"$log" 2>&1 &
sleep 15
pid=$(pid_of_app) || { echo "app did not start:"; cat "$log"; exit 1; }
cpu_idle=$(cpu_percent "$pid" "$idle")
rss_idle=$(rss_mb "$pid")
kill "$pid"; wait 2>/dev/null
echo "CPU: ${cpu_idle} % of all cores; memory: ${rss_idle} MB"
fi

echo
echo "Swap in use after: $(swap_used_mb) MB; $(vcgencmd measure_temp); $(vcgencmd get_throttled)"
rm -f "$log"
