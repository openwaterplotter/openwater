//! A Signal K server for the simulated boat (FR-SIM-004): what OpenWater's
//! Signal K client talks to in tests, as it would to the real server on a boat's Pi.
//!
//! The parts of Signal K 1.7 a client meets (<https://signalk.org/specification/1.7.0/doc/>):
//! - discovery: `GET /signalk` lists the endpoints, and mDNS announces `_signalk-ws._tcp` and
//!   `_signalk-http._tcp`;
//! - the delta stream, `ws://host:3000/signalk/v1/stream?subscribe=self|all|none`: a hello,
//!   then deltas; the client can send `subscribe` / `unsubscribe` messages;
//! - the full data tree over REST, `GET /signalk/v1/api/vessels/self/...`;
//! - meta (units, display names, alarm zones) once a client connects;
//! - security: with "Ask before sharing data" on, a client needs a token, which it gets
//!   through an access request that someone approves on chartsim's page, as on the real
//!   server's admin page.
//!
//! Written from the specification, independently of the core's `vessel::signalk` types, so
//! a misunderstanding in one shows up as a failure rather than agreeing with itself.

use std::collections::BTreeMap;
use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::broadcast;

use crate::instruments::{SPECS, ZONES};

/// Our boat's Signal K identity: a real server without an MMSI set uses a UUID like this.
pub const SELF_URN: &str = "urn:mrn:signalk:uuid:5c7b2e1a-8f3d-4c69-9a4e-0d6b1f2e7a90";
const VERSION: &str = "1.7.0";

/// `$source`s: our instruments, the ships' AIS, and the server's own plugin that works out
/// values from others (signalk-derived-data; its values carry its id).
pub const INSTRUMENTS: &str = "chartsim";
pub const AIS: &str = "chartsim.ais";
pub const DERIVED: &str = "derived-data";

/// A context's latest value at every path, with its time and `$source`.
type Latest = BTreeMap<String, (Value, String, &'static str)>;

/// Paths and their values.
type Values = Vec<(String, Value)>;

/// One second's data: each context's (path, value) pairs from one `$source`.
#[derive(Debug, Clone)]
pub struct Batch {
    pub timestamp: String,
    pub contexts: Vec<(String, &'static str, Values)>,
}

pub fn self_context() -> String {
    format!("vessels.{SELF_URN}")
}

/// ISO 8601 UTC with milliseconds, as Signal K timestamps are.
pub fn timestamp(at: SystemTime) -> String {
    let d = at.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO);
    let (date, time) = crate::time::from_unix(d);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        date.year, date.month, date.day, time.hour, time.minute, time.second, time.millis
    )
}

#[derive(Debug, Clone, Serialize)]
pub struct AccessRequest {
    pub id: String,
    pub client_id: String,
    pub description: String,
    pub address: String,
    /// "PENDING", "APPROVED" or "DENIED".
    pub state: &'static str,
    #[serde(skip)]
    token: Option<String>,
    /// Forgotten an hour after it was made, as the real server does.
    #[serde(skip)]
    made: Instant,
}

/// The real server forgets requests this long after they were made.
const REQUESTS_KEPT: Duration = Duration::from_secs(60 * 60);
/// It checks an open stream's token again at most this often.
const RECHECK_EVERY: Duration = Duration::from_secs(60);

