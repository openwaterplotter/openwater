//! Downloads that survive interruptions (FR-ACQ-006): resumable, with progress, cancellable,
//! and atomic (the finished file appears only when complete). A download carries on only
//! from a part of the same version of the file (see `tag_path`).
//!
//! HTTPS trust comes from the operating system's certificate store, not a bundled list: it
//! follows OS updates, and the usual bundled list (webpki-roots) is under a licence outside
//! NFR-MNT-006. See [`root_certs`].

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
#[cfg(target_os = "android")]
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use ureq::Agent;
use ureq::tls::{Certificate, PemItem, RootCerts, TlsConfig};

use crate::Error;

/// The most a download of unknown size may be (NOAA's catalogue is about 10 MB).
const MOST_UNSIZED_BYTES: u64 = 100 * 1024 * 1024;

/// The longest one request may take to send its body. ureq's limit is on the whole body,
/// not on the wait between reads, so [`download`] carries on from where a request got to in
/// a new one: a big file on a slow link arrives in several, and a link that has stalled is
/// noticed after this long. It is also the longest a cancel can wait for a read to return.
const WINDOW: Duration = Duration::from_secs(30);

/// Make the HTTP client. One is enough for all downloads; it reuses connections.
pub fn agent() -> Agent {
    let config = Agent::config_builder()
        .tls_config(TlsConfig::builder().root_certs(root_certs()).build())
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(WINDOW))
        .timeout_recv_body(Some(WINDOW))
        .http_status_as_error(false)
        .user_agent(concat!("ChartPlotter/", env!("CARGO_PKG_VERSION")))
        // Never on from HTTPS to plain HTTP.
        .https_only(true)
        .build();
    Agent::new_with_config(config)
}

/// The authorities HTTPS servers are checked against: the system's.
///
/// On Windows, macOS and Linux that is the platform verifier (the system's own check). On
/// Android it is Android's list of trusted authorities, read from its files and checked by
/// rustls, as on Linux: the platform verifier there asks Java's checker, which downloads each
/// authority's whole revocation list when it can't use OCSP and builds it on the app's small
/// Java heap. charts.noaa.gov's (DigiCert) is 10.7 MB, enough to run the app out of memory.
pub fn root_certs() -> RootCerts {
    #[cfg(target_os = "android")]
    {
        RootCerts::Specific(android_roots())
    }
    #[cfg(not(target_os = "android"))]
    {
        RootCerts::PlatformVerifier
    }
}

/// Android's trusted authorities, read once: the updatable list (Android 14 and later) if
/// there is one, else the system's.
#[cfg(target_os = "android")]
pub fn android_roots() -> Arc<Vec<Certificate<'static>>> {
    use std::sync::OnceLock;
    static ROOTS: OnceLock<Arc<Vec<Certificate<'static>>>> = OnceLock::new();
    Arc::clone(ROOTS.get_or_init(|| {
        Arc::new(read_roots(&[
            Path::new("/apex/com.android.conscrypt/cacerts"),
            Path::new("/system/etc/security/cacerts"),
        ]))
    }))
}

/// The certificates in the first of `dirs` that has any: every file's PEM certificates
/// (Android's files have a text description after the PEM, which is skipped). Unreadable
/// files and bad PEM are left out.
pub fn read_roots(dirs: &[&Path]) -> Vec<Certificate<'static>> {
    for dir in dirs {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        let mut certs = Vec::new();
        for entry in entries.flatten() {
            let Ok(bytes) = fs::read(entry.path()) else {
                continue;
            };
            certs.extend(ureq::tls::parse_pem(&bytes).filter_map(|item| match item {
                Ok(PemItem::Certificate(c)) => Some(c),
                _ => None,
            }));
        }
        if !certs.is_empty() {
            return certs;
        }
    }
    Vec::new()
}

