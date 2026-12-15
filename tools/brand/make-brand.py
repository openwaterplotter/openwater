#!/usr/bin/env python3
"""Make the OpenWater logo files in brand/ (design "A · Wave").

The lettering is the Outfit font (SIL OFL 1.1, brand/font/) turned into outlines, so the SVGs
look the same everywhere without the font. Each file comes in two colourings: `on-dark` (light
marks, for dark backgrounds; the splash screen) and `on-light` (dark marks, for white pages).

    python tools/brand/make-brand.py [--resvg <path to resvg>]

Needs `fonttools` and `uharfbuzz` (pip). With resvg (`cargo install resvg`), also writes the
PNGs (transparent background) and the F10R's boot splash (brand/splash-f10r.png).
"""
import argparse
import pathlib
import subprocess

import uharfbuzz as hb
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

ROOT = pathlib.Path(__file__).resolve().parents[2]
BRAND = ROOT / "brand"
FONT = BRAND / "font" / "Outfit.ttf"

COLOURS = {
    # ring, north line and name; waves; "CHARTPLOTTER"
    "on-dark": {"ink": "#E8F1F5", "wave": "#4CC3C7", "sub": "#9FB8C6"},
    "on-light": {"ink": "#0B1D2A", "wave": "#1C8C91", "sub": "#4A6474"},
}
SPLASH_GROUND = "#0B1D2A"

ICON = 168  # the mark's own square, in its own units


def num(v):
    return f"{v:.2f}".rstrip("0").rstrip(".")


def mark(c):
    """The wave mark, in a 168 × 168 square."""
    return (
        f'<circle cx="84" cy="84" r="78" fill="none" stroke="{c["ink"]}" stroke-width="5"/>'
        f'<path d="M22 92C44 74 62 74 84 92S124 110 146 92" fill="none" stroke="{c["wave"]}" '
        'stroke-width="9" stroke-linecap="round"/>'
        f'<path d="M30 118C50 102 66 102 84 118S118 134 138 118" fill="none" stroke="{c["wave"]}" '
        'stroke-width="7" stroke-linecap="round" opacity="0.6"/>'
        f'<path d="M84 26V60" fill="none" stroke="{c["ink"]}" stroke-width="5" stroke-linecap="round"/>'
    )


class Text:
    """A line of Outfit at a weight, shaped by HarfBuzz (kerning) and drawn as one path."""

    def __init__(self, text, size, weight, spacing=0.0):
        self.font = TTFont(FONT)
        self.upm = self.font["head"].unitsPerEm
        self.scale = size / self.upm
        self.size = size
        blob = hb.Blob.from_file_path(str(FONT))
        hbfont = hb.Font(hb.Face(blob))
        hbfont.set_variations({"wght": weight})
        buf = hb.Buffer()
        buf.add_str(text)
        buf.guess_segment_properties()
        hb.shape(hbfont, buf, {"kern": True, "liga": True})
        self.glyphs = []
        x = 0.0
        for info, pos in zip(buf.glyph_infos, buf.glyph_positions):
            self.glyphs.append((info.codepoint, x + pos.x_offset * self.scale))
            x += pos.x_advance * self.scale + spacing
        self.width = x - spacing  # CSS adds the spacing after the last letter too; we don't
        self.glyphset = self.font.getGlyphSet(location={"wght": weight})
        hhea = self.font["hhea"]
        self.ascent = hhea.ascent * self.scale
        self.descent = -hhea.descent * self.scale

    def baseline(self, top):
        """The baseline for a line box of `line-height: 1` starting at `top` (as CSS does)."""
        half_leading = (self.size - (self.ascent + self.descent)) / 2
        return top + half_leading + self.ascent

    def path(self, x, baseline, fill):
        order = self.font.getGlyphOrder()
        pen = SVGPathPen(self.glyphset, ntos=num)
        for gid, gx in self.glyphs:
            t = TransformPen(pen, (self.scale, 0, 0, -self.scale, x + gx, baseline))
            self.glyphset[order[gid]].draw(t)
        return f'<path fill="{fill}" d="{pen.getCommands()}"/>'


def svg(w, h, body, title):
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {num(w)} {num(h)}" '
        f'width="{num(w)}" height="{num(h)}" role="img" aria-label="{title}">'
        f"<title>{title}</title>{body}</svg>\n"
    )


def name_lines():
    return Text("OpenWater", 88, 600, -1), Text("CHARTPLOTTER", 22, 300, 12)


def stacked(c, ground=None, frame=None):
    """Mark above the name, centred: the splash design. `frame` (w, h) centres it in a screen."""
    name, sub = name_lines()
    gap1, gap2 = 40, 10
    w = max(ICON, name.width, sub.width)
    h = ICON + gap1 + name.size + gap2 + sub.size
    fw, fh = frame or (w, h)
    ox, oy = (fw - w) / 2, (fh - h) / 2
    body = f'<rect width="100%" height="100%" fill="{ground}"/>' if ground else ""
    body += f'<g transform="translate({num(ox + (w - ICON) / 2)} {num(oy)})">{mark(c)}</g>'
    top = oy + ICON + gap1
    body += name.path(ox + (w - name.width) / 2, name.baseline(top), c["ink"])
    top += name.size + gap2
    body += sub.path(ox + (w - sub.width) / 2, sub.baseline(top), c["sub"])
    return svg(fw, fh, body, "OpenWater Chartplotter")


def horizontal(c):
    """Mark on the left, the name to its right, the two centred on each other."""
    name, sub = name_lines()
    gap, gap2 = 36, 12
    text_h = name.size + gap2 + sub.size
    h = ICON
    w = ICON + gap + max(name.width, sub.width)
    tx, top = ICON + gap, (h - text_h) / 2
    body = mark(c)
    body += name.path(tx, name.baseline(top), c["ink"])
    body += sub.path(tx + 3, sub.baseline(top + name.size + gap2), c["sub"])
    return svg(w, h, body, "OpenWater Chartplotter")


def icon(c):
    return svg(ICON, ICON, mark(c), "OpenWater")


def png(resvg, src, out, width):
    subprocess.run([resvg, "--width", str(width), str(src), str(out)], check=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--resvg", help="resvg program, to write the PNGs")
    args = ap.parse_args()
    written = []
    for variant, c in COLOURS.items():
        for kind, make in (("icon", icon), ("logo-stacked", stacked), ("logo-horizontal", horizontal)):
            out = BRAND / f"openwater-{kind}-{variant}.svg"
            out.write_text(make(c), encoding="utf-8")
            written.append(out)
    # The F10R panel PC's boot splash: the whole landscape screen, 1280 × 800.
    splash = BRAND / "splash-f10r.svg"
    splash.write_text(stacked(COLOURS["on-dark"], SPLASH_GROUND, (1280, 800)), encoding="utf-8")
    written.append(splash)
    if args.resvg:
        png_dir = BRAND / "png"
        png_dir.mkdir(exist_ok=True)
        for variant in COLOURS:
            for size in (512, 192, 32):
                png(args.resvg, BRAND / f"openwater-icon-{variant}.svg",
                    png_dir / f"openwater-icon-{variant}-{size}.png", size)
            for kind in ("logo-stacked", "logo-horizontal"):
                png(args.resvg, BRAND / f"openwater-{kind}-{variant}.svg",
                    png_dir / f"openwater-{kind}-{variant}-1200.png", 1200)
        png(args.resvg, splash, BRAND / "splash-f10r.png", 1280)
    for f in written:
        print(f.relative_to(ROOT))


if __name__ == "__main__":
    main()