/// A device let in. As on the real server (its Security → Devices), a token is good while
/// its device is here: taking the device back stops every token it was given, and letting
/// the same device in again makes them all good again (the real server's tokens are signed,
/// not looked up, so nothing else remembers them).
#[derive(Debug, Clone)]
struct Device {
    client_id: String,
    description: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Client {
    pub id: u64,
    pub address: String,
    /// Who it is, if it came with a token.
    pub name: Option<String>,
    pub subscriptions: Vec<String>,
    pub deltas: u64,
}

#[derive(Default)]
struct Inner {
    security: bool,
    requests: Vec<AccessRequest>,
    devices: Vec<Device>,
    /// Every token given out, and whose: never forgotten (see [`Device`]).
    tokens: BTreeMap<String, String>,
    clients: Vec<Client>,
    next_id: u64,
    /// The latest value at every path, by context, for new clients and the REST tree.
    latest: BTreeMap<String, Latest>,
    deltas_sent: u64,
}

pub struct Server {
    pub port: u16,
    tx: broadcast::Sender<Arc<Batch>>,
    inner: Mutex<Inner>,
}

/// Commands from chartsim's page: `{"cmd":"approve_access","id":"1","approve":true}`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    ApproveAccess {
        id: String,
        approve: bool,
    },
    /// Ask before sharing data (Signal K's security on): clients need a token.
    SetSecurity {
        on: bool,
    },
    /// Take back an approved device (the real server's Security → Devices → Delete): its
    /// tokens stop working, it's disconnected within a minute and must ask again.
    ForgetAccess {
        id: String,
    },
}

/// What the page shows on the Signal K tab.
#[derive(Debug, Serialize)]
pub struct View {
    pub port: u16,
    pub security: bool,
    pub clients: Vec<Client>,
    pub requests: Vec<AccessRequest>,
    pub deltas_sent: u64,
}

