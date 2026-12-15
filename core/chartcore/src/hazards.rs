//! A route's hazards (FR-NAV-015): spots along the route for the sailor to verify, each with
//! why, in words, written when the route is worked out ("Rock 60 ft from the route.", "Bridge:
//! check the height under it at the tide when you pass."). They're part of the route: kept with
//! it in the settings ("nav.route_hazards", beside "nav.route"), saved in its GPX file as hazard
//! waypoints, and put back when it's opened. Each is marked on the route (a yellow triangle)
//! until the sailor acknowledges it ("Ack"), or the route no longer passes.

use serde::{Deserialize, Serialize};

use crate::{Shared, SharedState, lock, user_settings};
use settings::keys;

/// The setting the route's hazards are kept in, as JSON text ("" for none).
pub const KEY: &str = keys::NAV_ROUTE_HAZARDS;

/// A hazard kept with the route.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hazard {
    /// Unique in the route, for Ack.
    pub id: u32,
    /// Where the hazard itself is.
    pub lat: f64,
    pub lon: f64,
    /// What it is, and why it's worth a look, in the user's units.
    pub title: String,
    pub reason: String,
    /// How far from it the route may be and still pass it (metres): once the route is moved
    /// further away, it's no longer marked.
    pub reach_m: f64,
}

/// A hazard as the shells see it, with the spot on the route it's marked at.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HazardView {
    #[serde(flatten)]
    pub hazard: Hazard,
    /// The nearest point on the route to it, [lat, lon].
    pub at: [f64; 2],
}

/// Room past how far the route was from a hazard (metres) within which it still passes it.
const STILL_PASSES_M: f64 = 60.0;

/// Keep `hazards` as the route's.
pub fn set(s: &mut Shared, hazards: &[Hazard]) {
    let text = if hazards.is_empty() {
        String::new()
    } else {
        serde_json::to_string(hazards).unwrap_or_default()
    };
    user_settings::set_in(s, KEY, serde_json::Value::String(text));
}

/// A new hazard at [lat, lon] for the route `route`, numbered after those in `existing`.
pub fn new(
    existing: &[Hazard],
    route: &[[f64; 2]],
    at: [f64; 2],
    title: String,
    reason: String,
) -> Hazard {
    let id = existing.iter().map(|h| h.id).max().unwrap_or(0) + 1;
    let away = nearest_on(route, at).map_or(0.0, |(_, d)| d);
    Hazard {
        id,
        lat: at[0],
        lon: at[1],
        title,
        reason,
        reach_m: away + STILL_PASSES_M,
    }
}

/// Acknowledged: the hazard `id` is checked and its mark goes.
pub fn ack(shared: &SharedState, id: u32) {
    let mut s = lock(shared);
    let mut hazards = s.settings.nav.hazards.clone();
    let before = hazards.len();
    hazards.retain(|h| h.id != id);
    if hazards.len() != before {
        set(&mut s, &hazards);
    }
}

/// The hazards the route still passes, each with the point on the route nearest it.
pub fn on_route(hazards: Vec<Hazard>, route: &[[f64; 2]]) -> Vec<HazardView> {
    hazards
        .into_iter()
        .filter_map(|h| {
            let (at, d) = nearest_on(route, [h.lat, h.lon])?;
            (d <= h.reach_m).then_some(HazardView { hazard: h, at })
        })
        .collect()
}

/// The hazards as GPX waypoints, for the route's file: other apps show them as warnings.
pub fn to_gpx(hazards: &[Hazard]) -> Vec<gpx::Point> {
    hazards
        .iter()
        .map(|h| gpx::Point {
            lat: h.lat,
            lon: h.lon,
            name: Some(h.title.clone()),
            desc: Some(h.reason.clone()),
            sym: Some("Danger Area".into()),
            kind: Some(GPX_TYPE.into()),
            ..gpx::Point::default()
        })
        .collect()
}

