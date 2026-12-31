//! The Kotlin face of chartcore (ADR-0002: "the Android app reaches the Rust core through
//! UniFFI"), the twin of chartcore-ffi for C++: commands go in and state comes out as JSON
//! (ADR-0005), so the shells share one way of talking to the core whatever the language.
//!
//! In Kotlin (bindings generated into `uniffi.chartcore_uniffi`):
//! ```kotlin
//! val core = Core()                                   // throws CoreException
//! core.command("""{"cmd":"connect_tcp","host":"10.0.2.2","port":10110}""")
//! val state = core.stateJson()
//! ```
//!
//! `Core` is a Kotlin class holding an `Arc<Core>`; Kotlin's `close()` (or `use {}`) drops
//! it, stopping the core, and waits for it: up to two seconds, so never on the main thread.
//! The app never closes its core (CoreHolder.kt). An error is thrown as a Kotlin exception.

/// The same allocator as the desktop app's (chartcore-ffi has why: compiling a chart set on
/// several threads waited on Windows' allocator). Not on Android: mimalloc's thread-local
/// storage uses the "initial exec" model, which Android 10 refuses in a library loaded at run
/// time ("dlopen failed: TLS symbol ... using IE access model"); Android's own allocator is
/// used there.
#[cfg(not(target_os = "android"))]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

uniffi::setup_scaffolding!();

/// A failure the core reports, with its message, so Kotlin can tell a bad command from a
/// core that has stopped.
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum CoreError {
    /// A command that isn't valid JSON for the core: a bug in the app.
    #[error("{reason}")]
    BadCommand { reason: String },
    /// The core has stopped: nothing more will happen.
    #[error("the core has stopped")]
    Stopped,
    /// Anything else (a core that couldn't start, a style that isn't one).
    #[error("{reason}")]
    Failed { reason: String },
}

impl From<chartcore::CoreError> for CoreError {
    fn from(e: chartcore::CoreError) -> Self {
        match e {
            chartcore::CoreError::BadCommand(_) => CoreError::BadCommand {
                reason: e.to_string(),
            },
            chartcore::CoreError::Stopped => CoreError::Stopped,
            chartcore::CoreError::Start(_) => CoreError::Failed {
                reason: e.to_string(),
            },
        }
    }
}

/// Keeps boat data on the boat's network (chartcore's `boat_net`): the app's, as only it can ask
/// Android for a network other than the one in use. Neither may throw.
///
/// Implemented by the app, in Kotlin (`with_foreign`).
#[uniffi::export(with_foreign)]
pub trait BoatNetwork: Send + Sync {
    /// Put a socket on the boat's network; false when there's none, or it can't be.
    fn bind_socket(&self, fd: i32) -> bool;
    /// A name's addresses there, as text.
    fn resolve(&self, host: String) -> Vec<String>;
}

struct Device(std::sync::Arc<dyn BoatNetwork>);

impl chartcore::boat_net::Device for Device {
    fn bind(&self, fd: i32) -> bool {
        self.0.bind_socket(fd)
    }

    fn resolve(&self, host: &str) -> Vec<std::net::IpAddr> {
        let found = self.0.resolve(host.to_string());
        // (An IPv6 address can come with its interface, "fe80::1%wlan0", which isn't used.)
        found.iter().filter_map(|a| a.parse().ok()).collect()
    }
}

/// The app's way onto the boat's network, which connections bind their sockets to (ADR-0008).
/// Set before the core is started.
#[uniffi::export]
pub fn set_boat_network(network: std::sync::Arc<dyn BoatNetwork>) {
    chartcore::boat_net::set_device(std::sync::Arc::new(Device(network)));
}

#[derive(uniffi::Object)]
pub struct Core(chartcore::Core);

/// Run `f` for Kotlin. A panic (a bug) is logged by the core's panic hook, and Kotlin gets an
/// empty value instead, or an error for a call that can fail, as C++ does
/// (chartcore-ffi). UniFFI would otherwise throw `InternalException`, which few calls catch.
fn caught<T: Caught>(f: impl FnOnce() -> T) -> T {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| T::failed())
}

/// What a call gives Kotlin when it panicked.
trait Caught {
    fn failed() -> Self;
}

impl Caught for String {
    fn failed() -> Self {
        String::new()
    }
}

// Bytes (a picture), or numbers (a graph's points): none.
impl<T> Caught for Vec<T> {
    fn failed() -> Self {
        Vec::new()
    }
}

impl<T> Caught for Result<T, CoreError> {
    fn failed() -> Self {
        Err(CoreError::Failed {
            reason: "the core failed; the log has more".to_string(),
        })
    }
}

