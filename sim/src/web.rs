//! The web UI (FR-SIM-001): static files baked into the binary, and a WebSocket that
//! streams the state and takes commands (docs/04-simulator.md §4.4). For scripts and tests
//! (FR-SIM-007), the same commands and state over plain HTTP:
//!
//! ```text
//! curl -d '{"cmd":"add_ship","lat":47.69,"lon":-122.42,"name":"Ferry","sog_knots":12}' localhost:8180/command
//! curl localhost:8180/state
//! curl localhost:8180/scenario > scene.json     # and chartsim --scenario scene.json
//! ```

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};

use crate::instruments;
use crate::outputs::Stats;
use crate::replay::Replay;
use crate::signalk;
use crate::state::{Command, Sim};

/// How often clients get the state. The boat moves at 10 Hz; 5 Hz looks smooth.
const PUSH_INTERVAL: Duration = Duration::from_millis(200);

/// Cloned for each request, as axum needs: only the `Arc` is copied; all share one `Sim`.
#[derive(Clone)]
pub struct AppState {
    pub sim: Arc<Mutex<Sim>>,
    /// The Signal K server, unless started with `--no-signalk`.
    pub signalk: Option<Arc<signalk::Server>>,
    /// NMEA 0183's outputs and NMEA 2000's, counted apart.
    pub stats: Arc<Stats>,
    pub n2k_stats: Arc<Stats>,
    pub replays: Arc<Vec<Arc<Replay>>>,
}

pub fn router(state: AppState) -> Router {
    // `include_str!` reads the file at compile time, so the binary has no loose files
    // to ship and the UI works with no internet (apart from the map tiles).
    Router::new()
        .route(
            "/",
            get(|| async { Html(include_str!("../web/index.html")) }),
        )
        .route(
            "/app.js",
            get(|| async { asset("text/javascript", include_str!("../web/app.js")) }),
        )
        .route(
            "/vendor/leaflet/leaflet.js",
            get(|| async {
                asset(
                    "text/javascript",
                    include_str!("../web/vendor/leaflet/leaflet.js"),
                )
            }),
        )
        .route(
            "/vendor/leaflet/leaflet.css",
            get(|| async {
                asset(
                    "text/css",
                    include_str!("../web/vendor/leaflet/leaflet.css"),
                )
            }),
        )
        .route(
            "/instruments.js",
            get(|| async { asset("text/javascript", include_str!("../web/instruments.js")) }),
        )
        // The Instruments tab's sliders, presets and alarms (static: sent once).
        .route(
            "/instruments",
            get(|| async {
                asset_owned(
                    "application/json",
                    serde_json::to_string(&instruments::catalog()).unwrap_or_default(),
                )
            }),
        )
        .route("/ws", get(ws))
        .route("/command", post(command))
        .route(
            "/state",
            get(|State(state): State<AppState>| async move {
                asset_owned("application/json", view_json(&state))
            }),
        )
        .route(
            "/scenario",
            get(|State(state): State<AppState>| async move {
                let scenario = lock(&state.sim).scenario();
                asset_owned(
                    "application/json",
                    serde_json::to_string_pretty(&scenario).unwrap_or_default(),
                )
            }),
        )
        .layer(middleware::from_fn(only_this_computer))
        .with_state(state)
}

/// The control API has no login; it's for this computer only. Binding to localhost isn't enough:
/// a web page open in a browser here can send to localhost, and a name that resolves to
/// 127.0.0.1 (DNS rebinding) gets past same-origin rules. So the Host must be this computer by
/// name or address, and a request from a page (one with an Origin) must come from this page.
async fn only_this_computer(request: Request, next: Next) -> Response {
    if from_this_computer(request.headers()) {
        next.run(request).await
    } else {
        (
            StatusCode::FORBIDDEN,
            "chartsim's page is for this computer only\n",
        )
            .into_response()
    }
}

fn from_this_computer(headers: &HeaderMap) -> bool {
    let text = |name| headers.get(name).and_then(|v| v.to_str().ok());
    let Some(host) = text(header::HOST) else {
        return false;
    };
    // "localhost:8180", "127.0.0.1:8180", "[::1]:8180".
    let name = match host.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or(""),
        None => host.split(':').next().unwrap_or(""),
    };
    if !matches!(name, "localhost" | "127.0.0.1" | "::1") {
        return false;
    }
    match text(header::ORIGIN) {
        None => true,
        Some(origin) => origin.strip_prefix("http://") == Some(host),
    }
}

