//! Property tests: proptest generates thousands of random inputs per run and, on a
//! failure, shrinks the input to a minimal example.
//!
//! - `parse` never panics on anything (FR-DAT-009). The cargo-fuzz targets in `fuzz/` go
//!   further (docs/dev/fuzzing.md); these run with every `cargo test`.
//! - Whatever we encode parses back to the same values (within encoding precision): every
//!   sentence we read and write, the GPS ones and the instruments' (FR-DAT-001).

use nmea0183::{
    Alr, Date, DepthBelow, Dpt, FixMode, FixQuality, FixType, Gga, Gll, Gsa, Gsv, GsvAssembler,
    Hdg, Hdm, Hdt, LatLon, Mda, Measurement, Message, Mtw, Mwd, Mwv, Rmc, Rot, Rpm, RpmSource, Rsa,
    SatelliteInfo, Talker, UtcTime, Vdm, Vdr, Vhw, Vlw, Vtg, WindReference, Xdr, Zda, checksum,
    encode, parse,
};
use proptest::prelude::*;

proptest! {
    #[test]
    fn never_panics_on_any_text(line in "\\PC{0,120}") {
        let _ = parse(&line);
    }

    /// Random field contents behind a *correct* checksum, so the input gets past
    /// framing and into the field parsers, where the interesting bugs live.
    #[test]
    fn never_panics_on_plausible_sentences(
        kind in prop::sample::select(vec!["RMC", "GGA", "GLL", "VTG", "HDT", "HDM", "HDG", "ZDA", "GSA", "GSV"]),
        fields in prop::collection::vec("[0-9NSEWAVMTFK.\\-]{0,12}", 0..16),
    ) {
        let body = format!("GP{kind},{}", fields.join(","));
        let _ = parse(&format!("${body}*{:02X}", checksum(&body)));
    }

    #[test]
    fn rmc_round_trips(
        rmc in rmc_strategy(),
        talker in prop::sample::select(vec![Talker::GP, Talker::GN]),
    ) {
        let line = encode(talker, &Message::Rmc(rmc.clone()));
        let parsed = parse(&line).unwrap();
        prop_assert_eq!(parsed.talker, talker);
        let Message::Rmc(back) = parsed.message else { panic!("not RMC: {line}") };
        prop_assert_eq!(back.time.map(|t| t.millis / 10), rmc.time.map(|t| t.millis / 10));
        prop_assert_eq!(back.date, rmc.date);
        prop_assert_eq!(back.mode, rmc.mode);
        prop_assert!(close_pos(back.position, rmc.position), "{line}");
        prop_assert!(close(back.sog_knots, rmc.sog_knots, 0.05));
        prop_assert!(close(back.cog_true_deg, rmc.cog_true_deg, 0.05));
        prop_assert!(close(back.magnetic_variation_deg, rmc.magnetic_variation_deg, 0.05));
    }

    #[test]
    fn gga_round_trips(gga in gga_strategy()) {
        let line = encode(Talker::GN, &Message::Gga(gga.clone()));
        let Message::Gga(back) = parse(&line).unwrap().message else { panic!("not GGA: {line}") };
        prop_assert_eq!(back.quality, gga.quality);
        prop_assert_eq!(back.satellites, gga.satellites);
        prop_assert_eq!(back.dgps_station, gga.dgps_station);
        prop_assert!(close_pos(back.position, gga.position), "{line}");
        prop_assert!(close(back.altitude_m, gga.altitude_m, 0.05));
        prop_assert!(close(back.hdop, gga.hdop, 0.05));
    }

    /// Any heading, including ones just under 360° that round up, encodes to a line we
    /// parse back to within 0.05° (measured around the circle).
    #[test]
    fn gll_round_trips(
        position in prop::option::of(position_strategy()),
        time in prop::option::of(time_strategy()),
        mode in prop::option::of(mode_strategy()),
    ) {
        let gll = Gll { position, time, mode };
        let line = encode(Talker::GP, &Message::Gll(gll.clone()));
        let Message::Gll(back) = parse(&line).unwrap().message else { panic!("not GLL: {line}") };
        prop_assert!(close_pos(back.position, gll.position), "{line}");
        prop_assert_eq!(back.time.map(|t| t.millis / 10), gll.time.map(|t| t.millis / 10));
        prop_assert_eq!(back.mode, gll.mode);
    }

    #[test]
    fn vtg_round_trips(
        cog_true in prop::option::of(0.0..360.0f64),
        cog_magnetic in prop::option::of(0.0..360.0f64),
        sog in prop::option::of(0.0..100.0f64),
        mode in prop::option::of(mode_strategy()),
    ) {
        let vtg = Vtg { cog_true_deg: cog_true, cog_magnetic_deg: cog_magnetic, sog_knots: sog, mode };
        let line = encode(Talker::GP, &Message::Vtg(vtg));
        let Message::Vtg(back) = parse(&line).unwrap().message else { panic!("not VTG: {line}") };
        prop_assert!(close_heading(back.cog_true_deg, cog_true), "{line}");
        prop_assert!(close_heading(back.cog_magnetic_deg, cog_magnetic), "{line}");
        prop_assert!(close(back.sog_knots, sog, 0.05), "{line}");
        prop_assert_eq!(back.mode, mode);
    }

    #[test]
    fn zda_round_trips(
        time in prop::option::of(time_strategy()),
        date in prop::option::of((1980u16..2100, 1u8..=12, 1u8..=28)),
        zone in prop::option::of(-13 * 60 - 59..=13 * 60 + 59i16),
    ) {
        let zda = Zda {
            time,
            date: date.map(|(year, month, day)| Date { year, month, day }),
            local_zone_offset_min: zone,
        };
        let line = encode(Talker::GP, &Message::Zda(zda.clone()));
        let Message::Zda(back) = parse(&line).unwrap().message else { panic!("not ZDA: {line}") };
        prop_assert_eq!(back.time.map(|t| t.millis / 10), zda.time.map(|t| t.millis / 10));
        prop_assert_eq!(back.date, zda.date);
        prop_assert_eq!(back.local_zone_offset_min, zda.local_zone_offset_min);
    }

    #[test]
    fn gsa_round_trips(
        auto_selection in prop::option::of(any::<bool>()),
        fix_type in prop::option::of(prop::sample::select(vec![
            FixType::NoFix,
            FixType::Fix2d,
            FixType::Fix3d,
        ])),
        satellites in prop::collection::vec(1u16..=999, 0..=12),
        dops in prop::option::of((0.0..50.0f64, 0.0..50.0f64, 0.0..50.0f64)),
        system_id in prop::option::of(1u8..=6),
    ) {
        let gsa = Gsa {
            auto_selection,
            fix_type,
            satellites,
            pdop: dops.map(|d| d.0),
            hdop: dops.map(|d| d.1),
            vdop: dops.map(|d| d.2),
            system_id,
        };
        let line = encode(Talker::GN, &Message::Gsa(gsa.clone()));
        let Message::Gsa(back) = parse(&line).unwrap().message else { panic!("not GSA: {line}") };
        prop_assert_eq!(back.auto_selection, gsa.auto_selection);
        prop_assert_eq!(back.fix_type, gsa.fix_type);
        prop_assert_eq!(&back.satellites, &gsa.satellites);
        prop_assert!(close(back.pdop, gsa.pdop, 0.05) && close(back.vdop, gsa.vdop, 0.05));
        prop_assert_eq!(back.system_id, gsa.system_id);
    }

    #[test]
    fn gsv_round_trips(gsv in gsv_strategy()) {
        let line = encode(Talker::GP, &Message::Gsv(gsv.clone()));
        let Message::Gsv(back) = parse(&line).unwrap().message else { panic!("not GSV: {line}") };
        prop_assert_eq!(back, gsv);
    }

    /// Whatever order parts arrive in, the assembler never panics, and anything it
    /// returns is exactly the satellites of one in-order run "1 of n" ... "n of n".
    #[test]
    fn gsv_assembler_only_returns_complete_groups(
        parts in prop::collection::vec((1u8..=3, 1u8..=3, prop::sample::select(vec!["GP", "GL"])), 0..40),
    ) {
        let mut assembler = GsvAssembler::default();
        for (total, number, talker) in parts {
            if number > total {
                continue;
            }
            let talker = Talker::new(talker).unwrap();
            // Satellite ID encodes (message number) so we can check the order.
            let gsv = Gsv {
                total_messages: total,
                message_number: number,
                satellites_in_view: None,
                satellites: vec![SatelliteInfo {
                    id: u16::from(number),
                    elevation_deg: None,
                    azimuth_deg: None,
                    snr_db: None,
                }],
                signal_id: None,
            };
            if let Some(done) = assembler.add(talker, &gsv) {
                prop_assert_eq!(done.talker, talker);
                let ids: Vec<u16> = done.satellites.iter().map(|s| s.id).collect();
                prop_assert_eq!(ids, (1..=u16::from(total)).collect::<Vec<_>>());
            }
        }
    }

    #[test]
    fn hdt_round_trips(heading in prop::option::of(0.0..360.0f64)) {
        let line = encode(Talker::HE, &Message::Hdt(Hdt { heading_true_deg: heading }));
        let Message::Hdt(back) = parse(&line).unwrap().message else { panic!("not HDT: {line}") };
        prop_assert!(close_heading(back.heading_true_deg, heading), "{line}");
    }

    #[test]
    fn hdm_round_trips(heading in prop::option::of(0.0..360.0f64)) {
        let line = encode(Talker::HC, &Message::Hdm(Hdm { heading_magnetic_deg: heading }));
        let Message::Hdm(back) = parse(&line).unwrap().message else { panic!("not HDM: {line}") };
        prop_assert!(close_heading(back.heading_magnetic_deg, heading), "{line}");
    }

    #[test]
    fn hdg_round_trips(
        sensor in prop::option::of(0.0..360.0f64),
        deviation in prop::option::of(-30.0..30.0f64),
        variation in prop::option::of(-30.0..30.0f64),
    ) {
        let hdg = Hdg {
            sensor_heading_deg: sensor,
            deviation_deg: deviation,
            magnetic_variation_deg: variation,
        };
        let line = encode(Talker::HC, &Message::Hdg(hdg));
        let Message::Hdg(back) = parse(&line).unwrap().message else { panic!("not HDG: {line}") };
        prop_assert!(close_heading(back.sensor_heading_deg, sensor), "{line}");
        prop_assert!(close(back.deviation_deg, deviation, 0.05), "{line}");
        prop_assert!(close(back.magnetic_variation_deg, variation, 0.05), "{line}");
    }

    #[test]
    fn depth_round_trips(
        depth in prop::option::of(0.0..1000.0f64),
        offset in prop::option::of(-10.0..10.0f64),
        range in prop::option::of(1.0..1000.0f64),
        kind in 0usize..3,
    ) {
        let dpt = Dpt { depth_m: depth, offset_m: offset, range_m: range };
        let line = encode(Talker::II, &Message::Dpt(dpt));
        let Message::Dpt(back) = parse(&line).unwrap().message else { panic!("not DPT: {line}") };
        prop_assert!(close(back.depth_m, depth, TENTH), "{line}");
        prop_assert!(close(back.offset_m, offset, TENTH), "{line}");
        prop_assert!(close(back.range_m, range, 0.5 + 1e-9), "{line}");

        let below = DepthBelow { depth_m: depth };
        let m = [Message::Dbt, Message::Dbs, Message::Dbk][kind](below);
        let line = encode(Talker::II, &m);
        let back = parse(&line).unwrap().message;
        prop_assert_eq!(back.formatter(), m.formatter());
        let (Message::Dbt(b) | Message::Dbs(b) | Message::Dbk(b)) = back else { panic!("{line}") };
        prop_assert!(close(b.depth_m, depth, TENTH), "{line}");
    }

    #[test]
    fn wind_round_trips(
        angle in prop::option::of(0.0..360.0f64),
        relative in any::<bool>(),
        speed in prop::option::of(0.0..100.0f64),
        true_dir in prop::option::of(0.0..360.0f64),
        magnetic_dir in prop::option::of(0.0..360.0f64),
    ) {
        let reference = Some(if relative { WindReference::Relative } else { WindReference::True });
        let mwv = Mwv { angle_deg: angle, reference, speed_knots: speed };
        let line = encode(Talker::II, &Message::Mwv(mwv));
        let Message::Mwv(back) = parse(&line).unwrap().message else { panic!("not MWV: {line}") };
        prop_assert!(close_heading(back.angle_deg, angle), "{line}");
        prop_assert!(close(back.speed_knots, speed, TENTH), "{line}");
        if angle.is_some() || speed.is_some() {
            prop_assert_eq!(back.reference, reference);
        }

        let mwd = Mwd {
            direction_true_deg: true_dir,
            direction_magnetic_deg: magnetic_dir,
            speed_knots: speed,
        };
        let line = encode(Talker::II, &Message::Mwd(mwd));
        let Message::Mwd(back) = parse(&line).unwrap().message else { panic!("not MWD: {line}") };
        prop_assert!(close_heading(back.direction_true_deg, true_dir), "{line}");
        prop_assert!(close_heading(back.direction_magnetic_deg, magnetic_dir), "{line}");
        prop_assert!(close(back.speed_knots, speed, TENTH), "{line}");
    }

    #[test]
    fn water_round_trips(
        celsius in prop::option::of(-5.0..40.0f64),
        heading_true in prop::option::of(0.0..360.0f64),
        heading_magnetic in prop::option::of(0.0..360.0f64),
        speed in prop::option::of(0.0..50.0f64),
        total in prop::option::of(0.0..100_000.0f64),
        trip in prop::option::of(0.0..1000.0f64),
        set_true in prop::option::of(0.0..360.0f64),
        set_magnetic in prop::option::of(0.0..360.0f64),
        drift in prop::option::of(0.0..10.0f64),
    ) {
        let line = encode(Talker::II, &Message::Mtw(Mtw { celsius }));
        let Message::Mtw(back) = parse(&line).unwrap().message else { panic!("not MTW: {line}") };
        prop_assert!(close(back.celsius, celsius, TENTH), "{line}");

        let vhw = Vhw {
            heading_true_deg: heading_true,
            heading_magnetic_deg: heading_magnetic,
            speed_knots: speed,
        };
        let line = encode(Talker::II, &Message::Vhw(vhw));
        let Message::Vhw(back) = parse(&line).unwrap().message else { panic!("not VHW: {line}") };
        prop_assert!(close_heading(back.heading_true_deg, heading_true), "{line}");
        prop_assert!(close_heading(back.heading_magnetic_deg, heading_magnetic), "{line}");
        prop_assert!(close(back.speed_knots, speed, HUNDREDTH), "{line}");

        let line = encode(Talker::II, &Message::Vlw(Vlw { total_nm: total, trip_nm: trip }));
        let Message::Vlw(back) = parse(&line).unwrap().message else { panic!("not VLW: {line}") };
        prop_assert!(close(back.total_nm, total, HUNDREDTH), "{line}");
        prop_assert!(close(back.trip_nm, trip, HUNDREDTH), "{line}");

        let vdr = Vdr { set_true_deg: set_true, set_magnetic_deg: set_magnetic, drift_knots: drift };
        let line = encode(Talker::II, &Message::Vdr(vdr));
        let Message::Vdr(back) = parse(&line).unwrap().message else { panic!("not VDR: {line}") };
        prop_assert!(close_heading(back.set_true_deg, set_true), "{line}");
        prop_assert!(close_heading(back.set_magnetic_deg, set_magnetic), "{line}");
        prop_assert!(close(back.drift_knots, drift, TENTH), "{line}");
    }

    #[test]
    fn steering_and_engines_round_trip(
        starboard in prop::option::of(-45.0..45.0f64),
        port in prop::option::of(-45.0..45.0f64),
        turn in prop::option::of(-500.0..500.0f64),
        shaft in any::<bool>(),
        number in 0u8..10,
        rpm in prop::option::of(-4000.0..4000.0f64),
        pitch in prop::option::of(-100.0..100.0f64),
    ) {
        let line = encode(Talker::II, &Message::Rsa(Rsa { starboard_deg: starboard, port_deg: port }));
        let Message::Rsa(back) = parse(&line).unwrap().message else { panic!("not RSA: {line}") };
        prop_assert!(close(back.starboard_deg, starboard, TENTH), "{line}");
        prop_assert!(close(back.port_deg, port, TENTH), "{line}");

        let line = encode(Talker::II, &Message::Rot(Rot { deg_per_min: turn }));
        let Message::Rot(back) = parse(&line).unwrap().message else { panic!("not ROT: {line}") };
        prop_assert!(close(back.deg_per_min, turn, TENTH), "{line}");

        let source = if shaft { RpmSource::Shaft } else { RpmSource::Engine };
        let m = Rpm { source, number, rpm, pitch_percent: pitch };
        let line = encode(Talker::II, &Message::Rpm(m.clone()));
        let Message::Rpm(back) = parse(&line).unwrap().message else { panic!("not RPM: {line}") };
        prop_assert_eq!((back.source, back.number), (m.source, m.number));
        prop_assert!(close(back.rpm, rpm, 0.5 + 1e-9), "{line}");
        prop_assert!(close(back.pitch_percent, pitch, TENTH), "{line}");
    }

    #[test]
    fn mda_round_trips(
        pressure in prop::option::of(0.9..1.1f64),
        air in prop::option::of(-20.0..45.0f64),
        water in prop::option::of(-2.0..35.0f64),
        humidity in prop::option::of(0.0..100.0f64),
        dew in prop::option::of(-20.0..30.0f64),
        wind_true in prop::option::of(0.0..360.0f64),
        wind_magnetic in prop::option::of(0.0..360.0f64),
        wind in prop::option::of(0.0..100.0f64),
    ) {
        let mda = Mda {
            pressure_bar: pressure,
            air_celsius: air,
            water_celsius: water,
            humidity_percent: humidity,
            dew_point_celsius: dew,
            wind_true_deg: wind_true,
            wind_magnetic_deg: wind_magnetic,
            wind_knots: wind,
        };
        let line = encode(Talker::II, &Message::Mda(mda));
        let Message::Mda(back) = parse(&line).unwrap().message else { panic!("not MDA: {line}") };
        prop_assert!(close(back.pressure_bar, pressure, 0.000_05 + 1e-9), "{line}");
        prop_assert!(close(back.air_celsius, air, TENTH), "{line}");
        prop_assert!(close(back.water_celsius, water, TENTH), "{line}");
        prop_assert!(close(back.humidity_percent, humidity, TENTH), "{line}");
        prop_assert!(close(back.dew_point_celsius, dew, TENTH), "{line}");
        prop_assert!(close_heading(back.wind_true_deg, wind_true), "{line}");
        prop_assert!(close_heading(back.wind_magnetic_deg, wind_magnetic), "{line}");
        prop_assert!(close(back.wind_knots, wind, TENTH), "{line}");
    }

    /// An alarm's words come back whole, commas and all.
    #[test]
    fn alr_round_trips(
        time in prop::option::of(time_strategy()),
        id in 0u16..1000,
        active in any::<bool>(),
        acknowledged in any::<bool>(),
        text in "[A-Za-z0-9 .,:/-]{0,40}",
    ) {
        let alr = Alr { time, id, active, acknowledged, text };
        let line = encode(Talker::II, &Message::Alr(alr.clone()));
        let Message::Alr(back) = parse(&line).unwrap().message else { panic!("not ALR: {line}") };
        prop_assert_eq!(back.time.map(|t| t.millis / 10), alr.time.map(|t| t.millis / 10));
        prop_assert_eq!(
            (back.id, back.active, back.acknowledged, back.text),
            (alr.id, alr.active, alr.acknowledged, alr.text)
        );
    }

    #[test]
    fn xdr_round_trips(
        measurements in prop::collection::vec(
            (
                prop::sample::select(vec!['A', 'C', 'P', 'H', 'U', 'I', 'T', 'G']),
                prop::option::of(-10_000.0..10_000.0f64),
                prop::option::of(prop::sample::select(vec!['C', 'B', 'P', 'V', 'A', 'D'])),
                "[A-Za-z0-9#_]{0,12}",
            ),
            1..6,
        ),
    ) {
        let xdr = Xdr {
            measurements: measurements
                .into_iter()
                .map(|(kind, value, unit, name)| Measurement { kind, value, unit, name })
                .collect(),
        };
        let line = encode(Talker::II, &Message::Xdr(xdr.clone()));
        let Message::Xdr(back) = parse(&line).unwrap().message else { panic!("not XDR: {line}") };
        prop_assert_eq!(back.measurements.len(), xdr.measurements.len(), "{}", line);
        for (b, m) in back.measurements.iter().zip(&xdr.measurements) {
            prop_assert_eq!((b.kind, b.unit, &b.name), (m.kind, m.unit, &m.name), "{}", line);
            prop_assert!(close(b.value, m.value, 0.005 + 1e-9), "{line}");
        }
    }

    /// AIS fragments, from other ships (VDM) and our own transponder (VDO), keep their
    /// payload bit for bit.
    #[test]
    fn vdm_round_trips(
        own in any::<bool>(),
        fragments in 1u8..10,
        fragment in 1u8..10,
        sequence_id in prop::option::of(0u8..10),
        channel in prop::option::of(prop::sample::select(vec!['A', 'B', '1', '2'])),
        payload in "[0-9:;<=>?@A-W`a-w]{1,60}",
        fill_bits in 0u8..6,
    ) {
        let vdm = Vdm {
            fragments,
            fragment: fragment.min(fragments),
            sequence_id,
            channel,
            payload,
            fill_bits,
        };
        let m = if own { Message::Vdo(vdm.clone()) } else { Message::Vdm(vdm.clone()) };
        let line = encode(Talker::AI, &m);
        prop_assert!(line.starts_with('!'), "{line}");
        let back = parse(&line).unwrap().message;
        prop_assert_eq!(back, m);
    }
}

