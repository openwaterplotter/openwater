//! Numbers as the user reads them, in the units they chose (settings "units.depth",
//! "units.speed", "units.fuel", "units.temperature", "units.pressure"): one copy for the core's own
//! sentences and for both apps, which call it through their bridges. Values come in the
//! core's units: metres, knots, litres, seconds, degrees; a dashboard's values in SI.
//!
//! Times of day stay with each app: they follow the device's clock and time zone.

use crate::{METRES_PER_NM, MS_PER_KNOT};

const FEET_PER_METRE: f64 = 3.28084;
const METRES_PER_FATHOM: f64 = 1.8288;
const METRES_PER_MILE: f64 = 1609.344;
const MPH_PER_KNOT: f64 = 1.150779;
const GALLONS_PER_LITRE: f64 = 0.264172;
const PA_PER_PSI: f64 = 6894.757;
const PA_PER_INHG: f64 = 3386.389;
const PA_PER_HPA: f64 = 100.0;
const PA_PER_MMHG: f64 = 133.322;
const KELVIN: f64 = 273.15;

/// What depths are written in (setting "units.depth"). Heights go with it: metres, or feet
/// where depths are in feet or fathoms, as charts in fathoms give heights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DepthUnit {
    #[default]
    Metres,
    Feet,
    Fathoms,
}

impl std::str::FromStr for DepthUnit {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, ()> {
        match s {
            "metres" => Ok(DepthUnit::Metres),
            "feet" => Ok(DepthUnit::Feet),
            "fathoms" => Ok(DepthUnit::Fathoms),
            _ => Err(()),
        }
    }
}

/// What speeds are written in (setting "units.speed"); distances on the water go with it:
/// nautical miles, statute miles or kilometres.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpeedUnit {
    #[default]
    Knots,
    Kmh,
    Mph,
}

/// Setting "units.fuel": US gallons, or litres ("liters").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FuelUnit {
    #[default]
    Gallons,
    Litres,
}

/// Setting "units.temperature". Engine pressures go with it: psi, or bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TemperatureUnit {
    #[default]
    Fahrenheit,
    Celsius,
}

/// Setting "units.pressure": what the barometer is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AirPressureUnit {
    /// inHg with Fahrenheit, hPa with Celsius.
    #[default]
    WithTemperature,
    Hectopascals,
    InchesOfMercury,
    MillimetresOfMercury,
}

/// The user's choice of units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Units {
    pub depth: DepthUnit,
    pub speed: SpeedUnit,
    pub fuel: FuelUnit,
    pub temperature: TemperatureUnit,
    pub air_pressure: AirPressureUnit,
}

/// A value for a dashboard tile: the number, its unit, and for an angle off the bow, the
/// side ("port", "starboard" or "").
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Shown {
    pub text: String,
    pub unit: String,
    pub side: String,
}

/// A unit as shown: value × factor, with its symbol, to so many decimals.
struct Scale {
    factor: f64,
    symbol: &'static str,
    decimals: usize,
}

impl Units {
    /// From the settings' values; anything unknown is the default (metres, knots, gallons,
    /// Fahrenheit, air pressure with the temperature).
    pub fn from_settings(
        depth: &str,
        speed: &str,
        fuel: &str,
        temperature: &str,
        air_pressure: &str,
    ) -> Units {
        Units {
            depth: depth.parse().unwrap_or_default(),
            speed: match speed {
                "kmh" => SpeedUnit::Kmh,
                "mph" => SpeedUnit::Mph,
                _ => SpeedUnit::Knots,
            },
            fuel: if fuel == "liters" {
                FuelUnit::Litres
            } else {
                FuelUnit::Gallons
            },
            temperature: if temperature == "celsius" {
                TemperatureUnit::Celsius
            } else {
                TemperatureUnit::Fahrenheit
            },
            air_pressure: match air_pressure {
                "hpa" => AirPressureUnit::Hectopascals,
                "inhg" => AirPressureUnit::InchesOfMercury,
                "mmhg" => AirPressureUnit::MillimetresOfMercury,
                _ => AirPressureUnit::WithTemperature,
            },
        }
    }

