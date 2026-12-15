//! Writing a GPX 1.1 file, by hand: the format is small, and this keeps the output stable (the
//! same data always gives the same text, which the fuzz target checks).

use std::fmt::Write as _;

use crate::{Gpx, Point, format_time};

/// The file's text, GPX 1.1, with OpenWater as its creator.
pub fn write(gpx: &Gpx) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <gpx version=\"1.1\" creator=\"OpenWater Chartplotter\" \
         xmlns=\"http://www.topografix.com/GPX/1/1\">\n",
    );
    // GPX's order inside metadata: name, then time.
    let time = gpx.time.and_then(format_time);
    if gpx.name.is_some() || time.is_some() {
        out.push_str("  <metadata>");
        if let Some(name) = &gpx.name {
            let _ = write!(out, "<name>{}</name>", escape(name));
        }
        if let Some(t) = time {
            let _ = write!(out, "<time>{t}</time>");
        }
        out.push_str("</metadata>\n");
    }
    for p in &gpx.waypoints {
        point(&mut out, "wpt", p, 1);
    }
    for r in &gpx.routes {
        out.push_str("  <rte>\n");
        field(&mut out, "name", r.name.as_deref(), 2);
        field(&mut out, "desc", r.desc.as_deref(), 2);
        for p in &r.points {
            point(&mut out, "rtept", p, 2);
        }
        out.push_str("  </rte>\n");
    }
    for t in &gpx.tracks {
        out.push_str("  <trk>\n");
        field(&mut out, "name", t.name.as_deref(), 2);
        field(&mut out, "desc", t.desc.as_deref(), 2);
        for s in t.segments.iter().filter(|s| !s.is_empty()) {
            out.push_str("    <trkseg>\n");
            for p in s {
                point(&mut out, "trkpt", p, 3);
            }
            out.push_str("    </trkseg>\n");
        }
        out.push_str("  </trk>\n");
    }
    out.push_str("</gpx>\n");
    out
}

/// One point, in GPX's order for `wptType` (time, name, desc, sym, type).
/// A point without a real position (NaN or infinite) is left out: other apps refuse a file
/// with `lat="NaN"`.
fn point(out: &mut String, tag: &str, p: &Point, depth: usize) {
    if !(p.lat.is_finite() && p.lon.is_finite()) {
        return;
    }
    let pad = "  ".repeat(depth);
    // Seven decimals: about a centimetre, more than any GPS gives.
    let _ = write!(out, "{pad}<{tag} lat=\"{:.7}\" lon=\"{:.7}\"", p.lat, p.lon);
    let time = p.time.and_then(format_time);
    if time.is_none() && p.name.is_none() && p.desc.is_none() && p.sym.is_none() && p.kind.is_none()
    {
        out.push_str("/>\n");
        return;
    }
    out.push_str(">\n");
    let inner = depth.saturating_add(1);
    field(out, "time", time.as_deref(), inner);
    field(out, "name", p.name.as_deref(), inner);
    field(out, "desc", p.desc.as_deref(), inner);
    field(out, "sym", p.sym.as_deref(), inner);
    field(out, "type", p.kind.as_deref(), inner);
    let _ = writeln!(out, "{pad}</{tag}>");
}

fn field(out: &mut String, tag: &str, value: Option<&str>, depth: usize) {
    if let Some(v) = value {
        let _ = writeln!(out, "{}<{tag}>{}</{tag}>", "  ".repeat(depth), escape(v));
    }
}

/// Text made safe inside an element: the XML specials escaped, and the control characters XML
/// 1.0 can't hold at all left out (a tab and a newline are kept).
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' => out.push(c),
            c if c.is_control() || c == '\u{fffe}' || c == '\u{ffff}' => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Route, Track, read};

    fn sample() -> Gpx {
        let p = |lat, lon| Point {
            lat,
            lon,
            ..Point::default()
        };
        Gpx {
            name: Some("Saturday <sail>".into()),
            time: Some(1_794_075_900.0),
            waypoints: vec![Point {
                time: Some(1_794_075_900.0),
                name: Some("Fish & chips".into()),
                sym: Some("Fishing Area".into()),
                kind: Some("fish".into()),
                ..p(47.7, -122.4)
            }],
            routes: vec![Route {
                name: Some("To Port Madison".into()),
                desc: None,
                points: vec![p(47.68, -122.41), p(47.7, -122.5)],
            }],
            tracks: vec![Track {
                name: Some("Track".into()),
                desc: Some("A good day".into()),
                segments: vec![vec![p(47.68, -122.41), p(47.69, -122.42)], vec![]],
            }],
        }
    }

    #[test]
    fn what_is_written_reads_back_the_same() {
        let g = sample();
        let back = read(&write(&g)).unwrap();
        assert_eq!((back.name.clone(), back.time), (g.name.clone(), g.time));
        assert_eq!(back.waypoints, g.waypoints);
        assert_eq!(back.routes, g.routes);
        assert_eq!(
            back.tracks[0].segments.len(),
            1,
            "the empty segment isn't written"
        );
        assert_eq!(back.tracks[0].desc.as_deref(), Some("A good day"));
    }

    #[test]
    fn a_point_without_a_position_is_left_out() {
        let g = Gpx {
            waypoints: vec![
                Point {
                    lat: f64::NAN,
                    lon: 1.0,
                    ..Point::default()
                },
                Point {
                    lat: 1.0,
                    lon: f64::INFINITY,
                    ..Point::default()
                },
            ],
            ..Gpx::default()
        };
        assert!(!write(&g).contains("<wpt"));
    }

    #[test]
    fn control_characters_are_left_out() {
        let g = Gpx {
            name: Some("a\u{1}b".into()),
            ..Gpx::default()
        };
        assert_eq!(read(&write(&g)).unwrap().name.as_deref(), Some("ab"));
    }

    proptest::proptest! {
        // Any names and positions: what's written always reads, and once read back (names
        // trimmed, positions to seven decimals), writing and reading changes nothing more.
        #[test]
        fn writing_is_stable(name in ".{0,40}", lat in -90.0f64..=90.0, lon in -180.0f64..=180.0) {
            let g = Gpx {
                waypoints: vec![Point { lat, lon, name: Some(name), ..Point::default() }],
                ..Gpx::default()
            };
            let settled = write(&read(&write(&g)).unwrap());
            proptest::prop_assert_eq!(write(&read(&settled).unwrap()), settled);
        }
    }
}