#[uniffi::export]
impl Core {
    /// Starts the core (its threads, connections and timers).
    #[uniffi::constructor]
    pub fn new() -> Result<Self, CoreError> {
        caught(|| Ok(Core(chartcore::Core::start()?)))
    }

    /// A command, as JSON (`{"cmd": ...}`; chartcore's `Command`).
    pub fn command(&self, json: String) -> Result<(), CoreError> {
        caught(|| Ok(self.0.command_json(&json)?))
    }

    /// Everything the screen shows, as JSON.
    pub fn state_json(&self) -> String {
        caught(|| self.0.state_json())
    }

    pub fn charts_coverage_json(&self) -> String {
        caught(|| self.0.charts_coverage_json())
    }

    pub fn charts_veil_json(&self) -> String {
        caught(|| self.0.charts_veil_json())
    }

    pub fn settings_schema_json(&self) -> String {
        caught(|| self.0.settings_schema_json())
    }

    /// The settings for a bug report: nothing that names the user or places the boat.
    pub fn settings_report_json(&self) -> String {
        caught(|| self.0.settings_report_json())
    }

    pub fn time_zones_json(&self) -> String {
        caught(|| self.0.time_zones_json())
    }

    pub fn tide_stations_json(&self) -> String {
        caught(|| self.0.tide_stations_json())
    }

    pub fn current_arrows_json(&self, view: String) -> String {
        caught(|| self.0.current_arrows_json(&view))
    }

    pub fn weather_barbs_json(&self, view: String) -> String {
        caught(|| self.0.weather_barbs_json(&view))
    }

    pub fn weather_speeds(&self, view: String) -> Vec<u8> {
        caught(|| self.0.weather_speeds(&view))
    }

    pub fn wind_along_json(&self) -> String {
        caught(|| self.0.wind_along_json())
    }

    pub fn tracks_json(&self) -> String {
        caught(|| self.0.tracks_json())
    }

    /// A graphed value's samples at a spacing of `every` seconds, oldest first, SI, NaN for a
    /// gap (chartcore graphs.rs); fetch again when the state's `graph_tick` changes.
    pub fn graph_points(&self, path: String, every: u32) -> Vec<f64> {
        caught(|| self.0.graph_points(&path, every))
    }
}

/// A dashboard rule by name (chartcore::dash): `args` and the answer are JSON,
/// the answer as `{"r": ...}`, null for a bad call.
#[uniffi::export]
pub fn dash_call(op: String, args: String) -> String {
    caught(|| chartcore::dash::call_json(&op, &args))
}

/// A day colour (0xRRGGBB) as the palette shows it (chartcore::looks::palette_rgb).
#[uniffi::export]
pub fn palette_rgb(rgb: u32, palette: String, keep: bool) -> u32 {
    // On a panic, the color as it was.
    std::panic::catch_unwind(|| chartcore::looks::palette_rgb(rgb, &palette, keep)).unwrap_or(rgb)
}

/// The chart style (MapLibre's JSON) in a palette's colours.
#[uniffi::export]
pub fn palette_style(style_json: String, palette: String) -> Result<String, CoreError> {
    caught(|| {
        chartcore::looks::palette_style(&style_json, &palette)
            .map_err(|reason| CoreError::Failed { reason })
    })
}

/// The chart's looks for the depth unit, the safety depth and the tide
/// (chartcore::looks::depth_restyle).
#[uniffi::export]
pub fn depth_restyle(
    style_json: String,
    depth_unit: String,
    safety_depth: f64,
    tide_m: Option<f64>,
) -> String {
    caught(|| chartcore::looks::depth_restyle(&style_json, &depth_unit, safety_depth, tide_m))
}

/// The user's units: the values of the settings "units.depth", "units.speed", "units.fuel",
/// "units.temperature" and "units.pressure".
#[derive(uniffi::Record)]
pub struct UnitChoice {
    pub depth: String,
    pub speed: String,
    pub fuel: String,
    pub temperature: String,
    pub pressure: String,
}

/// A dashboard value as written: the number, its unit, and for an angle off the bow the side
/// ("port", "starboard" or "").
#[derive(uniffi::Record)]
pub struct ShownValue {
    pub text: String,
    pub unit: String,
    pub side: String,
}

/// A unit as a line: shown = value × factor + offset, and its symbol.
#[derive(uniffi::Record)]
pub struct UnitLine {
    pub factor: f64,
    pub offset: f64,
    pub symbol: String,
}

// The unit and geo calls are wrapped in `caught` as the rest are: a panic must not reach
// Kotlin. A failed one is empty text, or NaN, which the app shows as no value.

impl Caught for f64 {
    fn failed() -> Self {
        f64::NAN
    }
}

impl Caught for ShownValue {
    fn failed() -> Self {
        ShownValue {
            text: String::new(),
            unit: String::new(),
            side: String::new(),
        }
    }
}