    fn depth_scale(self) -> Scale {
        match self.depth {
            DepthUnit::Metres => Scale {
                factor: 1.0,
                symbol: "m",
                decimals: 1,
            },
            DepthUnit::Feet => Scale {
                factor: FEET_PER_METRE,
                symbol: "ft",
                decimals: 0,
            },
            DepthUnit::Fathoms => Scale {
                factor: 1.0 / METRES_PER_FATHOM,
                symbol: "fm",
                decimals: 1,
            },
        }
    }

    fn heights_in_metres(self) -> bool {
        self.depth == DepthUnit::Metres
    }

    fn height_scale(self) -> Scale {
        if self.heights_in_metres() {
            Scale {
                factor: 1.0,
                symbol: "m",
                decimals: 1,
            }
        } else {
            Scale {
                factor: FEET_PER_METRE,
                symbol: "ft",
                decimals: 0,
            }
        }
    }

    /// Distances on the water: nautical miles, or miles or km with mph or km/h.
    fn distance_scale(self) -> Scale {
        let (factor, symbol) = match self.speed {
            SpeedUnit::Knots => (1.0 / METRES_PER_NM, "nm"),
            SpeedUnit::Kmh => (1.0 / 1000.0, "km"),
            SpeedUnit::Mph => (1.0 / METRES_PER_MILE, "mi"),
        };
        Scale {
            factor,
            symbol,
            decimals: 1,
        }
    }

    fn speed_factor(self) -> f64 {
        match self.speed {
            SpeedUnit::Knots => 1.0,
            SpeedUnit::Kmh => crate::KMH_PER_KNOT,
            SpeedUnit::Mph => MPH_PER_KNOT,
        }
    }

