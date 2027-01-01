//! Point symbols for buoys, beacons and daymarks, drawn in the ECDIS **simplified** style
//! (FR-CHT-001: as in the ECDIS column of U.S. Chart No. 1, section Q):
//!
//! - buoys by shape (Q20-26): conical a slanted triangle, can a slanted parallelogram,
//!   spherical and barrel a circle with a centre dot, pillar and spar a thin slanted bar,
//!   super-buoy a dark trapezoid with a mast; installation and mooring buoys a dark shape (Q40);
//! - cardinal marks, isolated dangers and safe water: only their topmark (Q9): two yellow cones
//!   (N up-up, S down-down, E base to base, W point to point), two red balls, one red ball;
//! - beacons (Q80-82): an upright rectangle with a centre dot, or the topmark as above;
//! - a mark's colours fill the shape, several in bands (Q4) or stripes (Q5);
//! - unknown: a grey circle (buoy) or grey square (beacon), with a centre dot.
//!
//! The position is the centre of the symbol (Q1). Our own drawings of these designs (Q15): no
//! IHO or OpenCPN symbol files. Drawn by the compiler into a sprite sheet per palette, so the
//! colours follow day, dusk and night (`palette`), and every shell (Android too) gets the same.

use tiny_skia::{
    Color, FillRule, Mask, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Rect, Stroke, StrokeDash,
    Transform,
};

use crate::palette::{Palette, Treatment, convert};

/// The side of a symbol's square cell, in logical pixels (drawn at 1x and 2x).
pub const CELL: u32 = 24;

/// What a buoy, beacon or daymark looks like: everything its symbol depends on.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MarkSymbol {
    /// "buoy", "beacon" or "daymark".
    pub kind: &'static str,
    /// "lateral", "cardinal", "isolated_danger", "safe_water", "special", "installation",
    /// "daymark".
    pub cat: &'static str,
    /// BOYSHP, BCNSHP or TOPSHP (0 unknown).
    pub shape: u8,
    /// S-57 COLOUR codes, main first (empty: unknown).
    pub colours: Vec<u8>,
    /// COLPAT: 1 horizontal bands, 2 vertical stripes, ... (0 unknown).
    pub pattern: u8,
    /// CATCAM: 1 north, 2 east, 3 south, 4 west (0 not a cardinal).
    pub catcam: u8,
}

impl MarkSymbol {
    /// Its name in the sprite sheet (and the tiles' `icon` field).
    pub fn key(&self) -> String {
        let colours: Vec<String> = self.colours.iter().map(u8::to_string).collect();
        format!(
            "mk-{}-{}-{}-{}-{}-{}",
            self.kind,
            self.cat,
            self.shape,
            colours.join("."),
            self.pattern,
            self.catcam
        )
    }

    /// The symbol in `palette` at `ratio` device pixels per logical pixel; None only if the
    /// drawing library can't make the image.
    pub fn draw(&self, palette: Palette, ratio: u32) -> Option<Pixmap> {
        let side = CELL * ratio;
        let mut pm = Pixmap::new(side, side)?;
        let c = Canvas {
            ts: Transform::from_scale(ratio as f32, ratio as f32),
            palette,
            side,
        };
        let beacon = self.kind != "buoy";
        match self.cat {
            "cardinal" => c.cardinal(&mut pm, self.catcam, beacon),
            "isolated_danger" => c.two_balls(&mut pm, beacon),
            "safe_water" => c.ball(&mut pm),
            "installation" => c.installation(&mut pm),
            _ if beacon => c.beacon(&mut pm, self),
            _ => c.buoy(&mut pm, self),
        }
        Some(pm)
    }
}

/// Day colour of an S-57 COLOUR code (the same as the style's).
fn rgb(code: u8) -> [u8; 3] {
    match code {
        1 => [0xff, 0xff, 0xff],
        2 => [0x1b, 0x1b, 0x1b],
        3 => [0xd1, 0x2d, 0x2d],
        4 => [0x1f, 0x8a, 0x3a],
        5 => [0x2a, 0x5b, 0xd7],
        6 => [0xf2, 0xc2, 0x00],
        8 => [0x8b, 0x5a, 0x2b],
        9 => [0xf2, 0xa9, 0x00],
        10 => [0x8a, 0x4f, 0xbf],
        11 => [0xf2, 0x8c, 0x00],
        12 => [0xc2, 0x18, 0x5b],
        13 => [0xf4, 0x8f, 0xb1],
        _ => GREY,
    }
}

const GREY: [u8; 3] = [0x9a, 0xa0, 0xa6];
const INK: [u8; 3] = [0x1b, 0x1b, 0x1b];
const YELLOW: [u8; 3] = [0xf2, 0xc2, 0x00];
const RED: [u8; 3] = [0xe0, 0x4b, 0x4b];

struct Canvas {
    ts: Transform,
    palette: Palette,
    side: u32,
}

