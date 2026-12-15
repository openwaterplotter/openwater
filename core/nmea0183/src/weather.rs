//! A weather station (FR-DAT-011): MDA, Meteorological Composite, and ALR (an alarm).
//!
//! ```text
//! $WIMDA,30.05,I,1.0176,B,12.5,C,11.5,C,78.0,,8.8,C,270.0,T,255.0,M,12.0,N,6.2,M*hh
//!         │       │        │      │      │   │  │     │       │       │      └─ 18, 19: m/s
//!         │       │        │      │      │   │  │     │       │       └─ 16, 17: wind, knots
//!         │       │        │      │      │   │  │     │       └─ 14, 15: wind from, magnetic
//!         │       │        │      │      │   │  │     └─ 12, 13: wind from, true
//!         │       │        │      │      │   │  └─ 10, 11: dew point, °C
//!         │       │        │      │      │   └─ 9: absolute humidity, %
//!         │       │        │      │      └─ 8: relative humidity, %
//!         │       │        │      └─ 6, 7: water temperature, °C
//!         │       │        └─ 4, 5: air temperature, °C
//!         │       └─ 2, 3: pressure, bar
//!         └─ 0, 1: pressure, inches of mercury
//!
//! $IIALR,100005.00,001,A,V,Person overboard*hh   time, alarm number, A on / V cleared,
//!                                                A acknowledged / V not, its words
//! ```

use crate::Body;
use crate::error::Error;
use crate::fields::{self, Fields, UtcTime};
use units::MS_PER_KNOT;

const BAR_PER_INHG: f64 = 0.033_863_886_666_7;

/// MDA: what a weather station measures.
#[derive(Debug, Clone, PartialEq)]
pub struct Mda {
    /// From the bar field, or the inches of mercury one if that's all there is.
    pub pressure_bar: Option<f64>,
    pub air_celsius: Option<f64>,
    pub water_celsius: Option<f64>,
    /// Relative humidity, %.
    pub humidity_percent: Option<f64>,
    pub dew_point_celsius: Option<f64>,
    pub wind_true_deg: Option<f64>,
    pub wind_magnetic_deg: Option<f64>,
    pub wind_knots: Option<f64>,
}

impl Body for Mda {
    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        for (i, unit) in [
            (1, "I"),
            (3, "B"),
            (5, "C"),
            (7, "C"),
            (11, "C"),
            (13, "T"),
            (15, "M"),
            (17, "N"),
            (19, "M"),
        ] {
            f.unit(i, unit)?;
        }
        let inhg = f.non_negative(0, "pressure (inches)")?;
        let bar = f.non_negative(2, "pressure (bar)")?;
        let humidity = f.non_negative(8, "relative humidity")?;
        if humidity.is_some_and(|h| h > 100.0) {
            return Err(f.invalid("relative humidity", 8));
        }
        f.non_negative(9, "absolute humidity")?;
        let knots = f.non_negative(16, "wind speed (knots)")?;
        let ms = f.non_negative(18, "wind speed (m/s)")?;
        Ok(Mda {
            pressure_bar: bar
                .or(inhg.map(|v| v * BAR_PER_INHG))
                .filter(|v| v.is_finite()),
            air_celsius: f.f64(4, "air temperature")?,
            water_celsius: f.f64(6, "water temperature")?,
            humidity_percent: humidity,
            dew_point_celsius: f.f64(10, "dew point")?,
            wind_true_deg: f.heading(12, "wind direction (true)")?,
            wind_magnetic_deg: f.heading(14, "wind direction (magnetic)")?,
            wind_knots: knots
                .or(ms.map(|v| v / MS_PER_KNOT))
                .filter(|v| v.is_finite()),
        })
    }

    /// Bar, not inches, and knots, not m/s (see DBT).
    fn to_fields(&self) -> Vec<String> {
        let with = |v: String, unit: &str| {
            let u = fields::fmt_unit(&v, unit);
            [v, u]
        };
        let [bar, b] = with(fields::fmt_f64(self.pressure_bar, 4), "B");
        let [air, ac] = with(fields::fmt_f64(self.air_celsius, 1), "C");
        let [water, wc] = with(fields::fmt_f64(self.water_celsius, 1), "C");
        let [dew, dc] = with(fields::fmt_f64(self.dew_point_celsius, 1), "C");
        let [t, tu] = with(fields::fmt_heading(self.wind_true_deg), "T");
        let [m, mu] = with(fields::fmt_heading(self.wind_magnetic_deg), "M");
        let [n, nu] = with(
            fields::fmt_f64(self.wind_knots.map(fields::round_tenths), 1),
            "N",
        );
        vec![
            String::new(),
            String::new(),
            bar,
            b,
            air,
            ac,
            water,
            wc,
            fields::fmt_f64(self.humidity_percent.map(fields::round_tenths), 1),
            String::new(),
            dew,
            dc,
            t,
            tu,
            m,
            mu,
            n,
            nu,
            String::new(),
            String::new(),
        ]
    }
}

/// ALR: an alarm set or cleared.
#[derive(Debug, Clone, PartialEq)]
pub struct Alr {
    pub time: Option<UtcTime>,
    /// The alarm's number, from the device that raises it.
    pub id: u16,
    /// On (`A`), or cleared (`V`).
    pub active: bool,
    pub acknowledged: bool,
    pub text: String,
}

impl Body for Alr {
    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        let id = f.u16(1, "alarm number")?;
        let Some(id) = id.filter(|n| *n <= 999) else {
            return Err(f.invalid("alarm number", 1));
        };
        Ok(Alr {
            time: f.time(0)?,
            id,
            active: f.status(2)?,
            acknowledged: f.status(3)?,
            // Anything after a comma in the words is a field of its own: put back together.
            text: (4..f.count().max(5))
                .map(|i| f.str(i))
                .collect::<Vec<_>>()
                .join(","),
        })
    }

    fn to_fields(&self) -> Vec<String> {
        vec![
            fields::fmt_time(self.time),
            format!("{:03}", self.id),
            fields::fmt_status(self.active),
            fields::fmt_status(self.acknowledged),
            self.text.clone(),
        ]
    }
}

#[cfg(test)]
mod tests {
    use crate::{Message, parse};

    #[test]
    fn mda_from_a_weather_station() {
        let line = "$WIMDA,30.05,I,1.0176,B,12.5,C,11.5,C,78.0,,8.8,C,270.0,T,255.0,M,12.0,N,6.2,M";
        let Message::Mda(m) = parse(line).unwrap().message else {
            panic!()
        };
        assert_eq!(m.pressure_bar, Some(1.0176));
        assert_eq!((m.air_celsius, m.water_celsius), (Some(12.5), Some(11.5)));
        assert_eq!(
            (m.humidity_percent, m.dew_point_celsius),
            (Some(78.0), Some(8.8))
        );
        assert_eq!((m.wind_true_deg, m.wind_knots), (Some(270.0), Some(12.0)));
        // Only inches: converted.
        let Message::Mda(m) = parse("$WIMDA,30.00,I,,,,,,,,,,,,,,,,,,").unwrap().message else {
            panic!()
        };
        assert!((m.pressure_bar.unwrap() - 1.01592).abs() < 1e-4);
    }

    #[test]
    fn alr() {
        let Message::Alr(a) = parse("$IIALR,100005.00,001,A,V,Person overboard")
            .unwrap()
            .message
        else {
            panic!()
        };
        assert_eq!((a.id, a.active, a.acknowledged), (1, true, false));
        assert_eq!(a.text, "Person overboard");
        assert!(parse("$IIALR,100005.00,,A,V,x").is_err());
    }
}
