//! Place names as the app shows them. Since 2025 NOAA's charts and catalogue write "Gulf of
//! America" for the Gulf of Mexico, and "Lake America" for Lake Ontario (its chart titles read
//! "Lake America - Oswego, NY"). The app shows the names in long international use instead.
//! Everything a chart says that
//! reaches the screen (chart titles, names on the map and in the tap panel) goes through
//! [`display`].

/// (as charted, as shown). Matched as written, and in capitals ("GULF OF AMERICA").
const RENAMED: [(&str, &str); 2] = [
    ("Gulf of America", "Gulf of Mexico"),
    ("Lake America", "Lake Ontario"),
];

/// `text` with every renamed place name replaced.
pub fn display(text: &str) -> String {
    let mut out = text.to_string();
    for (from, to) in RENAMED {
        if out.contains(from) {
            out = out.replace(from, to);
        }
        let (from, to) = (from.to_uppercase(), to.to_uppercase());
        if out.contains(&from) {
            out = out.replace(&from, &to);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_in_international_use() {
        assert_eq!(
            display("Apalachee Bay and Gulf of America"),
            "Apalachee Bay and Gulf of Mexico"
        );
        assert_eq!(
            display("Lake America - Black River Bay, NY"),
            "Lake Ontario - Black River Bay, NY"
        );
        assert_eq!(display("GULF OF AMERICA"), "GULF OF MEXICO");
        assert_eq!(
            display("Seattle and Vicinity, WA"),
            "Seattle and Vicinity, WA"
        );
    }
}
