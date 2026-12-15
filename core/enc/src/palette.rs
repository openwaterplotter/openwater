//! Day, dusk and night colours (FR-CHT-005). The day colours are the design; dusk and night
//! are worked out from them, so every colour anywhere (chart, world map, own-ship, the app's
//! own screens) has all three and none can be forgotten.
//!
//! How: in OKLab (a colour space where equal steps look equal), dusk and night **turn
//! lightness around**: the pale sea and land of a day chart become dark, and the dark lines,
//! soundings and text become light, so what stood out still stands out. Hue stays, so blue
//! is still water and red is still red. Night is also kept dim (nothing brighter than about
//! 22 % of white, less after the shift to red) and shifted towards red, which disturbs night vision least.
//!
//! Some colours are already dark surfaces or accents (the app's navigation rail, its orange
//! buttons): turning those around would make a dark rail light. They get [`Treatment::Keep`]:
//! the same lightness, only dimmed.
//!
//! [`Palette::Dark`] is dark mode's, for the app's own screens while the chart stays in its day
//! colours: dusk's dark backgrounds with brighter text, as it's used in daylight too.
//!
//! The rules are ours, after the ideas in S-52 (dark backgrounds at dusk and night, low
//! luminance at night), not its colour tables (Q15).

use std::str::FromStr;

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Palette {
    Day,
    Dusk,
    Night,
    /// Dark mode: the app's own screens only, never the chart. Not a value of the boat's
    /// display.palette setting.
    Dark,
}

impl FromStr for Palette {
    type Err = ();
    /// The settings' ids: "day", "dusk", "night"; and "dark", for dark mode.
    fn from_str(s: &str) -> Result<Self, ()> {
        match s {
            "day" => Ok(Palette::Day),
            "dusk" => Ok(Palette::Dusk),
            "night" => Ok(Palette::Night),
            "dark" => Ok(Palette::Dark),
            _ => Err(()),
        }
    }
}

/// How a day colour becomes a dusk or night one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Treatment {
    /// Lightness turned around: for the chart and for light backgrounds and their text.
    Invert,
    /// Lightness kept, only dimmed: for dark surfaces and accents.
    Keep,
    /// Colours that are the message (a red or green buoy, a yellow cardinal): hue and colour
    /// kept in full, no shift to red (it would turn green to brown), dimmed less than `Keep`.
    /// Brightness dims the whole screen on top. Only for small symbols.
    Signal,
}

/// The rules for one palette.
struct Rule {
    /// Lightness range that inverted colours are put into (OKLab L, 0 black .. 1 white).
    dark: f32,
    light: f32,
    /// Below 1, mid-tones of inverted colours are lifted (grey text stays readable when the
    /// range is narrow): the inverted lightness is raised to this power.
    lift: f32,
    /// Kept colours' lightness is multiplied by this.
    keep: f32,
    /// Signal colours' lightness is multiplied by this.
    signal: f32,
    /// How much colour (chroma) stays.
    chroma: f32,
    /// Green and blue are multiplied by these (in linear light): the shift to red.
    green: f32,
    blue: f32,
}

fn rule(p: Palette) -> Option<Rule> {
    match p {
        Palette::Day => None,
        Palette::Dusk => Some(Rule {
            dark: 0.17,
            light: 0.82,
            lift: 1.0,
            keep: 0.8,
            signal: 0.9,
            chroma: 0.85,
            green: 1.0,
            blue: 1.0,
        }),
        // OKLab L 0.6 is ~22 % of white's luminance (L cubed), before the shift to red; Brightness goes lower.
        Palette::Night => Some(Rule {
            dark: 0.02,
            light: 0.6,
            lift: 0.55,
            keep: 0.5,
            signal: 0.8,
            chroma: 0.7,
            green: 0.6,
            blue: 0.4,
        }),
        // On a card, text is about 11:1 and secondary text about 6:1 or more (dusk's: 6.7:1 and
        // 3.6:1). Accents keep their lightness.
        Palette::Dark => Some(Rule {
            dark: 0.2,
            light: 0.96,
            lift: 0.7,
            keep: 1.0,
            signal: 1.0,
            chroma: 0.9,
            green: 1.0,
            blue: 1.0,
        }),
    }
}