/// One command from a script: 204 when applied, 400 with the reason when it isn't one, 409 with
/// the reason when it changes nothing (no such ship).
async fn command(State(state): State<AppState>, body: String) -> Response {
    match apply(&state, &body) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(Refused::NotACommand(e)) => {
            (StatusCode::BAD_REQUEST, format!("not a command: {e}\n")).into_response()
        }
        Err(Refused::Nothing(e)) => (StatusCode::CONFLICT, format!("{e}\n")).into_response(),
    }
}

/// Why a command wasn't carried out.
#[derive(Debug)]
enum Refused {
    NotACommand(String),
    /// A command, which changed nothing.
    Nothing(String),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::NotACommand(e) => write!(f, "not a command: {e}"),
            Refused::Nothing(e) => f.write_str(e),
        }
    }
}

/// A command for the boat and ships, the instruments, or the Signal K server: each part
/// knows its own `"cmd"` names. Not one of them: why each part refused it, since a command
/// with a wrong field is refused by all three and only its own part's reason helps.
fn apply(state: &AppState, text: &str) -> Result<(), Refused> {
    let boat_error = match serde_json::from_str::<Command>(text) {
        Ok(c) => return lock(&state.sim).apply(c).map_err(Refused::Nothing),
        Err(e) => e,
    };
    let instruments_error = match serde_json::from_str::<instruments::Command>(text) {
        Ok(c) => {
            lock(&state.sim).apply_instruments(c);
            return Ok(());
        }
        Err(e) => e,
    };
    let signalk_error = match (
        &state.signalk,
        serde_json::from_str::<signalk::Command>(text),
    ) {
        (Some(server), Ok(c)) => return server.apply(c).map_err(Refused::Nothing),
        (None, _) => "the Signal K server is off (--no-signalk)".to_string(),
        (Some(_), Err(e)) => e.to_string(),
    };
    Err(Refused::NotACommand(format!(
        "as a boat command: {boat_error}; as an instruments command: {instruments_error}; \
         as a Signal K command: {signalk_error}"
    )))
}

fn asset_owned(content_type: &'static str, body: String) -> Response {
    ([(header::CONTENT_TYPE, content_type)], body).into_response()
}

fn asset(content_type: &'static str, body: &'static str) -> Response {
    ([(header::CONTENT_TYPE, content_type)], body).into_response()
}

async fn ws(upgrade: WebSocketUpgrade, State(state): State<AppState>) -> Response {
    upgrade.on_upgrade(move |socket| session(socket, state))
}

/// One browser tab: push the state on a timer, apply commands as they arrive.
async fn session(mut socket: WebSocket, state: AppState) {
    let mut push = tokio::time::interval(PUSH_INTERVAL);
    push.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = push.tick() => {
                let json = view_json(&state);
                if socket.send(Message::Text(json.into())).await.is_err() {
                    return;
                }
            }
            msg = socket.recv() => match msg {
                Some(Ok(Message::Text(text))) => {
                    if let Err(e) = apply(&state, &text) {
                        eprintln!("ignored bad command {text:?}: {e}");
                    }
                }
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return,
                Some(Ok(_)) => {} // pings, binary: nothing to do
            },
        }
    }
}

fn view_json(state: &AppState) -> String {
    let replays = state.replays.iter().map(|r| r.snapshot()).collect();
    let signalk = state.signalk.as_ref().map(|s| s.view());
    let sim = lock(&state.sim);
    let mut view =
        serde_json::to_value(sim.view(state.stats.snapshot(), replays)).unwrap_or_default();
    view["signalk"] = serde_json::to_value(signalk).unwrap_or_default();
    view["n2k_stats"] = serde_json::to_value(state.n2k_stats.snapshot()).unwrap_or_default();
    view.to_string()
}

