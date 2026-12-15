//! XDR measurements as Signal K values (FR-DAT-011). XDR names aren't standard: each maker
//! has its own. The usual ones are known here (`ENGINE#0`, `FUEL#1`, `HOUSE#0`, `Barometer`,
//! `ROLL`...); any other still shows, under `sensors.xdr.<its name>.<what it measures>`
//! ("Watermaker pressure"), rather than being dropped.
//!
//! The name's `#n` is the instance: engine 0 is the main (or only) one, then as RPM numbers
//! them (`from0183::engine_id`); tanks keep their number (`tanks.fuel.1`).

use nmea0183::Measurement;

use crate::from0183::{engine_id, kelvin};

/// What a measurement measures, from its type letter and unit, in SI units; None for a unit
/// that doesn't go with its type.
fn quantity(m: &Measurement) -> Option<(Quantity, f64)> {
    let v = m.value?;
    use Quantity::*;
    Some(match (m.kind, m.unit) {
        ('C', Some('C') | None) => (Temperature, kelvin(v)),
        ('C', Some('K')) => (Temperature, v),
        ('P', Some('B')) => (Pressure, v * 1e5),
        ('P', Some('P') | None) => (Pressure, v),
        ('U', Some('V') | None) => (Voltage, v),
        ('I', Some('A') | None) => (Current, v),
        ('V' | 'E', Some('P')) => (Level, v / 100.0),
        ('H', Some('P') | None) => (Humidity, v / 100.0),
        ('A', Some('D') | None) => (Angle, v.to_radians()),
        ('T', Some('R') | None) => (Revolutions, v / 60.0),
        ('G', _) => (Value, v),
        _ => return None,
    })
    .filter(|(_, v)| v.is_finite())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Quantity {
    Temperature,
    Pressure,
    Voltage,
    Current,
    Level,
    Humidity,
    Angle,
    Revolutions,
    Value,
}

impl Quantity {
    /// The last part of a path for it, where nothing better is known.
    fn leaf(self) -> &'static str {
        match self {
            Quantity::Temperature => "temperature",
            Quantity::Pressure => "pressure",
            Quantity::Voltage => "voltage",
            Quantity::Current => "current",
            Quantity::Level => "currentLevel",
            Quantity::Humidity => "relativeHumidity",
            Quantity::Angle => "angle",
            Quantity::Revolutions => "revolutions",
            Quantity::Value => "value",
        }
    }
}

/// The Signal K path and value of one measurement; None if it has no value or a unit that
/// doesn't fit.
pub fn reading(m: &Measurement) -> Option<(String, f64)> {
    let (q, value) = quantity(m)?;
    // "ENGINE#0" → ("ENGINE", 0). Letters only, upper case, so "Engine_Oil" is "ENGINEOIL".
    let (base, instance) = m.name.split_once('#').unwrap_or((m.name.as_str(), ""));
    let key: String = base
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_uppercase();
    let n: u8 = instance.trim().parse().unwrap_or(0);
    let path = known(&key, n, q).or_else(|| unknown(&m.name, q))?;
    Some((path, value))
}

fn known(key: &str, n: u8, q: Quantity) -> Option<String> {
    use Quantity::*;
    let engine = || format!("propulsion.{}", engine_id(n));
    let tank = |fluid: &str| format!("tanks.{fluid}.{n}.currentLevel");
    let battery = |id: &str| {
        let id = if n == 0 {
            id.to_string()
        } else {
            format!("{id}{n}")
        };
        let leaf = match q {
            Voltage => "voltage",
            Current => "current",
            Temperature => "temperature",
            _ => return None,
        };
        Some(format!("electrical.batteries.{id}.{leaf}"))
    };
    Some(match (key, q) {
        // Engines.
        ("ENGINE" | "ENGINETEMP" | "COOLANT", Temperature) => format!("{}.temperature", engine()),
        ("ENGINE" | "RPM", Revolutions) => format!("{}.revolutions", engine()),
        ("ENGINEOIL" | "OIL", Temperature) => format!("{}.oilTemperature", engine()),
        ("ENGINEOIL" | "OIL" | "OILPRESSURE", Pressure) => format!("{}.oilPressure", engine()),
        ("COOLANT", Pressure) => format!("{}.coolantPressure", engine()),
        ("EXHAUST", Temperature) => format!("{}.exhaustTemperature", engine()),
        ("ALTERNATOR", Voltage) => format!("{}.alternatorVoltage", engine()),
        ("ENGINE" | "BOOST", Pressure) => format!("{}.boostPressure", engine()),
        // Tanks.
        ("FUEL" | "DIESEL", Level) => tank("fuel"),
        ("FRESHWATER" | "WATER", Level) => tank("freshWater"),
        ("WASTEWATER" | "GREYWATER" | "GRAYWATER", Level) => tank("wasteWater"),
        ("BLACKWATER" | "HOLDING", Level) => tank("blackWater"),
        ("LPG" | "GAS" | "PROPANE", Level) => tank("gas"),
        ("OIL" | "LUBRICATION", Level) => tank("lubrication"),
        ("LIVEWELL", Level) => tank("liveWell"),
        ("BAITWELL", Level) => tank("baitWell"),
        // Batteries, solar and shore power.
        ("HOUSE", _) => battery("house")?,
        ("START" | "STARTER", _) => battery("start")?,
        ("BATTERY" | "BATT", Voltage | Current | Temperature) => {
            let leaf = q.leaf();
            format!("electrical.batteries.{n}.{leaf}")
        }
        ("SOLAR", Voltage | Current) => {
            let id = if n == 0 {
                "main".to_string()
            } else {
                n.to_string()
            };
            format!("electrical.solar.{id}.{}", q.leaf())
        }
        ("SHORE", Voltage) => "electrical.ac.shore.phase.single.lineNeutralVoltage".to_string(),
        ("SHORE", Current) => "electrical.ac.shore.phase.single.current".to_string(),
        // Air and water.
        ("BARO" | "BAROMETER" | "AIRPRESSURE" | "ENVATMOSP", Pressure) => {
            "environment.outside.pressure".to_string()
        }
        ("AIR" | "AIRTEMP" | "OUTSIDE" | "ENVOUTAIRT", Temperature) => {
            "environment.outside.temperature".to_string()
        }
        ("AIR" | "OUTSIDE" | "HUMIDITY", Humidity) => {
            "environment.outside.relativeHumidity".to_string()
        }
        ("WATER" | "WATERTEMP" | "SEATEMP" | "ENVWATERT", Temperature) => {
            "environment.water.temperature".to_string()
        }
        ("CABIN" | "INSIDE" | "SALOON" | "ENVINSIDET", Temperature) => {
            "environment.inside.temperature".to_string()
        }
        ("CABIN" | "INSIDE" | "SALOON", Humidity) => {
            "environment.inside.relativeHumidity".to_string()
        }
        ("ENGINEROOM", Temperature) => "environment.inside.engineRoom.temperature".to_string(),
        ("FRIDGE" | "REFRIGERATOR", Temperature) => {
            "environment.inside.refrigerator.temperature".to_string()
        }
        ("FREEZER", Temperature) => "environment.inside.freezer.temperature".to_string(),
        // The boat's attitude and rudder.
        ("ROLL" | "HEEL", Angle) => "navigation.attitude.roll".to_string(),
        ("PITCH" | "PTCH", Angle) => "navigation.attitude.pitch".to_string(),
        ("YAW", Angle) => "navigation.attitude.yaw".to_string(),
        ("RUDDER", Angle) => "steering.rudderAngle".to_string(),
        _ => return None,
    })
}