/// `rgb` (0-255 each) in palette `p`.
pub fn convert(rgb: [u8; 3], p: Palette, t: Treatment) -> [u8; 3] {
    let Some(r) = rule(p) else { return rgb };
    let [l, a, b] = oklab(rgb.map(|c| to_linear(f32::from(c) / 255.0)));
    let l = match t {
        Treatment::Invert => r.dark + (1.0 - l).clamp(0.0, 1.0).powf(r.lift) * (r.light - r.dark),
        Treatment::Keep => l * r.keep,
        Treatment::Signal => l * r.signal,
    };
    if t == Treatment::Signal {
        let lin = in_gamut(l, a, b);
        return lin.map(|c| (from_linear(c.clamp(0.0, 1.0)) * 255.0).round() as u8);
    }
    let lin = in_gamut(l, a * r.chroma, b * r.chroma);
    let shifted = [lin[0], lin[1] * r.green, lin[2] * r.blue];
    shifted.map(|c| (from_linear(c.clamp(0.0, 1.0)) * 255.0).round() as u8)
}

/// A CSS colour as MapLibre styles write them ("#rgb", "#rrggbb", "#rrggbbaa", "rgb(...)",
/// "rgba(...)") in palette `p`, inverted; `None` if it isn't one of those.
pub fn css(colour: &str, p: Palette) -> Option<String> {
    let (rgb, alpha) = parse_css(colour)?;
    let [r, g, b] = convert(rgb, p, Treatment::Invert);
    Some(match alpha {
        None => format!("#{r:02x}{g:02x}{b:02x}"),
        Some(a) => format!("rgba({r}, {g}, {b}, {a})"),
    })
}

/// A whole MapLibre style in palette `p`: every colour in every layer's paint properties
/// (including inside expressions, e.g. the depth-area colours), inverted. In dark mode the
/// chart stays in its day colours.
pub fn style(style: &mut Value, p: Palette) {
    if matches!(p, Palette::Day | Palette::Dark) {
        return;
    }
    let Some(layers) = style.get_mut("layers").and_then(Value::as_array_mut) else {
        return;
    };
    for layer in layers {
        let Some(paint) = layer.get_mut("paint").and_then(Value::as_object_mut) else {
            continue;
        };
        for (key, value) in paint.iter_mut() {
            if key.ends_with("-color") {
                colours_in(value, p);
            }
        }
    }
}

