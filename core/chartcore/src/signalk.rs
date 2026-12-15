//! A Signal K server as a connection (FR-DAT-003, ADR-0008 §4): OpenWater is a client only.
//!
//! The server is usually a Raspberry Pi on the boat running OpenPlotter, gathering NMEA 0183
//! and 2000 into one stream. We read its WebSocket delta stream (`/signalk/v1/stream`) into
//! the vessel store, like any other connection: our boat's data and the ships it hears.
//!
//! A server with security on lets nobody read without a token. Like other Signal K apps, we
//! get one by asking: an **access request** that the boat's admin approves on the server's
//! own page (Security → Access Requests). The token is kept apart from the settings
//! (tokens.rs), filed under the connection's own device id, so the question is asked once.
//! A connection removed and added again is a new device.
//!
//! The connection is encrypted when the server offers it (NFR-SEC-004), its certificate
//! trusted on first use (signalk_net.rs); once encrypted, never plain again.

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::{self, Message, client::IntoClientRequest, http};
use vessel::from_signalk::{self, Reader};

use crate::connection::{Kind, Status, show, with_status};
use crate::signalk_net::{self, Endpoint, Fail, Reply};
use crate::{SharedState, links, lock};

/// What a server's admin sees in the list of devices asking for access.
pub const DESCRIPTION: &str = "OpenWater Chartplotter";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const RETRY_FIRST: Duration = Duration::from_secs(1);
const RETRY_MAX: Duration = Duration::from_secs(15);
/// How often to ask whether the admin has approved us yet.
const ASK_EVERY: Duration = Duration::from_secs(3);
/// When a request can't be made (the server wants a login, or takes no new devices), wait
/// this long before trying again: the admin may be changing its settings.
const AFTER_NO: Duration = Duration::from_secs(60);

/// Why a session ended.
enum Ended {
    /// The server wants a token (security on), or ours was taken back; where to ask.
    NeedsAccess(Endpoint),
    /// The server's certificate isn't the one trusted (signalk_net.rs); the new one's
    /// fingerprint.
    CertChanged(String),
    /// Couldn't connect, or the connection dropped: plain words, and the details.
    Failed(String, String),
}

/// Connect to the Signal K server at `host:port` and read it into the vessel store, asking
/// for access when it needs it. Runs until the task is aborted (the connection turned off or
/// changed, or off the boat's Wi-Fi).
pub async fn run(id: String, label: String, host: String, port: u16, shared: SharedState) {
    show(
        &shared,
        &id,
        Kind::SignalK,
        label,
        Some(format!("{host}:{port}")),
    );
    let mut retry = RETRY_FIRST;
    loop {
        let started = Instant::now();
        match session(&id, &host, port, &shared).await {
            Ended::NeedsAccess(ep) => {
                ask_for_access(&id, &ep, &shared).await;
                retry = RETRY_FIRST;
                continue;
            }
            Ended::CertChanged(fingerprint) => {
                cert_changed(&shared, &id, &host, fingerprint).await;
                retry = RETRY_FIRST;
                continue;
            }
            Ended::Failed(words, detail) => {
                with_status(&shared, &id, |c| {
                    c.status = Status::Retrying;
                    c.last_error = Some(words);
                    c.detail = Some(detail);
                });
            }
        }
        // A session that ran a while before dropping starts the backoff again.
        if started.elapsed() > Duration::from_secs(30) {
            retry = RETRY_FIRST;
        }
        tokio::time::sleep(retry).await;
        retry = (retry * 2).min(RETRY_MAX);
    }
}

/// The saved token for connection `id`, if any.
fn token(shared: &SharedState, id: &str) -> Option<String> {
    links::token(&lock(shared), id)
}

/// Where the fingerprint of the server's certificate is kept, in the connection's entry:
/// not a secret, so with the settings (a backup keeps it, and a restore doesn't ask again).
const CERT: &str = "cert_sha256";

fn pin(shared: &SharedState, id: &str) -> Option<String> {
    links::entry_text(&lock(shared), id, CERT)
}

/// One HTTP call to the server, keeping its certificate the first time it's seen.
async fn call_on(
    shared: &SharedState,
    id: &str,
    ep: &Endpoint,
    method: &str,
    path: &str,
    body: Option<&Value>,
) -> Result<Reply, Fail> {
    let pin = pin(shared, id);
    let (reply, seen) = signalk_net::call(ep, pin.as_deref(), method, path, body).await?;
    keep_cert(shared, id, pin.as_deref(), seen);
    Ok(reply)
}

