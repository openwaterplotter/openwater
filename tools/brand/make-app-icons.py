#!/usr/bin/env python3
"""Make the app icons from brand/openwater-app-icon*.svg: a round navy badge that reads on any
background (the plain mark's thin light ring vanishes on a light Start menu), in two drawings,
because fine detail turns to mush when small:

  openwater-app-icon.svg        ring, north line and two waves, for 40 px and up
  openwater-app-icon-small.svg  no ring, bolder waves and north line, for up to 32 px

Writes, all with transparent corners:
  brand/app-icon/openwater.ico                    16-256 px, built into the Windows exe
  brand/app-icon/png/openwater-app-icon-<n>.png   the same sizes, for the window icon (Qt)
  brand/msix/Assets/*.png                         the Start menu, taskbar and package logos
  brand/store/openwater-store-logo-<n>.png        the Store listing logos (300, 150, 71 px)

    python tools/brand/make-app-icons.py [--resvg <path to resvg>]

Needs only Python. Draws the SVGs with resvg if given, else with Microsoft Edge (headless),
which Windows has. Run it again after changing either SVG, and commit the results.
"""
import argparse
import os
import pathlib
import struct
import subprocess
import tempfile
import time

ROOT = pathlib.Path(__file__).resolve().parents[2]
BRAND = ROOT / "brand"
LARGE = BRAND / "openwater-app-icon.svg"
SMALL = BRAND / "openwater-app-icon-small.svg"

ICO_SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256)
SMALL_UP_TO = 32  # the simple drawing for these sizes and below

EDGES = (
    r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
    r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
)


def svg_for(size):
    return SMALL if size <= SMALL_UP_TO else LARGE


class Renderer:
    """Draws an SVG, centred on a transparent w × h picture, the badge `fill` of the short side."""

    def __init__(self, resvg):
        self.resvg = resvg
        self.edge = next((e for e in EDGES if os.path.exists(e)), None)
        if not resvg and not self.edge:
            raise SystemExit("Need resvg (--resvg) or Microsoft Edge to draw the SVGs.")
        self.tmp = pathlib.Path(tempfile.mkdtemp(prefix="openwater-icons-"))

    def render(self, svg, w, h, fill=1.0):
        side = round(min(w, h) * fill)
        out = self.tmp / f"r{w}x{h}-{side}-{svg.stem}.png"
        if self.resvg:
            if (w, h) != (side, side):
                raise SystemExit("resvg: only square pictures with fill 1 are supported here")
            subprocess.run([self.resvg, "--width", str(side), str(svg), str(out)], check=True)
            return out.read_bytes()
        page = self.tmp / f"{out.stem}.html"
        page.write_text(
            f'<html><body style="margin:0;background:transparent;width:{w}px;height:{h}px;'
            f'display:flex;align-items:center;justify-content:center;overflow:hidden">'
            f'<img src="{svg.as_uri()}" width="{side}" height="{side}"></body></html>',
            encoding="utf-8",
        )
        for attempt in range(4):  # Edge now and then draws nothing; ask again
            subprocess.run(
                [self.edge, "--headless=new", "--disable-gpu", "--hide-scrollbars",
                 f"--user-data-dir={self.tmp / 'profile'}",  # not the running Edge's profile
                 "--default-background-color=00000000", f"--window-size={w},{h}",
                 f"--screenshot={out}", page.as_uri()],
                check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            )
            for _ in range(50):  # the screenshot can land a moment after Edge returns
                if out.exists() and out.stat().st_size:
                    break
                time.sleep(0.1)
            if out.exists():
                break
        else:
            raise SystemExit(f"Edge drew nothing for {out.name}")
        time.sleep(0.1)
        png = out.read_bytes()
        got = struct.unpack(">II", png[16:24])
        if got != (w, h):
            raise SystemExit(f"Edge drew {got[0]}x{got[1]}, wanted {w}x{h}")
        return png


def write_ico(path, images):
    """images: {size: png bytes}. PNG-in-ICO, which Windows has read since Vista."""
    sizes = sorted(images)
    out = bytearray(struct.pack("<HHH", 0, 1, len(sizes)))
    offset = 6 + 16 * len(sizes)
    for s in sizes:
        data = images[s]
        out += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
    for s in sizes:
        out += images[s]
    path.write_bytes(out)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--resvg", help="resvg program, instead of Edge")
    args = ap.parse_args()
    r = Renderer(args.resvg)

    icon_dir = BRAND / "app-icon"
    (icon_dir / "png").mkdir(parents=True, exist_ok=True)
    images = {}
    for s in ICO_SIZES:
        images[s] = r.render(svg_for(s), s, s)
        (icon_dir / "png" / f"openwater-app-icon-{s}.png").write_bytes(images[s])
    write_ico(icon_dir / "openwater.ico", images)

    assets = BRAND / "msix" / "Assets"
    assets.mkdir(parents=True, exist_ok=True)

    def asset(name, w, h, fill=1.0):
        (assets / f"{name}.png").write_bytes(r.render(svg_for(min(w, h) * fill), w, h, fill))

    asset("StoreLogo", 50, 50)
    asset("Square44x44Logo", 44, 44)
    for s in (16, 20, 24, 30, 32, 36, 40, 44, 48, 60, 64, 72, 80, 96, 256):  # taskbar, Start, Alt-Tab: the closest size is used
        asset(f"Square44x44Logo.targetsize-{s}", s, s)
        asset(f"Square44x44Logo.targetsize-{s}_altform-unplated", s, s)  # no plate behind it
    # Tiles: the badge with some air around it.
    asset("Square71x71Logo", 71, 71, 0.8)
    asset("Square150x150Logo", 150, 150, 0.75)
    asset("Wide310x150Logo", 310, 150, 0.75)
    asset("Square310x310Logo", 310, 310, 0.75)

    # The Store listing's logos (Partner Center, Store listing -> Store logos): 1:1, transparent.
    store = BRAND / "store"
    store.mkdir(exist_ok=True)
    for n in (300, 150, 71):
        (store / f"openwater-store-logo-{n}.png").write_bytes(r.render(svg_for(n * 0.9), n, n, 0.9))

    for p in sorted(icon_dir.rglob("*")) + sorted(assets.glob("*.png")) + sorted(store.glob("*.png")):
        if p.is_file():
            print(p.relative_to(ROOT))


if __name__ == "__main__":
    main()
