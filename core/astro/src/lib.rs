//! The sun and the moon from the date and the boat's position, on the device (no internet):
//! when they rise and set, twilight, and the moon's phase, for the sun and moon tiles (docs/10
//! §10.12).
//!
//! The formulas are Jean Meeus's, *Astronomical Algorithms* (2nd ed., 1998), the ones NOAA's
//! solar calculator uses: the sun to about 0.01°, the moon to a few hundredths of a degree from the
//! main terms of his tables 47.A and 47.B. Rise and set times come out within a minute or two,
//! which is what a sailor reads them to. Times are unix seconds (UTC); angles are degrees.

/// The sun's centre this far below the horizon at sunrise and sunset: its radius and the
/// atmosphere's bending of its light.
pub const SUNRISE_DEG: f64 = -0.833;
/// Civil twilight ends (dusk) and begins (dawn): enough light to see the horizon and work on deck.
pub const CIVIL_DEG: f64 = -6.0;
/// Nautical twilight: the horizon can no longer be seen for a sight.
pub const NAUTICAL_DEG: f64 = -12.0;

fn sin(d: f64) -> f64 {
    d.to_radians().sin()
}
fn cos(d: f64) -> f64 {
    d.to_radians().cos()
}
fn norm(d: f64) -> f64 {
    d.rem_euclid(360.0)
}

/// The Julian day of a unix time.
pub fn julian_day(unix: f64) -> f64 {
    unix / 86400.0 + 2_440_587.5
}

/// Julian centuries since J2000.0.
fn centuries(unix: f64) -> f64 {
    (julian_day(unix) - 2_451_545.0) / 36525.0
}

/// Where a body is on the sky, seen from the earth's centre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Equatorial {
    pub ra_deg: f64,
    pub dec_deg: f64,
}

/// The obliquity of the ecliptic, with the main term of the nutation (Meeus 22.2, 25.8).
fn obliquity(t: f64) -> f64 {
    let omega = 125.04 - 1934.136 * t;
    23.439_291_111 - 0.013_004_166_7 * t - 1.638_9e-7 * t * t
        + 5.036_1e-7 * t * t * t
        + 0.002_56 * cos(omega)
}

fn to_equatorial(lambda: f64, beta: f64, eps: f64) -> Equatorial {
    let ra = (sin(lambda) * cos(eps) - beta.to_radians().tan() * sin(eps))
        .atan2(cos(lambda))
        .to_degrees();
    let dec = (sin(beta) * cos(eps) + cos(beta) * sin(eps) * sin(lambda))
        .clamp(-1.0, 1.0)
        .asin()
        .to_degrees();
    Equatorial {
        ra_deg: norm(ra),
        dec_deg: dec,
    }
}

/// The sun's apparent longitude on the ecliptic, and where it is on the sky (Meeus ch. 25, the
/// lower accuracy method: about 0.01°).
pub fn sun(unix: f64) -> (f64, Equatorial) {
    let t = centuries(unix);
    let l0 = 280.466_46 + 36_000.769_83 * t + 0.000_303_2 * t * t;
    let m = 357.529_11 + 35_999.050_29 * t - 0.000_153_7 * t * t;
    let c = (1.914_602 - 0.004_817 * t - 0.000_014 * t * t) * sin(m)
        + (0.019_993 - 0.000_101 * t) * sin(2.0 * m)
        + 0.000_289 * sin(3.0 * m);
    let omega = 125.04 - 1934.136 * t;
    let lambda = norm(l0 + c - 0.005_69 - 0.004_78 * sin(omega));
    (lambda, to_equatorial(lambda, 0.0, obliquity(t)))
}

/// The moon: its longitude and latitude on the ecliptic, its distance in km, and where it is
/// on the sky.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moon {
    pub lambda_deg: f64,
    pub beta_deg: f64,
    pub distance_km: f64,
    pub sky: Equatorial,
}