async fn get(shared: &SharedState, id: &str, ep: &Endpoint, path: &str) -> Result<Reply, Fail> {
    call_on(shared, id, ep, "GET", path, None).await
}

/// A certificate seen on a connection that was made: kept if it's new (the first use, or a
/// renewal an authority vouches for).
fn keep_cert(shared: &SharedState, id: &str, pin: Option<&str>, seen: Option<String>) {
    if let Some(seen) = seen
        && pin != Some(seen.as_str())
    {
        links::set_entry_text(shared, id, CERT, Some(&seen));
    }
}

/// Where and how to talk to the server: plain, or encrypted when it offers that (its plain
/// port redirects to its encrypted one, or its discovery document says `wss://`), or the
/// port typed is an encrypted one. Once a connection has been encrypted (a certificate is
/// kept), it is only ever encrypted, so nobody can talk it back into plain words.
async fn find_endpoint(
    shared: &SharedState,
    id: &str,
    host: &str,
    port: u16,
) -> Result<Endpoint, Ended> {
    let plain = Endpoint {
        host: host.to_string(),
        port,
        tls: false,
    };
    let encrypted = Endpoint {
        tls: true,
        ..plain.clone()
    };
    let only_encrypted = pin(shared, id).is_some();
    let (first, other) = if only_encrypted {
        (&encrypted, &plain)
    } else {
        (&plain, &encrypted)
    };
    let (ep, reply) = match get(shared, id, first, "/signalk").await {
        Ok(reply) => (first, reply),
        Err(Fail::CertChanged(fp)) => return Err(Ended::CertChanged(fp)),
        // It doesn't answer in that language: try the other.
        Err(Fail::NotHttp | Fail::Tls(_)) => match get(shared, id, other, "/signalk").await {
            Ok(reply) => (other, reply),
            Err(Fail::CertChanged(fp)) => return Err(Ended::CertChanged(fp)),
            Err(e) => return Err(failed(&e, host, port)),
        },
        Err(e) => return Err(failed(&e, host, port)),
    };
    // Sent on to its encrypted port, or told the stream is encrypted there.
    let offered = if matches!(reply.status, 301 | 302 | 303 | 307 | 308) {
        reply.location.as_deref().and_then(signalk_net::url_port)
    } else if reply.status == 200 && !ep.tls {
        reply
            .json
            .pointer("/endpoints/v1/signalk-ws")
            .and_then(Value::as_str)
            .and_then(signalk_net::url_port)
    } else {
        None
    };
    let (ep, reply) = match offered {
        Some((true, tls_port)) => {
            let to = Endpoint {
                host: host.to_string(),
                port: tls_port,
                tls: true,
            };
            match get(shared, id, &to, "/signalk").await {
                Ok(reply) => (to, reply),
                Err(Fail::CertChanged(fp)) => return Err(Ended::CertChanged(fp)),
                Err(e) => return Err(failed(&e, host, tls_port)),
            }
        }
        _ => (ep.clone(), reply),
    };
    if reply.status != 200 || reply.json.get("endpoints").is_none() {
        return Err(Ended::Failed(
            format!(
                "Something answers at {host} on port {port}, but it isn't a Signal K server. Is the port right? It's usually 3000."
            ),
            format!("GET {}/signalk: HTTP {}", ep.page(), reply.status),
        ));
    }
    if only_encrypted && !ep.tls {
        return Err(Ended::Failed(
            format!(
                "The Signal K server at {host} used to encrypt the connection, and now it doesn't. If its settings were changed on purpose, remove this connection and add it again."
            ),
            "the server offers only a plain connection now".to_string(),
        ));
    }
    Ok(ep)
}