/// A field sent to 0.1 comes back within half of that (and a hair, for the float).
const TENTH: f64 = 0.05 + 1e-9;
/// A field sent to 0.01.
const HUNDREDTH: f64 = 0.005 + 1e-9;

/// Headings survive encoding to 0.05°, measured around the circle (359.96 → 0.0 is fine).
fn close_heading(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            let diff = (a - b).rem_euclid(360.0);
            diff.min(360.0 - diff) <= 0.05 + 1e-9
        }
        _ => false,
    }
}

/// Positions survive encoding to 1/10000 minute (~0.2 m).
fn close_pos(a: Option<LatLon>, b: Option<LatLon>) -> bool {
    let tol = 1.0 / 60.0 / 10_000.0;
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => (a.lat - b.lat).abs() <= tol && (a.lon - b.lon).abs() <= tol,
        _ => false,
    }
}

fn close(a: Option<f64>, b: Option<f64>, tol: f64) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => (a - b).abs() <= tol,
        _ => false,
    }
}

fn time_strategy() -> impl Strategy<Value = UtcTime> {
    (0u8..24, 0u8..60, 0u8..60, 0u16..1000).prop_map(|(hour, minute, second, millis)| UtcTime {
        hour,
        minute,
        second,
        millis,
    })
}

