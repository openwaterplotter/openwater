//! Record an NMEA stream to a file, and play files back on their own TCP ports
//! (FR-SIM-009, ADR-0008).
//!
//! A recording is plain NMEA text with an NMEA 4.0 TAG block in front of each line giving
//! its time, in milliseconds as recorded here: `\c:1793741652123*66\!AIVDM,...`. Other tools
//! read the same format (Kystverket's AIS feed sends it, in seconds), and so does the app's
//! parser. Lines without a time are played at
//! [`UNTIMED_GAP`] apart, so plain logs such as Signal K's `plaka.log` work too.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tokio::fs::{File, OpenOptions};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::broadcast;
use tokio::time::Instant;

use crate::outputs::{Burst, Stats};

/// Gap between lines that have no time of their own (10 a second).
const UNTIMED_GAP: Duration = Duration::from_millis(100);
/// A longer silence in a recording (the receiver was off) is shortened to this.
const MAX_GAP: Duration = Duration::from_secs(30);

/// One `--replay file@port`: a file played in a loop to TCP clients on `port`.
#[derive(Debug)]
pub struct Replay {
    pub file: PathBuf,
    pub port: u16,
    pub stats: Arc<Stats>,
    /// Times the file has been played to the end.
    pub loops: AtomicU64,
}

/// What the web UI shows for a replay.
#[derive(Debug, Clone, Serialize)]
pub struct ReplaySnapshot {
    pub file: String,
    pub port: u16,
    pub tcp_clients: u64,
    pub tcp_lines: u64,
    pub loops: u64,
}

impl Replay {
    pub fn new(file: PathBuf, port: u16) -> Replay {
        Replay {
            file,
            port,
            stats: Arc::new(Stats::default()),
            loops: AtomicU64::new(0),
        }
    }

    pub fn snapshot(&self) -> ReplaySnapshot {
        let s = self.stats.snapshot();
        ReplaySnapshot {
            file: self
                .file
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            port: self.port,
            tcp_clients: s.tcp_clients,
            tcp_lines: s.tcp_lines,
            loops: self.loops.load(Ordering::Relaxed),
        }
    }
}

/// Parse `--replay` values: `path@port`.
pub fn parse_replay(text: &str) -> Result<Replay, String> {
    let (file, port) = text
        .rsplit_once('@')
        .ok_or(format!("--replay {text:?}: expected file@port"))?;
    let port = port
        .parse()
        .map_err(|_| format!("--replay {text:?}: bad port {port:?}"))?;
    Ok(Replay::new(PathBuf::from(file), port))
}

/// Split a recorded line into its time (ms since 1970, if it has one) and the sentence to
/// send. `None` for lines that aren't NMEA (blank, comments, a bad TAG block).
pub fn read_line(line: &str) -> Option<(Option<i64>, &str)> {
    let line = line.trim();
    let (tag, sentence) = nmea0183::split_tag_block(line).ok()?;
    if !(sentence.starts_with('$') || sentence.starts_with('!')) {
        return None;
    }
    Some((tag.and_then(|t| t.unix_ms), sentence))
}

/// When each line is due, relative to the start of the file, at `speed` times real time.
struct Clock {
    speed: f64,
    /// Time of the previous timed line in the recording.
    last_ms: Option<i64>,
    /// When the previous line was due, from the start of playing.
    due: Duration,
}

impl Clock {
    fn new(speed: f64) -> Clock {
        Clock {
            speed,
            last_ms: None,
            due: Duration::ZERO,
        }
    }

    fn next(&mut self, unix_ms: Option<i64>) -> Duration {
        let gap = match (unix_ms, self.last_ms) {
            (Some(now), Some(last)) => {
                // Time going backwards (a joined file, a clock change) counts as no gap.
                let ms = u64::try_from(now.saturating_sub(last)).unwrap_or(0);
                Duration::from_millis(ms).min(MAX_GAP)
            }
            (Some(_), None) => Duration::ZERO, // the first timed line starts the clock
            (None, _) => UNTIMED_GAP,
        };
        if unix_ms.is_some() {
            self.last_ms = unix_ms;
        }
        self.due += gap.div_f64(self.speed);
        self.due
    }
}

