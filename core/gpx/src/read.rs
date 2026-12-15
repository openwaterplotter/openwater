//! Reading a GPX file: a walk over the XML's events with a stack of the open elements, so a
//! `name` is only taken where it belongs (a point's, a route's, a track's, the file's), and one
//! inside an extension is left alone.

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::{Error, Gpx, Point, Route, Track, parse_time};

/// The longest name or description kept, in characters; the rest is cut off.
const LONGEST_TEXT: usize = 1000;

/// Read a GPX file (1.0 or 1.1). Points with no usable position are left out.
pub fn read(text: &str) -> Result<Gpx, Error> {
    let mut reader = Reader::from_str(text);
    let mut state = State::default();
    let mut text = String::new();
    loop {
        let event = reader.read_event().map_err(|e| Error::Xml(e.to_string()))?;
        match event {
            Event::Start(e) => {
                state.open(&e)?;
                text.clear();
            }
            // An element with nothing inside (a point with no name, say): opened and closed.
            Event::Empty(e) => {
                state.open(&e)?;
                text.clear();
                state.close("");
            }
            Event::Text(t) => text.push_str(&t.xml10_content()),
            Event::CData(t) => text.push_str(&t.into_inner()),
            // Entities such as &amp; come as their own events in quick-xml 0.42.
            Event::GeneralRef(r) => text.push_str(&entity(&r.into_inner())),
            Event::End(_) => state.close(std::mem::take(&mut text).trim()),
            Event::Eof => break,
            _ => {}
        }
    }
    if state.seen_gpx {
        Ok(state.gpx)
    } else {
        Err(Error::NotGpx)
    }
}

/// What the reader has so far, and where in the file it is.
#[derive(Default)]
struct State {
    gpx: Gpx,
    /// The elements open now, by local name (any namespace prefix dropped).
    path: Vec<String>,
    /// The point, route, track and track segment being read.
    point: Option<Point>,
    route: Option<Route>,
    track: Option<Track>,
    segment: Option<Vec<Point>>,
    seen_gpx: bool,
}

/// An element's name without its namespace prefix ("gpx:wpt" → "wpt").
fn local(e: &BytesStart) -> String {
    e.local_name().as_ref().to_string()
}

/// The text an entity stands for: the five XML ones, and numbered characters ("#233", "#xE9").
fn entity(name: &str) -> String {
    let c = match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => name.strip_prefix('#').and_then(|n| {
            let code = match n.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok(),
                None => n.parse().ok(),
            };
            code.and_then(char::from_u32)
        }),
    };
    c.map(String::from).unwrap_or_default()
}

/// A point's position from its `lat` and `lon` attributes; None if missing or not on the earth.
fn position(e: &BytesStart) -> Option<(f64, f64)> {
    let (mut lat, mut lon) = (None, None);
    for a in e.attributes().flatten() {
        let value = a.value.trim().parse::<f64>().ok();
        match a.key.local_name().as_ref() {
            "lat" => lat = value,
            "lon" => lon = value,
            _ => {}
        }
    }
    let (lat, lon) = (lat?, lon?);
    (lat.is_finite() && lon.is_finite() && lat.abs() <= 90.0 && lon.abs() <= 180.0)
        .then_some((lat, lon))
}

impl State {
    /// Whether the innermost open element is `name`.
    fn at(&self, name: &str) -> bool {
        self.path.last().map(String::as_str) == Some(name)
    }

    /// An element starts: begin what it holds. Points only count in their proper place.
    fn open(&mut self, e: &BytesStart) -> Result<(), Error> {
        let name = local(e);
        if self.path.is_empty() {
            if name != "gpx" {
                return Err(Error::NotGpx);
            }
            self.seen_gpx = true;
        }
        match name.as_str() {
            "wpt" if self.at("gpx") => self.point = new_point(e),
            "rte" if self.at("gpx") => self.route = Some(Route::default()),
            "rtept" if self.at("rte") && self.route.is_some() => self.point = new_point(e),
            "trk" if self.at("gpx") => self.track = Some(Track::default()),
            "trkseg" if self.at("trk") && self.track.is_some() => {
                self.segment = Some(Vec::new());
            }
            "trkpt" if self.at("trkseg") && self.segment.is_some() => self.point = new_point(e),
            _ => {}
        }
        self.path.push(name);
        Ok(())
    }