// Meeus tables 47.A and 47.B, their main terms: the multiples of D, M, M', F, then the sine
// coefficient (and for 47.A the distance's cosine one), in millionths of a degree and metres.
#[rustfmt::skip]
const LON_DIST: [(i8, i8, i8, i8, f64, f64); 32] = [
    (0, 0, 1, 0, 6_288_774.0, -20_905_355.0), (2, 0, -1, 0, 1_274_027.0, -3_699_111.0),
    (2, 0, 0, 0, 658_314.0, -2_955_968.0),    (0, 0, 2, 0, 213_618.0, -569_925.0),
    (0, 1, 0, 0, -185_116.0, 48_888.0),       (0, 0, 0, 2, -114_332.0, -3_149.0),
    (2, 0, -2, 0, 58_793.0, 246_158.0),       (2, -1, -1, 0, 57_066.0, -152_138.0),
    (2, 0, 1, 0, 53_322.0, -170_733.0),       (2, -1, 0, 0, 45_758.0, -204_586.0),
    (0, 1, -1, 0, -40_923.0, -129_620.0),     (1, 0, 0, 0, -34_720.0, 108_743.0),
    (0, 1, 1, 0, -30_383.0, 104_755.0),       (2, 0, 0, -2, 15_327.0, 10_321.0),
    (0, 0, 1, 2, -12_528.0, 0.0),             (0, 0, 1, -2, 10_980.0, 79_661.0),
    (4, 0, -1, 0, 10_675.0, -34_782.0),       (0, 0, 3, 0, 10_034.0, -23_210.0),
    (4, 0, -2, 0, 8_548.0, -21_636.0),        (2, 1, -1, 0, -7_888.0, 24_208.0),
    (2, 1, 0, 0, -6_766.0, 30_824.0),         (1, 0, -1, 0, -5_163.0, -8_379.0),
    (1, 1, 0, 0, 4_987.0, -16_675.0),         (2, -1, 1, 0, 4_036.0, -12_831.0),
    (2, 0, 2, 0, 3_994.0, -10_445.0),         (4, 0, 0, 0, 3_861.0, -11_650.0),
    (2, 0, -3, 0, 3_665.0, 14_403.0),         (0, 1, -2, 0, -2_689.0, -7_003.0),
    (2, 0, -1, 2, -2_602.0, 0.0),             (2, -1, -2, 0, 2_390.0, 10_056.0),
    (1, 0, 1, 0, -2_348.0, 6_322.0),          (2, -2, 0, 0, 2_236.0, -9_884.0),
];
#[rustfmt::skip]
const LAT: [(i8, i8, i8, i8, f64); 20] = [
    (0, 0, 0, 1, 5_128_122.0), (0, 0, 1, 1, 280_602.0), (0, 0, 1, -1, 277_693.0),
    (2, 0, 0, -1, 173_237.0),  (2, 0, -1, 1, 55_413.0), (2, 0, -1, -1, 46_271.0),
    (2, 0, 0, 1, 32_573.0),    (0, 0, 2, 1, 17_198.0),  (2, 0, 1, -1, 9_266.0),
    (0, 0, 2, -1, 8_822.0),    (2, -1, 0, -1, 8_216.0), (2, 0, -2, -1, 4_324.0),
    (2, 0, 1, 1, 4_200.0),     (2, 1, 0, -1, -3_359.0), (2, -1, -1, 1, 2_463.0),
    (2, -1, 0, 1, 2_211.0),    (2, -1, -1, -1, 2_065.0), (0, 1, -1, -1, -1_870.0),
    (4, 0, -1, -1, 1_828.0),   (0, 1, 0, 1, -1_794.0),
];

