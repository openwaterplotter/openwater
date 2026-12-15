//! Every command the shells send is one the core knows (ADR-0005: the shells talk to the core
//! only through commands, as JSON). The shells build their commands' JSON by hand, in QML,
//! C++ and Kotlin, so a command renamed in the core and not in a shell would be dropped
//! there with only a log line. This reads the shells' sources and checks each command name.
//!
//! It finds the name where the source writes it next to `cmd`: `"cmd":"x"`, `cmd: "x"`,
//! `{"cmd", "x"}`, `QStringLiteral("cmd"), QStringLiteral("x")` and `put("cmd", "x")`. A name
//! chosen at run time (`put("cmd", c)`) isn't seen.

use std::path::{Path, PathBuf};

/// The command names in `text`, with the line each is on.
fn names(text: &str) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let mut rest = line;
        while let Some(at) = rest.find("cmd") {
            rest = &rest[at + 3..];
            // What may stand between `cmd` and its name: quotes (escaped in a C++ or Kotlin
            // string), a colon or comma, spaces, and Qt's string wrapper.
            let after = rest
                .trim_start_matches(['"', '\\', ')', ':', ',', ' '])
                .trim_start_matches("QStringLiteral(")
                .trim_start_matches(['"', '\\']);
            if after.len() == rest.len() {
                continue;
            }
            let name: String = after
                .chars()
                .take_while(|c| c.is_ascii_lowercase() || *c == '_')
                .collect();
            let closed = after[name.len()..].starts_with(['"', '\\']);
            if !name.is_empty() && closed {
                out.push((name, n + 1));
            }
        }
    }
    out
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let path = e.path();
        if path.is_dir() {
            let skip = ["build", "test", "androidTest", ".gradle"];
            if !skip.iter().any(|s| path.ends_with(s)) {
                sources(&path, out);
            }
        } else if path
            .extension()
            .is_some_and(|x| ["qml", "js", "cpp", "h", "kt"].iter().any(|e| x == *e))
        {
            out.push(path);
        }
    }
}

/// Whether the core knows `name`: parsing `{"cmd": name}` fails for an unknown one with
/// serde's "unknown variant", and for a known one with its missing fields, if any.
fn known(name: &str) -> bool {
    match serde_json::from_str::<chartcore::Command>(&format!(r#"{{"cmd":"{name}"}}"#)) {
        Ok(_) => true,
        Err(e) => !e.to_string().contains("unknown variant"),
    }
}

#[test]
fn the_shells_send_only_commands_the_core_knows() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for shell in [
        "app-desktop/qml",
        "app-desktop/src",
        "app-android/app/src/main",
    ] {
        sources(&repo.join(shell), &mut files);
    }
    assert!(
        files.len() > 20,
        "the shells' sources aren't where expected"
    );
    let mut seen = 0;
    let mut unknown = Vec::new();
    for f in &files {
        let text = std::fs::read_to_string(f).unwrap_or_default();
        for (name, line) in names(&text) {
            seen += 1;
            if !known(&name) {
                unknown.push(format!("{}:{line}: {name}", f.display()));
            }
        }
    }
    assert!(
        seen > 100,
        "only {seen} commands found: has the way they're written changed?"
    );
    assert!(
        unknown.is_empty(),
        "commands the core doesn't know:\n{}",
        unknown.join("\n")
    );
}

#[test]
fn names_are_found_however_a_shell_writes_them() {
    let found = |s: &str| names(s).into_iter().map(|(n, _)| n).collect::<Vec<_>>();
    assert_eq!(
        found(r#"core.commandJson('{"cmd":"charts_get"}')"#),
        ["charts_get"]
    );
    assert_eq!(found(r#"send({cmd: "route_add", lat: 1})"#), ["route_add"]);
    assert_eq!(
        found(r#"{QStringLiteral("cmd"), QStringLiteral("clock_shift")}"#),
        ["clock_shift"]
    );
    assert_eq!(
        found(r#"QStringLiteral(R"({"cmd":"disconnect"})")"#),
        ["disconnect"]
    );
    assert_eq!(
        found(r#"JSONObject().put("cmd", "marker_add").put("lat", 1)"#),
        ["marker_add"]
    );
    assert_eq!(found(r#"put("cmd", c)"#), Vec::<String>::new());
    assert!(known("timer_set") && !known("timer_sett"));
}