async fn session(id: &str, host: &str, port: u16, shared: &SharedState) -> Ended {
    // First, is it a Signal K server at all, and is it encrypted? Its discovery document says.
    let ep = match find_endpoint(shared, id, host, port).await {
        Ok(ep) => ep,
        Err(ended) => return ended,
    };
    with_status(shared, id, |c| c.encrypted = ep.tls);

    // Without a token, ask the REST API whether we may read. The real server opens the stream
    // to anyone (so a client can log in over it) and then sends nothing; its REST API says
    // 401 when security is on and reading without logging in isn't allowed.
    let token = token(shared, id);
    if token.is_none() {
        match get(shared, id, &ep, "/signalk/v1/api/vessels/self").await {
            Ok(r) if matches!(r.status, 401 | 403) => return Ended::NeedsAccess(ep),
            Ok(_) => {}
            Err(Fail::CertChanged(fp)) => return Ended::CertChanged(fp),
            Err(e) => return failed(&e, host, ep.port),
        }
    }

    let mut request = match ep.stream_url().as_str().into_client_request() {
        Ok(r) => r,
        Err(e) => return Ended::Failed(format!("{host} isn't an address."), e.to_string()),
    };
    if let Some(token) = token
        && let Ok(value) = http::HeaderValue::from_str(&format!("Bearer {token}"))
    {
        request
            .headers_mut()
            .insert(http::header::AUTHORIZATION, value);
    }
    let stream = match signalk_net::open(&ep, pin(shared, id).as_deref()).await {
        Ok((stream, _)) => stream,
        Err(Fail::CertChanged(fp)) => return Ended::CertChanged(fp),
        Err(e) => return failed(&e, host, ep.port),
    };
    let connect = tokio_tungstenite::client_async(request, stream);
    let mut socket = match tokio::time::timeout(CONNECT_TIMEOUT, connect).await {
        Ok(Ok((socket, _))) => socket,
        Ok(Err(tungstenite::Error::Http(response)))
            if matches!(response.status().as_u16(), 401 | 403) =>
        {
            // Our token (if any) is no good (expired, or taken back): forget it and ask
            // again, as the same device (its id is kept with the connection).
            links::set_token(shared, id, None);
            return Ended::NeedsAccess(ep);
        }
        Ok(Err(e)) => {
            return Ended::Failed(plain_error(&e.to_string(), host, ep.port), e.to_string());
        }
        Err(_) => {
            return Ended::Failed(
                format!("The Signal K server at {host} didn't answer. Is it running?"),
                format!("no WebSocket answer within {} s", CONNECT_TIMEOUT.as_secs()),
            );
        }
    };
    with_status(shared, id, |c| {
        (c.last_error, c.detail) = (None, None);
        c.status = Status::Silent;
    });

    let source = links::source(&mut lock(shared), id);
    let mut reader = Reader::new(source, id);
    let mut tick = crate::clock::every(Duration::from_secs(1));
    loop {
        tokio::select! {
            _ = tick.tick() => {
                crate::connection::tick(shared, id);
                // Its rank follows the list (it may have been reordered).
                let source = lock(shared).connections.get(id).map(|c| c.source);
                if let Some(source) = source {
                    reader.set_source(source);
                }
            }
            message = socket.next() => match message {
                Some(Ok(Message::Text(text))) => read(&mut reader, text.as_str(), shared, id),
                Some(Ok(Message::Ping(data))) => {
                    if socket.send(Message::Pong(data)).await.is_err() {
                        return dropped(host);
                    }
                }
                Some(Ok(Message::Close(frame))) => {
                    // 1008 "policy violation": the server took our access back.
                    if frame.is_some_and(|f| u16::from(f.code) == 1008) {
                        links::set_token(shared, id, None);
                        return Ended::NeedsAccess(ep);
                    }
                    return dropped(host);
                }
                Some(Ok(_)) => {}
                Some(Err(e)) => return Ended::Failed(
                    format!("The connection to the Signal K server at {host} dropped."),
                    e.to_string(),
                ),
                None => return dropped(host),
            },
        }
    }
}

/// A failed call or connection, in plain words and the details.
fn failed(e: &Fail, host: &str, port: u16) -> Ended {
    let (words, detail) = match e {
        Fail::Io(d) => (plain_error(d, host, port), d.clone()),
        Fail::NotHttp => (
            format!(
                "Something answers at {host} on port {port}, but it isn't a Signal K server. Is the port right? It's usually 3000."
            ),
            "not an HTTP reply".to_string(),
        ),
        Fail::Tls(d) => (
            format!("Can't make an encrypted connection to the Signal K server at {host}."),
            d.clone(),
        ),
        Fail::CertChanged(fp) => (
            format!("The Signal K server at {host} doesn't match the one first connected to."),
            format!("certificate SHA-256 {fp}"),
        ),
    };
    Ended::Failed(words, detail)
}

fn dropped(host: &str) -> Ended {
    Ended::Failed(
        format!("The Signal K server at {host} closed the connection."),
        "closed".to_string(),
    )
}