/// Lock the shared state. If another thread panicked while holding the lock, the data
/// is still usable (it's only numbers), so carry on rather than panic too.
///
/// The lock is never held across an `.await`, so a `std::sync::Mutex` is fine here.
pub fn lock(sim: &Mutex<Sim>) -> std::sync::MutexGuard<'_, Sim> {
    sim.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    use super::*;

    #[test]
    fn only_this_computer_and_its_own_page() {
        let with = |host: &str, origin: Option<&str>| {
            let mut h = HeaderMap::new();
            h.insert(header::HOST, host.parse().unwrap());
            if let Some(o) = origin {
                h.insert(header::ORIGIN, o.parse().unwrap());
            }
            from_this_computer(&h)
        };
        // Scripts (curl) and the page itself.
        assert!(with("localhost:8180", None));
        assert!(with("127.0.0.1:8180", Some("http://127.0.0.1:8180")));
        assert!(with("[::1]:8180", Some("http://[::1]:8180")));
        // Another site's page, and a name rebound to 127.0.0.1.
        assert!(!with("localhost:8180", Some("https://example.com")));
        assert!(!with("localhost:8180", Some("http://localhost:3000")));
        assert!(!with("rebound.example.com:8180", None));
        assert!(!from_this_computer(&HeaderMap::new()));
    }

    /// The router served on a free local port, as `main` serves it, without Signal K.
    async fn serve() -> std::net::SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let state = AppState {
            sim: Arc::new(Mutex::new(Sim::default())),
            signalk: None,
            stats: Arc::new(Stats::default()),
            n2k_stats: Arc::new(Stats::default()),
            replays: Arc::new(Vec::new()),
        };
        tokio::spawn(async move { axum::serve(listener, router(state)).await });
        addr
    }

    /// One HTTP/1.1 request; the whole response, head and body.
    async fn http(addr: std::net::SocketAddr, method: &str, path: &str, body: &str) -> String {
        let mut s = TcpStream::connect(addr).await.unwrap();
        let req = format!(
            "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\
             Content-Length: {}\r\n\r\n{body}",
            body.len()
        );
        s.write_all(req.as_bytes()).await.unwrap();
        let mut out = String::new();
        tokio::time::timeout(Duration::from_secs(10), s.read_to_string(&mut out))
            .await
            .expect("no answer")
            .unwrap();
        out
    }

    #[tokio::test]
    async fn the_page_and_its_files() {
        let addr = serve().await;
        let page = http(addr, "GET", "/", "").await;
        assert!(page.starts_with("HTTP/1.1 200"), "{page}");
        assert!(page.contains("text/html"));
        for (path, kind) in [
            ("/app.js", "text/javascript"),
            ("/instruments.js", "text/javascript"),
            ("/vendor/leaflet/leaflet.css", "text/css"),
            ("/instruments", "application/json"),
        ] {
            let r = http(addr, "GET", path, "").await;
            assert!(
                r.starts_with("HTTP/1.1 200") && r.contains(kind),
                "{path}: {r}"
            );
        }
        assert!(
            http(addr, "GET", "/nothing", "")
                .await
                .starts_with("HTTP/1.1 404")
        );
    }

    #[tokio::test]
    async fn commands_over_http_change_the_state() {
        let addr = serve().await;
        let ship = r#"{"cmd":"add_ship","lat":47.69,"lon":-122.42,"name":"Ferry","sog_knots":12}"#;
        assert!(
            http(addr, "POST", "/command", ship)
                .await
                .starts_with("HTTP/1.1 204")
        );
        let scenario = http(addr, "GET", "/scenario", "").await;
        // AIS names are upper case (ITU-R M.1371's six-bit text).
        assert!(scenario.contains("\"FERRY\""), "{scenario}");
        let state = http(addr, "GET", "/state", "").await;
        let json = state.split("\r\n\r\n").nth(1).unwrap();
        let view: serde_json::Value = serde_json::from_str(json).unwrap();
        assert!(view["signalk"].is_null(), "no Signal K server: {view}");
        // Not a command: 400 with the reason, and nothing changes.
        let bad = http(addr, "POST", "/command", r#"{"cmd":"fly"}"#).await;
        assert!(
            bad.starts_with("HTTP/1.1 400") && bad.contains("not a command"),
            "{bad}"
        );
    }
}
