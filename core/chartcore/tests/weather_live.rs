//! Downloading real wind forecasts through the core's commands (FR-ENV-003, ADR-0010). Needs
//! the internet, so it only runs when asked: `cargo test -p chartcore --test weather_live --
//! --ignored`.

use std::time::{Duration, Instant};

use chartcore::{Core, Platform};

fn state(core: &Core) -> serde_json::Value {
    serde_json::from_str(&core.state_json()).unwrap()
}

/// Wait until nothing is downloading, at most `secs`.
fn settle(core: &Core, secs: u64) -> serde_json::Value {
    let started = Instant::now();
    std::thread::sleep(Duration::from_millis(300));
    loop {
        let w = state(core)["weather"].clone();
        if w["downloading"].is_null() {
            return w;
        }
        assert!(started.elapsed() < Duration::from_secs(secs), "{w}");
        std::thread::sleep(Duration::from_millis(300));
    }
}

#[test]
#[ignore = "downloads from NOAA"]
fn fills_in_only_what_the_view_lacks() {
    let dir = std::env::temp_dir().join(format!("chartcore-weather-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let core = Core::start_with(Platform::Isolated).unwrap();
    let settings = dir.join("settings.db");
    core.command_json(
        &serde_json::json!({"cmd": "settings_open", "path": settings.to_string_lossy()})
            .to_string(),
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(300));

    // Update now over Seattle: one piece, of the newest run, from now to 5 days after the run.
    core.command_json(
        r#"{"cmd":"weather_download","west":-122.6,"south":47.4,"east":-122.2,"north":47.8}"#,
    )
    .unwrap();
    let w = settle(&core, 300);
    assert!(w["error"].is_null(), "{w}");
    let f = &w["forecast"];
    assert_eq!(f["pieces"], 1);
    let made = f["made_unix"].as_f64().unwrap();
    assert_eq!(f["last_unix"].as_f64().unwrap() - made, 120.0 * 3600.0);
    let index = std::fs::read_to_string(dir.join("weather/pieces.json")).unwrap();
    assert!(index.contains("gfs-"), "{index}");

    // The map over the same place: nothing new to fetch (the run is known, the view is there).
    core.command_json(
        r#"{"cmd":"weather_map","west":-122.6,"south":47.4,"east":-122.2,"north":47.8,"zoom":10}"#,
    )
    .unwrap();
    let w = settle(&core, 30);
    assert_eq!(w["forecast"]["pieces"], 1, "{w}");
    assert_eq!(state(&core)["weather"]["newer_likely"], false);

    // East over the Cascades, after the 20 s between tries: only what's missing comes.
    std::thread::sleep(Duration::from_secs(21));
    core.command_json(
        r#"{"cmd":"weather_map","west":-120.6,"south":47.4,"east":-120.2,"north":47.8,"zoom":10}"#,
    )
    .unwrap();
    // It waits for the view to stay put a moment first.
    std::thread::sleep(Duration::from_secs(4));
    let w = settle(&core, 300);
    assert_eq!(w["forecast"]["pieces"], 2, "{w}");

    // The wind at a spot, from the newest run.
    core.command_json(r#"{"cmd":"wind_at","lat":47.6,"lon":-122.4}"#)
        .unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let s = state(&core);
    assert_eq!(s["wind"]["made_unix"].as_f64(), Some(made), "{}", s["wind"]);
    drop(core);
    let _ = std::fs::remove_dir_all(&dir);
}
