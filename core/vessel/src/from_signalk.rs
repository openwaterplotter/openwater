//! What a Signal K server sends on its delta stream (FR-DAT-003, ADR-0008 §4), read into our
//! own [`Delta`]s: a hello, then deltas for our boat and for every other vessel and aid it
//! knows of.
//!
//! The store already speaks Signal K, so little changes on the way in. What does:
//! - **Our boat's name.** A server calls its own boat by a long name (`vessels.urn:mrn:signalk:
//!   uuid:...` or by its MMSI), given in the hello as `self`. Deltas there become
//!   [`Context::OwnShip`].
//! - **Aids to navigation** come as `atons.urn:mrn:imo:mmsi:<n>`, and **search and rescue
//!   beacons** (AIS-SART, man overboard, EPIRB) as `sar.urn:mrn:imo:mmsi:<n>`; the store
//!   keeps them with the ships, by MMSI, as our AIS decoder does.
//! - **Fields of the vessel itself** (`{"path": "", "value": {"name": "Ferry"}}`) become their
//!   own paths (`name`).
//! - **Meta** updates (units, display names, zones) carry no values and are skipped for now.
//!
//! The text is untrusted (hard rule 5): anything unexpected is skipped or an error, never a
//! panic, and very long messages are refused.

use serde_json::{Map, Value as Json};

use crate::Source;
use crate::signalk::{Context, Delta, Path, PathValue, Update, Value, parse_iso_time};

/// Longest message read: a delta from a busy server is a few kilobytes.
pub const MAX_MESSAGE: usize = 512 * 1024;
/// Most updates, and values in all, taken from one message.
const MAX_UPDATES: usize = 256;
const MAX_VALUES: usize = 4096;

/// One message from the stream.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// The first message: who the server is, and what it calls our boat.
    Hello { self_context: Option<String> },
    /// Data for one vessel (or aid).
    Delta(Delta),
    /// Something else (a reply to a request, meta only): nothing to store.
    Other,
}

/// Why a message couldn't be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("message too long ({0} bytes)")]
    TooLong(usize),
    #[error("not JSON: {0}")]
    NotJson(String),
}

/// Reads one connection's stream: remembers what the server calls our boat.
#[derive(Debug, Clone)]
pub struct Reader {
    /// e.g. "vessels.urn:mrn:signalk:uuid:5c7b...", from the hello.
    self_context: Option<String>,
    source: Source,
    /// The connection's id, the start of each update's `$source` ("c1.chartsim").
    id: String,
}

impl Reader {
    pub fn new(source: Source, id: &str) -> Reader {
        Reader {
            self_context: None,
            source,
            id: id.to_string(),
        }
    }

    /// The connection's rank changed (the list was reordered).
    pub fn set_source(&mut self, source: Source) {
        self.source = source;
    }

    /// Read one message. `now_ms` stamps updates that come without a time.
    pub fn read(&mut self, text: &str, now_ms: i64) -> Result<Message, Error> {
        if text.len() > MAX_MESSAGE {
            return Err(Error::TooLong(text.len()));
        }
        let json: Json = serde_json::from_str(text).map_err(|e| Error::NotJson(e.to_string()))?;
        let Some(object) = json.as_object() else {
            return Ok(Message::Other);
        };
        if let Some(updates) = object.get("updates").and_then(Json::as_array) {
            let context = object
                .get("context")
                .and_then(Json::as_str)
                .unwrap_or("vessels.self");
            let delta = Delta {
                context: self.context(context),
                updates: updates
                    .iter()
                    .take(MAX_UPDATES)
                    .filter_map(|u| self.update(u.as_object()?, now_ms))
                    .collect(),
            };
            return Ok(if delta.updates.is_empty() {
                Message::Other
            } else {
                Message::Delta(delta)
            });
        }
        // The hello: `{"name", "version", "self", "roles", "timestamp"}`.
        if object.contains_key("version") || object.contains_key("self") {
            let self_context = object.get("self").and_then(Json::as_str).map(|s| {
                // Older servers give just the urn; the context has "vessels." in front.
                if s.starts_with("vessels.") {
                    s.to_string()
                } else {
                    format!("vessels.{s}")
                }
            });
            self.self_context.clone_from(&self_context);
            return Ok(Message::Hello { self_context });
        }
        Ok(Message::Other)
    }