/// One message from the stream: into the vessel store, and counted for the status.
fn read(reader: &mut Reader, text: &str, shared: &SharedState, id: &str) {
    let now = Instant::now();
    let message = reader.read(text, crate::connection::unix_ms());
    let mut s = lock(shared);
    let crate::Shared {
        vessel,
        connections,
        ..
    } = &mut *s;
    let Some(c) = connections.get_mut(id) else {
        return;
    };
    match message {
        Ok(from_signalk::Message::Delta(delta)) => {
            let ours = delta.context == vessel::Context::OwnShip;
            let kinds = delta.updates.iter().flat_map(|u| &u.values).map(|v| {
                if ours {
                    kind_of(v.path.as_str())
                } else {
                    "AIS"
                }
            });
            c.received(kinds, now);
            vessel.apply(&delta, now);
        }
        Ok(_) => {}
        Err(_) => c.bad_sentences += 1,
    }
}

/// What a path of our boat's is, in the connection's "Receiving ..." words.
pub(crate) fn kind_of(path: &str) -> &'static str {
    let starts = |p: &str| path.starts_with(p);
    match path {
        "navigation.position" => "position",
        "navigation.speedOverGround" => "speed",
        "navigation.speedThroughWater" => "speed through water",
        "environment.water.temperature" => "water temperature",
        _ if starts("navigation.courseOverGround") => "course",
        _ if starts("navigation.heading") => "heading",
        _ if starts("environment.depth.") => "depth",
        _ if starts("environment.wind.") => "wind",
        _ if starts("propulsion.") => "engine",
        _ if starts("tanks.") => "tanks",
        _ if starts("electrical.") => "batteries",
        _ if starts("environment.outside.") || starts("environment.inside.") => "weather",
        _ if starts("notifications.") => "alarms",
        _ => "other data",
    }
}

// ---- Asking for access ----

/// Ask the server to let us in, and wait until the admin says yes (the token is kept,
/// tokens.rs) or no (then wait until the user asks again: the spec says not to keep asking).
async fn ask_for_access(id: &str, ep: &Endpoint, shared: &SharedState) {
    let (host, port) = (ep.host.as_str(), ep.port);
    // Taken out first, so the lock is let go before `set_entry_text` takes it again. Inside the
    // `match`, the lock (a temporary) would be held to its end, and this thread would wait on
    // itself for ever.
    let saved = links::entry_text(&lock(shared), id, "client_id");
    let device = match saved {
        Some(c) => c,
        None => {
            let c = new_client_id();
            links::set_entry_text(shared, id, "client_id", Some(&c));
            c
        }
    };
    // A request still waiting from before (the app restarted): carry on with it.
    let waiting = lock(shared).tokens.request(&device).map(String::from);
    let href = match waiting {
        Some(href) => href,
        None => match send_request(id, &device, ep, shared).await {
            Some(href) => href,
            None => return,
        },
    };
    with_status(shared, id, |c| {
        c.status = Status::Waiting;
        c.last_error = Some(waiting_words(ep, &device));
        c.detail = None;
    });
    loop {
        tokio::time::sleep(ASK_EVERY).await;
        let reply = match get(shared, id, ep, &href).await {
            Ok(r) if r.status == 200 => r.json,
            // The server forgot the request (it restarted, or an hour went by): ask again.
            // The real server says so with 500 ("Unable to check request: not found").
            Ok(r) if matches!(r.status, 404 | 500) => {
                lock(shared).tokens.set_request(&device, None);
                return;
            }
            Ok(_) => continue,
            // Kept: asked about again once the server answers.
            Err(e) => {
                let Ended::Failed(words, detail) = failed(&e, host, port) else {
                    return;
                };
                wait_with(shared, id, words, detail, RETRY_MAX).await;
                return;
            }
        };
        if reply.get("state").and_then(Value::as_str) != Some("COMPLETED") {
            continue;
        }
        lock(shared).tokens.set_request(&device, None);
        let access = reply.get("accessRequest");
        let permission = access
            .and_then(|a| a.get("permission"))
            .and_then(Value::as_str);
        let token = access.and_then(|a| a.get("token")).and_then(Value::as_str);
        match (permission, token) {
            (Some("APPROVED"), Some(token)) => {
                links::set_token(shared, id, Some(token));
                return;
            }
            (Some("DENIED"), _) => {
                refused(shared, id, &device).await;
                return;
            }
            // Something wrong with the request itself: say so, and ask again later.
            _ => {
                let words = format!(
                    "The Signal K server couldn't take the request from {}. Trying again in a minute.",
                    description()
                );
                let detail = format!("access request: {reply}");
                wait_with(shared, id, words, detail, AFTER_NO).await;
                return;
            }
        }
    }
}