/// The moon (Meeus ch. 47, the main terms).
pub fn moon(unix: f64) -> Moon {
    let t = centuries(unix);
    let (t2, t3, t4) = (t * t, t * t * t, t * t * t * t);
    let lp = 218.316_447_7 + 481_267.881_234_21 * t - 0.001_578_6 * t2 + t3 / 538_841.0
        - t4 / 65_194_000.0;
    let d = 297.850_192_1 + 445_267.111_403_4 * t - 0.001_881_9 * t2 + t3 / 545_868.0
        - t4 / 113_065_000.0;
    let m = 357.529_109_2 + 35_999.050_290_9 * t - 0.000_153_6 * t2 + t3 / 24_490_000.0;
    let mp = 134.963_396_4 + 477_198.867_505_5 * t + 0.008_741_4 * t2 + t3 / 69_699.0
        - t4 / 14_712_000.0;
    let f = 93.272_095_0 + 483_202.017_523_3 * t - 0.003_653_9 * t2 - t3 / 3_526_000.0
        + t4 / 863_310_000.0;
    let a1 = 119.75 + 131.849 * t;
    let a2 = 53.09 + 479_264.290 * t;
    let a3 = 313.45 + 481_266.484 * t;
    // The earth's orbit's eccentricity shrinking: terms with the sun's anomaly M scale by it.
    let e = 1.0 - 0.002_516 * t - 0.000_007_4 * t2;
    let scale = |mm: i8| match mm.abs() {
        1 => e,
        2 => e * e,
        _ => 1.0,
    };
    let arg = |dd: i8, mm: i8, mpp: i8, ff: i8| {
        f64::from(dd) * d + f64::from(mm) * m + f64::from(mpp) * mp + f64::from(ff) * f
    };
    let (mut sl, mut sr, mut sb) = (0.0, 0.0, 0.0);
    for &(dd, mm, mpp, ff, l, r) in &LON_DIST {
        let a = arg(dd, mm, mpp, ff);
        sl += l * scale(mm) * sin(a);
        sr += r * scale(mm) * cos(a);
    }
    for &(dd, mm, mpp, ff, b) in &LAT {
        sb += b * scale(mm) * sin(arg(dd, mm, mpp, ff));
    }
    sl += 3958.0 * sin(a1) + 1962.0 * sin(lp - f) + 318.0 * sin(a2);
    sb += -2235.0 * sin(lp)
        + 382.0 * sin(a3)
        + 175.0 * sin(a1 - f)
        + 175.0 * sin(a1 + f)
        + 127.0 * sin(lp - mp)
        - 115.0 * sin(lp + mp);
    let lambda = norm(lp + sl / 1e6);
    let beta = sb / 1e6;
    Moon {
        lambda_deg: lambda,
        beta_deg: beta,
        distance_km: 385_000.56 + sr / 1000.0,
        sky: to_equatorial(lambda, beta, obliquity(t)),
    }
}

/// Greenwich mean sidereal time, degrees (Meeus 12.4).
pub fn sidereal_deg(unix: f64) -> f64 {
    let jd = julian_day(unix);
    let t = (jd - 2_451_545.0) / 36525.0;
    norm(
        280.460_618_37 + 360.985_647_366_29 * (jd - 2_451_545.0) + 0.000_387_933 * t * t
            - t * t * t / 38_710_000.0,
    )
}

/// How high a body at `sky` is above the horizon at `lat`, `lon` (east positive), degrees.
pub fn altitude(sky: Equatorial, unix: f64, lat: f64, lon: f64) -> f64 {
    let h = sidereal_deg(unix) + lon - sky.ra_deg;
    (sin(lat) * sin(sky.dec_deg) + cos(lat) * cos(sky.dec_deg) * cos(h))
        .clamp(-1.0, 1.0)
        .asin()
        .to_degrees()
}

pub fn sun_altitude(unix: f64, lat: f64, lon: f64) -> f64 {
    altitude(sun(unix).1, unix, lat, lon)
}

/// The moon's altitude less the height at which it rises and sets: its parallax lifts the
/// horizon for it, its radius and the atmosphere lower it (Meeus ch. 15).
fn moon_above_rising(unix: f64, lat: f64, lon: f64) -> f64 {
    let m = moon(unix);
    let parallax = (6378.14 / m.distance_km).asin().to_degrees();
    altitude(m.sky, unix, lat, lon) - (0.7275 * parallax - 0.5667)
}

/// What happens when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Sunrise,
    Sunset,
    CivilDawn,
    CivilDusk,
    NauticalDawn,
    NauticalDusk,
    Moonrise,
    Moonset,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Event {
    pub kind: Kind,
    pub unix: f64,
}

/// The most steps `crossings` takes: the callers need a few hundred.
const MOST_STEPS: usize = 10_000;