fn position_strategy() -> impl Strategy<Value = LatLon> {
    (-90.0..=90.0f64, -180.0..=180.0f64).prop_map(|(lat, lon)| LatLon { lat, lon })
}

fn mode_strategy() -> impl Strategy<Value = FixMode> {
    prop::sample::select(vec![
        FixMode::Autonomous,
        FixMode::Differential,
        FixMode::NotValid,
        FixMode::Simulator,
    ])
}

fn gsv_strategy() -> impl Strategy<Value = Gsv> {
    let satellite = (
        1u16..=999,
        prop::option::of(0u8..=90),
        prop::option::of(0u16..=359),
        prop::option::of(0u8..=99),
    )
        .prop_map(|(id, elevation_deg, azimuth_deg, snr_db)| SatelliteInfo {
            id,
            elevation_deg,
            azimuth_deg,
            snr_db,
        });
    (
        1u8..=9,
        prop::option::of(0u8..=99),
        prop::collection::vec(satellite, 0..=4),
        prop::option::of(1u8..=9),
    )
        .prop_flat_map(|(total, in_view, satellites, signal_id)| {
            (1..=total).prop_map(move |message_number| Gsv {
                total_messages: total,
                message_number,
                satellites_in_view: in_view,
                satellites: satellites.clone(),
                signal_id,
            })
        })
}

