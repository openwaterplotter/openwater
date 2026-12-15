"""Scripted end-to-end runs of the desktop app against chartsim: boat data goes in over each kind
of connection a boat has, and what the app's core saw is checked against what chartsim sent.

Each case starts its own chartsim (--local, on ports of its own, so a chartsim already running is
left alone) with a scene of a boat and a ship, then the app with a throwaway settings file and one
connection, and the test hooks --screenshot and --state-out (docs/dev/desktop.md). The checks read
the saved state; the screenshot is kept beside it to look at.

  python tools/tests/end_to_end.py [--app <chartplotter>] [--sim <chartsim>] [--on-screen x,y]
                                   [--only <case>] [--out <folder>]

Build both first: the desktop app (tools/build-desktop.ps1 or .sh) and chartsim (cargo build in
sim/). Standard library only.
"""

import argparse
import json
import math
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
EXE = ".exe" if os.name == "nt" else ""

# Away from chartsim's usual ports (8180, 10110, 1457, 3000).
HTTP_PORT, NMEA_PORT, N2K_PORT, SIGNALK_PORT = 18180, 20110, 20111, 23000

# The boat heading east at 6 kn, with a ship 0.5 nm off coming the other way: close enough that
# the close-ship alarm (FR-AIS-004) sounds while the app's defaults are on.
SCENE = {
    "boat": {"lat": 47.62, "lon": -122.40, "heading_deg": 90.0, "sog_knots": 6.0},
    "variation_deg": 15.0,
    "ships": [{"mmsi": 366999001, "name": "TEST SHIP", "lat": 47.625, "lon": -122.39,
               "heading_deg": 270.0, "sog_knots": 8.0}],
}
SHIP = 366999001

# Where the app's position may be from chartsim's, read a moment later: the boat moves about
# 3 m a second.
NEAR_M = 150.0


def metres_between(a, b):
    """Distance between two {lat, lon} points on a sphere, in metres (plenty for 150 m)."""
    la1, la2 = math.radians(a["lat"]), math.radians(b["lat"])
    dla, dlo = la2 - la1, math.radians(b["lon"] - a["lon"])
    h = math.sin(dla / 2) ** 2 + math.cos(la1) * math.cos(la2) * math.sin(dlo / 2) ** 2
    return 2 * 6371000.0 * math.asin(math.sqrt(h))


def angle_off(a, b):
    """Degrees between two bearings, 0 to 180."""
    return abs((a - b + 180.0) % 360.0 - 180.0)


def sim_state():
    with urllib.request.urlopen(f"http://localhost:{HTTP_PORT}/state", timeout=5) as r:
        return json.load(r)


def sim_command(command):
    req = urllib.request.Request(f"http://localhost:{HTTP_PORT}/command",
                                 data=json.dumps(command).encode(), method="POST")
    urllib.request.urlopen(req, timeout=5).close()


def port_free(port):
    with socket.socket() as s:
        return s.connect_ex(("127.0.0.1", port)) != 0


class Chartsim:
    """A chartsim of the test's own, stopped on leaving the `with`."""

    def __init__(self, exe, folder):
        self.exe, self.folder = exe, folder

    def __enter__(self):
        busy = [p for p in (HTTP_PORT, NMEA_PORT, N2K_PORT, SIGNALK_PORT) if not port_free(p)]
        if busy:
            sys.exit(f"ports in use, another test run may still be going: {busy}")
        scene = os.path.join(self.folder, "scene.json")
        with open(scene, "w", encoding="utf-8") as f:
            json.dump(SCENE, f)
        self.log = open(os.path.join(self.folder, "chartsim.log"), "w", encoding="utf-8")
        self.proc = subprocess.Popen(
            [self.exe, "--local", "--http-port", str(HTTP_PORT), "--nmea-port", str(NMEA_PORT),
             "--n2k-port", str(N2K_PORT), "--signalk-port", str(SIGNALK_PORT),
             "--no-udp", "--no-n2k-udp", "--scenario", scene],
            stdout=self.log, stderr=subprocess.STDOUT)
        for _ in range(50):
            try:
                sim_state()
                return self
            except OSError:
                time.sleep(0.2)
        self.__exit__()
        sys.exit("chartsim didn't start: see " + self.log.name)

    def __exit__(self, *_):
        self.proc.kill()
        self.proc.wait()
        self.log.close()


def run_app(args, folder, connection, seconds, while_running=None):
    """Runs the app with one connection until its screenshot; returns the state it saved."""
    state_file = os.path.join(folder, "state.json")
    command = [args.app, "--data", args.data, "--settings", os.path.join(folder, "settings.db"),
               "--set", "connections.list=" + json.dumps([connection]),
               "--screenshot", os.path.join(folder, "screen.png"), "--state-out", state_file,
               "--screenshot-after", str(seconds)]
    if args.on_screen:
        command += ["--on-screen", args.on_screen]
    with open(os.path.join(folder, "app.log"), "w", encoding="utf-8") as log:
        proc = subprocess.Popen(command, stdout=log, stderr=subprocess.STDOUT)
        try:
            deadline = time.monotonic() + seconds + 60
            while proc.poll() is None:
                if time.monotonic() > deadline:
                    raise RuntimeError("the app didn't finish: see " + log.name)
                if while_running:
                    while_running()
                time.sleep(0.5)
        finally:
            if proc.poll() is None:
                proc.kill()
    if proc.returncode != 0 or not os.path.exists(state_file):
        raise RuntimeError(f"the app ended with {proc.returncode} and no state: see {log.name}")
    with open(state_file, encoding="utf-8") as f:
        return json.load(f)