/// The times `f` crosses zero between `from` and `to`, looked for every `step` seconds and then
/// narrowed to a few seconds, each with whether it went up. At most [`MOST_STEPS`] steps, and
/// none at a time so large that a step doesn't move it.
fn crossings(f: impl Fn(f64) -> f64, from: f64, to: f64, step: f64) -> Vec<(f64, bool)> {
    let mut out = Vec::new();
    if !(from.is_finite() && to.is_finite() && step > 0.0) || to <= from {
        return out;
    }
    let (mut a, mut fa) = (from, f(from));
    for _ in 0..MOST_STEPS {
        let b = (a + step).min(to);
        if b <= a {
            break;
        }
        let fb = f(b);
        if (fa < 0.0) != (fb < 0.0) {
            let (mut lo, mut hi, flo) = (a, b, fa);
            for _ in 0..24 {
                let mid = 0.5 * (lo + hi);
                if (f(mid) < 0.0) == (flo < 0.0) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            out.push((0.5 * (lo + hi), fb >= 0.0));
        }
        a = b;
        fa = fb;
    }
    out
}

/// Sunrise, sunset, civil and nautical twilight, moonrise and moonset between `from` and `to`
/// at `lat`, `lon`, in time order. A day without a sunrise (polar night) or a sunset (midnight
/// sun) has none: the sun's altitude says which.
pub fn events(from: f64, to: f64, lat: f64, lon: f64) -> Vec<Event> {
    if !(lat.is_finite() && lon.is_finite()) {
        return Vec::new();
    }
    let lat = lat.clamp(-90.0, 90.0);
    let mut out = Vec::new();
    for (h0, up, down) in [
        (SUNRISE_DEG, Kind::Sunrise, Kind::Sunset),
        (CIVIL_DEG, Kind::CivilDawn, Kind::CivilDusk),
        (NAUTICAL_DEG, Kind::NauticalDawn, Kind::NauticalDusk),
    ] {
        for (unix, rising) in crossings(|t| sun_altitude(t, lat, lon) - h0, from, to, 600.0) {
            out.push(Event {
                kind: if rising { up } else { down },
                unix,
            });
        }
    }
    for (unix, rising) in crossings(|t| moon_above_rising(t, lat, lon), from, to, 600.0) {
        out.push(Event {
            kind: if rising {
                Kind::Moonrise
            } else {
                Kind::Moonset
            },
            unix,
        });
    }
    out.sort_by(|a, b| a.unix.total_cmp(&b.unix));
    out
}

/// The moon's phase: the share of its face lit (0 new to 1 full), where it is in its month
/// (0 new, 0.25 first quarter, 0.5 full, 0.75 last quarter), and whether it's growing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Phase {
    pub illumination: f64,
    pub age: f64,
    pub waxing: bool,
}

/// How far the moon is ahead of the sun along the ecliptic, 0 to 360 (0 new, 180 full).
fn elongation(unix: f64) -> f64 {
    norm(moon(unix).lambda_deg - sun(unix).0)
}

/// The moon's phase (Meeus ch. 48: the lit share from the angle sun-moon-earth).
pub fn phase(unix: f64) -> Phase {
    let m = moon(unix);
    let (sun_lambda, _) = sun(unix);
    let psi = (cos(m.beta_deg) * cos(m.lambda_deg - sun_lambda))
        .clamp(-1.0, 1.0)
        .acos();
    // The sun's distance, near enough: the phase angle barely depends on it.
    let r = 149_597_870.0;
    let i = (r * psi.sin()).atan2(m.distance_km - r * psi.cos());
    let age = norm(m.lambda_deg - sun_lambda) / 360.0;
    Phase {
        illumination: (1.0 + i.cos()) / 2.0,
        age,
        waxing: age < 0.5,
    }
}