fn waiting_words(ep: &Endpoint, device: &str) -> String {
    format!(
        "Waiting for approval. On the Signal K server's page ({}), open Security, then Access Requests, and approve “{}”, the one whose Identifier starts {}.",
        ep.page(),
        description(),
        short_id(device)
    )
}

/// The start of a device id, enough to pick it out on the server's page, which lists every
/// request and device by it (Identifier, Client ID): requests from several connections, or
/// asked again, all have the same description.
pub fn short_id(device: &str) -> &str {
    let end = device
        .char_indices()
        .nth(8)
        .map_or(device.len(), |(i, _)| i);
    device.get(..end).unwrap_or(device)
}

/// Send an access request; where to ask about it, or `None` (the status says why).
async fn send_request(
    id: &str,
    device: &str,
    ep: &Endpoint,
    shared: &SharedState,
) -> Option<String> {
    let body = json!({"clientId": device, "description": description(), "permissions": "readonly"});
    let path = "/signalk/v1/access/requests";
    let r = match call_on(shared, id, ep, "POST", path, Some(&body)).await {
        Ok(r) => r,
        Err(e) => {
            if let Ended::Failed(words, detail) = failed(&e, &ep.host, ep.port) {
                wait_with(shared, id, words, detail, RETRY_MAX).await;
            }
            return None;
        }
    };
    let (status, reply) = (r.status, r.json);
    let detail = format!("access request: HTTP {status} {reply}");
    let href = reply.get("href").and_then(Value::as_str);
    let message = reply.get("message").and_then(Value::as_str).unwrap_or("");
    let words = match (status, href) {
        (202, Some(href)) => {
            lock(shared).tokens.set_request(device, Some(href));
            return Some(href.to_string());
        }
        // Our earlier request is still waiting, and we don't know where to ask about it
        // (kept by an older version): wait for the admin, and ask again in a minute.
        (400, _) if message.contains("already requested") => waiting_words(ep, device),
        (403, _) => "This Signal K server doesn't take requests from new devices. Allow them in its Security settings (Allow New Device Registration).".to_string(),
        _ => "This Signal K server needs a user name and password, which OpenWater can't use yet. Allow read access without logging in, in its Security settings.".to_string(),
    };
    wait_with(shared, id, words, detail, AFTER_NO).await;
    None
}

/// The server's certificate changed (signalk_net.rs): stop, and say so, until the user says
/// to trust the new one ("Trust it"). Not on our own: a changed certificate is how another
/// device pretending to be the server would look.
async fn cert_changed(shared: &SharedState, id: &str, host: &str, fingerprint: String) {
    lock(shared).trust_server.remove(id);
    with_status(shared, id, |c| {
        c.status = Status::CertChanged;
        c.last_error = Some(format!(
            "The Signal K server at {host} doesn't match the one OpenWater first connected to, so reading from it has stopped. If the server was reinstalled or set up again, tap Trust it. If not, leave it: another device may be pretending to be your server."
        ));
        c.detail = Some(format!("new certificate SHA-256 {fingerprint}"));
    });
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        if lock(shared).trust_server.remove(id) {
            links::set_entry_text(shared, id, CERT, Some(&fingerprint));
            return;
        }
    }
}

/// The server said no. Asked again only when the user says so ("Ask again"), as the spec
/// asks: "refrain from sending further access requests until ... the user takes some action".
async fn refused(shared: &SharedState, id: &str, device: &str) {
    lock(shared).ask_again.remove(id);
    with_status(shared, id, |c| {
        c.status = Status::Refused;
        c.last_error = Some(format!(
            "The Signal K server said no to {}. To let it in, tap Ask again, then approve it on the server's page under Security, then Access Requests: the one whose Identifier starts {}.",
            description(),
            short_id(device)
        ));
        c.detail = None;
    });
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        if lock(shared).ask_again.remove(id) {
            return;
        }
    }
}

/// What a server's admin sees in the list of devices asking for access: the app, and which
/// computer it's on, for a boat with more than one screen.
fn description() -> String {
    match computer_name() {
        Some(name) => format!("{DESCRIPTION} ({name})"),
        None => DESCRIPTION.to_string(),
    }
}