    /// An element ends: file away what it held. `value` is its text.
    fn close(&mut self, value: &str) {
        let Some(name) = self.path.pop() else { return };
        let in_point = self.at("wpt") || self.at("rtept") || self.at("trkpt");
        let file_level = self.at("metadata") || self.at("gpx");
        match name.as_str() {
            // A point's own fields.
            "name" | "desc" | "sym" | "type" | "time" if in_point => {
                if let Some(p) = self.point.as_mut() {
                    match name.as_str() {
                        "name" => p.name = kept(value),
                        "desc" => p.desc = kept(value),
                        "sym" => p.sym = kept(value),
                        "type" => p.kind = kept(value),
                        _ => p.time = parse_time(value),
                    }
                }
            }
            // A route's or a track's, and the file's.
            "name" | "desc" if self.at("rte") => {
                if let Some(r) = self.route.as_mut() {
                    if name == "name" {
                        r.name = kept(value);
                    } else {
                        r.desc = kept(value);
                    }
                }
            }
            "name" | "desc" if self.at("trk") => {
                if let Some(t) = self.track.as_mut() {
                    if name == "name" {
                        t.name = kept(value);
                    } else {
                        t.desc = kept(value);
                    }
                }
            }
            // The file's: in its `metadata` (GPX 1.1), or right under `gpx` (GPX 1.0 has no
            // `metadata`).
            "name" if file_level => self.gpx.name = kept(value),
            "time" if file_level => self.gpx.time = parse_time(value),
            // The things themselves, once whole.
            "wpt" if self.at("gpx") => self.gpx.waypoints.extend(self.point.take()),
            "rtept" if self.at("rte") => {
                if let (Some(r), Some(p)) = (self.route.as_mut(), self.point.take()) {
                    r.points.push(p);
                }
            }
            "trkpt" if self.at("trkseg") => {
                if let (Some(s), Some(p)) = (self.segment.as_mut(), self.point.take()) {
                    s.push(p);
                }
            }
            "trkseg" if self.at("trk") => {
                if let (Some(t), Some(s)) = (self.track.as_mut(), self.segment.take())
                    && !s.is_empty()
                {
                    t.segments.push(s);
                }
            }
            "rte" if self.at("gpx") => self.gpx.routes.extend(self.route.take()),
            "trk" if self.at("gpx") => self.gpx.tracks.extend(self.track.take()),
            _ => {}
        }
    }
}

fn new_point(e: &BytesStart) -> Option<Point> {
    position(e).map(|(lat, lon)| Point {
        lat,
        lon,
        ..Point::default()
    })
}