/// The next new moon (`target` 0) or full moon (`target` 180) after `unix`, within 31 days.
pub fn next_phase(unix: f64, target: f64) -> Option<f64> {
    // How far past the target the moon is, -180 to 180: it crosses 0 going up at the moment.
    let past = |t: f64| (elongation(t) - target + 540.0).rem_euclid(360.0) - 180.0;
    crossings(past, unix, unix + 31.0 * 86400.0, 6.0 * 3600.0)
        .into_iter()
        // A wrap from 180 to -180 is the opposite phase, not this one.
        .find(|&(t, up)| up && past(t).abs() < 1.0)
        .map(|(t, _)| t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_too_large_to_step_ends() {
        // A step of 600 s doesn't move 1e20; this used to loop for ever.
        assert!(events(1e20, 1e20 + 1e6, 47.6, -122.3).is_empty());
        // Its 6-hour step does move it: an answer (meaningless that far off), and an end.
        let _ = next_phase(1e20, 0.0);
        let _ = next_phase(1e300, 0.0);
    }

    /// A unix time from a Julian day (Meeus's examples are in dynamical time, about a minute
    /// from UT then: well within these tolerances).
    fn unix_of(jd: f64) -> f64 {
        (jd - 2_440_587.5) * 86400.0
    }

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol
    }

    #[test]
    fn the_sun_as_in_meeus_example_25a() {
        // 1992 October 13, 0h: apparent longitude 199.90895°, RA 198.38083°, Dec −7.78507°.
        let (lambda, sky) = sun(unix_of(2_448_908.5));
        assert!(close(lambda, 199.908_95, 0.002), "{lambda}");
        assert!(close(sky.ra_deg, 198.380_83, 0.003), "{}", sky.ra_deg);
        assert!(close(sky.dec_deg, -7.785_07, 0.002), "{}", sky.dec_deg);
    }

    #[test]
    fn the_moon_as_in_meeus_example_47a() {
        // 1992 April 12, 0h: λ 133.162655°, β −3.229126°, Δ 368409.7 km (all his terms; the main
        // ones here are within a few hundredths).
        let m = moon(unix_of(2_448_724.5));
        assert!(close(m.lambda_deg, 133.162_655, 0.03), "{}", m.lambda_deg);
        assert!(close(m.beta_deg, -3.229_126, 0.02), "{}", m.beta_deg);
        assert!(close(m.distance_km, 368_409.7, 60.0), "{}", m.distance_km);
    }

    #[test]
    fn the_lit_share_as_in_meeus_example_48a() {
        // The same moment: k = 0.6786, waxing.
        let p = phase(unix_of(2_448_724.5));
        assert!(close(p.illumination, 0.6786, 0.005), "{}", p.illumination);
        assert!(p.waxing);
    }

    #[test]
    fn sidereal_time_as_in_meeus_example_12a() {
        // 1987 April 10, 0h UT: 13h10m46.3668s.
        assert!(close(
            sidereal_deg(unix_of(2_446_895.5)),
            197.693_195,
            0.000_1
        ));
    }

    /// The first event of `kind` from `from`, as minutes past `from`.
    fn minutes(evs: &[Event], kind: Kind, from: f64) -> f64 {
        let e = evs.iter().find(|e| e.kind == kind).expect("event");
        (e.unix - from) / 60.0
    }

    #[test]
    fn seattle_sunrise_and_sunset_at_the_solstices() {
        // Seattle, 47.61 N 122.33 W. June 21, 2026: sunrise 05:11 PDT (12:11 UTC), and the first
        // sunset after midnight UTC is the evening before's, 21:11 PDT (04:11 UTC); December 21:
        // sunrise 07:55 PST (15:55 UTC), the evening before's sunset 16:20 PST (00:20 UTC).
        // Within 3 minutes.
        let (lat, lon) = (47.61, -122.33);
        let june = 1_782_000_000.0; // 2026-06-21 00:00 UTC
        let evs = events(june, june + 86400.0 * 1.5, lat, lon);
        assert!(close(
            minutes(&evs, Kind::Sunrise, june),
            12.0 * 60.0 + 11.0,
            3.0
        ));
        assert!(close(
            minutes(&evs, Kind::Sunset, june),
            4.0 * 60.0 + 11.0,
            3.0
        ));
        let dec = 1_797_811_200.0; // 2026-12-21 00:00 UTC
        let evs = events(dec, dec + 86400.0 * 1.5, lat, lon);
        assert!(close(
            minutes(&evs, Kind::Sunrise, dec),
            15.0 * 60.0 + 55.0,
            3.0
        ));
        assert!(close(minutes(&evs, Kind::Sunset, dec), 20.0, 3.0));
        // Twilight comes before sunrise, nautical before civil.
        let dawn = minutes(&evs, Kind::CivilDawn, dec);
        let nautical = minutes(&evs, Kind::NauticalDawn, dec);
        assert!(nautical < dawn && dawn < 15.0 * 60.0 + 55.0);
    }

    #[test]
    fn no_sunrise_or_sunset_in_polar_night_or_midnight_sun() {
        // Tromsø, 69.65 N: the sun stays down at the December solstice, up at the June one.
        let (lat, lon) = (69.65, 18.96);
        for (day, up) in [(1_797_811_200.0, false), (1_782_000_000.0, true)] {
            let evs = events(day, day + 86400.0, lat, lon);
            assert!(
                !evs.iter()
                    .any(|e| matches!(e.kind, Kind::Sunrise | Kind::Sunset))
            );
            assert_eq!(sun_altitude(day + 43200.0, lat, lon) > 0.0, up);
        }
    }

    #[test]
    fn the_next_full_and_new_moon() {
        // Full moon 2024-01-25 17:54 UTC, new moon 2024-02-09 22:59 UTC: within 20 minutes.
        let from = 1_705_276_800.0; // 2024-01-15 00:00 UTC
        let full = next_phase(from, 180.0).expect("full");
        assert!(close(full, 1_706_205_240.0, 1200.0), "{full}");
        let new = next_phase(from, 0.0).expect("new");
        assert!(close(new, 1_707_519_540.0, 1200.0), "{new}");
        // Near full: nearly all lit; near new: nearly none.
        assert!(phase(full).illumination > 0.99);
        assert!(phase(new).illumination < 0.01);
    }

    #[test]
    fn a_moonrise_and_a_moonset_most_days() {
        let from = 1_782_000_000.0;
        let evs = events(from, from + 86400.0 * 2.0, 47.61, -122.33);
        assert!(evs.iter().any(|e| e.kind == Kind::Moonrise));
        assert!(evs.iter().any(|e| e.kind == Kind::Moonset));
    }

    #[test]
    fn sydney_at_the_december_solstice() {
        // Sydney, 33.87 S 151.21 E, December 21, 2026: sunrise 05:41 AEDT (18:41 UTC the day
        // before), sunset 20:05 AEDT (09:05 UTC). Within 3 minutes. The moon rises and sets there
        // too, as it does most days anywhere.
        let (lat, lon) = (-33.87, 151.21);
        let from = 1_797_811_200.0 - 86400.0; // 2026-12-20 00:00 UTC
        let evs = events(from, from + 86400.0 * 2.0, lat, lon);
        assert!(close(
            minutes(&evs, Kind::Sunrise, from),
            18.0 * 60.0 + 41.0,
            3.0
        ));
        assert!(close(
            minutes(&evs, Kind::Sunset, from),
            9.0 * 60.0 + 5.0,
            3.0
        ));
        assert!(evs.iter().any(|e| e.kind == Kind::Moonrise));
        assert!(evs.iter().any(|e| e.kind == Kind::Moonset));
    }

    #[test]
    fn no_phase_for_a_time_that_isnt_one() {
        assert_eq!(next_phase(f64::NAN, 0.0), None);
        assert_eq!(next_phase(f64::INFINITY, 180.0), None);
        assert_eq!(next_phase(1e20, 180.0), None);
    }

    proptest::proptest! {
        // Over thousands of years either side of now: the next full moon is found, within the
        // month after (a lunar month is 29.5 days).
        #[test]
        fn a_full_moon_every_month(t in -3.0e10f64..3.0e10) {
            let full = next_phase(t, 180.0);
            proptest::prop_assert!(full.is_some_and(|f| f > t && f - t < 30.0 * 86400.0), "{full:?}");
        }

        // Any place and time: no panic, events in order, a lit share between 0 and 1.
        #[test]
        fn anything_goes(lat in -100.0f64..100.0, lon in -400.0f64..400.0, t in 0.0f64..4.0e9) {
            let evs = events(t, t + 86400.0, lat, lon);
            proptest::prop_assert!(evs.windows(2).all(|w| w[0].unix <= w[1].unix));
            let p = phase(t);
            proptest::prop_assert!((0.0..=1.0).contains(&p.illumination));
        }
    }
}