impl Server {
    pub fn new(port: u16) -> Arc<Server> {
        let (tx, _) = broadcast::channel(8);
        Arc::new(Server {
            port,
            tx,
            inner: Mutex::new(Inner::default()),
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Send a second's data to every client, and keep it for new ones. Other vessels'
    /// contexts are replaced each time, so a ship that's gone is gone.
    pub fn publish(&self, batch: Batch) {
        {
            let mut inner = self.lock();
            let me = self_context();
            inner.latest.retain(|c, _| *c == me);
            for (context, source, values) in &batch.contexts {
                let entry = inner.latest.entry(context.clone()).or_default();
                for (path, value) in values {
                    entry.insert(
                        path.clone(),
                        (value.clone(), batch.timestamp.clone(), *source),
                    );
                }
            }
        }
        let _ = self.tx.send(Arc::new(batch));
    }

    /// Carry out `command`; Err, in words, for a request id nobody made.
    pub fn apply(&self, command: Command) -> Result<(), String> {
        let mut inner = self.lock();
        match command {
            Command::ApproveAccess { id, approve } => {
                let Some(r) = inner.requests.iter_mut().find(|r| r.id == id) else {
                    return Err(format!("no access request {id}"));
                };
                if !approve {
                    r.state = "DENIED";
                    return Ok(());
                }
                let token = new_token();
                r.state = "APPROVED";
                r.token = Some(token.clone());
                let device = Device {
                    client_id: r.client_id.clone(),
                    description: r.description.clone(),
                };
                inner.tokens.insert(token, device.client_id.clone());
                // One entry per device: approved again, it replaces the old one.
                inner.devices.retain(|d| d.client_id != device.client_id);
                inner.devices.push(device);
            }
            Command::SetSecurity { on } => inner.security = on,
            Command::ForgetAccess { id } => {
                let client = inner
                    .requests
                    .iter()
                    .find(|r| r.id == id)
                    .map(|r| r.client_id.clone())
                    .ok_or_else(|| format!("no access request {id}"))?;
                inner.devices.retain(|d| d.client_id != client);
                inner.requests.retain(|r| r.id != id);
            }
        }
        Ok(())
    }

    pub fn view(&self) -> View {
        let inner = self.lock();
        View {
            port: self.port,
            security: inner.security,
            clients: inner.clients.clone(),
            requests: inner.requests.clone(),
            deltas_sent: inner.deltas_sent,
        }
    }

    /// Who a token belongs to, if it's still good (its device is still let in).
    fn token_owner(&self, token: Option<&str>) -> Option<String> {
        let inner = self.lock();
        let client = inner.tokens.get(token?)?;
        inner
            .devices
            .iter()
            .find(|d| d.client_id == *client)
            .map(|d| d.description.clone())
    }

    /// Allowed in: security off, or a good token. Returns who it is (with a token).
    fn admit(&self, headers: &HeaderMap, query: &Params) -> Result<Option<String>, StatusCode> {
        let token = bearer(headers).or(query.token.as_deref());
        let owner = self.token_owner(token);
        if self.lock().security && owner.is_none() {
            return Err(StatusCode::UNAUTHORIZED);
        }
        Ok(owner)
    }
}

/// A token nobody can guess: two 64-bit numbers from the standard library's randomly seeded
/// hasher (no extra dependency; a test server needs no more).
fn new_token() -> String {
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let a = RandomState::new().hash_one(n);
    let b = RandomState::new().hash_one(n ^ u128::from(a));
    format!("{a:016x}{b:016x}")
}

/// `Authorization: Bearer <token>` (or `JWT <token>`, which the real server also takes).
fn bearer(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    value
        .strip_prefix("Bearer ")
        .or_else(|| value.strip_prefix("JWT "))
        .map(str::trim)
}

#[derive(Debug, Default, Deserialize)]
struct Params {
    subscribe: Option<String>,
    token: Option<String>,
}

pub fn router(server: Arc<Server>) -> Router {
    Router::new()
        .route("/signalk", get(discovery))
        .route("/signalk/", get(discovery))
        .route("/signalk/v1/api", get(api_root))
        .route("/signalk/v1/api/", get(api_root))
        .route("/signalk/v1/api/{*rest}", get(api))
        .route("/signalk/v1/stream", get(stream))
        .route("/signalk/v1/access/requests", post(request_access))
        .route("/signalk/v1/requests/{id}", get(request_state))
        .with_state(server)
}

/// `GET /signalk`: where the API and stream are, at the address the client used.
async fn discovery(headers: HeaderMap, State(server): State<Arc<Server>>) -> Response {
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .map(str::to_string)
        .unwrap_or_else(|| format!("localhost:{}", server.port));
    json_response(&json!({
        "endpoints": {"v1": {
            "version": VERSION,
            "signalk-http": format!("http://{host}/signalk/v1/api/"),
            "signalk-ws": format!("ws://{host}/signalk/v1/stream"),
        }},
        "server": {"id": "chartsim", "version": env!("CARGO_PKG_VERSION")},
    }))
}

fn json_response(value: &Value) -> Response {
    (
        [(header::CONTENT_TYPE, "application/json")],
        value.to_string(),
    )
        .into_response()
}

async fn api_root(
    headers: HeaderMap,
    Query(params): Query<Params>,
    State(server): State<Arc<Server>>,
) -> Response {
    api_at(&server, &headers, &params, "")
}

async fn api(
    Path(rest): Path<String>,
    headers: HeaderMap,
    Query(params): Query<Params>,
    State(server): State<Arc<Server>>,
) -> Response {
    api_at(&server, &headers, &params, &rest)
}

/// The full data tree, or the part of it at `rest` (`vessels/self/navigation/position`).
fn api_at(server: &Server, headers: &HeaderMap, params: &Params, rest: &str) -> Response {
    if let Err(status) = server.admit(headers, params) {
        return status.into_response();
    }
    let tree = full_tree(&server.lock().latest);
    let mut at = &tree;
    for part in rest.split('/').filter(|p| !p.is_empty()) {
        let part = if part == "self" && std::ptr::eq(at, &tree["vessels"]) {
            SELF_URN
        } else {
            part
        };
        match at.get(part) {
            Some(v) => at = v,
            None => return StatusCode::NOT_FOUND.into_response(),
        }
    }
    json_response(at)
}

/// Signal K's full format: `{"version", "self", "vessels": {urn: {navigation: {position:
/// {"value", "timestamp", "$source"}}}}}`.
fn full_tree(latest: &BTreeMap<String, Latest>) -> Value {
    let mut root = json!({"version": VERSION, "self": self_context(), "vessels": {}});
    for (context, values) in latest {
        let Some((group, id)) = context.split_once('.') else {
            continue;
        };
        let mut node = json!({});
        for (path, (value, ts, source)) in values {
            let leaf = json!({"value": value, "timestamp": ts, "$source": source});
            if path.is_empty() {
                // `{"path": "", "value": {"name": ...}}`: fields of the vessel itself.
                if let (Some(obj), Some(fields)) = (node.as_object_mut(), value.as_object()) {
                    obj.extend(fields.clone());
                }
                continue;
            }
            insert(&mut node, path, leaf);
        }
        if root.get(group).is_none() {
            root[group] = json!({});
        }
        root[group][id] = node;
    }
    root
}

fn insert(node: &mut Value, path: &str, leaf: Value) {
    let mut at = node;
    for part in path.split('.') {
        if !at.get(part).is_some_and(Value::is_object) {
            at[part] = json!({});
        }
        at = &mut at[part];
    }
    *at = leaf;
}

#[derive(Debug, Deserialize)]
struct NewRequest {
    #[serde(rename = "clientId")]
    client_id: String,
    #[serde(default)]
    description: String,
}

/// `POST /signalk/v1/access/requests`: a device asks to be let in. 202 and where to ask how
/// it went. As on the real server: a device whose earlier request is still waiting gets 400
/// "has already requested access"; one asking again later (refused, or let in and taken
/// back) makes a new request.
async fn request_access(
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    State(server): State<Arc<Server>>,
    body: String,
) -> Response {
    let Ok(req) = serde_json::from_str::<NewRequest>(&body) else {
        return (
            StatusCode::BAD_REQUEST,
            "expected {\"clientId\", \"description\"}",
        )
            .into_response();
    };
    let id = {
        let mut inner = server.lock();
        inner.requests.retain(|r| r.made.elapsed() < REQUESTS_KEPT);
        let waiting = inner
            .requests
            .iter()
            .any(|r| r.client_id == req.client_id && r.state == "PENDING");
        if waiting {
            let message = format!(
                "A device with clientId '{}' has already requested access",
                req.client_id
            );
            let body = json!({"state": "COMPLETED", "statusCode": 400, "message": message});
            return (
                StatusCode::BAD_REQUEST,
                [(header::CONTENT_TYPE, "application/json")],
                body.to_string(),
            )
                .into_response();
        }
        inner.next_id += 1;
        let id = inner.next_id.to_string();
        inner.requests.push(AccessRequest {
            id: id.clone(),
            client_id: req.client_id,
            description: req.description,
            address: addr.ip().to_string(),
            state: "PENDING",
            token: None,
            made: Instant::now(),
        });
        id
    };
    let body = json!({"state": "PENDING", "requestId": id, "statusCode": 202,
        "href": format!("/signalk/v1/requests/{id}")});
    (
        StatusCode::ACCEPTED,
        [(header::CONTENT_TYPE, "application/json")],
        body.to_string(),
    )
        .into_response()
}

/// `GET /signalk/v1/requests/{id}`: still waiting, or done with a token (or a no).
async fn request_state(Path(id): Path<String>, State(server): State<Arc<Server>>) -> Response {
    let mut inner = server.lock();
    inner.requests.retain(|r| r.made.elapsed() < REQUESTS_KEPT);
    // A request it doesn't know (forgotten after an hour, or a restart): the real server
    // answers 500 and these words, not 404.
    let Some(r) = inner.requests.iter().find(|r| r.id == id) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            [(header::CONTENT_TYPE, "text/plain")],
            "Unable to check request: not found",
        )
            .into_response();
    };
    let body = match r.state {
        "PENDING" => json!({"state": "PENDING", "requestId": r.id, "statusCode": 202}),
        state => {
            let mut access = json!({"permission": state});
            if let Some(t) = &r.token {
                access["token"] = json!(t);
            }
            json!({"state": "COMPLETED", "requestId": r.id, "statusCode": 200, "accessRequest": access})
        }
    };
    json_response(&body)
}

async fn stream(
    upgrade: WebSocketUpgrade,
    headers: HeaderMap,
    Query(params): Query<Params>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    State(server): State<Arc<Server>>,
) -> Response {
    let token = bearer(&headers)
        .or(params.token.as_deref())
        .map(str::to_string);
    let mut subs = match params.subscribe.as_deref() {
        Some("none") => vec![],
        Some("all") => vec![Sub::new("*", "*")],
        _ => vec![Sub::new("vessels.self", "*")],
    };
    let name = match server.admit(&headers, &params) {
        Ok(n) => n,
        // As the real server: without a token the stream opens (a client may log in over it)
        // but sends nothing, and closes at the next check; a token that's no good is turned
        // away. So clients ask the REST API (401) whether they need access.
        Err(_) if token.is_none() => {
            subs.clear();
            None
        }
        Err(status) => return status.into_response(),
    };
    upgrade.on_upgrade(move |socket| async move {
        let id = {
            let mut inner = server.lock();
            inner.next_id += 1;
            let id = inner.next_id;
            inner.clients.push(Client {
                id,
                address: addr.to_string(),
                name,
                subscriptions: subs.iter().map(Sub::describe).collect(),
                deltas: 0,
            });
            id
        };
        session(socket, &server, id, subs, token).await;
        server.lock().clients.retain(|c| c.id != id);
    })
}

/// A subscription: contexts and paths, each a pattern where `*` matches anything.
#[derive(Debug, Clone, PartialEq)]
struct Sub {
    context: String,
    path: String,
}

impl Sub {
    fn new(context: &str, path: &str) -> Sub {
        Sub {
            context: context.to_string(),
            path: path.to_string(),
        }
    }

