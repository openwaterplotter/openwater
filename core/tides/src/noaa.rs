//! Reading NOAA CO-OPS's station files into a [`Station`]. The three files are the metadata API's
//! `stations/<id>.json`, `stations/<id>/harcon.json` and `stations/<id>/datums.json` (all with
//! `units=metric`; feet are converted if that was missed). Untrusted input: errors, never panics.

use serde::Deserialize;

use crate::subordinate::{HeightRule, HeightUnit, Offset, Subordinate};
use crate::{Constituent, Harmonic, Station, constituents};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not a NOAA {what} file: {why}")]
    Json { what: &'static str, why: String },
    #[error("the station list has no station")]
    NoStation,
    #[error("the station is not a subordinate station with usable offsets")]
    NotSubordinate,
    #[error("the station has no {0} datum")]
    NoDatum(&'static str),
    #[error("the file's units are '{0}', not meters or feet")]
    Units(String),
    #[error("{0} is not a usable number")]
    Number(&'static str),
}

#[derive(Deserialize)]
struct StationFile {
    stations: Vec<StationEntry>,
}
#[derive(Deserialize)]
struct StationEntry {
    id: String,
    name: String,
    lat: f64,
    lng: f64,
}
#[derive(Deserialize)]
struct HarconFile {
    units: String,
    #[serde(rename = "HarmonicConstituents")]
    constituents: Vec<HarconEntry>,
}
#[derive(Deserialize)]
struct HarconEntry {
    name: String,
    amplitude: f64,
    #[serde(rename = "phase_GMT")]
    phase_gmt: f64,
}
#[derive(Deserialize)]
struct DatumFile {
    units: String,
    datums: Vec<DatumEntry>,
}
#[derive(Deserialize)]
struct DatumEntry {
    name: String,
    value: f64,
}

fn json<T: for<'de> Deserialize<'de>>(what: &'static str, text: &str) -> Result<T, Error> {
    serde_json::from_str(text).map_err(|e| Error::Json {
        what,
        why: e.to_string(),
    })
}

/// Metres per unit of the file, from its "units" word.
fn metres_per_unit(units: &str) -> Result<f64, Error> {
    match units.to_ascii_lowercase().as_str() {
        "meters" | "metric" => Ok(1.0),
        "feet" | "english" => Ok(0.3048),
        other => Err(Error::Units(other.to_string())),
    }
}

fn datum(file: &DatumFile, name: &'static str) -> Result<f64, Error> {
    file.datums
        .iter()
        .find(|d| d.name == name)
        .map(|d| d.value)
        .filter(|v| v.is_finite())
        .ok_or(Error::NoDatum(name))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OffsetsFile {
    ref_station_id: String,
    #[serde(rename = "type")]
    kind: String,
    height_offset_high_tide: Option<f64>,
    height_offset_low_tide: Option<f64>,
    time_offset_high_tide: Option<f64>,
    time_offset_low_tide: Option<f64>,
    height_adjusted_type: String,
}

/// Builds a subordinate station from `stations/<id>.json` and `stations/<id>/tidepredoffsets.json`.
/// NOAA gives fixed height offsets in feet; they are converted to metres.
pub fn subordinate(station_json: &str, offsets_json: &str) -> Result<Subordinate, Error> {
    let list: StationFile = json("station", station_json)?;
    let s = list.stations.into_iter().next().ok_or(Error::NoStation)?;
    let o: OffsetsFile = json("tide prediction offsets", offsets_json)?;
    if o.kind != "S" || o.ref_station_id.is_empty() {
        return Err(Error::NotSubordinate);
    }
    let rule = HeightRule::from_letter(&o.height_adjusted_type).ok_or(Error::NotSubordinate)?;
    let offset = |minutes, height| {
        Offset::checked(minutes, height, rule, HeightUnit::Feet).map_err(Error::Number)
    };
    if !s.lat.is_finite() || !s.lng.is_finite() {
        return Err(Error::Number("a position"));
    }
    Ok(Subordinate {
        id: s.id,
        name: s.name,
        lat: s.lat,
        lon: s.lng,
        reference_id: o.ref_station_id,
        rule,
        high: offset(o.time_offset_high_tide, o.height_offset_high_tide)?,
        low: offset(o.time_offset_low_tide, o.height_offset_low_tide)?,
    })
}

/// Builds the station from the three files' text.
pub fn station(station_json: &str, harcon_json: &str, datums_json: &str) -> Result<Station, Error> {
    let list: StationFile = json("station", station_json)?;
    let s = list.stations.into_iter().next().ok_or(Error::NoStation)?;
    let harcon: HarconFile = json("harmonic constants", harcon_json)?;
    let datums: DatumFile = json("datums", datums_json)?;

    let h_unit = metres_per_unit(&harcon.units)?;
    let d_unit = metres_per_unit(&datums.units)?;
    let msl_above_mllw_m = (datum(&datums, "MSL")? - datum(&datums, "MLLW")?) * d_unit;
    if !msl_above_mllw_m.is_finite() || !s.lat.is_finite() || !s.lng.is_finite() {
        return Err(Error::Number("a datum or position"));
    }

    let mut constituents = Vec::new();
    let mut skipped = Vec::new();
    for e in harcon.constituents {
        if !e.amplitude.is_finite() || !e.phase_gmt.is_finite() {
            return Err(Error::Number("an amplitude or phase"));
        }
        match constituents::find(&e.name) {
            Some(def) => constituents.push(Constituent {
                def,
                amplitude: e.amplitude * h_unit,
                phase_deg: e.phase_gmt,
            }),
            None => skipped.push(e.name),
        }
    }
    Ok(Station {
        id: s.id,
        name: s.name,
        lat: s.lat,
        lon: s.lng,
        tide: Harmonic {
            constituents,
            mean: msl_above_mllw_m,
        },
        skipped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATION: &str =
        r#"{"stations":[{"id":"9447130","name":"Seattle","lat":47.6026,"lng":-122.3393}]}"#;

    fn harcon(units: &str) -> String {
        format!(
            r#"{{"units":"{units}","HarmonicConstituents":[
                {{"name":"M2","amplitude":10.0,"phase_GMT":120.0}},
                {{"name":"XYZ9","amplitude":1.0,"phase_GMT":0.0}}]}}"#
        )
    }

    fn datums(units: &str) -> String {
        format!(
            r#"{{"units":"{units}","datums":[{{"name":"MLLW","value":0.0}},{{"name":"MSL","value":6.5}}]}}"#
        )
    }

    /// A file in feet (`units=english` missed) gives the same station in metres.
    #[test]
    fn feet_become_metres() {
        let metric = station(STATION, &harcon("meters"), &datums("meters")).unwrap();
        let feet = station(STATION, &harcon("feet"), &datums("english")).unwrap();
        assert_eq!(metric.tide.constituents[0].amplitude, 10.0);
        assert!((feet.tide.constituents[0].amplitude - 3.048).abs() < 1e-12);
        assert!((feet.tide.mean - 6.5 * 0.3048).abs() < 1e-12);
        assert_eq!(metric.tide.mean, 6.5);
        // A constituent the app doesn't know is listed, not guessed at.
        assert_eq!(feet.skipped, vec!["XYZ9".to_string()]);
        assert!(matches!(
            station(STATION, &harcon("fathoms"), &datums("meters")),
            Err(Error::Units(u)) if u == "fathoms"
        ));
        assert!(matches!(
            station(
                STATION,
                &harcon("meters"),
                r#"{"units":"meters","datums":[]}"#
            ),
            Err(Error::NoDatum("MSL"))
        ));
    }

    fn offsets(letter: &str, high_ft: f64) -> String {
        format!(
            r#"{{"refStationId":"9447130","type":"S","heightOffsetHighTide":{high_ft},
                "heightOffsetLowTide":0.9,"timeOffsetHighTide":-12,"timeOffsetLowTide":25,
                "heightAdjustedType":"{letter}"}}"#
        )
    }

    /// A subordinate station's offsets: a ratio as it is, a fixed amount from feet to metres.
    #[test]
    fn subordinate_ratio_and_fixed() {
        let r = subordinate(STATION, &offsets("R", 1.1)).unwrap();
        assert_eq!(
            (r.rule, r.reference_id.as_str()),
            (HeightRule::Ratio, "9447130")
        );
        assert_eq!((r.high.height, r.low.height), (1.1, 0.9));
        assert_eq!((r.high.minutes, r.low.minutes), (-12.0, 25.0));
        let f = subordinate(STATION, &offsets("F", 2.0)).unwrap();
        assert_eq!(f.rule, HeightRule::Fixed);
        assert!((f.high.height - 0.6096).abs() < 1e-12);
        assert!((f.low.height - 0.9 * 0.3048).abs() < 1e-12);
        // Neither letter, or not a subordinate station at all: refused.
        assert!(matches!(
            subordinate(STATION, &offsets("X", 1.0)),
            Err(Error::NotSubordinate)
        ));
        let harmonic = offsets("R", 1.0).replace(r#""type":"S""#, r#""type":"R""#);
        assert!(matches!(
            subordinate(STATION, &harmonic),
            Err(Error::NotSubordinate)
        ));
        let far = offsets("R", 1.0).replace("-12", "-5000");
        assert!(matches!(
            subordinate(STATION, &far),
            Err(Error::Number("a time offset"))
        ));
    }
}