impl Canvas {
    /// A colour in this palette: chromatic colours are signals (a red buoy stays clearly red
    /// at night, only dimmer: `Treatment::Signal`); black, white and grey turn around like
    /// the chart does, so a black symbol doesn't vanish on a dark night chart.
    fn paint(&self, [r, g, b]: [u8; 3]) -> Paint<'static> {
        let chroma = r.max(g).max(b) - r.min(g).min(b);
        let t = if chroma < 24 {
            Treatment::Invert
        } else {
            Treatment::Signal
        };
        let [r, g, b] = convert([r, g, b], self.palette, t);
        let mut p = Paint::default();
        p.set_color(Color::from_rgba8(r, g, b, 255));
        p.anti_alias = true;
        p
    }

    /// A colour in this palette with an explicit treatment.
    fn paint_as(&self, rgb: [u8; 3], t: Treatment) -> Paint<'static> {
        let [r, g, b] = convert(rgb, self.palette, t);
        let mut p = Paint::default();
        p.set_color(Color::from_rgba8(r, g, b, 255));
        p.anti_alias = true;
        p
    }

    /// A dotted outline (ECDIS draws underwater hazards with one).
    fn dotted(&self, pm: &mut Pixmap, path: &Path, rgb: [u8; 3]) {
        let stroke = Stroke {
            width: 1.1,
            dash: StrokeDash::new(vec![1.2, 1.3], 0.0),
            ..Stroke::default()
        };
        pm.stroke_path(
            path,
            &self.paint_as(rgb, Treatment::Invert),
            &stroke,
            self.ts,
            None,
        );
    }

    fn line(&self, pm: &mut Pixmap, points: &[(f32, f32)], width: f32) {
        let mut pb = PathBuilder::new();
        if let Some((&(x, y), rest)) = points.split_first() {
            pb.move_to(x, y);
            for &(x, y) in rest {
                pb.line_to(x, y);
            }
        }
        if let Some(path) = pb.finish() {
            let stroke = Stroke {
                width,
                ..Stroke::default()
            };
            pm.stroke_path(&path, &self.paint(INK), &stroke, self.ts, None);
        }
    }

    /// One of the danger symbols (Chart No. 1 section K, ECDIS column).
    fn danger(&self, pm: &mut Pixmap, key: &str) {
        const WATER: [u8; 3] = [0x8f, 0xbf, 0xe6];
        const DRIES: [u8; 3] = [0x7d, 0xc0, 0x8c];
        const DOTS: [u8; 3] = [0x3a, 0x3f, 0x44];
        const MAGENTA: [u8; 3] = [0xc0, 0x39, 0x8f];
        let circle = |r: f32| PathBuilder::from_circle(12.0, 12.0, r);
        let oval = || PathBuilder::from_oval(Rect::from_xywh(2.0, 6.0, 20.0, 12.0)?);
        match key {
            // Isolated danger: a magenta octagon with a white cross (K1, K13, K14.2, ...).
            "dg-isolated" => {
                let pts: Vec<(f32, f32)> = (0..8)
                    .map(|i| {
                        let a = std::f32::consts::PI / 8.0 * (2 * i + 1) as f32;
                        (12.0 + 8.5 * a.cos(), 12.0 + 8.5 * a.sin())
                    })
                    .collect();
                if let Some(oct) = poly(&pts) {
                    pm.fill_path(
                        &oct,
                        &self.paint_as(MAGENTA, Treatment::Signal),
                        FillRule::Winding,
                        self.ts,
                        None,
                    );
                }
                let mut pb = PathBuilder::new();
                pb.move_to(8.5, 8.5);
                pb.line_to(15.5, 15.5);
                pb.move_to(15.5, 8.5);
                pb.line_to(8.5, 15.5);
                if let Some(x) = pb.finish() {
                    let stroke = Stroke {
                        width: 2.4,
                        ..Stroke::default()
                    };
                    pm.stroke_path(
                        &x,
                        &self.paint_as([0xff, 0xff, 0xff], Treatment::Signal),
                        &stroke,
                        self.ts,
                        None,
                    );
                }
            }
            // Obstruction, depth not stated: a small blue dotted circle (K1, K40); green if it
            // covers and uncovers.
            "dg-obstn" | "dg-obstn-dries" => {
                if let Some(c) = circle(4.0) {
                    let fill = if key == "dg-obstn" { WATER } else { DRIES };
                    pm.fill_path(
                        &c,
                        &self.paint_as(fill, Treatment::Invert),
                        FillRule::Winding,
                        self.ts,
                        None,
                    );
                    self.dotted(pm, &c, DOTS);
                }
            }
            // Underwater hazard of known depth: a dotted oval, the depth written inside by the
            // style; blue to 20 m, unfilled deeper (K14-15, K26, K41).
            "dg-hazard" | "dg-hazard-deep" => {
                if let Some(o) = oval() {
                    if key == "dg-hazard" {
                        pm.fill_path(
                            &o,
                            &self.paint_as(WATER, Treatment::Invert),
                            FillRule::Winding,
                            self.ts,
                            None,
                        );
                    }
                    self.dotted(pm, &o, DOTS);
                }
            }
            // Rock that covers and uncovers or is awash: an asterisk (K11, K12).
            "dg-rock-awash" => {
                self.line(pm, &[(12.0, 6.0), (12.0, 18.0)], 1.3);
                self.line(pm, &[(6.8, 9.0), (17.2, 15.0)], 1.3);
                self.line(pm, &[(6.8, 15.0), (17.2, 9.0)], 1.3);
            }
            // Dangerous underwater rock of uncertain depth: a blue dotted circle with a cross
            // (K13).
            "dg-rock-unknown" => {
                if let Some(c) = circle(5.0) {
                    pm.fill_path(
                        &c,
                        &self.paint_as(WATER, Treatment::Invert),
                        FillRule::Winding,
                        self.ts,
                        None,
                    );
                    self.dotted(pm, &c, DOTS);
                }
                self.line(pm, &[(12.0, 8.0), (12.0, 16.0)], 1.2);
                self.line(pm, &[(8.0, 12.0), (16.0, 12.0)], 1.2);
            }
            // Wreck: the hull, a line with three masts (K29); in a blue dotted circle when it's
            // dangerous (K28).
            "dg-wreck" | "dg-wreck-dangerous" => {
                if key == "dg-wreck-dangerous"
                    && let Some(c) = circle(6.5)
                {
                    pm.fill_path(
                        &c,
                        &self.paint_as(WATER, Treatment::Invert),
                        FillRule::Winding,
                        self.ts,
                        None,
                    );
                    self.dotted(pm, &c, DOTS);
                }
                self.line(pm, &[(6.0, 12.0), (18.0, 12.0)], 1.2);
                for x in [9.0, 12.0, 15.0] {
                    self.line(pm, &[(x, 9.0), (x, 15.0)], 1.2);
                }
            }
            "lt-red" => self.flare(pm, [0xd1, 0x2d, 0x2d]),
            "lt-green" => self.flare(pm, [0x1f, 0xa0, 0x45]),
            "lt-yellow" => self.flare(pm, [0xf2, 0xc2, 0x00]),
            "lt-magenta" => self.flare(pm, [0xc0, 0x39, 0x8f]),
            // Opening bridge: two magenta rings, one inside the other (D23).
            "ov-opening" => {
                for r in [7.0, 3.8] {
                    if let Some(c) = circle(r) {
                        self.ring(pm, &c, MAGENTA, 1.6);
                    }
                }
            }
            k if k.starts_with("ar-") => self.area_symbol(pm, k),
            // Dolphin: a small land-coloured square with a dark border (F20).
            "st-dolphin" => {
                if let Some(r) = Rect::from_xywh(8.0, 8.0, 8.0, 8.0) {
                    let sq = PathBuilder::from_rect(r);
                    self.fill(pm, &sq, [0xe4, 0xd5, 0xa5]);
                    self.ring(pm, &sq, INK, 1.6);
                }
            }
            // Deviation dolphin: a post with a cross-bar and two legs (F21).
            "st-deviation" => {
                self.line(pm, &[(12.0, 5.0), (12.0, 19.0)], 1.4);
                self.line(pm, &[(8.0, 9.0), (16.0, 9.0)], 1.4);
                self.line(pm, &[(8.0, 9.0), (8.0, 19.0)], 1.4);
                self.line(pm, &[(16.0, 9.0), (16.0, 19.0)], 1.4);
                self.line(pm, &[(6.5, 19.0), (17.5, 19.0)], 1.4);
            }
            // Mooring buoy: the installation buoy's dark trapezoid (Q40).
            "st-mooring-buoy" => self.installation(pm),
            // Pylon: a dark ring with a centre dot (D26).
            "ov-pylon" => {
                if let Some(c) = circle(4.2) {
                    self.ring(pm, &c, INK, 1.6);
                }
                if let Some(c) = circle(1.4) {
                    self.fill(pm, &c, INK);
                }
            }
            // Radar conspicuous: a magenta starburst, eight rays round a small ring (D25-28).
            "ov-radar" => {
                if let Some(c) = circle(2.6) {
                    self.ring(pm, &c, MAGENTA, 1.2);
                }
                let mut pb = PathBuilder::new();
                for i in 0..8 {
                    let a = std::f32::consts::PI / 4.0 * i as f32;
                    let (s, c) = a.sin_cos();
                    pb.move_to(12.0 + 3.6 * c, 12.0 + 3.6 * s);
                    pb.line_to(12.0 + 7.5 * c, 12.0 + 7.5 * s);
                }
                if let Some(rays) = pb.finish() {
                    let stroke = Stroke {
                        width: 1.2,
                        ..Stroke::default()
                    };
                    pm.stroke_path(
                        &rays,
                        &self.paint_as(MAGENTA, Treatment::Signal),
                        &stroke,
                        self.ts,
                        None,
                    );
                }
            }
            _ => {}
        }
    }

    /// A light: a teardrop flare from the light's position (the cell's centre) towards the
    /// lower right, in the light's colour (Chart No. 1 P1, ECDIS column).
    fn flare(&self, pm: &mut Pixmap, rgb: [u8; 3]) {
        // Head: a circle at 135 degrees from the centre; tail: tangents back to the centre.
        let (hx, hy, r) = (18.5_f32, 18.5_f32, 3.6_f32);
        let (dx, dy) = (hx - 12.0, hy - 12.0);
        let d = (dx * dx + dy * dy).sqrt();
        let (ux, uy) = (dx / d, dy / d);
        let mut pb = PathBuilder::new();
        pb.move_to(12.0 + ux * 1.0, 12.0 + uy * 1.0);
        pb.line_to(hx - uy * r, hy + ux * r);
        pb.quad_to(
            hx + ux * r * 1.6 - uy * r,
            hy + uy * r * 1.6 + ux * r,
            hx + ux * r,
            hy + uy * r,
        );
        pb.quad_to(
            hx + ux * r * 1.6 + uy * r,
            hy + uy * r * 1.6 - ux * r,
            hx + uy * r,
            hy - ux * r,
        );
        pb.close();
        if let Some(path) = pb.finish() {
            pm.fill_path(
                &path,
                &self.paint_as(rgb, Treatment::Signal),
                FillRule::Winding,
                self.ts,
                None,
            );
            let stroke = Stroke {
                width: 0.8,
                ..Stroke::default()
            };
            pm.stroke_path(&path, &self.paint(INK), &stroke, self.ts, None);
        }
    }

    /// One of the area symbols ([`AREAS`]).
    fn area_symbol(&self, pm: &mut Pixmap, key: &str) {
        const MAG: [u8; 3] = [0xb0, 0x3c, 0x95];
        const LILAC: [u8; 3] = [0xd2, 0x86, 0xc2];
        let anchor = |c: &Canvas, pm: &mut Pixmap| {
            if let Some(ring) = PathBuilder::from_circle(12.0, 5.8, 1.7) {
                c.ring(pm, &ring, MAG, 1.3);
            }
            c.stroke(pm, &[(12.0, 7.5), (12.0, 19.0)], 1.5, MAG);
            c.stroke(pm, &[(8.5, 10.0), (15.5, 10.0)], 1.5, MAG);
            c.stroke(
                pm,
                &[
                    (5.5, 14.5),
                    (7.5, 17.8),
                    (12.0, 19.3),
                    (16.5, 17.8),
                    (18.5, 14.5),
                ],
                1.5,
                MAG,
            );
        };
        let ring = |c: &Canvas, pm: &mut Pixmap| {
            if let Some(r) = PathBuilder::from_circle(12.0, 12.0, 8.0) {
                c.ring(pm, &r, MAG, 1.5);
            }
        };
        match key {
            "ar-anchor" => anchor(self, pm),
            "ar-anchor-no" => {
                anchor(self, pm);
                self.stroke(pm, &[(5.0, 20.0), (19.0, 4.0)], 1.6, MAG);
            }
            "ar-entry-no" => {
                ring(self, pm);
                self.stroke(pm, &[(7.5, 12.0), (16.5, 12.0)], 2.4, MAG);
            }
            "ar-caution" => {
                ring(self, pm);
                self.stroke(pm, &[(12.0, 7.0), (12.0, 13.5)], 2.0, MAG);
                if let Some(dot) = PathBuilder::from_circle(12.0, 16.6, 1.2) {
                    self.fill(pm, &dot, MAG);
                }
            }
            "ar-info" => {
                if let Some(r) = Rect::from_xywh(5.0, 5.0, 14.0, 14.0) {
                    self.ring(pm, &PathBuilder::from_rect(r), MAG, 1.4);
                }
                if let Some(dot) = PathBuilder::from_circle(12.0, 8.6, 1.2) {
                    self.fill(pm, &dot, MAG);
                }
                self.stroke(pm, &[(12.0, 11.0), (12.0, 16.5)], 2.0, MAG);
            }
            // A submarine cable's wave (Chart No. 1 L30, ECDIS), as a line pattern. MapLibre
            // shows the middle of the image as tall as the line (6 px), unscaled: so a small
            // wave inside that band, three periods across the cell (a full-height wave shows
            // as separate slanted dashes).
            "ar-cable-wave" => {
                let pts: Vec<(f32, f32)> = (0..=48)
                    .map(|i| {
                        let x = i as f32 / 2.0;
                        (x, 12.0 - 1.3 * (x / 8.0 * std::f32::consts::TAU).sin())
                    })
                    .collect();
                // Thin and light.
                self.stroke(pm, &pts, 0.9, MAG);
            }
            // Water drawn well past its chart's scale (S-52's overscale pattern).
            "ar-enlarged" => {
                for x in [6.0, 18.0] {
                    self.stroke(pm, &[(x, -2.0), (x, 26.0)], 1.0, GREY);
                }
            }
            "ar-cable" => self.stroke(
                pm,
                &[
                    (4.0, 15.0),
                    (7.0, 9.0),
                    (10.0, 15.0),
                    (13.0, 9.0),
                    (16.0, 15.0),
                    (19.0, 9.0),
                ],
                1.6,
                MAG,
            ),
            "ar-fish" => {
                if let Some(body) =
                    Rect::from_xywh(4.0, 9.0, 11.0, 6.0).and_then(PathBuilder::from_oval)
                {
                    self.ring(pm, &body, MAG, 1.4);
                }
                if let Some(tail) = poly(&[(15.0, 12.0), (20.0, 8.5), (20.0, 15.5)]) {
                    self.ring(pm, &tail, MAG, 1.4);
                }
            }
            "ar-precaution" => {
                if let Some(t) = poly(&[(12.0, 3.5), (20.5, 19.5), (3.5, 19.5)]) {
                    self.ring(pm, &t, MAG, 1.5);
                }
                self.stroke(pm, &[(12.0, 9.0), (12.0, 14.5)], 1.8, MAG);
                if let Some(dot) = PathBuilder::from_circle(12.0, 17.0, 1.0) {
                    self.fill(pm, &dot, MAG);
                }
            }
            "ar-arrow" => {
                // A short head and a long shaft.
                if let Some(a) = poly(&[
                    (12.0, 0.5),
                    (18.0, 7.5),
                    (14.2, 7.5),
                    (14.2, 23.5),
                    (9.8, 23.5),
                    (9.8, 7.5),
                    (6.0, 7.5),
                ]) {
                    self.fill(pm, &a, LILAC);
                    self.ring(pm, &a, MAG, 1.0);
                }
            }
            _ => {}
        }
    }

    /// A polyline in `rgb`.
    fn stroke(&self, pm: &mut Pixmap, points: &[(f32, f32)], width: f32, rgb: [u8; 3]) {
        let mut pb = PathBuilder::new();
        if let Some((&(x, y), rest)) = points.split_first() {
            pb.move_to(x, y);
            for &(x, y) in rest {
                pb.line_to(x, y);
            }
        }
        if let Some(path) = pb.finish() {
            let stroke = Stroke {
                width,
                line_cap: tiny_skia::LineCap::Round,
                line_join: tiny_skia::LineJoin::Round,
                ..Stroke::default()
            };
            pm.stroke_path(&path, &self.paint(rgb), &stroke, self.ts, None);
        }
    }

    /// A circle's outline in `rgb` (a signal colour stays itself at night; ink turns around).
    fn ring(&self, pm: &mut Pixmap, path: &Path, rgb: [u8; 3], width: f32) {
        let stroke = Stroke {
            width,
            ..Stroke::default()
        };
        pm.stroke_path(path, &self.paint(rgb), &stroke, self.ts, None);
    }

    fn fill(&self, pm: &mut Pixmap, path: &Path, colour: [u8; 3]) {
        pm.fill_path(path, &self.paint(colour), FillRule::Winding, self.ts, None);
    }

    fn outline(&self, pm: &mut Pixmap, path: &Path) {
        let stroke = Stroke {
            width: 1.0,
            ..Stroke::default()
        };
        pm.stroke_path(path, &self.paint(INK), &stroke, self.ts, None);
    }

    /// Fill `path` with the mark's colours: one, or several in horizontal bands (top to
    /// bottom, Q4) or vertical stripes (COLPAT 2, Q5); grey if unknown. Then outline it.
    fn coloured(&self, pm: &mut Pixmap, path: &Path, colours: &[u8], pattern: u8) {
        let colours: Vec<[u8; 3]> = if colours.is_empty() {
            vec![GREY]
        } else {
            colours.iter().map(|&c| rgb(c)).collect()
        };
        if let [one] = colours.as_slice() {
            self.fill(pm, path, *one);
        } else if let Some(mut mask) = Mask::new(self.side, self.side) {
            mask.fill_path(path, FillRule::Winding, true, self.ts);
            let b = path.bounds();
            let n = colours.len() as f32;
            for (i, colour) in colours.iter().enumerate() {
                let i = i as f32;
                let rect = if pattern == 2 {
                    let w = b.width() / n;
                    Rect::from_xywh(b.left() + i * w, b.top(), w + 0.5, b.height())
                } else {
                    let h = b.height() / n;
                    Rect::from_xywh(b.left(), b.top() + i * h, b.width(), h + 0.5)
                };
                if let Some(rect) = rect {
                    pm.fill_rect(rect, &self.paint(*colour), self.ts, Some(&mask));
                }
            }
        }
        self.outline(pm, path);
    }

    fn dot(&self, pm: &mut Pixmap, x: f32, y: f32) {
        if let Some(p) = PathBuilder::from_circle(x, y, 1.1) {
            self.fill(pm, &p, INK);
        }
    }

    /// A buoy by its shape (Q20-26), in its colours.
    fn buoy(&self, pm: &mut Pixmap, m: &MarkSymbol) {
        let path = match (m.cat, m.shape) {
            // Conical (nun): a slanted triangle, upright edge on the right.
            (_, 1) => poly(&[(5.0, 17.0), (17.0, 17.0), (17.0, 5.0)]),
            // Can: a slanted parallelogram.
            (_, 2) => poly(&[(5.0, 17.0), (15.0, 17.0), (19.0, 7.0), (9.0, 7.0)]),
            // Pillar, spar: a slanted bar, with a centre dot; not too thin, as most lighted
            // buoys are pillars.
            (_, 4 | 5) => poly(&[(7.5, 19.5), (12.5, 19.5), (16.5, 4.5), (11.5, 4.5)]),
            // Super-buoy: a dark trapezoid with a mast.
            (_, 7) => {
                self.super_buoy(pm);
                return;
            }
            // Spherical, barrel, special purpose without a shape, unknown: a circle.
            _ => PathBuilder::from_circle(12.0, 12.0, 5.5),
        };
        if let Some(path) = path {
            self.coloured(pm, &path, &m.colours, m.pattern);
        }
        if !matches!(m.shape, 1 | 2) {
            self.dot(pm, 12.0, 12.0);
        }
    }

    /// A beacon or daymark: an upright rectangle (a smaller board for a daymark), with a
    /// centre dot on beacons (Q80-82).
    fn beacon(&self, pm: &mut Pixmap, m: &MarkSymbol) {
        let rect = if m.kind == "daymark" {
            Rect::from_xywh(8.0, 8.0, 8.0, 8.0)
        } else {
            Rect::from_xywh(9.0, 6.5, 6.0, 11.0)
        };
        if let Some(rect) = rect {
            let path = PathBuilder::from_rect(rect);
            self.coloured(pm, &path, &m.colours, m.pattern);
            if m.kind != "daymark" {
                self.dot(pm, 12.0, 12.0);
            }
        }
    }

    /// Two yellow cones: N both up, S both down, E base to base, W point to point (Q9,
    /// Q130.3). Taller on a beacon.
    fn cardinal(&self, pm: &mut Pixmap, catcam: u8, beacon: bool) {
        let (up_top, up_bottom) = match catcam {
            1 => (true, true),
            3 => (false, false),
            2 => (true, false),
            4 => (false, true),
            _ => (true, true),
        };
        let (w, h) = if beacon { (9.0, 7.5) } else { (8.0, 6.5) };
        for (top, up) in [(12.0 - h - 0.5, up_top), (12.5, up_bottom)] {
            let (l, r, b) = (12.0 - w / 2.0, 12.0 + w / 2.0, top + h);
            let tri = if up {
                poly(&[(l, b), (r, b), (12.0, top)])
            } else {
                poly(&[(l, top), (r, top), (12.0, b)])
            };
            if let Some(tri) = tri {
                self.fill(pm, &tri, YELLOW);
                self.outline(pm, &tri);
            }
        }
    }

    /// Two red balls, one above the other (Q9, Q82).
    fn two_balls(&self, pm: &mut Pixmap, beacon: bool) {
        let dx = if beacon { 0.0 } else { 2.0 };
        for (x, y) in [(12.0 + dx, 7.5), (12.0 - dx, 16.5)] {
            if let Some(ball) = PathBuilder::from_circle(x, y, 3.6) {
                self.fill(pm, &ball, RED);
                self.outline(pm, &ball);
            }
        }
    }

    /// One red ball with a centre dot (safe water, Q9).
    fn ball(&self, pm: &mut Pixmap) {
        if let Some(ball) = PathBuilder::from_circle(12.0, 12.0, 6.0) {
            self.fill(pm, &ball, RED);
            self.outline(pm, &ball);
        }
        self.dot(pm, 12.0, 12.0);
    }

    /// Installation and mooring buoys: a dark trapezoid with a knob (Q40).
    fn installation(&self, pm: &mut Pixmap) {
        let body = poly(&[(5.5, 17.0), (18.5, 17.0), (15.5, 12.0), (8.5, 12.0)]);
        let knob = PathBuilder::from_circle(12.0, 10.5, 2.2);
        for p in [body, knob].into_iter().flatten() {
            self.fill(pm, &p, INK);
        }
    }

    /// A super-buoy: a dark trapezoid with a mast (Q26).
    fn super_buoy(&self, pm: &mut Pixmap) {
        let body = poly(&[(4.5, 18.0), (19.5, 18.0), (16.5, 12.5), (7.5, 12.5)]);
        let mast = Rect::from_xywh(11.0, 6.0, 2.0, 7.0).map(PathBuilder::from_rect);
        for p in [body, mast].into_iter().flatten() {
            self.fill(pm, &p, INK);
        }
    }
}