    fn describe(&self) -> String {
        format!("{} {}", self.context, self.path)
    }

    fn wants(&self, context: &str, path: &str) -> bool {
        let context_ok = if self.context == "vessels.self" {
            context == self_context()
        } else {
            glob(&self.context, context)
        };
        context_ok && glob(&self.path, path)
    }
}

/// `*` matches any run of characters (dots too, as the Signal K server's matcher does).
fn glob(pattern: &str, text: &str) -> bool {
    let (p, t) = (pattern.as_bytes(), text.as_bytes());
    let (mut pi, mut ti) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        if pi < p.len() && p[pi] == b'*' {
            star = Some((pi, ti));
            pi += 1;
        } else if pi < p.len() && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if let Some((sp, st)) = star {
            pi = sp + 1;
            ti = st + 1;
            star = Some((sp, st + 1));
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == b'*')
}

/// What a client sends to change its subscriptions.
#[derive(Debug, Deserialize)]
struct SubscribeMessage {
    #[serde(default)]
    context: Option<String>,
    #[serde(default)]
    subscribe: Option<Vec<PathSub>>,
    #[serde(default)]
    unsubscribe: Option<Vec<PathSub>>,
}

#[derive(Debug, Deserialize)]
struct PathSub {
    path: String,
}

fn delta(context: &str, source: &str, timestamp: &str, values: &[(String, Value)]) -> String {
    let values: Vec<Value> = values
        .iter()
        .map(|(p, v)| json!({"path": p, "value": v}))
        .collect();
    json!({
        "context": context,
        "updates": [{
            "source": {"label": source, "type": "signalk"},
            "$source": source,
            "timestamp": timestamp,
            "values": values,
        }],
    })
    .to_string()
}

/// Units, names and alarm zones for our boat's paths: what a client shows beside a value.
fn meta_delta(timestamp: &str) -> String {
    let mut meta: Vec<Value> = Vec::new();
    for s in SPECS.iter().filter(|s| s.direct) {
        let mut value = json!({"displayName": s.label});
        if let Some(units) = units(s.quantity) {
            value["units"] = json!(units);
        }
        if let Some((_, _, zones)) = ZONES.iter().find(|(p, _, _)| *p == s.id) {
            value["zones"] = json!(zones);
        }
        meta.push(json!({"path": s.id, "value": value}));
    }
    for (path, _, zones) in ZONES
        .iter()
        .filter(|(p, _, _)| !SPECS.iter().any(|s| s.id == *p))
    {
        meta.push(json!({"path": path, "value": {"zones": zones}}));
    }
    json!({"context": self_context(), "updates": [{"timestamp": timestamp, "meta": meta}]})
        .to_string()
}

fn units(q: crate::instruments::Quantity) -> Option<&'static str> {
    use crate::instruments::Quantity as Q;
    Some(match q {
        Q::Bearing | Q::Angle => "rad",
        Q::Speed => "m/s",
        Q::Depth => "m",
        Q::Temperature => "K",
        Q::Pressure | Q::AirPressure => "Pa",
        Q::Ratio => "ratio",
        Q::Voltage => "V",
        Q::Current => "A",
        Q::Rpm => "Hz",
        Q::FlowRate => "m3/s",
        Q::Choice => return None,
    })
}

