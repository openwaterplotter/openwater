//! Numbers in the user's units, for both apps: [`units::text`] by name, as the
//! bridges call it. The apps pass the unit settings with each call, so a number and the screen
//! around it always agree, with no state kept here.

pub use units::text::{Line, Shown, Units};

/// The choice from the settings' values ("units.depth", "units.speed", "units.fuel",
/// "units.temperature", "units.pressure"); unknown values are the defaults.
pub fn units(depth: &str, speed: &str, fuel: &str, temperature: &str, pressure: &str) -> Units {
    Units::from_settings(depth, speed, fuel, temperature, pressure)
}

/// `value` as `what`: "distance" (metres), "speed" (knots), "tide_height", "whole_height",
/// "limit_height", "boat" (metres), "fuel" (litres), "fuel_rate" (litres an hour), "bearing"
/// (degrees true), "duration" (seconds; NaN for none). Anything else: the plain number.
pub fn text(u: Units, what: &str, value: f64) -> String {
    match what {
        "distance" => u.distance(value),
        "speed" => u.speed(value),
        "tide_height" => u.tide_height(value),
        "whole_height" => u.whole_height(value),
        "limit_height" => u.limit_height(value),
        "boat" => u.boat(value),
        "fuel" => u.fuel(value),
        "fuel_rate" => u.fuel_rate(value),
        "bearing" => units::text::bearing(value),
        "duration" => units::text::duration(value),
        _ => format!("{value}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn by_name() {
        let u = units("feet", "mph", "liters", "celsius", "hpa");
        assert_eq!(text(u, "speed", 10.0), "11.5 mph");
        assert_eq!(text(u, "fuel", 40.0), "40 L");
        assert_eq!(text(u, "bearing", 365.0), "005° T");
        assert_eq!(text(u, "duration", f64::NAN), "—");
        assert_eq!(text(u, "anything", 2.5), "2.5");
    }
}