impl Caught for UnitLine {
    fn failed() -> Self {
        UnitLine {
            factor: 1.0,
            offset: 0.0,
            symbol: String::new(),
        }
    }
}

impl Caught for GeoStep {
    fn failed() -> Self {
        GeoStep {
            metres: f64::NAN,
            bearing: f64::NAN,
        }
    }
}

impl Caught for GeoPoint {
    fn failed() -> Self {
        GeoPoint {
            lat: f64::NAN,
            lon: f64::NAN,
        }
    }
}

fn choice(u: &UnitChoice) -> chartcore::text::Units {
    chartcore::text::units(&u.depth, &u.speed, &u.fuel, &u.temperature, &u.pressure)
}

/// `value` written in the user's units as `what` ("distance", "speed", "bearing", "duration"
/// and others: chartcore::text::text).
#[uniffi::export]
pub fn unit_text(units: &UnitChoice, what: String, value: f64) -> String {
    caught(|| chartcore::text::text(choice(units), &what, value))
}

/// A number setting's value with its schema `unit` ("m", "kn", "L/h", "%", "min"), as Settings
/// shows it.
#[uniffi::export]
pub fn setting_text(units: &UnitChoice, key: String, unit: String, value: f64) -> String {
    caught(|| choice(units).setting(&key, &unit, value))
}

/// One −/+ step of a number setting with `unit` ("m", "kn", "L/h"; others by `plain_step`),
/// landing on a whole step in the unit it's shown in.
#[uniffi::export]
pub fn setting_step(
    units: &UnitChoice,
    key: String,
    unit: String,
    value: f64,
    direction: f64,
    plain_step: f64,
) -> f64 {
    caught(|| choice(units).step(&key, &unit, value, direction, plain_step))
}

/// A dashboard value of `kind` (SI) from Signal K `path`.
#[uniffi::export]
pub fn shown_value(units: &UnitChoice, kind: String, path: String, si: f64) -> ShownValue {
    caught(|| {
        let s = choice(units).shown(&kind, &path, si);
        ShownValue {
            text: s.text,
            unit: s.unit,
            side: s.side,
        }
    })
}

/// A unit as a line: a dashboard kind's (from SI), or "height" (metres), "knots", "litres".
#[uniffi::export]
pub fn unit_line(units: &UnitChoice, kind: String) -> UnitLine {
    caught(|| {
        let l = choice(units).line(&kind);
        UnitLine {
            factor: l.factor,
            offset: l.offset,
            symbol: l.symbol,
        }
    })
}

/// From one position to another: metres, and the initial true bearing (0-360).
#[derive(uniffi::Record)]
pub struct GeoStep {
    pub metres: f64,
    pub bearing: f64,
}

/// A position.
#[derive(uniffi::Record)]
pub struct GeoPoint {
    pub lat: f64,
    pub lon: f64,
}

/// From one position to another along a great circle, across the 180° meridian too.
#[uniffi::export]
pub fn geo_between(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> GeoStep {
    caught(|| {
        let (metres, bearing) = chartcore::geo::between(lat1, lon1, lat2, lon2);
        GeoStep { metres, bearing }
    })
}

/// The position `metres` from (`lat`, `lon`) towards `bearing` (true).
#[uniffi::export]
pub fn geo_moved(lat: f64, lon: f64, bearing: f64, metres: f64) -> GeoPoint {
    caught(|| {
        let (lat, lon) = chartcore::geo::moved(lat, lon, bearing, metres);
        GeoPoint { lat, lon }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A panic never reaches Kotlin as UniFFI's `InternalException`.
    #[test]
    fn a_panic_gives_an_empty_value() {
        let text: String = caught(|| panic!("a bug"));
        let points: Vec<f64> = caught(|| panic!("a bug"));
        let done: Result<(), CoreError> = caught(|| panic!("a bug"));
        assert_eq!((text, points), (String::new(), vec![]));
        assert!(matches!(done, Err(CoreError::Failed { .. })));
    }

    /// The core's errors as Kotlin sees them: a bad command says what was wrong with it.
    #[test]
    fn errors_keep_their_kind_and_reason() {
        let bad = serde_json::from_str::<chartcore::Command>(r#"{"cmd":"sail"}"#).unwrap_err();
        let CoreError::BadCommand { reason } = CoreError::from(chartcore::CoreError::from(bad))
        else {
            panic!()
        };
        assert!(reason.contains("sail"), "{reason}");
        assert!(matches!(
            CoreError::from(chartcore::CoreError::Stopped),
            CoreError::Stopped
        ));
        let io = std::io::Error::other("no threads");
        assert!(matches!(
            CoreError::from(chartcore::CoreError::from(io)),
            CoreError::Failed { reason } if reason.contains("no threads")
        ));
    }
}
