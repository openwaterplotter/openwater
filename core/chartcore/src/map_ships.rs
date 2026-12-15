//! Our boat and the other ships as the apps' maps draw them: GeoJSON, each feature's
//! "part" saying which layer draws it. One collection for our boat (the boat, its course line,
//! the 6-minute mark) and one for the ships (each ship, its course vector, its ghost with the
//! timeline ahead): each update of a map source is a re-tile and a frame of its own
//! (NFR-PERF-004), so few sources, and the same text while nothing changes, so the map stays
//! idle.
//!
//! Made from the same `vessel::Snapshot` and `ShipView`s the state carries, so what's drawn is
//! what the state says.

use serde_json::{Value, json};
use vessel::{Beacon, Point, ShipAlarm, ShipView, Snapshot};

fn lon_lat(lat: f64, lon: f64) -> Value {
    // GeoJSON is [longitude, latitude].
    json!([lon, lat])
}

fn point(p: Point) -> Value {
    json!({ "type": "Point", "coordinates": lon_lat(p.lat, p.lon) })
}

fn line(a: Point, b: Point) -> Value {
    json!({ "type": "LineString", "coordinates": [lon_lat(a.lat, a.lon), lon_lat(b.lat, b.lon)] })
}

fn feature(geometry: Value, properties: Value) -> Value {
    json!({ "type": "Feature", "geometry": geometry, "properties": properties })
}

fn collection(features: Vec<Value>) -> Value {
    json!({ "type": "FeatureCollection", "features": features })
}

/// The map's name for an alarm: "close", "silenced" or "" (drawn red while alarming).
fn alarm_name(a: Option<ShipAlarm>) -> &'static str {
    match a {
        Some(ShipAlarm::Close) => "close",
        Some(ShipAlarm::Silenced) => "silenced",
        None => "",
    }
}

/// The map's name for a rescue beacon's symbol: "sart", "mob", "epirb" or "".
fn beacon_name(b: Option<Beacon>) -> &'static str {
    match b {
        Some(Beacon::Sart) => "sart",
        Some(Beacon::Mob) => "mob",
        Some(Beacon::Epirb) => "epirb",
        None => "",
    }
}

/// Our boat: the boat (pointing along its orientation; with none at all, north and faded like
/// a last known course, so it never turns into another shape), its course line to the far end
/// the core gives (a rhumb line off the screen), and where it will be in 6 minutes. Empty with
/// no position.
pub fn own_ship(vessel: &Snapshot) -> Value {
    let mut parts = Vec::new();
    if let Some(pos) = &vessel.position {
        let here = Point {
            lat: pos.value.lat,
            lon: pos.value.lon,
        };
        let (uncertain, deg) = match &vessel.orientation {
            Some(o) => (o.uncertain, o.deg),
            None => (true, 0.0),
        };
        parts.push(feature(
            point(here),
            json!({ "part": "boat", "stale": pos.stale, "uncertain": uncertain, "deg": deg }),
        ));
        if let Some(end) = vessel.cog_line_end {
            parts.push(feature(line(here, end), json!({ "part": "cog" })));
        }
        if let Some(mark) = vessel.cog_vector_end {
            parts.push(feature(point(mark), json!({ "part": "mark" })));
        }
    }
    collection(parts)
}

/// The other ships: each pointing along its heading, else (moving) its course, else a circle
/// (deg -1: a still ship's course is only its GPS wandering); its course vector; and with the
/// timeline ahead, where it will be then, red too when it will alarm later ("ahead"), as its
/// mark on the timeline is. Only what changes the drawing goes in (not their age), so the map
/// stays idle between reports.
pub fn ships(ships: &[ShipView]) -> Value {
    let mut out = Vec::new();
    for s in ships {
        let deg = s
            .heading_deg
            .or(s.cog_deg.filter(|_| !s.still))
            .unwrap_or(-1.0);
        let alarm = alarm_name(s.alarm);
        out.push(feature(
            point(s.position),
            json!({
                "part": "ship",
                "mmsi": s.mmsi,
                "name": s.name.as_deref().unwrap_or(""),
                "still": s.still,
                "lost": s.lost,
                "alarm": alarm,
                "beacon": beacon_name(s.beacon),
                "aton": aton_symbol(s.aton, s.virtual_aid),
                "virtual": s.virtual_aid,
                "deg": deg,
            }),
        ));
        if let Some(end) = s.vector_end {
            out.push(feature(
                line(s.position, end),
                json!({ "part": "vector", "alarm": alarm }),
            ));
        }
        if let Some(ghost) = s.ghost {
            let later = s.alarm.is_none() && s.alarm_in_s.is_some();
            out.push(feature(
                point(ghost),
                json!({ "part": "ghost", "alarm": if later { "ahead" } else { alarm }, "deg": s.cog_deg.unwrap_or(deg) }),
            ));
        }
    }
    collection(out)
}