fn poly(points: &[(f32, f32)]) -> Option<Path> {
    let mut pb = PathBuilder::new();
    let (&(x0, y0), rest) = points.split_first()?;
    pb.move_to(x0, y0);
    for &(x, y) in rest {
        pb.line_to(x, y);
    }
    pb.close();
    pb.finish()
}

/// The danger symbols (rocks, wrecks, obstructions; Chart No. 1 section K, ECDIS column),
/// always in the sprite. The style picks one from a danger's depth, water level and the
/// depth of the water around it (style.rs, danger_icon).
pub const DANGERS: [&str; 9] = [
    "dg-isolated",
    "dg-obstn",
    "dg-obstn-dries",
    "dg-hazard",
    "dg-hazard-deep",
    "dg-rock-awash",
    "dg-rock-unknown",
    "dg-wreck",
    "dg-wreck-dangerous",
];

/// The light flares (Chart No. 1 P1, ECDIS): red, green, yellow (white and yellow lights)
/// and magenta (other colours), as S-52 colours them. Always in the sprite.
pub const LIGHTS: [&str; 4] = ["lt-red", "lt-green", "lt-yellow", "lt-magenta"];

/// What a mast can hit (Chart No. 1 D23, D26, ECDIS column): an opening bridge's magenta
/// bull's-eye on its span, a pylon, and the magenta starburst of a line that shows well on
/// radar. Always in the sprite.
pub const OVERHEAD: [&str; 3] = ["ov-opening", "ov-pylon", "ov-radar"];