fn rmc_strategy() -> impl Strategy<Value = Rmc> {
    (
        prop::option::of(time_strategy()),
        prop::option::of(position_strategy()),
        prop::option::of(0.0..100.0f64),
        prop::option::of(0.0..359.9f64),
        prop::option::of((1980u16..2080, 1u8..=12, 1u8..=28)),
        prop::option::of(-30.0..30.0f64),
        prop::option::of(mode_strategy()),
    )
        .prop_map(|(time, position, sog, cog, date, variation, mode)| Rmc {
            time,
            position,
            sog_knots: sog,
            cog_true_deg: cog,
            date: date.map(|(year, month, day)| Date { year, month, day }),
            magnetic_variation_deg: variation,
            mode,
        })
}

fn gga_strategy() -> impl Strategy<Value = Gga> {
    (
        prop::option::of(time_strategy()),
        prop::option::of(position_strategy()),
        0u8..=8,
        prop::option::of(0u8..=99),
        prop::option::of(0.0..50.0f64),
        prop::option::of(-100.0..9000.0f64),
        prop::option::of(0u16..=1023),
    )
        .prop_map(
            |(time, position, q, satellites, hdop, altitude_m, dgps_station)| Gga {
                time,
                position,
                quality: FixQuality::from_digit(q).unwrap(),
                satellites,
                hdop,
                altitude_m,
                geoid_separation_m: None,
                dgps_age_s: None,
                dgps_station,
            },
        )
}