/// The `<type>` of a hazard waypoint in a route's file.
const GPX_TYPE: &str = "hazard";

/// The hazards in a route's GPX file, for the route `route`.
pub fn from_gpx(points: &[gpx::Point], route: &[[f64; 2]]) -> Vec<Hazard> {
    let mut out: Vec<Hazard> = Vec::new();
    for p in points
        .iter()
        .filter(|p| p.kind.as_deref() == Some(GPX_TYPE))
    {
        let h = new(
            &out,
            route,
            [p.lat, p.lon],
            p.name.clone().unwrap_or_else(|| "Hazard".into()),
            p.desc.clone().unwrap_or_default(),
        );
        out.push(h);
    }
    out
}

/// What a suggested route found worth a look, in words: the title and the reason ("Bridge",
/// "check the height under it at the tide"; "Rock", "60 ft from the route").
pub struct Words<'a> {
    pub unit: enc::explain::DepthUnit,
    /// The safety depth and mast height the route was planned with (metres).
    pub safety_depth: f64,
    pub mast_height: f64,
    /// What the charts there measure depths and clearances from ("low tide (MLLW)").
    pub depth_datum: Option<&'a str>,
    pub height_datum: Option<&'a str>,
    /// The route's first and last points: a note about a place says which end it's at.
    pub start: [f64; 2],
    pub end: [f64; 2],
}

impl Words<'_> {
    pub fn describe(&self, n: &enc::plan::Note) -> (String, String) {
        use enc::explain::{height, length};
        let unit = self.unit;
        let away = height(n.distance_m, unit);
        let depths = self
            .depth_datum
            .map_or("as charted".to_string(), |d| format!("at {d}"));
        let heights = self
            .height_datum
            .map_or("as charted".to_string(), |d| format!("above {d}"));
        let name = match n.kind {
            "shallow" => "Shallow water".to_string(),
            "dries" => "Ground that dries".to_string(),
            "chart edge" => "Edge of the charts".to_string(),
            "traffic lane" => "Traffic lane".to_string(),
            "no entry" => "No-entry area".to_string(),
            "power line" | "cable" | "pipe" | "conveyor" => {
                format!("{} overhead", capitalised(n.kind))
            }
            k => capitalised(k),
        };
        if n.place {
            let at = [n.lat, n.lon];
            let start = dist2(at, self.start) <= dist2(at, self.end);
            let what = if n.kind == "land" {
                "on land".to_string()
            } else {
                format!("at a {}", n.kind)
            };
            return if start {
                (
                    "Start".into(),
                    format!(
                        "The start is {what}: the route leaves from the water nearest it. Check the way out."
                    ),
                )
            } else {
                (
                    "Destination".into(),
                    format!(
                        "The place you picked is {what}: the route ends in the water nearest it. Check the way in."
                    ),
                )
            };
        }
        let mast = if self.mast_height > 0.0 {
            format!(" against your {} mast", height(self.mast_height, unit))
        } else {
            String::new()
        };
        let reason = match n.kind {
            "traffic lane" => {
                "The route runs along a traffic lane. Keep clear of the ships using it.".to_string()
            }
            "bridge" | "power line" | "cable" | "pipe" | "conveyor" => match n.clearance_m {
                Some(c) => format!(
                    "Charted clearance {} {heights}. Check the height under it at the tide when you pass{mast}.",
                    height(c, unit)
                ),
                None => format!(
                    "Its clearance isn't charted. Check the height under it before you pass{mast}."
                ),
            },
            "opening bridge" => match n.clearance_m {
                Some(c) => format!(
                    "Charted clearance {} {heights} when closed. Check the height at the tide{mast}, or when it opens.",
                    height(c, unit)
                ),
                None => "Check when it opens, and the height under it when closed.".to_string(),
            },
            // Beside the route, not on it: how far, as for a rock, so it doesn't read as if the
            // route went through water it only passes.
            "shallow" if n.distance_m > 0.0 => format!(
                "{name} {away} from the route: less than {} deep {depths}.",
                length(self.safety_depth, unit)
            ),
            "dries" if n.distance_m > 0.0 => {
                format!("{name} {away} from the route: it dries {depths}.")
            }
            "shallow" => format!(
                "Less than {} deep {depths}{}. Check the depth at the tide when you pass.",
                length(self.safety_depth, unit),
                n.depth_m
                    .filter(|d| *d > 0.0)
                    .map(|d| format!(", {} in places", length(d, unit)))
                    .unwrap_or_default()
            ),
            "dries" => format!(
                "It dries {depths}: passable only with enough tide. Check the depth when you pass."
            ),
            "chart edge" if n.distance_m > 0.0 => format!(
                "The charts end {away} from the route: nothing is charted beyond. Check the area."
            ),
            // Within a few metres of the line (enc::plan::check): one passed further off isn't
            // noted.
            "buoy" | "beacon" | "daymark" => "The route runs over it. Pass clear of it.".to_string(),
            "chart edge" => {
                "The route reaches the end of the charts: nothing is charted beyond. Check the area."
                    .to_string()
            }
            _ => {
                let deep = n
                    .depth_m
                    .filter(|d| *d > 0.0)
                    .map(|d| format!(", {} deep {depths}", length(d, unit)))
                    .unwrap_or_default();
                if n.distance_m > 0.0 {
                    format!("{name} {away} from the route{deep}.")
                } else {
                    format!("The route passes over it{deep}. Check the depth when you pass.")
                }
            }
        };
        (name, reason)
    }
}

fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|first| first.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

fn dist2(a: [f64; 2], b: [f64; 2]) -> f64 {
    let cos = a[0].to_radians().cos();
    let (dy, dx) = (a[0] - b[0], (a[1] - b[1]) * cos);
    dx * dx + dy * dy
}

/// The point of the route (a line through `route`) nearest `p`, and how far it is (metres).
fn nearest_on(route: &[[f64; 2]], p: [f64; 2]) -> Option<([f64; 2], f64)> {
    let frame = enc::geo::Frame::new(enc::Pos {
        lat: p[0],
        lon: p[1],
    });
    let xy = |q: [f64; 2]| {
        frame.xy(enc::Pos {
            lat: q[0],
            lon: q[1],
        })
    };
    let back = |xy: (f64, f64)| {
        let q = frame.pos(xy);
        [q.lat, q.lon]
    };
    let mut best: Option<((f64, f64), f64)> = None;
    let mut consider = |q: (f64, f64)| {
        let d = q.0.hypot(q.1);
        if best.is_none_or(|(_, b)| d < b) {
            best = Some((q, d));
        }
    };
    consider(xy(*route.first()?));
    for w in route.windows(2) {
        let [a, b] = w else { continue };
        let ((ax, ay), (bx, by)) = (xy(*a), xy(*b));
        let (dx, dy) = (bx - ax, by - ay);
        let len2 = dx * dx + dy * dy;
        let t = if len2 > 0.0 {
            (-(ax * dx + ay * dy) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        consider((ax + t * dx, ay + t * dy));
    }
    best.map(|(q, d)| (back(q), d))
}

#[cfg(test)]
mod tests {
    use super::*;

    // A degree of longitude is about 75 km at 47.7° N.
    const EAST: f64 = 1.0 / 75_000.0;

    #[test]
    fn marked_on_the_route_until_it_moves_away() {
        let near = [[47.69, -122.4 + 20.0 * EAST], [47.71, -122.4 + 20.0 * EAST]];
        let h = new(
            &[],
            &near,
            [47.7, -122.4],
            "Rock".into(),
            "Rock 20 m from the route.".into(),
        );
        assert_eq!(h.id, 1);
        let shown = on_route(vec![h.clone()], &near);
        assert_eq!(shown.len(), 1);
        assert!((shown[0].at[0] - 47.7).abs() < 1e-6);
        assert!((shown[0].at[1] - near[0][1]).abs() < 1e-6, "on the route");
        // Moved 500 m away: no longer marked.
        let far = [
            [47.69, -122.4 + 500.0 * EAST],
            [47.71, -122.4 + 500.0 * EAST],
        ];
        assert!(on_route(vec![h.clone()], &far).is_empty());
        assert!(on_route(vec![h.clone()], &[]).is_empty());
        // The next one is numbered after it.
        assert_eq!(
            new(&[h], &near, [47.7, -122.4], String::new(), String::new()).id,
            2
        );
    }

    #[test]
    fn kept_in_the_route_file() {
        let route = [[47.69, -122.4 + 20.0 * EAST], [47.71, -122.4 + 20.0 * EAST]];
        let h = new(
            &[],
            &route,
            [47.7, -122.4],
            "Rock".into(),
            "Rock 20 m from the route.".into(),
        );
        let g = gpx::Gpx {
            waypoints: to_gpx(std::slice::from_ref(&h)),
            ..gpx::Gpx::default()
        };
        let back = gpx::read(&gpx::write(&g)).unwrap();
        let read = from_gpx(&back.waypoints, &route);
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].title, "Rock");
        assert_eq!(read[0].reason, h.reason);
        assert!((read[0].reach_m - h.reach_m).abs() < 0.5);
        // Other waypoints aren't hazards.
        let marker = gpx::Point {
            lat: 47.7,
            lon: -122.4,
            ..gpx::Point::default()
        };
        assert!(from_gpx(&[marker], &route).is_empty());
    }

    #[test]
    fn why_in_words() {
        let words = Words {
            unit: enc::explain::DepthUnit::Feet,
            safety_depth: 5.4864,
            mast_height: 16.764,
            depth_datum: Some("low tide (MLLW)"),
            height_datum: Some("high tide (MHW)"),
            start: [47.6, -122.4],
            end: [47.8, -122.4],
        };
        let note = |kind: &'static str| enc::plan::Note {
            leg: 0,
            kind,
            distance_m: 18.288,
            lat: 47.7,
            lon: -122.4,
            depth_m: None,
            clearance_m: None,
            place: false,
        };
        assert_eq!(
            words.describe(&note("rock")),
            ("Rock".into(), "Rock 60 ft from the route.".into())
        );
        let bridge = enc::plan::Note {
            distance_m: 0.0,
            clearance_m: Some(22.86),
            ..note("bridge")
        };
        assert_eq!(
            words.describe(&bridge).1,
            "Charted clearance 75 ft above high tide (MHW). Check the height under it at the tide when you pass against your 55 ft mast."
        );
        let shallow = enc::plan::Note {
            distance_m: 0.0,
            depth_m: Some(3.6576),
            ..note("shallow")
        };
        assert_eq!(
            words.describe(&shallow).1,
            "Less than 18 ft deep at low tide (MLLW), 12 ft in places. Check the depth at the tide when you pass."
        );
        let beside = enc::plan::Note {
            depth_m: Some(3.6576),
            ..note("shallow")
        };
        assert_eq!(
            words.describe(&beside),
            (
                "Shallow water".into(),
                "Shallow water 60 ft from the route: less than 18 ft deep at low tide (MLLW)."
                    .into()
            )
        );
        assert_eq!(
            words.describe(&note("dries")).1,
            "Ground that dries 60 ft from the route: it dries at low tide (MLLW)."
        );
        let buoy = enc::plan::Note {
            distance_m: 0.0,
            ..note("buoy")
        };
        assert_eq!(
            words.describe(&buoy),
            (
                "Buoy".into(),
                "The route runs over it. Pass clear of it.".into()
            )
        );
        let end = enc::plan::Note {
            place: true,
            lat: 47.79,
            ..note("land")
        };
        assert_eq!(words.describe(&end).0, "Destination");
    }
}
