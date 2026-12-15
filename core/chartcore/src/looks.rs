//! The chart's looks for the shells, one copy for both bridges: a colour or a whole
//! style in a palette's colours, and the looks that follow the depth unit, the safety depth and
//! the tide (enc::style::depth_restyle), set on the loaded style's layers in place.

use enc::palette::{Palette, Treatment};

/// A day colour (0xRRGGBB) as `palette` ("day", "dusk", "night") shows it: dusk and night
/// darken and redden it, or keep its hue for dark surfaces and accents (`keep`).
pub fn palette_rgb(rgb: u32, palette: &str, keep: bool) -> u32 {
    let p = palette.parse().unwrap_or(Palette::Day);
    let t = if keep {
        Treatment::Keep
    } else {
        Treatment::Invert
    };
    let [_, r, g, b] = rgb.to_be_bytes();
    let [r, g, b] = enc::palette::convert([r, g, b], p, t);
    u32::from_be_bytes([0, r, g, b])
}

/// A MapLibre style (JSON) with every paint colour in `palette`.
pub fn palette_style(style_json: &str, palette: &str) -> Result<String, String> {
    let mut style: serde_json::Value =
        serde_json::from_str(style_json).map_err(|e| format!("not a style: {e}"))?;
    enc::palette::style(&mut style, palette.parse().unwrap_or(Palette::Day));
    Ok(style.to_string())
}

/// The chart's looks that follow the depth unit ("metres", "feet", "fathoms": setting
/// "units.depth") and the safety depth in metres ("boat.safety_depth"), for the shell to set on
/// the loaded style's layers in place: {layer id: {"paint": {..}, "layout": {..}}}. The
/// contours come from the chart set's style (its "chartplotter:contours"), given as
/// `style_json`. With `tide_m` (the tides layer on: the tide's height at the time shown),
/// soundings and drying areas include the tide (FR-ENV-004).
pub fn depth_restyle(
    style_json: &str,
    depth_unit: &str,
    safety_depth: f64,
    tide_m: Option<f64>,
) -> String {
    let contours: Vec<f64> = serde_json::from_str::<serde_json::Value>(style_json)
        .ok()
        .and_then(|s| {
            s.get("metadata")?
                .get("chartplotter:contours")?
                .as_array()
                .cloned()
        })
        .map(|a| a.iter().filter_map(serde_json::Value::as_f64).collect())
        .unwrap_or_default();
    enc::style::depth_restyle(
        &contours,
        depth_unit.parse().unwrap_or_default(),
        safety_depth,
        tide_m,
    )
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_from_any_text() {
        assert_eq!(palette_rgb(0x123456, "day", false), 0x123456);
        assert!(palette_style("not json", "night").is_err());
        let looks: serde_json::Value = serde_json::from_str(&depth_restyle(
            r#"{"metadata":{"chartplotter:contours":[2,5,10]}}"#,
            "feet",
            3.0,
            None,
        ))
        .unwrap();
        assert!(looks["depcnt"]["paint"].is_object(), "{looks}");
    }
}
