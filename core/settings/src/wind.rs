//! Each dashboard chart tile has its own wind button. A settings file from before
//! schema 3 has none: a chart tile showed the wind from its own layers or, without them, from
//! the Chart page's "map.wind", and only while "map.wind_drawn" (the switch on the wind's key)
//! was on. This keeps what each tile showed: in the schema 3 migration, and on every write of
//! "dashboards.list" for a dashboard from an older file or a screen that doesn't set `wind`.
//! The settings do it, not the shells, so both apps see the same (ADR-0005).

use serde_json::Value;

/// `list` (setting "dashboards.list") with `wind` on each chart tile that has none: as it showed
/// with the Chart page's wind `wind` and its switch `drawn`. A tile whose Layers button was turned
/// off had no way to change it, so it gets no wind button either. None: no tile needed it.
pub(crate) fn keep_wind(list: &Value, wind: bool, drawn: bool) -> Option<Value> {
    let mut out = list.clone();
    let mut changed = false;
    let dashboards = out.as_array_mut()?;
    for dashboard in dashboards {
        let Some(layouts) = dashboard.get_mut("layouts").and_then(Value::as_array_mut) else {
            continue;
        };
        for layout in layouts {
            let Some(tiles) = layout.get_mut("tiles").and_then(Value::as_array_mut) else {
                continue;
            };
            for tile in tiles {
                let Some(t) = tile.as_object_mut() else {
                    continue;
                };
                if t.get("type").and_then(Value::as_str) != Some("chart") || t.contains_key("wind")
                {
                    continue;
                }
                let own = t.get("layers").and_then(Value::as_object);
                let on = own.map_or(wind, |l| {
                    l.get("wind").and_then(Value::as_bool) == Some(true)
                });
                let shown = own
                    .and_then(|l| l.get("wind_drawn"))
                    .and_then(Value::as_bool)
                    .unwrap_or(drawn);
                let no_button =
                    own.is_some() && t.get("layers_button").and_then(Value::as_bool) == Some(false);
                t.insert("wind".into(), Value::Bool(on && shown));
                if no_button {
                    t.insert("wind_button".into(), Value::Bool(false));
                }
                changed = true;
            }
        }
    }
    changed.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn list() -> Value {
        json!([{"id": "d", "layouts": [{"cols": 10, "rows": 8, "tiles": [
            {"id": "t1", "type": "chart"},
            {"id": "t2", "type": "chart", "layers": {"wind": true}, "layers_button": false},
            {"id": "t3", "type": "chart", "wind": false},
            {"id": "t4", "type": "number"},
            {"id": "t5", "type": "chart", "layers": {"wind": true, "wind_drawn": false}}
        ]}]}])
    }

    #[test]
    fn each_chart_tile_keeps_the_wind_it_showed() {
        let out = keep_wind(&list(), true, true).unwrap();
        let t = &out[0]["layouts"][0]["tiles"];
        assert_eq!(t[0]["wind"], true);
        assert!(t[0].get("wind_button").is_none());
        assert_eq!(t[1]["wind"], true);
        assert_eq!(t[1]["wind_button"], false);
        assert_eq!(t[2]["wind"], false);
        assert!(t[3].get("wind").is_none());
        assert_eq!(t[4]["wind"], false);
        // Hidden by the old switch: off.
        let out = keep_wind(&list(), true, false).unwrap();
        assert_eq!(out[0]["layouts"][0]["tiles"][0]["wind"], false);
        // Nothing left to do: none.
        assert_eq!(keep_wind(&out, true, true), None);
    }

    #[test]
    fn odd_shapes_are_left_alone() {
        for odd in [
            json!(null),
            json!({}),
            json!([1, "x"]),
            json!([{"layouts": 3}]),
            json!([{"layouts": [{"tiles": [7]}]}]),
        ] {
            assert_eq!(keep_wind(&odd, true, true), None);
        }
    }
}