    fn context(&self, context: &str) -> Context {
        if context == "vessels.self" || self.self_context.as_deref() == Some(context) {
            return Context::OwnShip;
        }
        // An aid to navigation, or a search and rescue beacon (AIS-SART, man overboard,
        // EPIRB: `sar`): kept with the ships, by MMSI, as AIS gives them, where the store
        // tells a beacon by its number and raises the alarm.
        if let Some(n) = ["atons.urn:mrn:imo:mmsi:", "sar.urn:mrn:imo:mmsi:"]
            .iter()
            .find_map(|prefix| context.strip_prefix(prefix))
            .and_then(|n| n.parse().ok())
        {
            return Context::Mmsi(n);
        }
        Context::from(context.to_string())
    }

    fn update(&self, u: &Map<String, Json>, now_ms: i64) -> Option<Update> {
        let values = u.get("values")?.as_array()?;
        let label = u
            .get("$source")
            .and_then(Json::as_str)
            .or_else(|| u.get("source")?.get("label")?.as_str())
            .unwrap_or("signalk");
        let mut out = Vec::new();
        for v in values.iter().take(MAX_VALUES) {
            let (Some(path), Some(value)) = (v.get("path").and_then(Json::as_str), v.get("value"))
            else {
                continue;
            };
            if path.is_empty() {
                // Fields of the vessel itself: the name is the one we use.
                if let Some(name) = value.get("name").and_then(Json::as_str) {
                    out.push(PathValue {
                        path: Path::Name,
                        value: Value::Text(name.to_string()),
                    });
                }
                continue;
            }
            // `null` means "no value now".
            if value.is_null() {
                continue;
            }
            let Ok(value) = serde_json::from_value::<Value>(value.clone()) else {
                continue;
            };
            out.push(PathValue {
                path: Path::from(path.to_string()),
                value,
            });
        }
        if out.is_empty() {
            return None;
        }
        Some(Update {
            source: self.source,
            label: format!("{}.{label}", self.id),
            timestamp: u
                .get("timestamp")
                .and_then(Json::as_str)
                .and_then(parse_iso_time)
                .or(Some(now_ms)),
            values: out,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SELF: &str = "vessels.urn:mrn:signalk:uuid:5c7b2e1a-8f3d-4c69-9a4e-0d6b1f2e7a90";

    fn reader() -> Reader {
        let mut r = Reader::new(Source { id: 3, rank: 2 }, "c1");
        let hello = format!(
            r#"{{"name":"signalk-server","version":"2.10.0","self":"{SELF}","roles":["master","main"],"timestamp":"2026-11-11T10:00:00.000Z"}}"#
        );
        assert_eq!(
            r.read(&hello, 0),
            Ok(Message::Hello {
                self_context: Some(SELF.to_string())
            })
        );
        r
    }

    fn delta(m: Message) -> Delta {
        match m {
            Message::Delta(d) => d,
            other => panic!("not a delta: {other:?}"),
        }
    }

    #[test]
    fn our_boat_by_the_name_the_server_gives_it() {
        let mut r = reader();
        let text = format!(
            r#"{{"context":"{SELF}","updates":[{{"source":{{"label":"n2k"}},"$source":"n2k.115","timestamp":"2026-11-11T10:00:01.500Z",
                "values":[{{"path":"navigation.speedOverGround","value":3.2}},
                          {{"path":"navigation.position","value":{{"latitude":47.68,"longitude":-122.41}}}},
                          {{"path":"propulsion.main.revolutions","value":36.6}},
                          {{"path":"environment.depth.belowKeel","value":null}}]}}]}}"#
        );
        let d = delta(r.read(&text, 0).unwrap());
        assert_eq!(d.context, Context::OwnShip);
        let u = &d.updates[0];
        assert_eq!(u.label, "c1.n2k.115");
        assert_eq!(u.source, Source { id: 3, rank: 2 });
        assert_eq!(u.timestamp, parse_iso_time("2026-11-11T10:00:01.500Z"));
        assert_eq!(u.number(&Path::SpeedOverGround), Some(3.2));
        assert!(matches!(u.get(&Path::Position), Some(Value::Position(_))));
        // Paths the core has no name for still come in (an engine, for the dashboard).
        assert_eq!(
            u.number(&Path::from("propulsion.main.revolutions".to_string())),
            Some(36.6)
        );
        assert_eq!(u.values.len(), 3, "null skipped");
    }

    #[test]
    fn ships_and_aids_by_mmsi_with_their_names() {
        let mut r = reader();
        let ship = r#"{"context":"vessels.urn:mrn:imo:mmsi:366990001","updates":[{"$source":"chartsim.ais","values":[
            {"path":"","value":{"name":"FERRY"}},{"path":"","value":{"mmsi":"366990001"}},
            {"path":"design.length","value":{"overall":120}},{"path":"navigation.headingTrue","value":1.5}]}]}"#;
        let d = delta(r.read(ship, 7).unwrap());
        assert_eq!(d.context, Context::Mmsi(366_990_001));
        let u = &d.updates[0];
        assert_eq!(u.get(&Path::Name), Some(&Value::Text("FERRY".into())));
        assert!(matches!(u.get(&Path::Length), Some(Value::Other(_))));
        assert_eq!(u.timestamp, Some(7), "stamped now when it has no time");

        let aid = r#"{"context":"atons.urn:mrn:imo:mmsi:993672001","updates":[{"values":[
            {"path":"atonType","value":{"id":28}},{"path":"virtual","value":true}]}]}"#;
        assert_eq!(
            delta(r.read(aid, 0).unwrap()).context,
            Context::Mmsi(993_672_001)
        );

        // A man overboard beacon, where Signal K servers put search and rescue beacons.
        let mob = r#"{"context":"sar.urn:mrn:imo:mmsi:972010001","updates":[{"values":[
            {"path":"navigation.position","value":{"latitude":47.68,"longitude":-122.43}},
            {"path":"navigation.state","value":"ais-sart"}]}]}"#;
        assert_eq!(
            delta(r.read(mob, 0).unwrap()).context,
            Context::Mmsi(972_010_001)
        );
    }

    #[test]
    fn a_beacon_from_the_server_is_a_beacon_on_the_chart() {
        let mut r = reader();
        let mut store = crate::Store::default();
        let now = std::time::Instant::now();
        let mob = r#"{"context":"sar.urn:mrn:imo:mmsi:972010001","updates":[{"values":[
            {"path":"navigation.position","value":{"latitude":47.68,"longitude":-122.43}},
            {"path":"navigation.speedOverGround","value":0.25}]}]}"#;
        store.apply(&delta(r.read(mob, 0).unwrap()), now);
        let ships = store.ships(now);
        assert_eq!(ships.len(), 1);
        assert_eq!(ships[0].beacon, Some(crate::Beacon::Mob));
    }

    #[test]
    fn meta_and_odd_messages_are_nothing_to_store() {
        let mut r = reader();
        let meta = format!(
            r#"{{"context":"{SELF}","updates":[{{"meta":[{{"path":"propulsion.main.temperature","value":{{"units":"K"}}}}]}}]}}"#
        );
        assert_eq!(r.read(&meta, 0), Ok(Message::Other));
        assert_eq!(r.read("[1,2]", 0), Ok(Message::Other));
        assert_eq!(
            r.read(r#"{"requestId":"1","state":"COMPLETED"}"#, 0),
            Ok(Message::Other)
        );
        assert_eq!(
            r.read(r#"{"updates":[{"values":"no"},7]}"#, 0),
            Ok(Message::Other)
        );
        assert!(matches!(r.read("{", 0), Err(Error::NotJson(_))));
        let long = " ".repeat(MAX_MESSAGE + 1);
        assert!(matches!(r.read(&long, 0), Err(Error::TooLong(_))));
    }

    #[test]
    fn before_the_hello_only_vessels_self_is_ours() {
        let mut r = Reader::new(Source::default(), "c2");
        let text = r#"{"updates":[{"values":[{"path":"navigation.speedOverGround","value":1}]}]}"#;
        assert_eq!(delta(r.read(text, 0).unwrap()).context, Context::OwnShip);
        // An older server's bare urn.
        r.read(
            r#"{"version":"1.0.0","self":"urn:mrn:imo:mmsi:366000001"}"#,
            0,
        )
        .unwrap();
        let text = r#"{"context":"vessels.urn:mrn:imo:mmsi:366000001","updates":[{"values":[{"path":"navigation.speedOverGround","value":1}]}]}"#;
        assert_eq!(delta(r.read(text, 0).unwrap()).context, Context::OwnShip);
    }
}