/// Download `url` to `dest`. Bytes already in `dest.part` from an earlier, interrupted try
/// are kept and only the rest is requested. `progress(done, total)` is called as data
/// arrives (`total` is 0 if unknown). `expected_size` is what the catalogue says the file is:
/// the result must be the size the server says it is, which is usually the same, but NOAA
/// rebuilds a zip now and then after its catalogue is made, and the catalogue keeps the old
/// size. Without either, any size up to `MOST_UNSIZED_BYTES`. Setting `cancel` stops the
/// download (the partial file is kept).
///
/// A request that runs out of time (`WINDOW`) or loses its connection part way is followed
/// by another for the rest, as long as each gets further than the one before; one that gets
/// no further has stalled, and the download fails with the partial file kept.
pub fn download(
    agent: &Agent,
    url: &str,
    dest: &Path,
    expected_size: Option<u64>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<(), Error> {
    // HTTPS only: NOAA doesn't sign its cells, so their integrity rests on it.
    if !url.starts_with("https://") {
        return Err(Error::Download(format!("{url}: not HTTPS")));
    }
    download_from(agent, url, dest, expected_size, cancel, progress)
}

/// [`download`] without the HTTPS check, so tests can use a plain local server.
fn download_from(
    agent: &Agent,
    url: &str,
    dest: &Path,
    mut expected_size: Option<u64>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<(), Error> {
    let part = part_path(dest);
    let mut furthest = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    loop {
        let (mut response, have, size) = open(agent, url, dest, expected_size)?;
        // Later requests in this download expect the server's size, not the catalogue's.
        expected_size = size.or(expected_size);
        let total = expected_size.unwrap_or(0);

        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .append(have > 0)
            .truncate(have == 0)
            .open(&part)?;
        let mut reader = response.body_mut().as_reader();
        let mut buffer = vec![0u8; 64 * 1024];
        let mut done = have;
        progress(done, total);
        let broken = loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            let n = match reader.read(&mut buffer) {
                Ok(0) if expected_size.is_some_and(|s| done < s) => {
                    break format!("the connection closed at {done} of {total} bytes");
                }
                Ok(0) => break String::new(),
                Ok(n) => n,
                Err(e) => break e.to_string(),
            };
            file.write_all(buffer.get(..n).unwrap_or_default())?;
            done += n as u64;
            // A file of unknown size (the catalogue), or more than the server said, stops.
            if expected_size.map_or(done > MOST_UNSIZED_BYTES, |s| done > s) {
                drop(file);
                remove(&part)?;
                remove(&tag_path(dest))?;
                return Err(Error::Download(format!("{url}: too big")));
            }
            progress(done, total);
        };
        file.sync_all()?;
        drop(file);

        if broken.is_empty() {
            fs::rename(&part, dest)?;
            remove(&tag_path(dest))?;
            return Ok(());
        }
        if done <= furthest {
            return Err(Error::Download(format!("{url}: {broken}")));
        }
        furthest = done;
    }
}

/// Ask for the rest of `url` after what `dest`'s part holds. Returns the response, how many
/// of the part's bytes it follows (0: the whole file, so the part starts again) and the whole
/// file's size, if the server says.
///
/// The rest is asked for only if the server's file is the version the part came from: the
/// request carries the version tag kept with the part (If-Range), and a server whose file has
/// changed sends all of the new one instead (NOAA rebuilds zips now and then, often to the
/// same size). A part without a tag, or not from the server's file by its size, is thrown
/// away and the whole file asked for.
fn open(
    agent: &Agent,
    url: &str,
    dest: &Path,
    expected_size: Option<u64>,
) -> Result<(ureq::http::Response<ureq::Body>, u64, Option<u64>), Error> {
    let part = part_path(dest);
    let tag_file = tag_path(dest);
    // A tag that isn't a header value (a damaged file) would fail every request.
    let tag = fs::read_to_string(&tag_file)
        .ok()
        .filter(|t| !t.is_empty() && t.bytes().all(|b| b == b' ' || b.is_ascii_graphic()));
    let mut have = match tag {
        Some(_) => fs::metadata(&part).map(|m| m.len()).unwrap_or(0),
        None => 0,
    };
    loop {
        let mut request = agent.get(url);
        if let (true, Some(tag)) = (have > 0, &tag) {
            request = request
                .header("Range", &format!("bytes={have}-"))
                .header("If-Range", tag);
        }
        let response = request.call().map_err(|e| Error::Download(e.to_string()))?;
        let status = response.status().as_u16();
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
        };
        let size = whole_size(
            status,
            header("content-length").as_deref(),
            header("content-range").as_deref(),
        );
        match status {
            206 if size.is_some_and(|s| s <= have) || size != expected_size.or(size) => {
                // Not the file the part came from, or nothing left to send.
                if have == 0 {
                    // Asked for the whole file and still not it: asking again won't help.
                    return Err(Error::Download(format!(
                        "{url}: the server sent part of a file of the wrong size"
                    )));
                }
                drop(response);
                remove(&part)?;
                have = 0;
            }
            206 if have > 0 => return Ok((response, have, size)),
            200 | 206 => {
                // The whole file: keep its version with the part, for carrying on later.
                match version(
                    header("etag").as_deref(),
                    header("last-modified").as_deref(),
                ) {
                    Some(v) => fs::write(&tag_file, v)?,
                    None => remove(&tag_file)?,
                }
                return Ok((response, 0, size));
            }
            _ => return Err(Error::Download(format!("{url}: HTTP {status}"))),
        }
    }
}

