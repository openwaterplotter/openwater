//! The page in a window of its own, so chartscope starts and closes like any Windows program:
//! Microsoft Edge, part of Windows, in its app mode (no tabs, no address bar), with a profile
//! kept apart from the user's browser.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::Duration;

/// Opens the window. The process ends when its last window closes; but when another chartscope's
/// window is open already, Edge hands this one over to that process and ends at once.
pub fn open(url: &str) -> std::io::Result<Child> {
    let missing = |what: &str| std::io::Error::other(format!("can't find {what}"));
    let edge = ["ProgramFiles(x86)", "ProgramFiles"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|p| PathBuf::from(p).join(r"Microsoft\Edge\Application\msedge.exe"))
        .find(|p| p.exists())
        .ok_or_else(|| missing("Microsoft Edge"))?;
    let data = std::env::var_os("LOCALAPPDATA").ok_or_else(|| missing("the app data folder"))?;
    let profile = PathBuf::from(data).join("chartscope").join("window");
    let mut command = Command::new(edge);
    // Wide enough for the three columns. Only the first time: Edge remembers the window's size
    // and place, and this would override them.
    if !profile.exists() {
        command.arg("--window-size=1500,950");
    }
    command
        .arg(format!("--app={url}"))
        .arg(format!("--user-data-dir={}", profile.display()))
        .args([
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-sync",
            "--disable-extensions",
            // Edge would otherwise stay running with no window, and chartscope with it.
            "--disable-background-mode",
        ])
        .spawn()
}

/// Whether what's listening on the port is another chartscope.
pub fn is_chartscope(port: u16) -> bool {
    let ask = || -> std::io::Result<String> {
        let wait = Duration::from_secs(1);
        let mut s =
            TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), wait)?;
        s.set_read_timeout(Some(wait))?;
        s.set_write_timeout(Some(wait))?;
        s.write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")?;
        // The title is near the top of the page.
        let mut page = Vec::new();
        s.take(4096).read_to_end(&mut page)?;
        Ok(String::from_utf8_lossy(&page).into_owned())
    };
    ask().is_ok_and(|page| page.contains("<title>chartscope</title>"))
}