fn colours_in(v: &mut Value, p: Palette) {
    match v {
        Value::String(s) => {
            if let Some(c) = css(s, p) {
                *s = c;
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|i| colours_in(i, p)),
        _ => {}
    }
}

fn parse_css(s: &str) -> Option<([u8; 3], Option<f32>)> {
    let s = s.trim();
    if let Some(hex) = s.strip_prefix('#') {
        let digits: Vec<u8> = hex
            .chars()
            .map(|c| c.to_digit(16).and_then(|d| u8::try_from(d).ok()))
            .collect::<Option<_>>()?;
        return match digits.as_slice() {
            [r, g, b] => Some(([r * 17, g * 17, b * 17], None)),
            [r1, r2, g1, g2, b1, b2] => Some(([r1 * 16 + r2, g1 * 16 + g2, b1 * 16 + b2], None)),
            [r1, r2, g1, g2, b1, b2, a1, a2] => Some((
                [r1 * 16 + r2, g1 * 16 + g2, b1 * 16 + b2],
                Some(f32::from(a1 * 16 + a2) / 255.0),
            )),
            _ => None,
        };
    }
    let inner = s
        .strip_prefix("rgba(")
        .or_else(|| s.strip_prefix("rgb("))?
        .strip_suffix(')')?;
    let parts: Vec<f32> = inner
        .split(',')
        .map(|x| x.trim().parse().ok())
        .collect::<Option<_>>()?;
    let channel = |x: f32| x.clamp(0.0, 255.0).round() as u8;
    match parts.as_slice() {
        [r, g, b] => Some(([channel(*r), channel(*g), channel(*b)], None)),
        [r, g, b, a] => Some((
            [channel(*r), channel(*g), channel(*b)],
            Some(a.clamp(0.0, 1.0)),
        )),
        _ => None,
    }
}

// ---- sRGB <-> OKLab (Björn Ottosson's published matrices, public domain) ----

fn to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn from_linear(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn oklab([r, g, b]: [f32; 3]) -> [f32; 3] {
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn linear_rgb(l: f32, a: f32, b: f32) -> [f32; 3] {
    let l_ = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m_ = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s_ = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * l_ - 3.307_711_6 * m_ + 0.230_969_94 * s_,
        -1.268_438 * l_ + 2.609_757_4 * m_ - 0.341_319_38 * s_,
        -0.004_196_086_3 * l_ - 0.703_418_6 * m_ + 1.707_614_7 * s_,
    ]
}

/// Linear RGB for an OKLab colour, with less colour if it would fall outside what a screen
/// can show (so a too-strong colour turns greyer rather than changing hue).
fn in_gamut(l: f32, a: f32, b: f32) -> [f32; 3] {
    let mut k = 1.0;
    for _ in 0..12 {
        let rgb = linear_rgb(l, a * k, b * k);
        if rgb.iter().all(|c| (-0.001..=1.001).contains(c)) {
            return rgb;
        }
        k *= 0.8;
    }
    linear_rgb(l, 0.0, 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn lightness(rgb: [u8; 3]) -> f32 {
        oklab(rgb.map(|c| to_linear(f32::from(c) / 255.0)))[0]
    }
    fn hex(s: &str) -> [u8; 3] {
        parse_css(s).unwrap().0
    }

    #[test]
    fn day_is_the_design() {
        assert_eq!(
            convert([12, 200, 99], Palette::Day, Treatment::Invert),
            [12, 200, 99]
        );
        assert_eq!(css("#a3c99c", Palette::Day).unwrap(), "#a3c99c");
    }

    #[test]
    fn oklab_round_trips() {
        for rgb in [
            [0, 0, 0],
            [255, 255, 255],
            [234, 88, 12],
            [30, 42, 51],
            [134, 182, 224],
        ] {
            let [l, a, b] = oklab(rgb.map(|c| to_linear(f32::from(c) / 255.0)));
            let back =
                linear_rgb(l, a, b).map(|c| (from_linear(c.clamp(0.0, 1.0)) * 255.0).round() as u8);
            assert_eq!(back, rgb);
        }
    }

    #[test]
    fn dusk_and_night_turn_a_day_chart_dark() {
        let deep_water = hex("#f4f8fb");
        let sounding = hex("#111418");
        for p in [Palette::Dusk, Palette::Night] {
            let sea = convert(deep_water, p, Treatment::Invert);
            let text = convert(sounding, p, Treatment::Invert);
            assert!(lightness(sea) < 0.25, "{p:?} sea {sea:?}");
            // Soundings stay readable: lighter than the sea by a clear margin.
            assert!(
                lightness(text) - lightness(sea) > 0.3,
                "{p:?} {text:?} on {sea:?}"
            );
        }
    }

    #[test]
    fn night_is_dim_and_red() {
        // Nothing brighter than OKLab L 0.6, whatever it was by day.
        for c in [
            "#ffffff", "#000000", "#f2c200", "#1f8a3a", "#86b6e0", "#ea580c",
        ] {
            for t in [Treatment::Invert, Treatment::Keep] {
                let n = convert(hex(c), Palette::Night, t);
                assert!(lightness(n) <= 0.61, "{c} {t:?} -> {n:?}");
            }
        }
        // White text by day turns to dim text by night, more red than blue.
        let [r, g, b] = convert(hex("#000000"), Palette::Night, Treatment::Invert);
        assert!(r > g && g > b, "{r} {g} {b}");
    }

    #[test]
    fn signal_colours_stay_recognisable_at_night() {
        // A green buoy stays clearly green and a red one red; yellow stays yellow, not brown.
        let [r, g, b] = convert(hex("#1f8a3a"), Palette::Night, Treatment::Signal);
        assert!(g > r + 30 && g > b + 30, "green {r} {g} {b}");
        let [r, g, b] = convert(hex("#d12d2d"), Palette::Night, Treatment::Signal);
        assert!(r > g + 60 && r > b + 60, "red {r} {g} {b}");
        let [r, g, b] = convert(hex("#f2c200"), Palette::Night, Treatment::Signal);
        assert!(r > 150 && g > 110 && b < 60, "yellow {r} {g} {b}");
    }

    #[test]
    fn hue_survives() {
        // A red light is still red, a green one still green, water still blue.
        let [r, g, b] = convert(hex("#d12d2d"), Palette::Dusk, Treatment::Invert);
        assert!(r > g && r > b);
        let [r, g, b] = convert(hex("#1f8a3a"), Palette::Dusk, Treatment::Invert);
        assert!(g > r && g > b);
        let [r, g, b] = convert(hex("#86b6e0"), Palette::Dusk, Treatment::Invert);
        assert!(b > r && b > g);
    }

    #[test]
    fn kept_colours_stay_dark_or_bright() {
        // The dark navigation rail stays dark; the orange accent stays orange-bright.
        let rail = convert(hex("#1e2a33"), Palette::Dusk, Treatment::Keep);
        assert!(lightness(rail) < lightness(hex("#1e2a33")));
        let orange = convert(hex("#ea580c"), Palette::Dusk, Treatment::Keep);
        assert!(lightness(orange) > 0.5);
    }

    /// WCAG's contrast ratio.
    fn contrast(a: [u8; 3], b: [u8; 3]) -> f32 {
        let luminance = |rgb: [u8; 3]| {
            let [r, g, b] = rgb.map(|c| to_linear(f32::from(c) / 255.0));
            0.2126 * r + 0.7152 * g + 0.0722 * b
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn dark_mode_text_is_easy_to_read() {
        let dark = |c| convert(hex(c), Palette::Dark, Treatment::Invert);
        let card = dark("#ffffff");
        assert!(lightness(card) < 0.25, "{card:?}");
        // The app's text, its secondary texts, and accents written as text (the route's blue,
        // the current's, the alarm red).
        for (c, least) in [
            ("#141a21", 10.0),
            ("#4a5560", 6.5),
            ("#5b6670", 5.5),
            ("#1d4ed8", 5.5),
            ("#1d4f91", 5.5),
            ("#b42318", 5.5),
        ] {
            let ratio = contrast(dark(c), card);
            assert!(ratio >= least, "{c}: {ratio}");
        }
        // White on the buttons and the alarm stays readable: both are kept.
        let keep = |c| convert(hex(c), Palette::Dark, Treatment::Keep);
        for c in ["#1d4ed8", "#b42318"] {
            assert!(contrast(keep("#ffffff"), keep(c)) >= 4.5, "{c}");
        }
    }

    #[test]
    fn dark_mode_leaves_the_chart_alone() {
        let day = json!({ "layers": [
            { "id": "bg", "type": "background", "paint": { "background-color": "#ffffff" } }
        ] });
        let mut s = day.clone();
        style(&mut s, "dark".parse().unwrap());
        assert_eq!(s, day);
    }

    #[test]
    fn css_forms() {
        assert_eq!(parse_css("#fff"), Some(([255, 255, 255], None)));
        assert_eq!(parse_css("rgb(1, 2, 3)"), Some(([1, 2, 3], None)));
        assert_eq!(parse_css(" rgba(1,2,3,0.5) "), Some(([1, 2, 3], Some(0.5))));
        assert_eq!(parse_css("#11223380").unwrap().1, Some(128.0 / 255.0));
        for not in [
            "get",
            "drval1",
            "#12",
            "#ggg",
            "rgb(1,2)",
            "",
            "hsl(1,2%,3%)",
        ] {
            assert_eq!(parse_css(not), None, "{not}");
        }
        assert!(
            css("rgba(255,255,255,0.4)", Palette::Night)
                .unwrap()
                .ends_with(", 0.4)")
        );
    }

    #[test]
    fn a_style_is_repainted_inside_expressions_only_in_colours() {
        let mut s = json!({
            "layers": [
                { "id": "bg", "type": "background", "paint": { "background-color": "#ffffff" } },
                { "id": "depare", "type": "fill", "paint": {
                    "fill-color": ["case", ["<", ["get", "drval1"], 5], "#86b6e0", "#f4f8fb"],
                    "fill-opacity": 0.5 } },
                { "id": "names", "type": "symbol", "layout": { "text-field": "#ffffff" } }
            ]
        });
        style(&mut s, Palette::Night);
        assert_ne!(s["layers"][0]["paint"]["background-color"], "#ffffff");
        let fill = &s["layers"][1]["paint"]["fill-color"];
        assert_eq!(fill[1], json!(["<", ["get", "drval1"], 5]));
        assert_ne!(fill[2], "#86b6e0");
        assert_eq!(s["layers"][1]["paint"]["fill-opacity"], 0.5);
        // Only paint colours: a text field that happens to look like one is left alone.
        assert_eq!(s["layers"][2]["layout"]["text-field"], "#ffffff");
    }

    #[test]
    fn convert_never_panics() {
        for r in (0..=255).step_by(15) {
            for g in (0..=255).step_by(15) {
                for b in (0..=255).step_by(15) {
                    for p in [Palette::Dusk, Palette::Night, Palette::Dark] {
                        for t in [Treatment::Invert, Treatment::Keep] {
                            convert([r, g, b], p, t);
                        }
                    }
                }
            }
        }
    }
}