/// This computer's name ("NAV-LAPTOP", "chartplotter"), if it has a useful one.
pub fn computer_name() -> Option<String> {
    // Read once: asked on every state read while Find connections is open, ten times a second,
    // under the core's lock.
    static NAME: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    NAME.get_or_init(read_computer_name).clone()
}

fn read_computer_name() -> Option<String> {
    let name = std::env::var("COMPUTERNAME")
        .ok()
        .or_else(|| std::fs::read_to_string("/proc/sys/kernel/hostname").ok())
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())?;
    let name: String = name
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(40)
        .collect();
    (!name.is_empty() && name != "localhost").then_some(name)
}

async fn wait_with(shared: &SharedState, id: &str, words: String, detail: String, wait: Duration) {
    with_status(shared, id, |c| {
        c.status = Status::Retrying;
        c.last_error = Some(words);
        c.detail = Some(detail);
    });
    tokio::time::sleep(wait).await;
}

/// A new id for this app on a server, in the UUID form Signal K servers expect. Random
/// enough that two devices never pick the same.
fn new_client_id() -> String {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let a = RandomState::new().hash_one(n);
    let b = RandomState::new().hash_one(n ^ u128::from(a));
    let hex = format!("{a:016x}{b:016x}");
    let part = |from: usize, to: usize| hex.get(from..to).unwrap_or_default();
    // Version 4 and variant bits, as a random UUID has.
    format!(
        "{}-{}-4{}-a{}-{}",
        part(0, 8),
        part(8, 12),
        part(13, 16),
        part(17, 20),
        part(20, 32)
    )
}

/// A connection error in plain words (NFR-USE-005).
fn plain_error(detail: &str, host: &str, port: u16) -> String {
    let d = detail.to_lowercase();
    if d.contains("refused") || d.contains("connectionfailed") || d.contains("connection failed") {
        format!(
            "Nothing is answering at {host} on port {port}. Is the Signal K server on, and is the port right? It's usually 3000."
        )
    } else if d.contains("host") && (d.contains("not found") || d.contains("resolve")) {
        format!("Can't find {host} on this network. Check the address.")
    } else if d.contains("timed out") || d.contains("timeout") {
        format!("The Signal K server at {host} didn't answer in time.")
    } else {
        format!("Can't reach the Signal K server at {host}.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_is_named_by_the_start_of_its_id() {
        assert_eq!(short_id("fed94e5f-1dd7-49bc-ab87-95f26f506a59"), "fed94e5f");
        assert_eq!(short_id("abc"), "abc");
        // Not a byte count: a stranger id from an older version can't split a character.
        assert_eq!(short_id("ééééééééé"), "éééééééé");
    }

    #[test]
    fn paths_in_plain_words() {
        assert_eq!(kind_of("navigation.position"), "position");
        assert_eq!(kind_of("navigation.headingMagnetic"), "heading");
        assert_eq!(kind_of("environment.depth.belowKeel"), "depth");
        assert_eq!(kind_of("propulsion.main.oilPressure"), "engine");
        assert_eq!(kind_of("tanks.fuel.0.currentLevel"), "tanks");
        assert_eq!(kind_of("electrical.batteries.house.voltage"), "batteries");
        assert_eq!(
            kind_of("environment.inside.refrigerator.temperature"),
            "weather"
        );
        assert_eq!(kind_of("notifications.mob"), "alarms");
        assert_eq!(kind_of("design.length"), "other data");
    }

    #[test]
    fn client_ids_look_like_uuids_and_differ() {
        let a = new_client_id();
        let b = new_client_id();
        assert_ne!(a, b);
        let parts: Vec<usize> = a.split('-').map(str::len).collect();
        assert_eq!(parts, [8, 4, 4, 4, 12], "{a}");
        assert!(a.chars().all(|c| c.is_ascii_hexdigit() || c == '-'));
    }

    #[test]
    fn addresses() {
        let ep = |host: &str| Endpoint {
            host: host.to_string(),
            port: 3000,
            tls: false,
        };
        assert_eq!(ep("10.10.10.1").host_port(), "10.10.10.1:3000");
        assert_eq!(ep("fe80::1").host_port(), "[fe80::1]:3000");
        assert_eq!(
            Endpoint {
                tls: true,
                ..ep("pi")
            }
            .stream_url(),
            "wss://pi:3000/signalk/v1/stream?subscribe=all"
        );
        assert!(
            plain_error("Connection refused (os error 111)", "pi", 3000)
                .contains("Nothing is answering")
        );
    }
}