/// Text cut to [`LONGEST_TEXT`] characters; None when empty.
fn kept(value: &str) -> Option<String> {
    (!value.is_empty()).then(|| value.chars().take(LONGEST_TEXT).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<gpx version="1.1" creator="test" xmlns="http://www.topografix.com/GPX/1/1">
  <metadata><name>Weekend</name></metadata>
  <wpt lat="47.7" lon="-122.4">
    <time>2026-11-07T18:25:00Z</time>
    <name>Good &amp; deep</name>
    <sym>Fishing Area</sym>
    <type>fish</type>
    <extensions><x:name xmlns:x="urn:x">not this</x:name></extensions>
  </wpt>
  <wpt lat="200" lon="0"><name>off the earth</name></wpt>
  <wpt lat="47.8" lon="-122.5"/>
  <rte>
    <name>To Port Madison</name>
    <rtept lat="47.68" lon="-122.41"/>
    <rtept lat="47.70" lon="-122.50"><name>Point &#233;</name></rtept>
  </rte>
  <trk>
    <name>Saturday</name>
    <trkseg>
      <trkpt lat="47.68" lon="-122.41"><time>2026-11-07T18:25:00Z</time></trkpt>
      <trkpt lat="47.69" lon="-122.42"><time>2026-11-07T18:25:10Z</time></trkpt>
    </trkseg>
    <trkseg></trkseg>
  </trk>
</gpx>"#;

    #[test]
    fn a_file_reads_with_its_markers_routes_and_tracks() {
        let g = read(SAMPLE).unwrap();
        assert_eq!(g.name.as_deref(), Some("Weekend"));
        assert_eq!(g.waypoints.len(), 2, "the one off the earth is left out");
        let w = &g.waypoints[0];
        assert_eq!((w.lat, w.lon), (47.7, -122.4));
        assert_eq!(
            w.name.as_deref(),
            Some("Good & deep"),
            "not the extension's name"
        );
        assert_eq!(w.sym.as_deref(), Some("Fishing Area"));
        assert_eq!(w.kind.as_deref(), Some("fish"));
        assert_eq!(w.time, Some(1_794_075_900.0));
        assert_eq!(g.routes[0].name.as_deref(), Some("To Port Madison"));
        assert_eq!(g.routes[0].points.len(), 2);
        assert_eq!(g.routes[0].points[1].name.as_deref(), Some("Point é"));
        assert_eq!(g.tracks[0].name.as_deref(), Some("Saturday"));
        assert_eq!(
            g.tracks[0].segments.len(),
            1,
            "the empty segment is left out"
        );
        assert_eq!(g.tracks[0].segments[0][1].time, Some(1_794_075_910.0));
    }

    /// GPX 1.0, as older plotters write it: the file's name and time right under `gpx`, and
    /// fields 1.1 dropped (`course`, `speed`), which are left alone.
    const SAMPLE_1_0: &str = r#"<?xml version="1.0"?>
<gpx version="1.0" creator="an older plotter" xmlns="http://www.topografix.com/GPX/1/0">
  <name>Saturday's trip</name>
  <desc>Out and back</desc>
  <time>2026-11-07T18:00:00Z</time>
  <wpt lat="47.7" lon="-122.4"><name>Anchorage</name></wpt>
  <trk>
    <name>Saturday</name>
    <trkseg>
      <trkpt lat="47.68" lon="-122.41">
        <time>2026-11-07T18:25:00Z</time><course>271.5</course><speed>2.5</speed>
      </trkpt>
    </trkseg>
  </trk>
</gpx>"#;

    #[test]
    fn a_gpx_1_0_file_keeps_its_name_and_time() {
        let g = read(SAMPLE_1_0).unwrap();
        assert_eq!(g.name.as_deref(), Some("Saturday's trip"));
        assert_eq!(g.time, Some(1_794_074_400.0));
        assert_eq!(g.waypoints[0].name.as_deref(), Some("Anchorage"));
        assert_eq!(g.tracks[0].name.as_deref(), Some("Saturday"));
        assert_eq!(g.tracks[0].segments[0][0].time, Some(1_794_075_900.0));
    }

    #[test]
    fn a_name_elsewhere_isnt_the_files() {
        let g = read(
            r#"<gpx><extensions><name>not this</name></extensions><wpt lat="1" lon="2"/></gpx>"#,
        )
        .unwrap();
        assert_eq!(g.name, None);
    }

    /// GPX 1.0 (older GPS software still writes it): no `metadata`, the file's name and time at
    /// the top, and a track point's speed and course in elements 1.1 dropped.
    #[test]
    fn gpx_1_0_reads() {
        let g = read(
            r#"<?xml version="1.0"?>
<gpx version="1.0" creator="An old GPS" xmlns="http://www.topografix.com/GPX/1/0">
  <name>Summer cruise</name>
  <time>2004-06-01T12:00:00Z</time>
  <wpt lat="47.6" lon="-122.4"><name>Home</name><sym>Anchor</sym></wpt>
  <trk><name>Day 1</name><trkseg>
    <trkpt lat="47.61" lon="-122.41"><time>2004-06-01T12:00:00Z</time><speed>2.5</speed><course>90</course></trkpt>
    <trkpt lat="47.62" lon="-122.42"><time>2004-06-01T12:01:00Z</time></trkpt>
  </trkseg></trk>
</gpx>"#,
        )
        .unwrap();
        assert_eq!(g.name.as_deref(), Some("Summer cruise"));
        assert_eq!(g.time, Some(1_086_091_200.0));
        assert_eq!(g.waypoints[0].sym.as_deref(), Some("Anchor"));
        let seg = &g.tracks[0].segments[0];
        assert_eq!(seg.len(), 2);
        assert_eq!(seg[1].time, Some(1_086_091_260.0));
    }

    /// Route and track points carry the same name, description and symbol as markers.
    #[test]
    fn route_and_track_points_keep_their_details() {
        let g = read(
            r#"<gpx version="1.1">
  <rte><name>Out</name><rtept lat="1" lon="2"><name>Buoy</name><desc>Red, flashing</desc><sym>Buoy</sym></rtept></rte>
  <trk><trkseg><trkpt lat="3" lon="4"><desc>Reefed here</desc><sym>Flag</sym></trkpt></trkseg></trk>
</gpx>"#,
        )
        .unwrap();
        let r = &g.routes[0].points[0];
        assert_eq!(
            (r.name.as_deref(), r.desc.as_deref(), r.sym.as_deref()),
            (Some("Buoy"), Some("Red, flashing"), Some("Buoy"))
        );
        let t = &g.tracks[0].segments[0][0];
        assert_eq!(
            (t.desc.as_deref(), t.sym.as_deref()),
            (Some("Reefed here"), Some("Flag"))
        );
    }

    /// A file that writes GPX with a namespace prefix reads the same as one without.
    #[test]
    fn namespace_prefixes_are_ignored() {
        let g = read(
            r#"<gpx:gpx xmlns:gpx="http://www.topografix.com/GPX/1/1" version="1.1">
  <gpx:metadata><gpx:name>Prefixed</gpx:name></gpx:metadata>
  <gpx:wpt lat="10" lon="20"><gpx:name>Rock</gpx:name></gpx:wpt>
  <gpx:rte><gpx:rtept lat="11" lon="21"/></gpx:rte>
</gpx:gpx>"#,
        )
        .unwrap();
        assert_eq!(g.name.as_deref(), Some("Prefixed"));
        assert_eq!(g.waypoints[0].name.as_deref(), Some("Rock"));
        assert_eq!(
            (g.routes[0].points[0].lat, g.routes[0].points[0].lon),
            (11.0, 21.0)
        );
    }

    #[test]
    fn what_isnt_gpx_is_refused() {
        assert_eq!(read("<kml></kml>"), Err(Error::NotGpx));
        assert_eq!(read(""), Err(Error::NotGpx));
        assert!(matches!(read("<gpx><wpt"), Ok(_) | Err(Error::Xml(_))));
        assert!(read("<gpx/>").unwrap().waypoints.is_empty());
    }
}
