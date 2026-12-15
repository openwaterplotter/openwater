//! No position: why, in plain words (hard rule 6), for the status box both apps show in the
//! speed's place. From the connections and the network.

use crate::connection::{ConnectionStatus, Status};
use crate::links::DEVICE_GPS;

/// Why there's no fresh position, or None when there is one. `connections` in priority order;
/// `here`: the Wi-Fi this device is on ("" for none); `trusted`: network connections may open.
pub(crate) fn words(
    fresh: bool,
    has_position: bool,
    connections: &[&ConnectionStatus],
    here: &str,
    trusted: bool,
) -> Option<String> {
    if fresh {
        return None;
    }
    let cs = connections;
    let receiving = |c: &ConnectionStatus| c.status == Status::Receiving;
    // On a network that isn't the boat's, with nothing coming in (a USB GPS still works
    // anywhere): say so, rather than what each connection is waiting for.
    if !here.is_empty() && !trusted && !cs.iter().any(|c| receiving(c)) {
        return Some(format!("No connections on “{here}”."));
    }
    if has_position {
        return Some("Position lost: last known shown in gray".into());
    }
    if cs.is_empty() {
        return Some("Not connected".into());
    }
    // What could give a position (not ships only, as from an AIS receiver), but hasn't yet.
    // This device's own GPS (Android) isn't what's wrong while the boat's has still to connect.
    let ships_only =
        |c: &ConnectionStatus| !c.data.is_empty() && c.data.iter().all(|k| *k == "AIS");
    let could: Vec<_> = cs
        .iter()
        .filter(|c| receiving(c) && !ships_only(c))
        .collect();
    if let Some(boat) = could.iter().find(|c| c.id != DEVICE_GPS) {
        // Named only when it's the one: naming one of several suggests it's the only one.
        return Some(if could.len() == 1 {
            format!("{}: waiting for a position fix…", boat.label)
        } else {
            "Waiting for a position fix…".into()
        });
    }
    let left: Vec<_> = cs
        .iter()
        .filter(|c| c.id != DEVICE_GPS && !receiving(c))
        .collect();
    if left.is_empty() {
        return Some(if cs.iter().any(|c| c.id == DEVICE_GPS) {
            "Waiting for a GPS signal".into()
        } else {
            "No position: no GPS connected".into()
        });
    }
    let with = |s: Status| left.iter().find(|c| c.status == s);
    if let Some(c) = with(Status::Silent) {
        return Some(format!("{}: connected, no data", c.label));
    }
    if let Some(c) = with(Status::Retrying) {
        return Some(format!("Can't reach {}, retrying…", c.label));
    }
    // Network connections open only on the boat's Wi-Fi (ADR-0008; a cable is trusted).
    if left.iter().all(|c| c.status == Status::Waiting) {
        return Some("Waiting for your boat's Wi-Fi".into());
    }
    let c = with(Status::Connecting).or(left.first());
    Some(format!(
        "Connecting to {}…",
        c.map(|c| c.label.as_str()).unwrap_or_default()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connection::Kind;
    use vessel::Source;

    fn conn(id: &str, label: &str, status: Status, data: &[&'static str]) -> ConnectionStatus {
        let mut c = ConnectionStatus::new(id, Kind::Network, label.into(), None, Source::default());
        c.status = status;
        c.data = data.to_vec();
        c
    }

    fn say(cs: &[ConnectionStatus], here: &str, trusted: bool) -> String {
        let refs: Vec<&ConnectionStatus> = cs.iter().collect();
        words(false, false, &refs, here, trusted).unwrap_or_default()
    }

    #[test]
    fn a_fresh_position_needs_no_words() {
        assert_eq!(words(true, true, &[], "", true), None);
    }

    #[test]
    fn why_there_is_no_position() {
        use Status::*;
        assert_eq!(say(&[], "", true), "Not connected");
        assert_eq!(
            say(&[conn("c1", "Gateway", Waiting, &[])], "Marina", false),
            "No connections on “Marina”."
        );
        let gps = conn("c1", "Boat GPS", Receiving, &["depth"]);
        assert_eq!(
            say(&[gps], "", true),
            "Boat GPS: waiting for a position fix…"
        );
        let two = [
            conn("c1", "A", Receiving, &[]),
            conn("c2", "B", Receiving, &[]),
        ];
        assert_eq!(say(&two, "", true), "Waiting for a position fix…");
        let ais = conn("c1", "AIS receiver", Receiving, &["AIS"]);
        assert_eq!(say(&[ais], "", true), "No position: no GPS connected");
        let device = conn(DEVICE_GPS, "This device's GPS", Receiving, &[]);
        assert_eq!(say(&[device], "", true), "Waiting for a GPS signal");
        assert_eq!(
            say(&[conn("c1", "Gateway", Silent, &[])], "", true),
            "Gateway: connected, no data"
        );
        assert_eq!(
            say(&[conn("c1", "Gateway", Retrying, &[])], "", true),
            "Can't reach Gateway, retrying…"
        );
        assert_eq!(
            say(&[conn("c1", "Gateway", Waiting, &[])], "", true),
            "Waiting for your boat's Wi-Fi"
        );
        assert_eq!(
            say(&[conn("c1", "Gateway", Connecting, &[])], "", true),
            "Connecting to Gateway…"
        );
        let lost: Vec<&ConnectionStatus> = vec![];
        assert_eq!(
            words(false, true, &lost, "", true).as_deref(),
            Some("Position lost: last known shown in gray")
        );
    }
}
