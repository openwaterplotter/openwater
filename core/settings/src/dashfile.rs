//! Dashboards in a file of their own: exported from Storage → Dashboards on one screen,
//! imported on another or on another boat.
//!
//! The file is JSON, each dashboard exactly as setting "dashboards.list" keeps it:
//!
//! ```json
//! {"format": "openwater-dashboards", "version": 1,
//!  "dashboards": [{"id": "d1", "name": "Sailing", "layouts": [{"cols": 30, "rows": 18, "tiles": [...]}]}]}
//! ```
//!
//! A file may come from anywhere: reading never panics (hard rule 5), a file over
//! [`MOST_BYTES`] isn't read, and each dashboard is checked as the setting checks it
//! (`invalid_dashboard`); one that fails is left out, not the whole file.

use serde_json::{Value, json};

/// The file's extension.
pub const EXTENSION: &str = "owdash";
/// What the file says it is.
pub const FORMAT: &str = "openwater-dashboards";
/// The version written; a file of a later one may hold what this app can't show.
pub const VERSION: u64 = 1;
/// A file larger than this isn't read: twenty dashboards of 64 tiles are well under it.
pub const MOST_BYTES: u64 = 4 * 1024 * 1024;
/// At most this many dashboards from one file, as setting "dashboards.list" holds.
pub const MOST_DASHBOARDS: usize = 20;

/// What a file read holds: its dashboards that can be added, and how many were left out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Read {
    pub dashboards: Vec<Value>,
    pub left_out: usize,
}

/// Read a dashboards file's text. Errors are in plain words, to show after "Couldn't read this
/// file: ".
pub fn read(text: &str) -> Result<Read, String> {
    let v: Value =
        serde_json::from_str(text).map_err(|_| "it isn't a dashboards file".to_string())?;
    if v.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err("it isn't an OpenWater dashboards file".into());
    }
    match v.get("version").and_then(Value::as_u64) {
        Some(n) if (1..=VERSION).contains(&n) => {}
        Some(n) if n > VERSION => return Err("it was made by a newer version of the app".into()),
        _ => return Err("it isn't an OpenWater dashboards file".into()),
    }
    let Some(all) = v.get("dashboards").and_then(Value::as_array) else {
        return Err("it has no dashboards".into());
    };
    let mut out = Read::default();
    for d in all {
        if out.dashboards.len() < MOST_DASHBOARDS && crate::registry::invalid_dashboard(d).is_none()
        {
            out.dashboards.push(d.clone());
        } else {
            out.left_out += 1;
        }
    }
    Ok(out)
}

/// A dashboards file holding `dashboards`, as text (pretty, so it can be read and compared).
pub fn write(dashboards: &[Value]) -> String {
    let file = json!({ "format": FORMAT, "version": VERSION, "dashboards": dashboards });
    serde_json::to_string_pretty(&file).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dash(id: &str, name: &str) -> Value {
        json!({ "id": id, "name": name, "layouts": [{ "cols": 30, "rows": 18, "tiles": [
            { "id": "t1", "type": "number", "x": 0, "y": 0, "w": 3, "h": 2, "path": "navigation.speedOverGround" },
            { "id": "t2", "type": "chart", "x": 3, "y": 0, "w": 20, "h": 18 }
        ] }] })
    }

    #[test]
    fn what_is_written_reads_back_the_same() {
        let ds = vec![dash("d1", "Sailing"), dash("d2", "Motoring")];
        let back = read(&write(&ds)).unwrap();
        assert_eq!(
            back,
            Read {
                dashboards: ds,
                left_out: 0
            }
        );
    }

    #[test]
    fn a_dashboard_that_isnt_whole_is_left_out_not_the_file() {
        let mut bad = dash("d2", "Off the grid");
        bad["layouts"][0]["tiles"][0]["x"] = json!(29);
        let text = write(&[dash("d1", "Sailing"), bad, json!("nonsense")]);
        let r = read(&text).unwrap();
        assert_eq!(r.dashboards, vec![dash("d1", "Sailing")]);
        assert_eq!(r.left_out, 2);
    }

    #[test]
    fn other_files_say_why_they_cant_be_read() {
        assert_eq!(read("<gpx/>").unwrap_err(), "it isn't a dashboards file");
        assert_eq!(
            read(r#"{"format":"other","version":1,"dashboards":[]}"#).unwrap_err(),
            "it isn't an OpenWater dashboards file"
        );
        assert_eq!(
            read(r#"{"format":"openwater-dashboards","version":7,"dashboards":[]}"#).unwrap_err(),
            "it was made by a newer version of the app"
        );
        assert_eq!(
            read(r#"{"format":"openwater-dashboards","version":0}"#).unwrap_err(),
            "it isn't an OpenWater dashboards file"
        );
        assert_eq!(
            read(r#"{"format":"openwater-dashboards","version":1}"#).unwrap_err(),
            "it has no dashboards"
        );
    }

    #[test]
    fn at_most_twenty_from_one_file() {
        let many: Vec<Value> = (1..=25)
            .map(|i| dash(&format!("d{i}"), &format!("Dash {i}")))
            .collect();
        let r = read(&write(&many)).unwrap();
        assert_eq!(r.dashboards.len(), MOST_DASHBOARDS);
        assert_eq!(r.left_out, 5);
    }

    /// Found by fuzzing: a tile with a huge number in a field of its own. It reads, and writes
    /// out and back as the same dashboard (the number may come back a bit apart).
    #[test]
    fn a_huge_number_in_a_tile_reads_and_writes_back() {
        let text = r#"{"format":"openwater-dashboards","version":1,"dashboards":[{"id":"d1","name":"Sailing","layouts":[{"cols":30,"rows":18,"tiles":[{"id":"t1","type":"number","x":0,"y":0,"w":3,"h":2,"path":"navigation.speedOart","x":3,"o":0,"\u007f":4444444044444444444444444444444420,"w":3,"h":2}]}]}]}"#;
        let r = read(text).unwrap();
        assert_eq!(r.dashboards.len(), 1);
        let back = read(&write(&r.dashboards)).unwrap();
        assert_eq!(back.dashboards.len(), 1);
        assert_eq!(back.dashboards[0]["name"], "Sailing");
    }
}