    pub fn speed_symbol(self) -> &'static str {
        match self.speed {
            SpeedUnit::Knots => "kn",
            SpeedUnit::Kmh => "km/h",
            SpeedUnit::Mph => "mph",
        }
    }

    fn fuel_factor(self) -> f64 {
        match self.fuel {
            FuelUnit::Gallons => GALLONS_PER_LITRE,
            FuelUnit::Litres => 1.0,
        }
    }

    fn fuel_symbols(self) -> (&'static str, &'static str) {
        match self.fuel {
            FuelUnit::Gallons => ("gal", "gal/h"),
            FuelUnit::Litres => ("L", "L/h"),
        }
    }

    fn fahrenheit(self) -> bool {
        self.temperature == TemperatureUnit::Fahrenheit
    }

    /// The barometer's, from pascals.
    fn air_pressure_scale(self) -> Scale {
        let (pascals, symbol, decimals) = match self.air_pressure {
            AirPressureUnit::Hectopascals => (PA_PER_HPA, "hPa", 0),
            AirPressureUnit::InchesOfMercury => (PA_PER_INHG, "inHg", 2),
            AirPressureUnit::MillimetresOfMercury => (PA_PER_MMHG, "mmHg", 0),
            AirPressureUnit::WithTemperature if self.fahrenheit() => (PA_PER_INHG, "inHg", 2),
            AirPressureUnit::WithTemperature => (PA_PER_HPA, "hPa", 0),
        };
        Scale {
            factor: 1.0 / pascals,
            symbol,
            decimals,
        }
    }

    /// A distance on the water: "0.42 nm", "3.1 nm", "12 nm"; with mph, feet under a tenth of
    /// a mile (by 10), with km/h, metres under 100 m (by 5).
    pub fn distance(self, metres: f64) -> String {
        let fmt = |v: f64| {
            if v < 1.0 {
                format!("{v:.2}")
            } else if v < 10.0 {
                format!("{v:.1}")
            } else {
                format!("{}", v.round())
            }
        };
        match self.speed {
            SpeedUnit::Mph => {
                let mi = metres / METRES_PER_MILE;
                if mi < 0.1 {
                    format!("{} ft", (metres * FEET_PER_METRE / 10.0).round() * 10.0)
                } else {
                    format!("{} mi", fmt(mi))
                }
            }
            SpeedUnit::Kmh => {
                let km = metres / 1000.0;
                if km < 0.1 {
                    format!("{} m", (metres / 5.0).round() * 5.0)
                } else {
                    format!("{} km", fmt(km))
                }
            }
            SpeedUnit::Knots => format!("{} nm", fmt(metres / METRES_PER_NM)),
        }
    }

    /// A speed, to a tenth: "5.2 kn".
    pub fn speed(self, knots: f64) -> String {
        format!("{:.1} {}", knots * self.speed_factor(), self.speed_symbol())
    }

    /// A tide's height, to a tenth as tide tables give it: "1.2 m", "3.9 ft".
    pub fn tide_height(self, metres: f64) -> String {
        let s = self.height_scale();
        format!("{:.1} {}", metres * s.factor, s.symbol)
    }

    /// A ship's length or width, or a distance from the anchor, whole: "12 m", "40 ft".
    pub fn whole_height(self, metres: f64) -> String {
        let s = self.height_scale();
        format!("{} {}", (metres * s.factor).round(), s.symbol)
    }

    /// A limit set in round numbers, as the anchor's: whole metres, or feet by 5.
    pub fn limit_height(self, metres: f64) -> String {
        let s = self.height_scale();
        let step = if self.heights_in_metres() { 1.0 } else { 5.0 };
        format!("{} {}", (metres * s.factor / step).round() * step, s.symbol)
    }

    /// The boat's own measures (safety depth, mast, a ship's draft): metres to a tenth, else
    /// whole feet (fathoms are for chart depths only).
    pub fn boat(self, metres: f64) -> String {
        let s = self.height_scale();
        format!("{:.*} {}", s.decimals, metres * s.factor, s.symbol)
    }

    /// A number setting's value with its `unit` from the settings' schema ("m", "kn", "L/h",
    /// "%", "min"), as Settings shows it. Lengths are in the unit they're stepped in: the ships
    /// alarm's distance on the water, the look-ahead width whole, others as heights; from 10
    /// up without the tenth ("30 m").
    pub fn setting(self, key: &str, unit: &str, value: f64) -> String {
        match unit {
            "m" => {
                let s = self.length_scale(key);
                let text = format!("{:.*}", s.decimals, value * s.factor);
                let text = match text.strip_suffix(".0") {
                    Some(whole) if whole.trim_start_matches('-').len() >= 2 => whole,
                    _ => &text,
                };
                format!("{text} {}", s.symbol)
            }
            "kn" => self.speed(value),
            "L/h" => self.fuel_rate(value),
            "%" => format!("{}%", value.round()),
            "" => format!("{}", value.round()),
            _ => format!("{} {unit}", value.round()),
        }
    }

    fn length_scale(self, key: &str) -> Scale {
        match key {
            "alarms.ships_distance" => self.distance_scale(),
            "boat.look_ahead_width" => Scale {
                decimals: 0,
                ..self.height_scale()
            },
            _ => self.height_scale(),
        }
    }

    /// Fuel: a tenth under 10, else whole: "4.2 gal", "15 L".
    pub fn fuel(self, litres: f64) -> String {
        let v = litres * self.fuel_factor();
        let n = if v < 10.0 {
            format!("{v:.1}")
        } else {
            format!("{}", v.round())
        };
        format!("{n} {}", self.fuel_symbols().0)
    }

    /// A fuel burn, to a tenth: "1.5 gal/h".
    pub fn fuel_rate(self, litres_per_hour: f64) -> String {
        format!(
            "{:.1} {}",
            litres_per_hour * self.fuel_factor(),
            self.fuel_symbols().1
        )
    }

    /// One −/+ step of a setting from `value` (in the core's units), in the unit it's shown
    /// in, landing on a whole step there. `unit` is the setting's ("m", "kn", "L/h"); others
    /// step by `plain_step`. Not kept within the setting's limits: the caller does that.
    pub fn step(self, key: &str, unit: &str, value: f64, direction: f64, plain_step: f64) -> f64 {
        let (factor, step) = match unit {
            "m" => {
                let s = self.length_scale(key);
                let step = match (key, self.heights_in_metres()) {
                    ("alarms.ships_distance", _) => 0.1,
                    // 10 m to 1 km: steps the size of the setting.
                    ("boat.look_ahead_width", true) => 10.0,
                    ("boat.look_ahead_width", false) => 25.0,
                    ("boat.safety_depth" | "boat.mast_height", true) => 0.1,
                    (_, true) => 0.5,
                    (_, false) => 1.0,
                };
                (s.factor, step)
            }
            "kn" => (
                self.speed_factor(),
                if self.speed == SpeedUnit::Kmh {
                    0.1
                } else {
                    0.5
                },
            ),
            "L/h" => (self.fuel_factor(), 0.5),
            _ => return value + direction * plain_step,
        };
        ((value * factor + direction * step) / step).round() * step / factor
    }

    /// A dashboard value of `kind` (SI) from Signal K `path`.
    pub fn shown(self, kind: &str, path: &str, si: f64) -> Shown {
        let plain = |text: String, unit: &str| Shown {
            text,
            unit: unit.to_string(),
            side: String::new(),
        };
        let fixed = |v: f64, d: usize| format!("{v:.d$}");
        match kind {
            "speed" => plain(
                fixed(si / MS_PER_KNOT * self.speed_factor(), 1),
                self.speed_symbol(),
            ),
            "bearing" => plain(
                format!("{}°", whole_degrees(si.to_degrees())),
                if path.ends_with("Magnetic") { "M" } else { "" },
            ),
            "angle" => {
                let deg = si.to_degrees();
                // Wind off the bow, and the turn for the route point: which side, as sailors
                // say it, P or S beside the number.
                if path.contains("wind.angle") || path.ends_with("nextPoint.angle") {
                    let (unit, side) = if deg < -0.5 {
                        ("P", "port")
                    } else if deg > 0.5 {
                        ("S", "starboard")
                    } else {
                        ("", "")
                    };
                    Shown {
                        text: format!("{}°", deg.abs().round()),
                        unit: unit.into(),
                        side: side.into(),
                    }
                } else {
                    plain(
                        format!("{}°", fixed(deg, if deg.abs() < 10.0 { 1 } else { 0 })),
                        "",
                    )
                }
            }
            "depth" => {
                let s = self.depth_scale();
                plain(fixed(si * s.factor, s.decimals), s.symbol)
            }
            "distance" => {
                let s = self.distance_scale();
                plain(fixed(si * s.factor, 1), s.symbol)
            }
            "temperature" if self.fahrenheit() => {
                plain(fixed((si - KELVIN) * 9.0 / 5.0 + 32.0, 0), "°F")
            }
            "temperature" => plain(fixed(si - KELVIN, 1), "°C"),
            "voltage" => plain(fixed(si, if si < 100.0 { 2 } else { 0 }), "V"),
            "current" => plain(fixed(si, 1), "A"),
            "percent" => plain(fixed(si * 100.0, 0), "%"),
            "pressure" if self.fahrenheit() => plain(fixed(si / PA_PER_PSI, 0), "psi"),
            "pressure" => plain(fixed(si / 1e5, 1), "bar"),
            "air_pressure" => {
                let s = self.air_pressure_scale();
                plain(fixed(si * s.factor, s.decimals), s.symbol)
            }
            "rpm" => plain(fixed(si * 60.0, 0), "rpm"),
            "flow" => plain(
                fixed(si * 3.6e6 * self.fuel_factor(), 1),
                self.fuel_symbols().1,
            ),
            "hours" => plain(fixed(si / 3600.0, 1), "h"),
            "power" => plain(fixed(si, 0), "W"),
            _ => plain(format!("{}", (si * 100.0).round() / 100.0), ""),
        }
    }

    /// A unit as a line, shown = value × factor + offset, and its symbol: for a dashboard
    /// `kind` from SI (a needle's scale typed in the user's units and kept in SI, a graph's
    /// axis), and for "height" (metres), "knots" and "litres", the units the core keeps.
    pub fn line(self, kind: &str) -> Line {
        let line = |factor: f64, offset: f64, symbol: &str| Line {
            factor,
            offset,
            symbol: symbol.to_string(),
        };
        let fuel = self.fuel_symbols();
        match kind {
            "height" => {
                let s = self.height_scale();
                line(s.factor, 0.0, s.symbol)
            }
            "knots" => line(self.speed_factor(), 0.0, self.speed_symbol()),
            "litres" => line(self.fuel_factor(), 0.0, fuel.0),
            "speed" => line(self.speed_factor() / MS_PER_KNOT, 0.0, self.speed_symbol()),
            "depth" => {
                let s = self.depth_scale();
                line(s.factor, 0.0, s.symbol)
            }
            "distance" => {
                let s = self.distance_scale();
                line(s.factor, 0.0, s.symbol)
            }
            "temperature" if self.fahrenheit() => line(1.8, -KELVIN * 1.8 + 32.0, "°F"),
            "temperature" => line(1.0, -KELVIN, "°C"),
            "voltage" => line(1.0, 0.0, "V"),
            "current" => line(1.0, 0.0, "A"),
            "percent" => line(100.0, 0.0, "%"),
            "pressure" if self.fahrenheit() => line(1.0 / PA_PER_PSI, 0.0, "psi"),
            "pressure" => line(1e-5, 0.0, "bar"),
            "air_pressure" => {
                let s = self.air_pressure_scale();
                line(s.factor, 0.0, s.symbol)
            }
            "rpm" => line(60.0, 0.0, "rpm"),
            "flow" => line(3.6e6 * self.fuel_factor(), 0.0, fuel.1),
            "hours" => line(1.0 / 3600.0, 0.0, "h"),
            "power" => line(1.0, 0.0, "W"),
            "angle" => line(180.0 / std::f64::consts::PI, 0.0, "°"),
            _ => line(1.0, 0.0, ""),
        }
    }
}