/// Play `replay.file` to `bursts` for ever, starting again at the end. The lines sent
/// leave out the TAG block, as a live device would.
pub async fn play(replay: Arc<Replay>, speed: f64, bursts: broadcast::Sender<Burst>) {
    loop {
        if let Err(e) = play_once(&replay.file, speed, &bursts).await {
            eprintln!("replay {}: {e}", replay.file.display());
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
        replay.loops.fetch_add(1, Ordering::Relaxed);
    }
}

async fn play_once(
    file: &Path,
    speed: f64,
    bursts: &broadcast::Sender<Burst>,
) -> std::io::Result<()> {
    let mut lines = BufReader::new(File::open(file).await?).lines();
    let start = Instant::now();
    let mut clock = Clock::new(speed);
    let mut sent_any = false;
    while let Some(line) = lines.next_line().await? {
        let Some((time, sentence)) = read_line(&line) else {
            continue;
        };
        tokio::time::sleep_until(start + clock.next(time)).await;
        // `Err` only means nobody is connected right now.
        let _ = bursts.send(Burst::new(&[sentence.to_string()]));
        sent_any = true;
    }
    if !sent_any {
        // An empty file: don't spin.
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
    Ok(())
}

/// `chartsim record host:port file`: connect, and append every line to `file` with a TAG
/// block giving the time it arrived. Lines that already carry a time keep it. Reconnects
/// when the stream drops, so it can run for hours.
pub async fn record(from: SocketAddr, file: &Path) -> std::io::Result<()> {
    let mut out = OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .await?;
    println!("Recording {from} to {}", file.display());
    let mut count: u64 = 0;
    loop {
        match TcpStream::connect(from).await {
            Ok(stream) => {
                println!("Connected to {from}");
                let mut reader = BufReader::new(stream);
                let mut bytes = Vec::new();
                // Bytes, not text: a line that isn't UTF-8 (noise on a serial gateway) is kept
                // with its bad bytes replaced, not taken for the end of the stream.
                let ended = loop {
                    bytes.clear();
                    match reader.read_until(b'\n', &mut bytes).await {
                        Ok(0) => break "closed the connection".to_string(),
                        Ok(_) => {}
                        Err(e) => break format!("stopped sending ({e})"),
                    }
                    let line = String::from_utf8_lossy(&bytes);
                    if let Some(tagged) = tag_line(&line, unix_now_ms()) {
                        out.write_all(tagged.as_bytes()).await?;
                        out.write_all(b"\n").await?;
                        // Each line written through at once: chartsim is stopped with Ctrl+C,
                        // which would lose what tokio's file still held.
                        out.flush().await?;
                        count += 1;
                        if count.is_multiple_of(1000) {
                            println!("{count} lines recorded");
                        }
                    }
                };
                println!("{from} {ended} ({count} lines so far); retrying");
            }
            Err(e) => eprintln!("can't connect to {from}: {e}; retrying"),
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

/// The line to record: as it is if it already has a time, otherwise with one added.
fn tag_line(line: &str, unix_ms: i64) -> Option<String> {
    let line = line.trim();
    let (tag, sentence) = nmea0183::split_tag_block(line).ok()?;
    if !(sentence.starts_with('$') || sentence.starts_with('!')) {
        return None;
    }
    Some(match tag {
        Some(t) if t.unix_ms.is_some() => line.to_string(),
        Some(t) => format!("{}{sentence}", nmea0183::write_tag_block(unix_ms, t.source)),
        None => format!("{}{sentence}", nmea0183::write_tag_block(unix_ms, None)),
    })
}

fn unix_now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(0))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AIS: &str = "!AIVDM,1,1,,B,15N9wEPP01G?h>PKAMfbkwvH086q,0*35";

    #[test]
    fn replay_option() {
        let r = parse_replay("testdata/downloads/recordings/a@b.nmea@10114").unwrap();
        assert_eq!(
            r.file,
            PathBuf::from("testdata/downloads/recordings/a@b.nmea")
        );
        assert_eq!(r.port, 10114);
        assert!(parse_replay("file.nmea").is_err());
        assert!(parse_replay("file.nmea@port").is_err());
    }

    #[test]
    fn reads_recorded_lines() {
        assert_eq!(
            read_line(&format!("\\c:1793741652*56\\{AIS}\r")),
            Some((Some(1_793_741_652_000), AIS))
        );
        assert_eq!(read_line(AIS), Some((None, AIS)));
        assert_eq!(read_line(""), None);
        assert_eq!(read_line("# a comment"), None);
        assert_eq!(read_line("\\c:1*00\\$GPHDT,1,T"), None);
    }

    #[test]
    fn clock_follows_the_recording() {
        let mut c = Clock::new(1.0);
        assert_eq!(c.next(Some(1_000)), Duration::ZERO);
        assert_eq!(c.next(Some(1_000)), Duration::ZERO);
        assert_eq!(c.next(Some(3_500)), Duration::from_millis(2_500));
        // Backwards: no gap. A long silence: shortened.
        assert_eq!(c.next(Some(2_000)), Duration::from_millis(2_500));
        assert_eq!(
            c.next(Some(600_000)),
            Duration::from_millis(2_500) + MAX_GAP
        );
        // Untimed lines: a fixed gap.
        assert_eq!(c.next(None), Duration::from_millis(2_600) + MAX_GAP);
    }

    #[test]
    fn clock_runs_faster() {
        let mut c = Clock::new(10.0);
        c.next(Some(0));
        assert_eq!(c.next(Some(10_000)), Duration::from_secs(1));
    }

    #[test]
    fn recorded_lines_get_a_time() {
        assert_eq!(
            tag_line(AIS, 1_793_741_652_123),
            Some(format!("\\c:1793741652123*66\\{AIS}"))
        );
        // A line with its own time is kept; a source without a time keeps the source.
        let timed = format!(
            "{}{AIS}",
            nmea0183::write_tag_block(1_700_000_000_000, None)
        );
        assert_eq!(tag_line(&timed, 1_793_741_652_123), Some(timed.clone()));
        let sourced = format!("\\s:2573345\\{AIS}");
        assert_eq!(
            tag_line(&sourced, 1_793_741_652_123),
            Some(format!(
                "{}{AIS}",
                nmea0183::write_tag_block(1_793_741_652_123, Some("2573345"))
            ))
        );
        assert_eq!(tag_line("hello", 1), None);
    }

    #[tokio::test]
    async fn record_writes_what_arrives_with_its_time() {
        use tokio::io::AsyncWriteExt;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let from = listener.local_addr().unwrap();
        let timed = format!(
            "{}$GPHDT,1.0,T*34",
            nmea0183::write_tag_block(1_700_000_000_000, None)
        );
        let sent = format!("{AIS}\r\nnot a sentence\r\n{timed}\r\n");
        tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            s.write_all(sent.as_bytes()).await.unwrap();
        });
        let file =
            std::env::temp_dir().join(format!("chartsim-record-{}.nmea", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let recording = tokio::spawn({
            let file = file.clone();
            async move { record(from, &file).await }
        });
        // Written once the sender has closed; then it waits to connect again.
        let mut text = String::new();
        for _ in 0..100 {
            text = std::fs::read_to_string(&file).unwrap_or_default();
            if text.lines().count() >= 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        recording.abort();
        let _ = std::fs::remove_file(&file);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2, "{text}");
        assert!(lines[0].starts_with("\\c:") && lines[0].ends_with(AIS));
        assert_eq!(lines[1], timed);
    }

    #[tokio::test(start_paused = true)]
    async fn plays_a_file_in_time() {
        let dir = std::env::temp_dir().join(format!("chartsim-replay-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("two.nmea");
        std::fs::write(
            &file,
            format!("\\c:1793741652*56\\{AIS}\n\\c:1793741654*50\\$GPHDT,1.0,T\n"),
        )
        .unwrap();
        let (tx, mut rx) = broadcast::channel(16);
        let replay = Arc::new(Replay::new(file, 0));
        tokio::spawn(play(Arc::clone(&replay), 2.0, tx));

        let start = Instant::now();
        assert_eq!(&*rx.recv().await.unwrap().text, format!("{AIS}\r\n"));
        assert_eq!(&*rx.recv().await.unwrap().text, "$GPHDT,1.0,T\r\n");
        // Two seconds apart in the recording, at twice the speed.
        assert_eq!(start.elapsed(), Duration::from_secs(1));
        // Then it starts again.
        assert_eq!(&*rx.recv().await.unwrap().text, format!("{AIS}\r\n"));
        assert_eq!(replay.loops.load(Ordering::Relaxed), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