/// Remove a file that may not be there.
fn remove(path: &Path) -> std::io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// The whole file's size, as the server gives it: a 200's Content-Length, or the total in a
/// 206's Content-Range ("bytes 100-199/200"). None if it doesn't say.
fn whole_size(status: u16, length: Option<&str>, range: Option<&str>) -> Option<u64> {
    match status {
        200 => length?.trim().parse().ok(),
        206 => range?.rsplit_once('/')?.1.trim().parse().ok(),
        _ => None,
    }
}

/// The version a server gives its file, for If-Range: a strong ETag, else the
/// Last-Modified date. None if it gives neither (a weak ETag can't be used in If-Range), and
/// then a download that stops starts again from the beginning.
fn version(etag: Option<&str>, last_modified: Option<&str>) -> Option<String> {
    let usable = |v: &&str| !v.is_empty() && !v.starts_with("W/");
    etag.map(str::trim)
        .filter(usable)
        .or(last_modified.map(str::trim).filter(|v| !v.is_empty()))
        .map(str::to_string)
}

fn part_path(dest: &Path) -> PathBuf {
    sibling(dest, ".part")
}

/// Where the version of the file a part came from is kept (see [`version`]).
fn tag_path(dest: &Path) -> PathBuf {
    sibling(dest, ".part.tag")
}

fn sibling(dest: &Path, suffix: &str) -> PathBuf {
    let mut name = dest.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    dest.with_file_name(name)
}

