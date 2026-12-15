//! Known answers from another implementation: real type 19 and type 27 messages from gpsd's
//! regression data (`testdata/gpsd.txt`), decoded and checked against the values gpsd gives
//! them. The round trips in `properties.rs` show only that our encoder and decoder agree.

use ais::{Bits, Body, Message, Size, decode};

/// The fixture line `n` (0-based) decoded: its payload and fill bits, fields 5 and 6.
fn message(n: usize) -> Message {
    let line = include_str!("../testdata/gpsd.txt")
        .lines()
        .filter(|l| l.starts_with('!'))
        .nth(n)
        .unwrap();
    let fields: Vec<&str> = line.split(['*', ',']).collect();
    let bits = Bits::from_armor(fields[5], fields[6].parse().unwrap()).unwrap();
    decode(&bits).unwrap()
}

#[track_caller]
fn near(a: Option<f64>, b: f64, within: f64) {
    let a = a.unwrap_or_else(|| panic!("None, expected {b}"));
    assert!((a - b).abs() <= within, "{a} isn't {b}");
}

#[test]
fn type_19_extended_class_b() {
    let m = message(0);
    assert_eq!((m.kind(), m.mmsi), (19, 367_059_850));
    let Body::ClassBExtended(p, d) = m.body else {
        panic!("{:?}", m.body)
    };
    let pos = p.position.unwrap();
    near(Some(pos.lat), 29.543_695, 1e-6);
    near(Some(pos.lon), -88.810_391_7, 1e-6);
    near(p.sog_knots, 8.7, 1e-9);
    near(p.cog_deg, 335.9, 1e-9);
    assert_eq!(p.heading_deg, None, "511: not available");
    assert_eq!((p.accurate, p.second), (false, Some(46)));
    assert_eq!(d.name.as_deref(), Some("CAPT.J.RIMES"));
    assert_eq!(d.ship_type, Some(70));
    assert_eq!(
        d.size,
        Some(Size {
            to_bow: 5,
            to_stern: 21,
            to_port: 4,
            to_starboard: 4
        })
    );
}

#[test]
fn type_27_long_range() {
    // The 96-bit form, which few senders use.
    let m = message(1);
    assert_eq!((m.kind(), m.repeat, m.mmsi), (27, 1, 236_091_959));
    let Body::LongRange(p) = m.body else {
        panic!("{:?}", m.body)
    };
    let pos = p.position.unwrap();
    // A tenth of a minute: gpsd gives four decimals.
    near(Some(pos.lat), 87.0650, 1e-4);
    near(Some(pos.lon), -154.2017, 1e-4);
    near(p.sog_knots, 0.0, 1e-9);
    near(p.cog_deg, 0.0, 1e-9);
    assert_eq!((p.status, p.accurate), (Some(3), false));

    let m = message(2);
    assert_eq!((m.kind(), m.repeat, m.mmsi), (27, 1, 206_914_217));
    let Body::LongRange(p) = m.body else {
        panic!("{:?}", m.body)
    };
    let pos = p.position.unwrap();
    near(Some(pos.lat), 4.8400, 1e-4);
    near(Some(pos.lon), 137.0233, 1e-4);
    near(p.sog_knots, 57.0, 1e-9);
    near(p.cog_deg, 167.0, 1e-9);
    assert_eq!(p.status, Some(2));
}
