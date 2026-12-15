//! The sentences that may send a value in another unit: each is read into the one unit the
//! crate gives (metres, knots, bar), whichever field the device filled in. Every figure here
//! is worked out by hand from the unit's definition: 1 ft = 0.3048 m, 1 fathom = 6 ft,
//! 1 kn = 1852 m/h, 1 mi = 1609.344 m, 1 inHg = 3386.389 Pa.

use nmea0183::{Message, checksum, parse};

/// `body` (between `$` and `*`) as a whole line.
fn line(body: &str) -> String {
    format!("${body}*{:02X}", checksum(body))
}

fn message(body: &str) -> Message {
    parse(&line(body))
        .unwrap_or_else(|e| panic!("{body}: {e}"))
        .message
}

#[track_caller]
fn near(a: Option<f64>, b: f64) {
    let a = a.unwrap_or_else(|| panic!("None, expected {b}"));
    assert!((a - b).abs() < 1e-6, "{a} isn't {b}");
}

#[test]
fn depth_in_feet_or_fathoms() {
    // Metres win when they're there; then feet; then fathoms.
    let Message::Dbt(d) = message("SDDBT,32.8,f,10.0,M,5.5,F") else {
        panic!()
    };
    near(d.depth_m, 10.0);
    let Message::Dbt(d) = message("SDDBT,32.8,f,,M,,F") else {
        panic!()
    };
    near(d.depth_m, 32.8 * 0.3048);
    let Message::Dbs(d) = message("SDDBS,,f,,M,5.5,F") else {
        panic!()
    };
    near(d.depth_m, 5.5 * 6.0 * 0.3048);
    let Message::Dbk(d) = message("SDDBK,,f,,M,,F") else {
        panic!()
    };
    assert_eq!(d.depth_m, None);
}

#[test]
fn a_wrong_unit_letter_is_an_error() {
    assert!(parse(&line("SDDBT,32.8,x,10.0,M,5.5,F")).is_err());
    assert!(parse(&line("WIMWV,45.0,R,10.0,Q,A")).is_err());
}

#[test]
fn water_speed_in_km_h() {
    let Message::Vhw(v) = message("VWVHW,,T,,M,,N,18.52,K") else {
        panic!()
    };
    near(v.speed_knots, 10.0);
    let Message::Vhw(v) = message("VWVHW,,T,,M,6.5,N,18.52,K") else {
        panic!()
    };
    near(v.speed_knots, 6.5);
}

#[test]
fn wind_speed_in_any_unit() {
    let speed = |body| {
        let Message::Mwv(m) = message(body) else {
            panic!()
        };
        m.speed_knots
    };
    near(speed("WIMWV,45.0,R,12.0,N,A"), 12.0);
    near(speed("WIMWV,45.0,R,18.52,K,A"), 10.0);
    // 10 m/s = 36 km/h = 36 / 1.852 kn.
    near(speed("WIMWV,45.0,R,10.0,M,A"), 36.0 / 1.852);
    // 10 mph = 16.09344 km/h.
    near(speed("WIMWV,45.0,T,10.0,S,A"), 16.093_44 / 1.852);
    // No unit: knots and m/s differ about twofold, so the speed can't be read.
    assert_eq!(speed("WIMWV,45.0,R,10.0,,A"), None);

    let Message::Mwd(m) = message("WIMWD,270.0,T,255.0,M,,N,10.0,M") else {
        panic!()
    };
    near(m.speed_knots, 36.0 / 1.852);
}

#[test]
fn pressure_in_inches_of_mercury() {
    let Message::Mda(m) = message("WIMDA,30.05,I,,B,12.5,C,,C,,,,C,,T,,M,,N,5.0,M") else {
        panic!()
    };
    near(m.pressure_bar, 30.05 * 0.033_863_89);
    // 5 m/s, sent in the m/s field alone.
    near(m.wind_knots, 18.0 / 1.852);
    let Message::Mda(m) = message("WIMDA,30.05,I,1.0176,B,,C,,C,,,,C,,T,,M,,N,,M") else {
        panic!()
    };
    near(m.pressure_bar, 1.0176);
}
