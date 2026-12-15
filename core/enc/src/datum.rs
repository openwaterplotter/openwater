//! What charted depths and heights are measured from (S-57 VERDAT codes), in one set of words
//! for the tap, route notes and the tide card: plain words first, the chart's term in
//! brackets for those who know it.

/// A tide level a chart measures from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Datum {
    /// Plain words: "average daily low tide".
    pub words: &'static str,
    /// The chart's term: "MLLW".
    pub short: &'static str,
    /// The chart gives it as approximate ("about ...").
    pub about: bool,
    /// An extreme the tide rarely passes (LAT, HAT and the like), rather than an average.
    pub extreme: bool,
}

const fn level(words: &'static str, short: &'static str, about: bool, extreme: bool) -> Datum {
    Datum {
        words,
        short,
        about,
        extreme,
    }
}

/// The tide level of a VERDAT code; None for a lake or local level (codes 24, 25) and for
/// codes this doesn't word (the chart's own name is then in `catalogue::vertical_datum`).
pub fn datum(code: u8) -> Option<Datum> {
    Some(match code {
        12 => level("average daily low tide", "MLLW", false, false),
        15 => level("average daily low tide", "MLLW", true, false),
        5 => level("average low tide", "MLW", false, false),
        14 => level("average low tide", "MLW", true, false),
        23 => level("the lowest predicted tide", "LAT", false, true),
        10 => level("the lowest predicted tide", "LAT", true, true),
        27 => level("the year's lowest tide", "LLWLT", true, true),
        3 => level("average sea level", "MSL", false, false),
        19 => level("average sea level", "MSL", true, false),
        16 => level("average high tide", "MHW", false, false),
        21 => level("average daily high tide", "MHHW", false, false),
        18 => level("high tide", "HW", false, false),
        17 => level("spring high tide", "MHWS", false, true),
        20 => level("spring high tide", "HWS", false, true),
        28 => level("the year's highest tide", "HHWLT", true, true),
        29 => level("the highest tide", "NHHW", true, true),
        30 => level("the highest predicted tide", "HAT", false, true),
        _ => return None,
    })
}

/// A local chart level (the Lake Washington Ship Canal's) rather than a tide.
pub const LOCAL: u8 = 24;
/// The Great Lakes' chart level.
pub const LAKE: u8 = 25;

/// The level in a few words, for a list or a route note: "average daily low tide (MLLW)",
/// "about the lowest predicted tide (LAT)", "the chart's local water level".
pub fn named(code: u8) -> String {
    match (code, datum(code)) {
        (_, Some(d)) => format!(
            "{}{} ({})",
            if d.about { "about " } else { "" },
            d.words,
            d.short
        ),
        (LOCAL, None) => "the chart's local water level".into(),
        (LAKE, None) => "the lake's chart level (IGLD 1985)".into(),
        _ => match crate::catalogue::vertical_datum(code) {
            Some(name) => format!("chart datum ({name})"),
            None => "chart datum".into(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worded_once() {
        assert_eq!(named(12), "average daily low tide (MLLW)");
        assert_eq!(named(10), "about the lowest predicted tide (LAT)");
        assert_eq!(named(5), "average low tide (MLW)");
        assert_eq!(named(LOCAL), "the chart's local water level");
        assert!(named(1).starts_with("chart datum"));
    }

    /// Every level's short name is the initials of its name in the S-57 Object Catalogue
    /// (VERDAT), and it's "about" wherever the catalogue says "Approximate". (The words for
    /// some others are "about" too: "the year's lowest tide" for LLWLT is near enough.)
    #[test]
    fn short_names_follow_the_catalogue() {
        let mut checked = 0;
        for code in 0..=u8::MAX {
            let (Some(d), Some(name)) = (datum(code), crate::catalogue::vertical_datum(code))
            else {
                continue;
            };
            let rest = name.strip_prefix("Approximate ");
            let initials: String = rest
                .unwrap_or(name)
                .split(' ')
                .filter_map(|w| w.chars().next())
                .map(|c| c.to_ascii_uppercase())
                .collect();
            assert_eq!(d.short, initials, "code {code}: {name}");
            assert!(d.about || rest.is_none(), "code {code}: {name}");
            checked += 1;
        }
        assert_eq!(checked, 17, "every worded level is in the catalogue");
    }
}
