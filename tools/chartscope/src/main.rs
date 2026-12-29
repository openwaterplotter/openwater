//! chartscope: a developer tool that shows what's inside chart files, in a window of its own
//! (issue #68, docs/dev/chartscope.md): MBTiles files, vector or raster, with the tiles on a grid
//! and each one's layers, features and properties; and ENC cells, with their objects.
//!
//! Its options: `chartscope --help` (USAGE below).

// No console window beside the app's. Debug builds keep it, for messages and `--serve`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Reads files from anywhere, so the same lints as the core's parsers (hard rule 5).
#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic
    )
)]

mod cell;
mod downloads;
mod files;
mod find;
mod mbtiles;
#[cfg_attr(not(test), deny(clippy::arithmetic_side_effects))]
mod mvt;
mod sample;
mod set;
mod web;
mod window;

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use tokio::net::TcpListener;

const USAGE: &str = "usage: chartscope [--serve] [--port 8190] [file or folder]...\n\n\
     Shows the files (.mbtiles, or .000 for an ENC cell) in a window; a folder opens its\n\
     MBTiles files, and its ENC cells together as All charts.\n\
     --serve: no window, only the page, for any browser (always so outside Windows)";

struct Options {
    port: u16,
    serve: bool,
    paths: Vec<PathBuf>,
}

/// An empty message asks for the usage only.
fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut o = Options {
        port: 8190,
        serve: !cfg!(windows),
        paths: Vec::new(),
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--port" => {
                let port = args.next().ok_or("--port needs a value")?;
                o.port = port
                    .parse()
                    .map_err(|_| format!("--port: can't use {port:?}"))?;
            }
            "--serve" => o.serve = true,
            "-h" | "--help" => return Err(String::new()),
            other if other.starts_with("--") => return Err(format!("unknown option {other}")),
            path => o.paths.push(PathBuf::from(path)),
        }
    }
    Ok(o)
}

#[tokio::main]
async fn main() -> ExitCode {
    let options = match parse_args(std::env::args().skip(1)) {
        Ok(o) => o,
        Err(e) if e.is_empty() => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("chartscope: {e}\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    match run(options).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tell(&format!("chartscope: {e}"));
            ExitCode::FAILURE
        }
    }
}

async fn run(options: Options) -> std::io::Result<()> {
    // This computer only: the page can read any file the user can.
    let listen = |port| TcpListener::bind((Ipv4Addr::LOCALHOST, port));
    if options.serve {
        let listener = listen(options.port).await?;
        println!("chartscope: {}", page(options.port, &options.paths));
        return axum::serve(listener, web::router()).await;
    }
    // Started again: another window of the one that's running. Edge would hand the window to
    // that one's Edge, so this one's own server would end at once with nothing to show.
    if let Some(port) = window::running() {
        window::open(&page(port, &options.paths))?;
        return Ok(());
    }
    let listener = match listen(options.port).await {
        Ok(l) => l,
        Err(_) if window::is_chartscope(options.port) => {
            window::open(&page(options.port, &options.paths))?;
            return Ok(());
        }
        // Another program has the port. Not the first choice, because the page's saved folder
        // belongs to its address, port included.
        Err(_) => listen(0).await?,
    };
    let port = listener.local_addr()?.port();
    window::remember(port);
    let ended = match window::open(&page(port, &options.paths)) {
        Ok(mut window) => tokio::select! {
            served = axum::serve(listener, web::router()) => served,
            closed = tokio::task::spawn_blocking(move || window.wait()) => closed?.map(|_| ()),
        },
        Err(e) => Err(e),
    };
    window::forget(port);
    downloads::stop();
    ended
}

/// What went wrong, in a message box: a release build has no console to say it in.
#[cfg(all(windows, not(debug_assertions)))]
fn tell(message: &str) {
    use std::os::windows::process::CommandExt;
    // No console window of PowerShell's own (CREATE_NO_WINDOW). The message goes in the
    // environment, so nothing in it is read as PowerShell.
    let _ = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "Add-Type -AssemblyName PresentationFramework; \
             [void][System.Windows.MessageBox]::Show($env:CHARTSCOPE_ERROR, 'chartscope')",
        ])
        .env("CHARTSCOPE_ERROR", message)
        .creation_flags(0x0800_0000)
        .status();
}

#[cfg(not(all(windows, not(debug_assertions))))]
fn tell(message: &str) {
    eprintln!("{message}");
}

/// The page's address, with the files for it to open. A path that can't be read goes along: the
/// page shows what's wrong with it, and there may be no console to say so.
fn page(port: u16, paths: &[PathBuf]) -> String {
    let query: Vec<(&str, String)> = paths
        .iter()
        .flat_map(|p| opened(p))
        .map(|f: PathBuf| ("open", Path::display(&f).to_string()))
        .collect();
    let query = serde_urlencoded::to_string(query).unwrap_or_default();
    let mark = if query.is_empty() { "" } else { "?" };
    format!("http://localhost:{port}/{mark}{query}")
}

/// What a path from the command line opens: a file itself; a folder's MBTiles files, and its ENC
/// cells as the folder, which the page shows as All charts. One address for each cell would pass
/// Windows' limit on a command line (32,767 characters) with the app's 1,200 cells.
fn opened(path: &Path) -> Vec<PathBuf> {
    let Ok(found) = files::expand(path) else {
        return vec![path.to_path_buf()];
    };
    if !path.is_dir() {
        return found;
    }
    let is_cell = |f: &PathBuf| f.extension().is_some_and(|e| e == "000");
    let (cells, mut out): (Vec<PathBuf>, Vec<PathBuf>) = found.into_iter().partition(is_cell);
    match cells.len() {
        0 => {}
        1 => out.extend(cells),
        _ => out.push(std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_and_the_page_address() {
        let args = |a: &[&str]| parse_args(a.iter().map(ToString::to_string));
        let o = args(&["--serve", "--port", "8200", "no such & file.mbtiles"]).unwrap();
        assert!(o.serve);
        assert_eq!(
            page(o.port, &o.paths),
            "http://localhost:8200/?open=no+such+%26+file.mbtiles"
        );
        assert_eq!(page(8190, &[]), "http://localhost:8190/");
        assert!(args(&["--port", "x"]).is_err());
        assert!(args(&["--what"]).is_err());
    }

    #[test]
    fn a_folder_of_cells_opens_as_one() {
        let dir = tempfile::tempdir().unwrap();
        let names = |found: Vec<PathBuf>| -> Vec<String> {
            let name = |f: &PathBuf| f.file_name().unwrap().to_string_lossy().into_owned();
            found.iter().map(name).collect()
        };
        std::fs::write(dir.path().join("set.mbtiles"), "").unwrap();
        std::fs::write(dir.path().join("A.000"), "").unwrap();
        // One cell is opened as itself.
        assert_eq!(names(opened(dir.path())), ["set.mbtiles", "A.000"]);
        for n in 0..2000 {
            std::fs::create_dir(dir.path().join(format!("C{n}"))).unwrap();
            std::fs::write(dir.path().join(format!("C{n}/C{n}.000")), "").unwrap();
        }
        let folder = dir
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert_eq!(
            names(opened(dir.path())),
            ["set.mbtiles".to_string(), folder]
        );
        assert!(page(8190, &[dir.path().to_path_buf()]).len() < 1000);
    }
}