/// Read a whole (small) file into memory, e.g. for the catalogue after downloading it.
pub fn read_to_string(path: &Path) -> Result<String, Error> {
    let mut s = String::new();
    File::open(path)?.read_to_string(&mut s)?;
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roots_come_from_the_first_folder_with_any() {
        let base = std::env::temp_dir().join(format!("roots-{}", std::process::id()));
        let empty = base.join("empty");
        let android = base.join("android");
        fs::create_dir_all(&empty).unwrap();
        fs::create_dir_all(&android).unwrap();
        // As Android's files: the PEM, then a text description.
        let pem = "-----BEGIN CERTIFICATE-----\nMAMCAQA=\n-----END CERTIFICATE-----\n\
                   Certificate:\n    Data:\n        Version: 3 (0x2)\n";
        fs::write(android.join("00673b5b.0"), pem).unwrap();
        fs::write(android.join("broken.0"), "-----BEGIN CERTIFICATE-----\n!!").unwrap();
        let missing = base.join("missing");
        let roots = read_roots(&[&missing, &empty, &android]);
        assert_eq!(roots.len(), 1);
        assert_eq!(roots[0].der(), &[0x30, 0x03, 0x02, 0x01, 0x00]);
        assert!(read_roots(&[&missing, &empty]).is_empty());
        fs::remove_dir_all(&base).unwrap();
    }

    use std::io::BufRead;
    use std::net::{TcpListener, TcpStream};
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;

    /// How a test server behaves.
    #[derive(Clone, Copy)]
    struct Serve {
        /// Bytes sent at a time, and the wait after each.
        chunk: usize,
        gap: Duration,
        /// Sends nothing past this offset (holds the connection open a while instead).
        stall_at: usize,
        /// Answers a request for the whole file with a 206 for a file of another size.
        bad_206: bool,
        /// The file's ETag. A ranged request with another in If-Range gets the whole file.
        etag: &'static str,
        /// Sends the whole file to a ranged request too, as some servers do.
        ignore_range: bool,
        /// Answers 404.
        missing: bool,
    }

    /// A plain HTTP server on a free local port, serving `file` with ranges, until the test
    /// ends. Returns its URL and a count of the requests it has had.
    fn serve(file: Vec<u8>, how: Serve) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/file.zip", listener.local_addr().unwrap());
        let count = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&count);
        let file = Arc::new(file);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                counted.fetch_add(1, Ordering::Relaxed);
                let file = Arc::clone(&file);
                std::thread::spawn(move || answer(stream, &file, how));
            }
        });
        (url, count)
    }

    fn answer(mut stream: TcpStream, file: &[u8], how: Serve) {
        let mut from = None;
        let mut if_range = None;
        let mut lines = std::io::BufReader::new(stream.try_clone().unwrap()).lines();
        while let Some(Ok(line)) = lines.next() {
            if line.is_empty() {
                break;
            }
            if let Some(range) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                from = range.trim_end_matches('-').parse::<usize>().ok();
            }
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("if-range")
            {
                if_range = Some(value.trim().to_string());
            }
        }
        if if_range.is_some_and(|v| v != how.etag) || how.ignore_range {
            from = None;
        }
        if how.missing {
            let _ = write!(
                stream,
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n"
            );
            return;
        }
        let total = file.len();
        let head = match (from, how.bad_206) {
            (None, true) => format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Length: {total}\r\n\
                 Content-Range: bytes 0-{}/{}\r\n",
                total - 1,
                total + 1
            ),
            (None, false) => format!("HTTP/1.1 200 OK\r\nContent-Length: {total}\r\n"),
            (Some(f), _) => format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\n\
                 Content-Range: bytes {f}-{}/{total}\r\n",
                total - f,
                total - 1
            ),
        };
        let etag = how.etag;
        let _ = write!(stream, "{head}ETag: {etag}\r\nConnection: close\r\n\r\n");
        let mut at = from.unwrap_or(0);
        while at < total {
            if at >= how.stall_at {
                std::thread::sleep(Duration::from_secs(2));
                return;
            }
            let end = (at + how.chunk).min(total).min(how.stall_at);
            if stream.write_all(&file[at..end]).is_err() {
                return;
            }
            at = end;
            std::thread::sleep(how.gap);
        }
    }

    /// A client like [`agent`]'s, over plain HTTP, with a short window.
    fn test_agent() -> Agent {
        let window = Some(Duration::from_millis(300));
        let config = Agent::config_builder()
            .timeout_recv_response(window)
            .timeout_recv_body(window)
            .http_status_as_error(false)
            .build();
        Agent::new_with_config(config)
    }

    fn test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("download-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    const STEADY: Serve = Serve {
        chunk: 200,
        gap: Duration::from_millis(40),
        stall_at: usize::MAX,
        bad_206: false,
        etag: "\"v1\"",
        ignore_range: false,
        missing: false,
    };

    #[test]
    fn a_file_slower_than_the_window_still_arrives() {
        // 4000 bytes at 200 every 40 ms: about 0.8 s, with a 0.3 s window.
        let file: Vec<u8> = (0..4000u32).map(|i| (i % 251) as u8).collect();
        let (url, requests) = serve(file.clone(), STEADY);
        let dir = test_dir("slow");
        let dest = dir.join("file.zip");
        let mut last = (0, 0);
        download_from(
            &test_agent(),
            &url,
            &dest,
            Some(4000),
            &AtomicBool::new(false),
            &mut |done, total| last = (done, total),
        )
        .unwrap();
        assert_eq!(fs::read(&dest).unwrap(), file);
        assert!(!part_path(&dest).exists());
        assert_eq!(last, (4000, 4000));
        assert!(
            requests.load(Ordering::Relaxed) > 1,
            "carried on in new requests"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_stalled_download_fails_and_keeps_what_came() {
        let file = vec![7u8; 4000];
        let how = Serve {
            chunk: 500,
            gap: Duration::from_millis(10),
            stall_at: 1500,
            ..STEADY
        };
        let (url, requests) = serve(file, how);
        let dir = test_dir("stall");
        let dest = dir.join("file.zip");
        let result = download_from(
            &test_agent(),
            &url,
            &dest,
            Some(4000),
            &AtomicBool::new(false),
            &mut |_, _| {},
        );
        assert!(matches!(result, Err(Error::Download(_))), "{result:?}");
        assert!(!dest.exists());
        assert_eq!(fs::metadata(part_path(&dest)).unwrap().len(), 1500);
        // The first got to 1500, the second nowhere.
        assert_eq!(requests.load(Ordering::Relaxed), 2);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_part_of_the_wrong_file_is_never_asked_for_twice() {
        let how = Serve {
            bad_206: true,
            ..STEADY
        };
        let (url, requests) = serve(vec![1u8; 100], how);
        let dir = test_dir("bad206");
        let dest = dir.join("file.zip");
        let result = download_from(
            &test_agent(),
            &url,
            &dest,
            Some(100),
            &AtomicBool::new(false),
            &mut |_, _| {},
        );
        assert!(matches!(result, Err(Error::Download(_))), "{result:?}");
        assert_eq!(requests.load(Ordering::Relaxed), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Download `file` from a server of it, with `old` already in the part and `tag` kept
    /// with it (none: no tag file). Returns what arrived.
    fn carry_on(file: &[u8], old: &[u8], tag: Option<&str>, name: &str) -> Vec<u8> {
        carry_on_from(STEADY, file, old, tag, name)
    }

    fn carry_on_from(
        how: Serve,
        file: &[u8],
        old: &[u8],
        tag: Option<&str>,
        name: &str,
    ) -> Vec<u8> {
        let (url, _) = serve(file.to_vec(), how);
        let dir = test_dir(name);
        let dest = dir.join("file.zip");
        fs::write(part_path(&dest), old).unwrap();
        if let Some(tag) = tag {
            fs::write(tag_path(&dest), tag).unwrap();
        }
        let size = Some(file.len() as u64);
        download_from(
            &test_agent(),
            &url,
            &dest,
            size,
            &AtomicBool::new(false),
            &mut |_, _| {},
        )
        .unwrap();
        let got = fs::read(&dest).unwrap();
        assert!(!part_path(&dest).exists() && !tag_path(&dest).exists());
        fs::remove_dir_all(&dir).unwrap();
        got
    }

    #[test]
    fn a_part_carries_on_only_into_the_same_version() {
        let file: Vec<u8> = (0..2000u32).map(|i| (i % 251) as u8).collect();
        // The same version: the rest is appended.
        assert_eq!(carry_on(&file, &file[..700], Some("\"v1\""), "same"), file);
        // The server's file changed, to the same size: all of the new one, none of the old.
        assert_eq!(
            carry_on(&file, &[9u8; 700], Some("\"v0\""), "changed"),
            file
        );
        // A part from before versions were kept, or with a damaged tag: started again.
        assert_eq!(carry_on(&file, &[9u8; 700], None, "untagged"), file);
        assert_eq!(
            carry_on(&file, &[9u8; 700], Some("\"v1\"\n"), "damaged"),
            file
        );
    }

    /// A server that ignores Range sends the whole file: the part starts again, and nothing
    /// is appended twice. (From such a server a file that takes longer than one request's
    /// window never arrives: each request starts again from the beginning and gets no
    /// further, so the download fails as stalled.)
    #[test]
    fn a_whole_file_for_a_ranged_request_starts_the_part_again() {
        let file: Vec<u8> = (0..2000u32).map(|i| (i % 251) as u8).collect();
        let how = Serve {
            ignore_range: true,
            chunk: 2000,
            gap: Duration::ZERO,
            ..STEADY
        };
        assert_eq!(
            carry_on_from(how, &file, &file[..700], Some("\"v1\""), "norange"),
            file
        );
    }

    /// Cancelled: stops at once, keeping the part for next time.
    #[test]
    fn a_cancelled_download_stops_and_keeps_the_part() {
        let (url, _) = serve(vec![5u8; 4000], STEADY);
        let dir = test_dir("cancel");
        let dest = dir.join("file.zip");
        let cancel = AtomicBool::new(false);
        let result = download_from(
            &test_agent(),
            &url,
            &dest,
            Some(4000),
            &cancel,
            &mut |done, _| {
                if done >= 1000 {
                    cancel.store(true, Ordering::Relaxed);
                }
            },
        );
        assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
        assert!(!dest.exists());
        let kept = fs::metadata(part_path(&dest)).unwrap().len();
        assert!((1000..4000).contains(&kept), "{kept}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_missing_file_or_plain_http_is_an_error() {
        let how = Serve {
            missing: true,
            ..STEADY
        };
        let (url, _) = serve(vec![], how);
        let dir = test_dir("missing");
        let dest = dir.join("file.zip");
        let none = AtomicBool::new(false);
        let result = download_from(&test_agent(), &url, &dest, None, &none, &mut |_, _| {});
        assert!(
            matches!(&result, Err(Error::Download(e)) if e.contains("HTTP 404")),
            "{result:?}"
        );
        assert!(!dest.exists());
        // NOAA doesn't sign its cells: only HTTPS.
        let result = download(&test_agent(), &url, &dest, None, &none, &mut |_, _| {});
        assert!(
            matches!(&result, Err(Error::Download(e)) if e.contains("not HTTPS")),
            "{result:?}"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    /// The catalogue's size is a guess the server corrects: a file grown since arrives whole.
    #[test]
    fn the_servers_size_wins_over_the_catalogues() {
        let file = vec![3u8; 1500];
        let (url, _) = serve(file.clone(), STEADY);
        let dir = test_dir("resized");
        let dest = dir.join("file.zip");
        let mut total = 0;
        download_from(
            &test_agent(),
            &url,
            &dest,
            Some(1000),
            &AtomicBool::new(false),
            &mut |_, t| total = t,
        )
        .unwrap();
        assert_eq!((fs::read(&dest).unwrap(), total), (file, 1500));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_version_is_a_strong_etag_or_the_date() {
        let date = "Tue, 01 Dec 2026 10:00:00 GMT";
        assert_eq!(
            version(Some("\"abc\""), Some(date)).as_deref(),
            Some("\"abc\"")
        );
        assert_eq!(
            version(Some("W/\"abc\""), Some(date)).as_deref(),
            Some(date)
        );
        assert_eq!(version(None, Some(date)).as_deref(), Some(date));
        assert_eq!(version(Some("W/\"abc\""), None), None);
        assert_eq!(version(Some(" "), None), None);
    }

    #[test]
    fn the_whole_size_is_the_servers() {
        assert_eq!(whole_size(200, Some("103742"), None), Some(103742));
        assert_eq!(
            whole_size(206, Some("100"), Some("bytes 100-199/200")),
            Some(200)
        );
        assert_eq!(whole_size(206, Some("100"), Some("bytes 100-199/*")), None);
        assert_eq!(whole_size(200, None, None), None);
        assert_eq!(whole_size(200, Some("lots"), None), None);
        assert_eq!(whole_size(404, Some("10"), None), None);
    }
}