async fn session(
    mut socket: WebSocket,
    server: &Server,
    id: u64,
    mut subs: Vec<Sub>,
    token: Option<String>,
) {
    let mut rx = server.tx.subscribe();
    let mut checked = Instant::now();
    let now = timestamp(SystemTime::now());
    let hello = json!({
        "name": "chartsim",
        "version": VERSION,
        "self": self_context(),
        "roles": ["master", "main"],
        "timestamp": now,
    });
    if socket
        .send(Message::Text(hello.to_string().into()))
        .await
        .is_err()
    {
        return;
    }
    if !subs.is_empty() && !send_cached(&mut socket, server, id, &subs, &now).await {
        return;
    }
    loop {
        tokio::select! {
            batch = rx.recv() => match batch {
                Ok(batch) => {
                    // A token taken back (or security turned on) ends the session, found at
                    // the next check: the real server checks at most once a minute, and
                    // says why in a message before closing.
                    if checked.elapsed() >= RECHECK_EVERY {
                        checked = Instant::now();
                        let allowed = !server.lock().security
                            || server.token_owner(token.as_deref()).is_some();
                        if !allowed {
                            // Not JSON (an unquoted key): the real server sends exactly this
                            // (signalk-server, src/interfaces/ws.ts), so clients meet it here too.
                            let why = r#"{message: "Connection disconnected by security constraint"}"#;
                            let _ = socket.send(Message::Text(why.into())).await;
                            let _ = socket.send(Message::Close(Some(CloseFrame {
                                code: 1000,
                                reason: "".into(),
                            }))).await;
                            return;
                        }
                    }
                    for (context, source, values) in &batch.contexts {
                        let wanted: Vec<(String, Value)> = values
                            .iter()
                            .filter(|(p, _)| subs.iter().any(|s| s.wants(context, p)))
                            .cloned()
                            .collect();
                        if wanted.is_empty() {
                            continue;
                        }
                        let text = delta(context, source, &batch.timestamp, &wanted);
                        if socket.send(Message::Text(text.into())).await.is_err() {
                            return;
                        }
                        count(server, id);
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => return,
            },
            msg = socket.recv() => match msg {
                Some(Ok(Message::Text(text))) => {
                    let Ok(m) = serde_json::from_str::<SubscribeMessage>(&text) else { continue };
                    let context = m.context.unwrap_or_else(|| "vessels.self".into());
                    let was_empty = subs.is_empty();
                    if m.unsubscribe.is_some() {
                        // The specification only defines unsubscribing from everything.
                        subs.clear();
                    }
                    for p in m.subscribe.unwrap_or_default() {
                        subs.push(Sub::new(&context, &p.path));
                    }
                    if let Some(c) = server.lock().clients.iter_mut().find(|c| c.id == id) {
                        c.subscriptions = subs.iter().map(Sub::describe).collect();
                    }
                    if was_empty && !subs.is_empty() {
                        let now = timestamp(SystemTime::now());
                        if !send_cached(&mut socket, server, id, &subs, &now).await {
                            return;
                        }
                    }
                }
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return,
                Some(Ok(_)) => {}
            },
        }
    }
}

/// On (re)subscribing: the meta, then the latest value of everything wanted, as a real
/// server does, so a client doesn't wait for each value to change.
async fn send_cached(
    socket: &mut WebSocket,
    server: &Server,
    id: u64,
    subs: &[Sub],
    now: &str,
) -> bool {
    let mut messages = vec![meta_delta(now)];
    {
        let inner = server.lock();
        for (context, values) in &inner.latest {
            for source in [INSTRUMENTS, AIS, DERIVED] {
                let wanted: Vec<(String, Value)> = values
                    .iter()
                    .filter(|(_, (_, _, from))| *from == source)
                    .filter(|(p, _)| subs.iter().any(|s| s.wants(context, p)))
                    .map(|(p, (v, _, _))| (p.clone(), v.clone()))
                    .collect();
                if !wanted.is_empty() {
                    messages.push(delta(context, source, now, &wanted));
                }
            }
        }
    }
    for m in messages {
        if socket.send(Message::Text(m.into())).await.is_err() {
            return false;
        }
        count(server, id);
    }
    true
}

fn count(server: &Server, id: u64) {
    let mut inner = server.lock();
    inner.deltas_sent += 1;
    if let Some(c) = inner.clients.iter_mut().find(|c| c.id == id) {
        c.deltas += 1;
    }
}

/// Announce the server on the local network, as the real one does, so a client finds it
/// without typing an address. Kept running for as long as the returned daemon lives.
pub fn announce(port: u16) -> Result<mdns_sd::ServiceDaemon, mdns_sd::Error> {
    let daemon = mdns_sd::ServiceDaemon::new()?;
    let host = format!(
        "{}.local.",
        hostname().unwrap_or_else(|| "chartsim".to_string())
    );
    let self_urn = self_context();
    let props = [
        ("txtvers", "1"),
        ("roles", "master,main"),
        ("self", self_urn.as_str()),
        ("swname", "chartsim"),
        ("swvers", env!("CARGO_PKG_VERSION")),
    ];
    // This computer's IPv4 addresses, named in the announcement itself: left to the library alone
    // (`enable_addr_auto`), on Windows only an IPv6 link-local address goes out on the Wi-Fi, and
    // OpenWater, which keeps IPv4 addresses, wouldn't list chartsim. The IPv6 ones are still added by themselves.
    let ipv4: Vec<String> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(v4) if !v4.ip.is_loopback() && !v4.ip.is_link_local() => {
                Some(v4.ip.to_string())
            }
            _ => None,
        })
        .collect();
    let addresses = ipv4.join(",");
    for kind in ["_signalk-ws._tcp.local.", "_signalk-http._tcp.local."] {
        let info = mdns_sd::ServiceInfo::new(
            kind,
            "chartsim",
            &host,
            addresses.as_str(),
            port,
            &props[..],
        )?
        .enable_addr_auto();
        daemon.register(info)?;
    }
    Ok(daemon)
}