/// A name we don't know: `sensors.xdr.<name>.<quantity>`, the name in camelCase so it reads
/// as words ("WATER_MAKER" → "waterMaker" → "Water maker pressure"). None without a name.
fn unknown(name: &str, q: Quantity) -> Option<String> {
    let mut out = String::new();
    for (i, word) in name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .enumerate()
    {
        let lower = word.to_ascii_lowercase();
        if i == 0 {
            out.push_str(&lower);
        } else {
            let mut chars = lower.chars();
            if let Some(first) = chars.next() {
                out.push(first.to_ascii_uppercase());
                out.push_str(chars.as_str());
            }
        }
    }
    (!out.is_empty()).then(|| format!("sensors.xdr.{out}.{}", q.leaf()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(kind: char, value: f64, unit: char, name: &str) -> Measurement {
        Measurement {
            kind,
            value: Some(value),
            unit: Some(unit),
            name: name.into(),
        }
    }

    fn path(kind: char, value: f64, unit: char, name: &str) -> String {
        reading(&m(kind, value, unit, name)).unwrap().0
    }

    #[test]
    fn the_usual_names() {
        assert_eq!(
            reading(&m('C', 85.0, 'C', "ENGINE#0")),
            Some(("propulsion.main.temperature".into(), 358.15))
        );
        assert_eq!(
            reading(&m('P', 3.4, 'B', "ENGINEOIL#0")),
            Some(("propulsion.main.oilPressure".into(), 340_000.0))
        );
        assert_eq!(path('V', 40.0, 'P', "FUEL#1"), "tanks.fuel.1.currentLevel");
        assert_eq!(reading(&m('V', 40.0, 'P', "FUEL#1")).unwrap().1, 0.4);
        assert_eq!(
            path('U', 12.8, 'V', "HOUSE#0"),
            "electrical.batteries.house.voltage"
        );
        assert_eq!(
            path('I', -3.0, 'A', "HOUSE#0"),
            "electrical.batteries.house.current"
        );
        assert_eq!(
            path('U', 12.6, 'V', "START#0"),
            "electrical.batteries.start.voltage"
        );
        assert_eq!(
            path('U', 12.6, 'V', "BATTERY#1"),
            "electrical.batteries.1.voltage"
        );
        assert_eq!(
            path('I', 4.0, 'A', "SOLAR#0"),
            "electrical.solar.main.current"
        );
        assert_eq!(
            path('C', 21.0, 'C', "CABIN"),
            "environment.inside.temperature"
        );
        assert_eq!(
            path('H', 55.0, 'P', "CABIN"),
            "environment.inside.relativeHumidity"
        );
        assert_eq!(
            path('P', 1.013, 'B', "Barometer"),
            "environment.outside.pressure"
        );
        assert_eq!(path('A', -5.0, 'D', "ROLL"), "navigation.attitude.roll");
        assert_eq!(
            path('C', 4.0, 'C', "FRIDGE"),
            "environment.inside.refrigerator.temperature"
        );
        assert_eq!(
            path('C', 90.0, 'C', "ENGINE#2"),
            "propulsion.port.temperature"
        );
    }

    #[test]
    fn other_names_still_show() {
        assert_eq!(
            path('P', 55.0, 'B', "WATER_MAKER"),
            "sensors.xdr.waterMaker.pressure"
        );
        // No name, or a unit that doesn't fit the type: nothing.
        assert_eq!(reading(&m('P', 1.0, 'B', "")), None);
        assert_eq!(reading(&m('C', 1.0, 'V', "ENGINE#0")), None);
    }
}