/// Which symbol an AIS aid to navigation gets (Chart No. 1 S 17-18; the apps' images are
/// "ais-aton-" and this): a real one, the radio station circle round the charted buoy ("real");
/// a virtual one, its mark's function inside the circle; "" for a ship (`aton` None). Types:
/// ITU-R M.1371 table 72; the lateral ones as IALA B, the United States' (port green,
/// starboard red).
pub fn aton_symbol(aton: Option<u8>, virtual_aid: bool) -> &'static str {
    let Some(kind) = aton else {
        return "";
    };
    if !virtual_aid {
        return "real";
    }
    match kind {
        9 | 20 => "north",
        10 | 21 => "east",
        11 | 22 => "south",
        12 | 23 => "west",
        13 | 15 | 24 | 26 => "port",
        14 | 16 | 25 | 27 => "starboard",
        17 | 28 => "danger",
        18 | 29 => "safe",
        19 | 30 => "special",
        _ => "virtual",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vessel::{Orientation, OrientationSource};

    fn at(lat: f64, lon: f64) -> Point {
        Point { lat, lon }
    }

    fn boat(orientation: Option<Orientation>) -> Snapshot {
        Snapshot {
            position: Some(vessel::Value {
                value: vessel::LatLon {
                    lat: 47.6,
                    lon: -122.4,
                },
                age_ms: 0,
                stale: false,
                source: 0,
            }),
            cog_true_deg: None,
            sog_knots: None,
            heading_true_deg: None,
            variation_deg: None,
            fix: None,
            orientation,
            moving: true,
            weak_fix: false,
            cog_vector_end: None,
            cog_line_end: None,
        }
    }

    #[test]
    fn our_boat_with_its_course() {
        let mut vessel = boat(Some(Orientation {
            deg: 45.0,
            source: OrientationSource::Heading,
            uncertain: false,
        }));
        vessel.cog_line_end = Some(at(48.0, -122.0));
        vessel.cog_vector_end = Some(at(47.61, -122.39));
        let f = own_ship(&vessel);
        let parts: Vec<&Value> = f["features"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|x| &x["properties"]["part"])
            .collect();
        assert_eq!(parts, [&json!("boat"), &json!("cog"), &json!("mark")]);
        assert_eq!(
            f["features"][0]["geometry"]["coordinates"],
            json!([-122.4, 47.6])
        );
        assert_eq!(f["features"][0]["properties"]["deg"], 45.0);
        // No orientation: north, faded. No position: nothing.
        let bare = own_ship(&boat(None));
        assert_eq!(bare["features"][0]["properties"]["uncertain"], true);
        let mut lost = boat(None);
        lost.position = None;
        assert_eq!(own_ship(&lost)["features"], json!([]));
    }

    #[test]
    fn ships_point_where_they_go() {
        let list = [
            ShipView {
                mmsi: 1,
                position: at(1.0, 2.0),
                heading_deg: Some(90.0),
                cog_deg: Some(80.0),
                vector_end: Some(at(1.1, 2.1)),
                alarm: Some(ShipAlarm::Close),
                ..ShipView::default()
            },
            ShipView {
                mmsi: 2,
                position: at(1.0, 2.0),
                cog_deg: Some(80.0),
                still: true,
                ghost: Some(at(1.2, 2.2)),
                alarm_in_s: Some(300.0),
                ..ShipView::default()
            },
            ShipView {
                mmsi: 3,
                position: at(1.0, 2.0),
                aton: Some(14),
                virtual_aid: true,
                ..ShipView::default()
            },
        ];
        let f = ships(&list);
        let props: Vec<&Value> = f["features"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|x| &x["properties"])
            .collect();
        assert_eq!(props.len(), 5);
        assert_eq!(
            (props[0]["deg"].clone(), props[0]["alarm"].clone()),
            (json!(90.0), json!("close"))
        );
        assert_eq!(
            (props[1]["part"].clone(), props[1]["alarm"].clone()),
            (json!("vector"), json!("close"))
        );
        // Still, no heading: a circle; its ghost alarms later.
        assert_eq!(props[2]["deg"], -1.0);
        assert_eq!(
            (
                props[3]["part"].clone(),
                props[3]["alarm"].clone(),
                props[3]["deg"].clone()
            ),
            (json!("ghost"), json!("ahead"), json!(80.0))
        );
        assert_eq!(
            (props[4]["aton"].clone(), props[4]["name"].clone()),
            (json!("starboard"), json!(""))
        );
        assert_eq!(aton_symbol(Some(14), false), "real");
        assert_eq!(aton_symbol(Some(1), true), "virtual");
    }

    #[test]
    fn the_maps_names_are_the_states() {
        // The apps match the map's alarm and beacon names against the state's own.
        for a in [ShipAlarm::Close, ShipAlarm::Silenced] {
            assert_eq!(json!(alarm_name(Some(a))), json!(a));
        }
        for b in [Beacon::Sart, Beacon::Mob, Beacon::Epirb] {
            assert_eq!(json!(beacon_name(Some(b))), json!(b));
        }
    }
}