/// Harbour structures as points (Chart No. 1 F20-F21, Q40, ECDIS): a dolphin's bordered square,
/// a deviation dolphin, a mooring buoy. Piles and posts are dots the style draws. Always in the
/// sprite.
pub const STRUCTURES: [&str; 3] = ["st-dolphin", "st-deviation", "st-mooring-buoy"];

/// What an area is, at a point inside it (Chart No. 1 M, N, ECDIS, magenta): an anchorage's
/// anchor, anchoring prohibited, entry prohibited, a caution's "!", information's "i", a cable
/// area, a marine farm's fish, a precautionary area's triangle, a traffic lane's arrow (pointing
/// up: the style turns it to the lane's direction). Always in the sprite.
pub const AREAS: [&str; 11] = [
    "ar-cable-wave",
    "ar-anchor",
    "ar-anchor-no",
    "ar-entry-no",
    "ar-caution",
    "ar-info",
    "ar-cable",
    "ar-fish",
    "ar-precaution",
    "ar-arrow",
    "ar-enlarged",
];

/// The fixed symbol `key` (one of [`DANGERS`], [`LIGHTS`] or [`OVERHEAD`]) in `palette` at
/// `ratio`.
pub fn draw_named(key: &str, palette: Palette, ratio: u32) -> Option<Pixmap> {
    let side = CELL * ratio;
    let mut pm = Pixmap::new(side, side)?;
    let c = Canvas {
        ts: Transform::from_scale(ratio as f32, ratio as f32),
        palette,
        side,
    };
    c.danger(&mut pm, key);
    Some(pm)
}