fn hostname() -> Option<String> {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .map(|h| h.to_lowercase())
        .filter(|h| !h.is_empty() && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globs() {
        assert!(glob("*", "navigation.position"));
        assert!(glob("navigation.*", "navigation.position"));
        assert!(glob(
            "propulsion.*.revolutions",
            "propulsion.main.revolutions"
        ));
        assert!(!glob("navigation.*", "environment.depth.belowKeel"));
        assert!(glob("vessels.*", "vessels.urn:mrn:imo:mmsi:366000001"));
        assert!(!glob("vessels.*", "atons.urn:mrn:imo:mmsi:993000001"));
        assert!(glob("navigation.position", "navigation.position"));
        assert!(!glob("navigation.position", "navigation.positions"));
    }

    #[test]
    fn subscriptions_pick_contexts_and_paths() {
        let me = self_context();
        let s = Sub::new("vessels.self", "navigation.*");
        assert!(s.wants(&me, "navigation.position"));
        assert!(!s.wants("vessels.urn:mrn:imo:mmsi:1", "navigation.position"));
        assert!(!s.wants(&me, "environment.wind.angleApparent"));
        assert!(Sub::new("*", "*").wants("atons.urn:mrn:imo:mmsi:9", "virtual"));
    }

    #[test]
    fn the_full_tree_nests_paths() {
        let mut latest = BTreeMap::new();
        let mut me = BTreeMap::new();
        me.insert(
            "navigation.speedOverGround".to_string(),
            (json!(2.5), "t".to_string(), DERIVED),
        );
        me.insert(
            String::new(),
            (json!({"name": "Seabird"}), "t".to_string(), INSTRUMENTS),
        );
        latest.insert(self_context(), me);
        let tree = full_tree(&latest);
        let boat = &tree["vessels"][SELF_URN];
        assert_eq!(boat["navigation"]["speedOverGround"]["value"], 2.5);
        assert_eq!(boat["navigation"]["speedOverGround"]["$source"], DERIVED);
        assert_eq!(boat["name"], "Seabird");
        assert_eq!(tree["self"], self_context());
    }

    #[test]
    fn deltas_are_signal_k_shaped() {
        let d: Value = serde_json::from_str(&delta(
            &self_context(),
            INSTRUMENTS,
            "2026-11-11T10:00:00.000Z",
            &[("navigation.speedOverGround".into(), json!(2.5))],
        ))
        .unwrap();
        assert_eq!(d["context"], self_context());
        let u = &d["updates"][0];
        assert_eq!(u["timestamp"], "2026-11-11T10:00:00.000Z");
        assert_eq!(u["values"][0]["path"], "navigation.speedOverGround");
        assert_eq!(u["$source"], "chartsim");
    }

    #[test]
    fn timestamps() {
        let t = UNIX_EPOCH + Duration::from_millis(1_792_240_335_250);
        assert_eq!(timestamp(t), "2026-10-17T12:32:15.250Z");
    }

    #[test]
    fn access_requests_get_a_token_when_approved() {
        let server = Server::new(3000);
        server.lock().requests.push(AccessRequest {
            id: "1".into(),
            client_id: "abc".into(),
            description: "OpenWater".into(),
            address: "127.0.0.1".into(),
            state: "PENDING",
            token: None,
            made: Instant::now(),
        });
        server.apply(Command::SetSecurity { on: true }).unwrap();
        let none = HeaderMap::new();
        assert!(server.admit(&none, &Params::default()).is_err());

        server
            .apply(Command::ApproveAccess {
                id: "1".into(),
                approve: true,
            })
            .unwrap();
        let token = server.lock().requests[0].token.clone().unwrap();
        let mut headers = HeaderMap::new();
        headers.insert(
            header::AUTHORIZATION,
            format!("Bearer {token}").parse().unwrap(),
        );
        assert_eq!(
            server.admit(&headers, &Params::default()),
            Ok(Some("OpenWater".to_string()))
        );

        server
            .apply(Command::ForgetAccess { id: "1".into() })
            .unwrap();
        assert!(server.admit(&headers, &Params::default()).is_err());

        // Let in again as the same device: the old token works again, as on the real server.
        server.lock().requests.push(AccessRequest {
            id: "2".into(),
            client_id: "abc".into(),
            description: "OpenWater".into(),
            address: "127.0.0.1".into(),
            state: "PENDING",
            token: None,
            made: Instant::now(),
        });
        server
            .apply(Command::ApproveAccess {
                id: "2".into(),
                approve: true,
            })
            .unwrap();
        assert!(server.admit(&headers, &Params::default()).is_ok());
        assert_eq!(server.lock().devices.len(), 1);
    }
}
