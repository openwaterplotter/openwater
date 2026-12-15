"""Make core/tz/data/zones.bin: the world's time zone boundaries, small enough to ship, for the
clock's "Boat's position" time zone.

From timezone-boundary-builder (https://github.com/evansiroky/timezone-boundary-builder), its
"with oceans, now" release: legal zones ashore and into territorial waters, the nautical zones
(Etc/GMT+N) at sea, and zones that agree from now on merged. Its data is ODbL 1.0 (OpenStreetMap):
attributed in app-desktop/licences/THIRD-PARTY-NOTICES.txt (ODbL accepted for this data,
NFR-MNT-006).

Borders are simplified (Douglas-Peucker, TOLERANCE degrees): a boat within that of a border may
be given the zone across it.

    python -I tools/tz/make-zones.py [release]     # e.g. 2026f; default: the latest

The download goes in build/tz-data/ (not committed); the output is committed.

The file (little-endian):
    "TZB1"
    u16 zones; each: u8 length, the name (ASCII)
    u32 polygons; each: u16 zone, i32 min lon, min lat, max lon, max lat (1e-4 degrees),
        u16 rings; each: u32 points, the first as i32 lon, lat, the rest as zigzag varint deltas
"""

import json
import os
import struct
import sys
import urllib.request
import zipfile

REPO = "evansiroky/timezone-boundary-builder"
ASSET = "timezones-with-oceans-now.geojson.zip"
SCALE = 10_000          # 1e-4 degrees: about 11 m
TOLERANCE = 0.0015      # degrees: about 150 m

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
WORK = os.path.join(ROOT, "build", "tz-data")
OUT = os.path.join(ROOT, "core", "tz", "data", "zones.bin")


def latest_release():
    with urllib.request.urlopen(f"https://api.github.com/repos/{REPO}/releases/latest") as r:
        return json.load(r)["tag_name"]


def download(release):
    os.makedirs(WORK, exist_ok=True)
    path = os.path.join(WORK, f"{release}-{ASSET}")
    if not os.path.exists(path):
        url = f"https://github.com/{REPO}/releases/download/{release}/{ASSET}"
        print("downloading", url)
        urllib.request.urlretrieve(url, path)
    return path


def simplify(points, tol):
    """Douglas-Peucker on a closed ring of (x, y) ints, without recursion. Keeps the first and the
    point farthest from it, so a ring stays a ring."""
    n = len(points)
    if n < 5:
        return points
    tol2 = (tol * SCALE) ** 2
    keep = [False] * n
    keep[0] = keep[n - 1] = True
    # The farthest point from the first splits the ring in two open lines.
    x0, y0 = points[0]
    far = max(range(n), key=lambda i: (points[i][0] - x0) ** 2 + (points[i][1] - y0) ** 2)
    keep[far] = True
    stack = [(0, far), (far, n - 1)]
    while stack:
        a, b = stack.pop()
        if b - a < 2:
            continue
        ax, ay = points[a]
        bx, by = points[b]
        dx, dy = bx - ax, by - ay
        length2 = dx * dx + dy * dy
        best, best_d = -1, -1.0
        for i in range(a + 1, b):
            px, py = points[i]
            if length2 == 0:
                d = (px - ax) ** 2 + (py - ay) ** 2
            else:
                cross = dx * (py - ay) - dy * (px - ax)
                d = cross * cross / length2
            if d > best_d:
                best, best_d = i, d
        if best_d > tol2:
            keep[best] = True
            stack.append((a, best))
            stack.append((best, b))
    return [p for p, k in zip(points, keep) if k]


def ring_points(coords):
    out = []
    for lon, lat in coords:
        p = (int(round(lon * SCALE)), int(round(lat * SCALE)))
        if not out or out[-1] != p:
            out.append(p)
    if len(out) > 1 and out[0] == out[-1]:
        out.pop()
    return out


def varint(n, buf):
    n = (n << 1) ^ (n >> 63)  # zigzag
    while True:
        b = n & 0x7F
        n >>= 7
        if n:
            buf.append(b | 0x80)
        else:
            buf.append(b)
            return


def main():
    release = sys.argv[1] if len(sys.argv) > 1 else latest_release()
    path = download(release)
    with zipfile.ZipFile(path) as z:
        name = next(n for n in z.namelist() if n.endswith(".json") or n.endswith(".geojson"))
        print("reading", name)
        data = json.loads(z.read(name))
    zones, polygons = [], []
    total_in = total_out = 0
    for f in data["features"]:
        tzid = f["properties"]["tzid"]
        if tzid not in zones:
            zones.append(tzid)
        zi = zones.index(tzid)
        g = f["geometry"]
        polys = [g["coordinates"]] if g["type"] == "Polygon" else g["coordinates"]
        for poly in polys:
            rings = []
            for k, ring in enumerate(poly):
                pts = ring_points(ring)
                total_in += len(pts)
                pts = simplify(pts, TOLERANCE)
                if len(pts) >= 3:
                    rings.append(pts)
                    total_out += len(pts)
                elif k == 0:
                    # Its outer ring vanished: the polygon goes, holes and all.
                    break
            else:
                if rings:
                    polygons.append((zi, rings))
    buf = bytearray(b"TZB1")
    buf += struct.pack("<H", len(zones))
    for z in zones:
        b = z.encode("ascii")
        buf += struct.pack("<B", len(b)) + b
    buf += struct.pack("<I", len(polygons))
    for zi, rings in polygons:
        xs = [p[0] for r in rings for p in r]
        ys = [p[1] for r in rings for p in r]
        buf += struct.pack("<Hiiii", zi, min(xs), min(ys), max(xs), max(ys))
        buf += struct.pack("<H", len(rings))
        for r in rings:
            buf += struct.pack("<Iii", len(r), r[0][0], r[0][1])
            for (x1, y1), (x2, y2) in zip(r, r[1:]):
                varint(x2 - x1, buf)
                varint(y2 - y1, buf)
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "wb") as f:
        f.write(buf)
    print(f"{release}: {len(zones)} zones, {len(polygons)} polygons, {total_in} points -> {total_out}, "
          f"{len(buf) / 1e6:.2f} MB -> {OUT}")


if __name__ == "__main__":
    main()