class Checks:
    def __init__(self, case):
        self.case, self.failed = case, []

    def that(self, ok, what):
        print(f"  {'ok  ' if ok else 'FAIL'} {what}")
        if not ok:
            self.failed.append(f"{self.case}: {what}")


def value(state, key):
    v = state.get("vessel", {}).get(key) or {}
    return v.get("value") if not v.get("stale", True) else None


def check_boat(c, state, sim):
    """The boat's position, speed and course, as chartsim sent them."""
    boat = sim["vessel"]
    position = value(state, "position")
    c.that(position is not None, "a fresh position")
    if position:
        off = metres_between(position, boat)
        c.that(off < NEAR_M, f"the position is chartsim's ({off:.0f} m off)")
    sog = value(state, "sog_knots")
    c.that(sog is not None and abs(sog - boat["sog_knots"]) < 0.5, f"speed {sog} kn, chartsim {boat['sog_knots']}")
    cog = value(state, "cog_true_deg")
    c.that(cog is not None and angle_off(cog, boat["heading_deg"]) < 5, f"course {cog}°, chartsim {boat['heading_deg']}°")


def check_connection(c, state, wanted_data):
    """The one connection is receiving and carries what chartsim sends over it."""
    entries = [e for e in state.get("connections", []) if e.get("status") == "receiving"]
    c.that(len(entries) == 1, "one connection receiving: "
           + ", ".join(f"{e.get('label')} {e.get('status')}" for e in state.get("connections", [])))
    if entries:
        data = entries[0].get("data", [])
        missing = [d for d in wanted_data if d not in data]
        c.that(not missing, "its data includes " + ", ".join(wanted_data)
               + (f" (missing {missing})" if missing else ""))


def check_ship(c, state):
    """The scene's ship, from AIS, near enough to sound the close-ship alarm."""
    ships = {s.get("mmsi"): s for s in state.get("ships", [])}
    c.that(SHIP in ships, f"ship {SHIP} from AIS")
    alarm = state.get("alarm") or {}
    c.that(SHIP in (alarm.get("ships") or []) and alarm.get("sounding"), "the close-ship alarm sounds for it")


def case_nmea0183(args, folder):
    c = Checks("NMEA 0183")
    connection = {"type": "nmea0183_tcp", "id": "c1", "host": "localhost", "port": NMEA_PORT, "on": True}
    with Chartsim(args.sim, folder):
        state = run_app(args, folder, connection, 12)
        sim = sim_state()
    check_boat(c, state, sim)
    check_connection(c, state, ["position", "depth", "wind", "AIS"])
    check_ship(c, state)
    return c.failed


def case_nmea2000(args, folder):
    c = Checks("NMEA 2000 gateway")
    connection = {"type": "nmea2000_tcp", "id": "c1", "host": "localhost", "port": N2K_PORT, "on": True}
    with Chartsim(args.sim, folder):
        state = run_app(args, folder, connection, 12)
        sim = sim_state()
    check_boat(c, state, sim)
    check_connection(c, state, ["position", "depth", "wind"])
    return c.failed


def case_signalk(args, folder):
    """Signal K with "Ask before sharing data" on: the app asks for access, the script approves
    it as someone on chartsim's page would, and then the data comes (FR-DAT-003)."""
    c = Checks("Signal K")
    connection = {"type": "signalk", "id": "c1", "host": "localhost", "port": SIGNALK_PORT, "on": True}
    asked = []

    def approve():
        for r in sim_state()["signalk"].get("requests", []):
            if r.get("state") == "PENDING" and r["id"] not in asked:
                asked.append(r["id"])
                sim_command({"cmd": "approve_access", "id": r["id"], "approve": True})

    with Chartsim(args.sim, folder):
        sim_command({"cmd": "set_security", "on": True})
        state = run_app(args, folder, connection, 25, approve)
        sim = sim_state()
    c.that(len(asked) == 1, f"the app asked for access once ({len(asked)})")
    # The token itself stays out of the state (tokens.rs); the list says there is one.
    entry = next((e for e in state.get("connection_list", []) if e.get("id") == "c1"), {})
    c.that(entry.get("approved") is True, "the connection has its token")
    check_boat(c, state, sim)
    check_connection(c, state, ["position", "depth", "wind"])
    return c.failed


CASES = {"nmea0183": case_nmea0183, "nmea2000": case_nmea2000, "signalk": case_signalk}


def main():
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--app", default=os.path.join(
        ROOT, "build", "desktop-win-test" if os.name == "nt" else "desktop", "chartplotter" + EXE))
    p.add_argument("--sim", default=os.path.join(ROOT, "sim", "target", "debug", "chartsim" + EXE))
    p.add_argument("--data", default=os.path.join(ROOT, "testdata", "downloads"))
    p.add_argument("--on-screen", help="x,y: open the app's window on that monitor, without the focus")
    p.add_argument("--only", choices=sorted(CASES), action="append")
    p.add_argument("--out", help="keep each case's settings, logs, screenshot and state here")
    args = p.parse_args()
    for exe in (args.app, args.sim):
        if not os.path.exists(exe):
            sys.exit(f"not built: {exe}")

    out = args.out or tempfile.mkdtemp(prefix="openwater-e2e-")
    failed = []
    for name in args.only or CASES:
        folder = os.path.join(out, name)
        os.makedirs(folder, exist_ok=True)
        print(name)
        try:
            failed += CASES[name](args, folder)
        except RuntimeError as e:
            print(f"  FAIL {e}")
            failed.append(f"{name}: {e}")
    if args.out:
        print(f"kept in {out}")
    elif not failed:
        shutil.rmtree(out, ignore_errors=True)
    else:
        print(f"what the failed runs left: {out}")
    print("all passed" if not failed else f"{len(failed)} failed:\n  " + "\n  ".join(failed))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