/// A unit as a line: shown = value × factor + offset.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Line {
    pub factor: f64,
    pub offset: f64,
    pub symbol: String,
}

/// Degrees 0-359, whole, from any angle (negative, or 359.6 becoming 0).
fn whole_degrees(deg: f64) -> f64 {
    deg.rem_euclid(360.0).round().rem_euclid(360.0)
}

/// A true bearing: "005° T", from any angle.
pub fn bearing(deg: f64) -> String {
    format!("{:03}° T", whole_degrees(deg))
}

/// How long: minutes, or hours and minutes ("1 h 05"); "—" for no time.
pub fn duration(seconds: f64) -> String {
    if !seconds.is_finite() {
        return "—".into();
    }
    let m = (seconds / 60.0).round();
    if m < 60.0 {
        format!("{m} min")
    } else {
        format!("{} h {:02}", (m / 60.0).floor(), m.rem_euclid(60.0))
    }
}

/// A depth or length in a chart's sentence: metres to a tenth below 31 m ("5 m" for 5.0),
/// feet whole, fathoms to a tenth below 10.
pub fn length(metres: f64, unit: DepthUnit) -> String {
    let (value, symbol, decimals) = match unit {
        DepthUnit::Metres => (metres, "m", if metres.abs() < 31.0 { 1 } else { 0 }),
        DepthUnit::Feet => (metres * FEET_PER_METRE, "ft", 0),
        DepthUnit::Fathoms => {
            let fm = metres / METRES_PER_FATHOM;
            (fm, "fm", if fm.abs() < 10.0 { 1 } else { 0 })
        }
    };
    let text = format!("{value:.decimals$}");
    // "5.0 m" reads as "5 m".
    let text = text.strip_suffix(".0").unwrap_or(&text).to_string();
    format!("{text} {symbol}")
}