/// The symbol the style repeats along a line: its whole cell is the pattern.
const PATTERNS: [&str; 2] = ["ar-cable-wave", "ar-enlarged"];

/// How many device pixels are empty on every side of a symbol, as `(left and right, top and
/// bottom)`: the same on opposite sides, so its middle stays on its position.
fn margins(image: &Pixmap) -> (u32, u32) {
    let (w, h) = (image.width(), image.height());
    let (mut across, mut down) = (w / 2, h / 2);
    let mut drawn = false;
    for (i, p) in (0u32..).zip(image.pixels()) {
        if p.alpha() > 0 {
            let (x, y) = (i % w, i / w);
            across = across.min(x).min(w - 1 - x);
            down = down.min(y).min(h - 1 - y);
            drawn = true;
        }
    }
    if drawn { (across, down) } else { (0, 0) }
}

/// A MapLibre sprite sheet: every mark symbol and the danger symbols in a grid, as a PNG,
/// and its index as JSON (`{"<key>": {"x", "y", "width", "height", "pixelRatio"}}`). The index
/// has only the drawn part of each cell: MapLibre leaves out a symbol whose picture meets
/// another's, empty edges included, so whole cells hid buoys with clear water between them (#109).
pub fn sprite(symbols: &[MarkSymbol], palette: Palette, ratio: u32) -> Option<(Vec<u8>, String)> {
    const COLUMNS: u32 = 16;
    let cell = CELL * ratio;
    let mut images: Vec<(String, Pixmap)> = Vec::with_capacity(symbols.len() + DANGERS.len());
    for symbol in symbols {
        images.push((symbol.key(), symbol.draw(palette, ratio)?));
    }
    for key in DANGERS
        .into_iter()
        .chain(LIGHTS)
        .chain(OVERHEAD)
        .chain(STRUCTURES)
        .chain(AREAS)
    {
        images.push((key.to_string(), draw_named(key, palette, ratio)?));
    }
    let count = u32::try_from(images.len()).ok()?.max(1);
    let rows = count.div_ceil(COLUMNS);
    let mut sheet = Pixmap::new(cell * COLUMNS.min(count), cell * rows)?;
    let mut index = serde_json::Map::new();
    for (i, (key, image)) in (0u32..).zip(images) {
        let (x, y) = ((i % COLUMNS) * cell, (i / COLUMNS) * cell);
        sheet.draw_pixmap(
            i32::try_from(x).ok()?,
            i32::try_from(y).ok()?,
            image.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        let (across, down) = if PATTERNS.contains(&key.as_str()) {
            (0, 0)
        } else {
            margins(&image)
        };
        index.insert(
            key,
            serde_json::json!({
                "x": x + across, "y": y + down,
                "width": cell - 2 * across, "height": cell - 2 * down,
                "pixelRatio": ratio
            }),
        );
    }
    let png = sheet.encode_png().ok()?;
    Some((png, serde_json::Value::Object(index).to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(kind: &'static str, cat: &'static str, shape: u8, colours: &[u8]) -> MarkSymbol {
        MarkSymbol {
            kind,
            cat,
            shape,
            colours: colours.to_vec(),
            pattern: 1,
            catcam: 0,
        }
    }

    /// The colour at logical pixel (x, y) of a 1x drawing.
    fn at(pm: &Pixmap, x: u32, y: u32) -> [u8; 4] {
        let c = pm.pixel(x, y).unwrap().demultiply();
        [c.red(), c.green(), c.blue(), c.alpha()]
    }

    #[test]
    fn keys_tell_symbols_apart() {
        let a = mark("buoy", "lateral", 1, &[4]);
        let b = mark("buoy", "lateral", 2, &[4]);
        let c = mark("buoy", "lateral", 1, &[3]);
        assert_ne!(a.key(), b.key());
        assert_ne!(a.key(), c.key());
        assert_eq!(a.key(), "mk-buoy-lateral-1-4-1-0");
    }

    #[test]
    fn a_green_can_is_green_and_centred() {
        let pm = mark("buoy", "lateral", 2, &[4])
            .draw(Palette::Day, 1)
            .unwrap();
        // Inside the parallelogram: green; the corners of the cell: empty.
        let [r, g, b, a] = at(&pm, 12, 12);
        assert!(g > r && g > b && a == 255, "{r} {g} {b} {a}");
        assert_eq!(at(&pm, 0, 0)[3], 0);
        assert_eq!(at(&pm, 23, 23)[3], 0);
    }

    #[test]
    fn junction_buoys_are_banded() {
        // Red-green-red (a preferred channel to starboard): red at the top and bottom of the
        // shape, green in the middle.
        let pm = mark("buoy", "lateral", 2, &[3, 4, 3])
            .draw(Palette::Day, 2)
            .unwrap();
        let mid = at(&pm, 24, 24);
        assert!(mid[1] > mid[0], "middle {mid:?}");
        let top = at(&pm, 30, 17);
        assert!(top[0] > top[1], "top {top:?}");
    }

    #[test]
    fn cardinals_point_their_cones() {
        // North: both cones point up, so the top row of each cone is narrow (yellow only in
        // the middle); south: both point down.
        let north = MarkSymbol {
            catcam: 1,
            ..mark("buoy", "cardinal", 0, &[2, 6])
        };
        let south = MarkSymbol {
            catcam: 3,
            ..mark("buoy", "cardinal", 0, &[6, 2])
        };
        let n = north.draw(Palette::Day, 2).unwrap();
        let s = south.draw(Palette::Day, 2).unwrap();
        // Near the top of the upper cone: well beside a north cone's point (logical 9, 6.5),
        // so empty; well inside a south cone's wide top (11, 6), so yellow.
        assert_eq!(at(&n, 18, 13)[3], 0);
        let [r, g, b, _] = at(&s, 22, 12);
        assert!(r > 200 && g > 150 && b < 80, "{r} {g} {b}");
    }

    #[test]
    fn night_keeps_a_red_buoy_red() {
        let pm = mark("buoy", "lateral", 1, &[3])
            .draw(Palette::Night, 1)
            .unwrap();
        let [r, g, b, _] = at(&pm, 15, 15);
        assert!(r > g && r > b, "{r} {g} {b}");
    }

    #[test]
    fn a_sprite_indexes_every_symbol() {
        let symbols: Vec<MarkSymbol> = (1..=20).map(|s| mark("buoy", "lateral", s, &[3])).collect();
        let (png, json) = sprite(&symbols, Palette::Day, 2).unwrap();
        assert!(png.starts_with(b"\x89PNG"));
        let index: serde_json::Value = serde_json::from_str(&json).unwrap();
        for s in &symbols {
            assert_eq!(index[s.key()]["pixelRatio"], 2);
        }
        // 20 symbols: two rows of a 16-wide grid, 48 pixels each. The danger symbols follow.
        let number = |key: &str, field: &str| index[key][field].as_u64().unwrap();
        assert_eq!(number(&symbols[16].key(), "y") / 48, 1);
        for key in DANGERS
            .into_iter()
            .chain(LIGHTS)
            .chain(OVERHEAD)
            .chain(STRUCTURES)
            .chain(AREAS)
        {
            // In the middle of its cell, so on its position.
            for (at, size) in [("x", "width"), ("y", "height")] {
                let (at, size) = (number(key, at), number(key, size));
                assert!(size > 0 && size <= 48, "{key}");
                assert_eq!(at % 48 * 2 + size, 48, "{key}");
            }
        }
        for pattern in PATTERNS {
            assert_eq!(number(pattern, "width"), 48);
        }
        // Empty edges would keep buoys further apart than they look.
        assert!(number(&symbols[0].key(), "width") <= 2 * 18);
    }

    #[test]
    fn the_isolated_danger_is_magenta() {
        let pm = draw_named("dg-isolated", Palette::Day, 1).unwrap();
        // Inside the octagon, off the cross: magenta.
        let [r, g, b, a] = at(&pm, 12, 6);
        assert!(r > 150 && b > 100 && g < 100 && a == 255, "{r} {g} {b} {a}");
        // Every danger symbol draws something.
        for key in DANGERS
            .into_iter()
            .chain(LIGHTS)
            .chain(OVERHEAD)
            .chain(STRUCTURES)
            .chain(AREAS)
        {
            let pm = draw_named(key, Palette::Night, 2).unwrap();
            assert!(pm.pixels().iter().any(|p| p.alpha() > 0), "{key}");
        }
    }

    #[test]
    fn a_light_flares_to_the_lower_right() {
        let pm = draw_named("lt-green", Palette::Day, 1).unwrap();
        // The head (lower right) is green; the upper left is empty.
        let [r, g, b, a] = at(&pm, 18, 18);
        assert!(g > r && g > b && a == 255, "{r} {g} {b} {a}");
        assert_eq!(at(&pm, 6, 6)[3], 0);
    }

    #[test]
    fn every_kind_draws() {
        for (kind, cat, shape) in [
            ("buoy", "lateral", 0),
            ("buoy", "lateral", 7),
            ("buoy", "special", 4),
            ("buoy", "installation", 0),
            ("buoy", "isolated_danger", 0),
            ("buoy", "safe_water", 3),
            ("beacon", "lateral", 0),
            ("beacon", "cardinal", 0),
            ("daymark", "daymark", 0),
        ] {
            for p in [Palette::Day, Palette::Dusk, Palette::Night] {
                assert!(
                    mark(kind, cat, shape, &[]).draw(p, 2).is_some(),
                    "{kind} {cat}"
                );
            }
        }
    }
}
