//! The settings for a bug report: what helps find a bug, and nothing that says who the
//! user is or where the boat is. A report may be pasted into a public issue.
//!
//! Decided by each setting's kind, so a setting added later is safe without anyone remembering
//! this file: numbers, choices and switches are shown as they are (they can't hold a name, a
//! place or a password); text is shown only for the keys in [`TEXT_SHOWN`], which hold ids, and
//! otherwise only whether it's set; a list is shown as how many it holds, and connections also
//! as their kind and whether they're on (never a host, a Wi-Fi name or a token).

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::registry::{Kind, REGISTRY};

/// Text settings whose values are ids chosen from the app's own lists, safe to show.
pub const TEXT_SHOWN: &[&str] = &["chart.strip"];

/// `values` (every setting by key, as [`crate::Settings::values`] gives them) as the report shows
/// them. Keys not in the registry are left out.
pub fn report(values: &BTreeMap<&str, Value>) -> Value {
    let mut out = serde_json::Map::new();
    for def in REGISTRY {
        let Some(value) = values.get(def.key) else {
            continue;
        };
        let shown = match def.kind {
            Kind::Number { .. } | Kind::Choice { .. } | Kind::Bool => value.clone(),
            Kind::Text { .. } if TEXT_SHOWN.contains(&def.key) => value.clone(),
            Kind::Text { .. } => {
                let set = value.as_str().is_some_and(|s| !s.trim().is_empty());
                json!(if set { "(set)" } else { "(empty)" })
            }
            Kind::List { .. } => list(def.key, value),
            // How many: the views hold positions.
            Kind::Map { .. } => {
                json!(format!(
                    "({} kept)",
                    value.as_object().map_or(0, serde_json::Map::len)
                ))
            }
        };
        out.insert(def.key.to_string(), shown);
    }
    Value::Object(out)
}

/// A list: how many it holds; connections as their kinds and whether each is on.
fn list(key: &str, value: &Value) -> Value {
    let items = value.as_array().map(Vec::as_slice).unwrap_or_default();
    if key == "connections.list" {
        let kinds: Vec<Value> = items
            .iter()
            .map(|c| {
                let kind = c.get("type").and_then(Value::as_str).unwrap_or("?");
                let on = c.get("on").and_then(Value::as_bool).unwrap_or(true);
                json!(format!("{kind}{}", if on { "" } else { " (off)" }))
            })
            .collect();
        return Value::Array(kinds);
    }
    json!(format!("{} items", items.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(pairs: &[(&'static str, Value)]) -> BTreeMap<&'static str, Value> {
        let mut v: BTreeMap<&'static str, Value> = REGISTRY
            .iter()
            .map(|d| (d.key, d.default.to_value()))
            .collect();
        v.extend(pairs.iter().cloned());
        v
    }

    #[test]
    fn nothing_that_names_or_places_the_user() {
        let v = values(&[
            ("connections.boat_wifi", json!("Sea Breeze Wi-Fi")),
            ("map.last_view", json!("47.68412,-122.41093,14,1")),
            (
                "files.folder",
                json!("C:\\Users\\someone\\Documents\\OpenWater"),
            ),
            ("anchor.watch", json!("{\"lat\":47.68,\"lon\":-122.41}")),
            ("mob.mark", json!("{\"at\":[47.68,-122.41],\"since\":1.0}")),
            (
                "connections.list",
                json!([
                    {"id": "a", "type": "signalk", "host": "boat.local", "port": 3000,
                     "token": "eyJhbGciOi.secret", "client_id": "xyz", "on": true},
                    {"id": "b", "type": "nmea2000_tcp", "host": "192.168.1.20", "port": 1457,
                     "name": "Yacht Devices", "on": false},
                ]),
            ),
        ]);
        let text = report(&v).to_string();
        for private in [
            "Sea Breeze",
            "47.68",
            "-122.41",
            "someone",
            "boat.local",
            "192.168",
            "secret",
            "xyz",
            "Yacht",
        ] {
            assert!(!text.contains(private), "{private} in {text}");
        }
        let r = report(&v);
        assert_eq!(
            r["connections.list"],
            json!(["signalk", "nmea2000_tcp (off)"])
        );
        assert_eq!(r["connections.boat_wifi"], "(set)");
        assert_eq!(r["map.last_view"], "(set)");
    }

    #[test]
    fn numbers_choices_and_switches_are_shown() {
        let v = values(&[
            ("boat.safety_depth", json!(3.5)),
            ("units.depth", json!("feet")),
            ("alarms.on", json!(false)),
            ("chart.strip", json!("speed,depth")),
        ]);
        let r = report(&v);
        assert_eq!(r["boat.safety_depth"], 3.5);
        assert_eq!(r["units.depth"], "feet");
        assert_eq!(r["alarms.on"], false);
        assert_eq!(r["chart.strip"], "speed,depth");
        // Every setting has a line, shown or summed up.
        assert_eq!(r.as_object().unwrap().len(), REGISTRY.len());
    }

    #[test]
    fn shown_text_is_registered_text() {
        for key in TEXT_SHOWN {
            let def = REGISTRY.iter().find(|d| d.key == *key);
            assert!(
                matches!(def.map(|d| &d.kind), Some(Kind::Text { .. })),
                "{key}"
            );
        }
    }
}