/// A height (a clearance, a mast) in a chart's sentence: as [`length`], but in feet where
/// depths are in fathoms, as charts in fathoms give heights.
pub fn height(metres: f64, unit: DepthUnit) -> String {
    match unit {
        DepthUnit::Fathoms => length(metres, DepthUnit::Feet),
        u => length(metres, u),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(depth: &str, speed: &str) -> Units {
        Units::from_settings(depth, speed, "gallons", "fahrenheit", "")
    }

    #[test]
    fn distances_in_the_speeds_unit() {
        let kn = units("feet", "knots");
        assert_eq!(kn.distance(500.0), "0.27 nm");
        assert_eq!(kn.distance(5556.0), "3.0 nm");
        assert_eq!(kn.distance(30000.0), "16 nm");
        assert_eq!(units("feet", "mph").distance(100.0), "330 ft");
        assert_eq!(units("feet", "mph").distance(3000.0), "1.9 mi");
        assert_eq!(units("metres", "kmh").distance(42.0), "40 m");
        assert_eq!(units("metres", "kmh").distance(12_345.0), "12 km");
    }

    #[test]
    fn speeds_heights_and_fuel() {
        let u = units("fathoms", "knots");
        assert_eq!(u.speed(5.24), "5.2 kn");
        assert_eq!(units("metres", "kmh").speed(10.0), "18.5 km/h");
        assert_eq!(u.tide_height(1.0), "3.3 ft");
        assert_eq!(units("metres", "knots").tide_height(1.0), "1.0 m");
        assert_eq!(u.whole_height(12.0), "39 ft");
        assert_eq!(u.limit_height(30.0), "100 ft");
        assert_eq!(units("metres", "knots").limit_height(30.4), "30 m");
        assert_eq!(u.boat(2.4384), "8 ft");
        assert_eq!(units("metres", "knots").boat(2.44), "2.4 m");
        assert_eq!(u.setting("alarms.ships_distance", "m", 1852.0), "1.0 nm");
        let m = units("metres", "knots");
        assert_eq!(m.setting("anchor.radius", "m", 30.0), "30 m");
        assert_eq!(m.setting("anchor.radius", "m", 30.5), "30.5 m");
        assert_eq!(m.setting("boat.safety_depth", "m", 2.0), "2.0 m");
        assert_eq!(m.setting("boat.look_ahead_width", "m", 100.0), "100 m");
        assert_eq!(m.setting("x", "%", 50.0), "50%");
        assert_eq!(m.setting("x", "min", 10.0), "10 min");
        let litres = Units::from_settings("metres", "knots", "liters", "celsius", "");
        assert_eq!(litres.fuel(12.4), "12 L");
        assert_eq!(u.fuel(10.0), "2.6 gal");
        assert_eq!(u.fuel_rate(2.0), "0.5 gal/h");
    }

    #[test]
    fn bearings_and_durations() {
        assert_eq!(bearing(5.0), "005° T");
        assert_eq!(bearing(-5.0), "355° T");
        assert_eq!(bearing(359.6), "000° T");
        assert_eq!(duration(45.0 * 60.0), "45 min");
        assert_eq!(duration(65.0 * 60.0), "1 h 05");
        assert_eq!(duration(f64::NAN), "—");
    }

    #[test]
    fn steps_land_on_the_shown_unit() {
        let ft = units("feet", "knots");
        // 8 ft (2.4384 m) up a step: 9 ft.
        let up = ft.step("boat.safety_depth", "m", 2.4384, 1.0, 0.0);
        assert!((up * FEET_PER_METRE - 9.0).abs() < 1e-9, "{up}");
        let m = units("metres", "knots");
        assert!((m.step("boat.safety_depth", "m", 2.44, 1.0, 0.0) - 2.5).abs() < 1e-9);
        assert!((m.step("anchor.radius", "m", 30.0, -1.0, 0.0) - 29.5).abs() < 1e-9);
        assert!((m.step("boat.cruise", "kn", 5.2, 1.0, 0.0) - 5.5).abs() < 1e-9);
        assert_eq!(m.step("x", "", 3.0, 1.0, 2.0), 5.0);
        assert!((m.step("boat.look_ahead_width", "m", 100.0, 1.0, 0.0) - 110.0).abs() < 1e-9);
        let w = ft.step("boat.look_ahead_width", "m", 100.0, 1.0, 0.0) * FEET_PER_METRE;
        assert!((w - 350.0).abs() < 1e-9, "{w}");
    }

    #[test]
    fn dashboard_values() {
        let u = units("feet", "knots");
        let s = u.shown("speed", "navigation.speedOverGround", 2.0 * MS_PER_KNOT);
        assert_eq!((s.text.as_str(), s.unit.as_str()), ("2.0", "kn"));
        let a = u.shown(
            "angle",
            "environment.wind.angleApparent",
            (-30f64).to_radians(),
        );
        assert_eq!(
            (a.text.as_str(), a.unit.as_str(), a.side.as_str()),
            ("30°", "P", "port")
        );
        assert_eq!(u.shown("bearing", "x", (-0.1f64).to_radians()).text, "0°");
        assert_eq!(u.shown("temperature", "x", KELVIN + 20.0).text, "68");
        assert_eq!(u.shown("other", "x", 3.0).text, "3");
        assert_eq!(u.shown("other", "x", 1.23456).text, "1.23");
        // The line agrees with the numbers.
        let l = u.line("temperature");
        assert!(((KELVIN + 20.0) * l.factor + l.offset - 68.0).abs() < 1e-9);
        assert_eq!(l.symbol, "°F");
        assert_eq!(u.line("height").symbol, "ft");
        assert!((units("metres", "kmh").line("knots").factor - 1.852).abs() < 1e-12);
    }

    #[test]
    fn air_pressure_in_its_own_unit() {
        let shown = |temperature: &str, pressure: &str| {
            let u = Units::from_settings("feet", "knots", "gallons", temperature, pressure);
            let s = u.shown("air_pressure", "environment.outside.pressure", 101_325.0);
            // A gauge's scale and a graph's axis agree with the number.
            let l = u.line("air_pressure");
            assert_eq!(l.symbol, s.unit);
            let number: f64 = s.text.parse().unwrap();
            assert!((101_325.0 * l.factor - number).abs() < 0.51, "{number}");
            format!("{} {}", s.text, s.unit)
        };
        // Until one is chosen, it goes with the temperature.
        assert_eq!(shown("fahrenheit", "with_temperature"), "29.92 inHg");
        assert_eq!(shown("celsius", "with_temperature"), "1013 hPa");
        assert_eq!(shown("fahrenheit", ""), "29.92 inHg");
        for temperature in ["fahrenheit", "celsius"] {
            assert_eq!(shown(temperature, "hpa"), "1013 hPa");
            assert_eq!(shown(temperature, "inhg"), "29.92 inHg");
            assert_eq!(shown(temperature, "mmhg"), "760 mmHg");
        }
        // An engine's oil pressure doesn't follow the barometer.
        let u = Units::from_settings("feet", "knots", "gallons", "fahrenheit", "hpa");
        assert_eq!(u.shown("pressure", "x", 3.4e5).unit, "psi");
    }

    #[test]
    fn chart_sentences() {
        assert_eq!(length(5.0, DepthUnit::Metres), "5 m");
        assert_eq!(length(5.4864, DepthUnit::Feet), "18 ft");
        assert_eq!(height(22.86, DepthUnit::Fathoms), "75 ft");
    }
}
