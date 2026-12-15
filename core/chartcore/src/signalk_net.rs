//! The Signal K client's network (FR-DAT-003, NFR-SEC-004): a plain or an encrypted (TLS)
//! connection to the server, and the few HTTP calls it needs (discovery, the REST check,
//! access requests), on the same connection type as the WebSocket stream.
//!
//! **Which certificate is trusted.** A boat's Signal K server usually makes its own
//! certificate (the Node server's is "localhost", self-signed, ten years), which no
//! authority vouches for. So, as SSH does with a computer it hasn't met: the certificate seen
//! on the first encrypted connection is trusted from then on (its SHA-256 fingerprint is kept
//! with the connection), and a different one later stops the connection until the user says
//! to trust it: the server's certificate was renewed, or something else is answering. One that
//! this device's own trusted authorities vouch for (a server with a real domain's certificate)
//! is accepted when it changes, so renewals don't ask.

use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, WebPkiSupportedAlgorithms};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// A whole HTTP call, from connecting to the last byte of the reply.
const CALL_TIMEOUT: Duration = Duration::from_secs(10);
/// Biggest reply read: discovery and access replies are a few hundred bytes.
const MOST_REPLY: usize = 64 * 1024;

pub trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}
pub type Stream = Box<dyn Io>;

/// Where the server is, and whether it's spoken to encrypted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    pub host: String,
    pub port: u16,
    pub tls: bool,
}

impl Endpoint {
    /// "host:port", with an IPv6 address in brackets.
    pub fn host_port(&self) -> String {
        if self.host.contains(':') && !self.host.starts_with('[') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }

    /// Its web page, for the user's words: "https://openplotter.local:3443".
    pub fn page(&self) -> String {
        let scheme = if self.tls { "https" } else { "http" };
        format!("{scheme}://{}", self.host_port())
    }

    pub fn stream_url(&self) -> String {
        let scheme = if self.tls { "wss" } else { "ws" };
        format!(
            "{scheme}://{}/signalk/v1/stream?subscribe=all",
            self.host_port()
        )
    }
}

/// Why a connection or call failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fail {
    /// Couldn't connect, or the connection dropped (the system's words).
    Io(String),
    /// Something answered, but not in HTTP: often TLS asked for in plain words, or the other
    /// way round.
    NotHttp,
    /// An encrypted connection couldn't be made, but not over the certificate.
    Tls(String),
    /// The server's certificate isn't the one trusted; this is the new one's fingerprint.
    CertChanged(String),
}

/// Connect to `ep`, checking its certificate against `pin` (the fingerprint trusted, if any).
/// With TLS, also the fingerprint of the certificate it showed, to keep when it's new.
pub async fn open(ep: &Endpoint, pin: Option<&str>) -> Result<(Stream, Option<String>), Fail> {
    let connect = crate::boat_net::connect(&ep.host, ep.port);
    let tcp = match tokio::time::timeout(CONNECT_TIMEOUT, connect).await {
        Ok(Ok(tcp)) => tcp,
        Ok(Err(e)) => return Err(Fail::Io(e.to_string())),
        Err(_) => return Err(Fail::Io("connection timed out".to_string())),
    };
    if !ep.tls {
        return Ok((Box::new(tcp), None));
    }
    let seen = Arc::new(Mutex::new(None));
    let verifier = Pinned {
        pin: pin.map(String::from),
        seen: Arc::clone(&seen),
        algorithms: provider().signature_verification_algorithms,
    };
    let config = rustls::ClientConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .map_err(|e| Fail::Tls(e.to_string()))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth();
    let name =
        ServerName::try_from(ep.host.clone()).map_err(|e| Fail::Tls(format!("name: {e}")))?;
    let handshake = tokio_rustls::TlsConnector::from(Arc::new(config)).connect(name, tcp);
    let result = tokio::time::timeout(CONNECT_TIMEOUT, handshake).await;
    let seen = seen.lock().ok().and_then(|s| s.clone());
    match result {
        Ok(Ok(tls)) => Ok((Box::new(tls), seen)),
        Ok(Err(e)) => match (seen, pin) {
            (Some(new), Some(old)) if new != old => Err(Fail::CertChanged(new)),
            _ => Err(Fail::Tls(e.to_string())),
        },
        Err(_) => Err(Fail::Io("TLS handshake timed out".to_string())),
    }
}

fn provider() -> Arc<CryptoProvider> {
    static PROVIDER: OnceLock<Arc<CryptoProvider>> = OnceLock::new();
    Arc::clone(PROVIDER.get_or_init(|| Arc::new(rustls::crypto::ring::default_provider())))
}

/// This device's own check of certificates (the authorities it trusts), made once; `None` if
/// the system has none to offer. On Android, its list of authorities checked by rustls (see
/// `charts::download::root_certs`).
fn system_verifier() -> Option<&'static Arc<dyn ServerCertVerifier>> {
    static SYSTEM: OnceLock<Option<Arc<dyn ServerCertVerifier>>> = OnceLock::new();
    SYSTEM.get_or_init(make_system_verifier).as_ref()
}

#[cfg(not(target_os = "android"))]
fn make_system_verifier() -> Option<Arc<dyn ServerCertVerifier>> {
    let v = rustls_platform_verifier::Verifier::new(provider()).ok()?;
    Some(Arc::new(v))
}

#[cfg(target_os = "android")]
fn make_system_verifier() -> Option<Arc<dyn ServerCertVerifier>> {
    let mut roots = rustls::RootCertStore::empty();
    roots.add_parsable_certificates(
        charts::download::android_roots()
            .iter()
            .map(|c| CertificateDer::from(c.der().to_vec())),
    );
    let v =
        rustls::client::WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider())
            .build()
            .ok()?;
    Some(v)
}

/// A certificate's SHA-256 fingerprint, in hex.
pub fn fingerprint(der: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, der)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Trust on first use, else the pinned certificate, else one the system's authorities vouch
/// for. Whatever it is, the server must still prove it holds the certificate's key (the
/// handshake signatures, checked as usual).
#[derive(Debug)]
struct Pinned {
    pin: Option<String>,
    seen: Arc<Mutex<Option<String>>>,
    algorithms: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let fp = fingerprint(end_entity.as_ref());
        if let Ok(mut seen) = self.seen.lock() {
            *seen = Some(fp.clone());
        }
        match &self.pin {
            None => Ok(ServerCertVerified::assertion()),
            Some(pin) if *pin == fp => Ok(ServerCertVerified::assertion()),
            Some(_) => {
                // A changed certificate an authority vouches for (a renewal): accepted.
                let system = system_verifier().ok_or_else(|| {
                    rustls::Error::General("the server's certificate has changed".into())
                })?;
                system
                    .verify_server_cert(end_entity, intermediates, server_name, ocsp_response, now)
                    .map_err(|_| {
                        rustls::Error::General("the server's certificate has changed".into())
                    })
            }
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

// ---- HTTP: one request per connection, as small as Signal K needs ----

/// A reply: its status, its body as JSON (Null if it isn't), and where it redirects to.
#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    pub status: u16,
    pub json: Value,
    pub location: Option<String>,
}

/// One call: connect, send, read the reply. With TLS, also the certificate seen (see
/// [`open`]).
pub async fn call(
    ep: &Endpoint,
    pin: Option<&str>,
    method: &str,
    path: &str,
    body: Option<&Value>,
) -> Result<(Reply, Option<String>), Fail> {
    let work = async {
        let (mut stream, seen) = open(ep, pin).await?;
        let body = body.map(Value::to_string).unwrap_or_default();
        let mut head = format!(
            "{method} {path} HTTP/1.1\r\nHost: {}\r\nUser-Agent: ChartPlotter/{}\r\nAccept: application/json\r\nConnection: close\r\n",
            ep.host_port(),
            env!("CARGO_PKG_VERSION")
        );
        if method != "GET" {
            head.push_str(&format!(
                "Content-Type: application/json\r\nContent-Length: {}\r\n",
                body.len()
            ));
        }
        head.push_str("\r\n");
        head.push_str(&body);
        stream
            .write_all(head.as_bytes())
            .await
            .map_err(|e| Fail::Io(e.to_string()))?;
        let mut data = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            match stream.read(&mut buf).await {
                Ok(0) => break,
                Ok(n) => {
                    data.extend_from_slice(buf.get(..n).unwrap_or_default());
                    if data.len() > MOST_REPLY {
                        break;
                    }
                }
                // A reply read in full and then cut short (TLS without a goodbye) is kept.
                Err(_) if !data.is_empty() => break,
                Err(e) => return Err(Fail::Io(e.to_string())),
            }
        }
        let reply = parse_reply(&data).ok_or(Fail::NotHttp)?;
        Ok((reply, seen))
    };
    tokio::time::timeout(CALL_TIMEOUT, work)
        .await
        .unwrap_or_else(|_| Err(Fail::Io("timed out".to_string())))
}

/// A whole HTTP/1.1 reply, from the server (untrusted): `None` if it isn't one. Never panics
/// (hard rule 5).
pub fn parse_reply(data: &[u8]) -> Option<Reply> {
    let mut headers = [httparse::EMPTY_HEADER; 48];
    let mut response = httparse::Response::new(&mut headers);
    let httparse::Status::Complete(head_len) = response.parse(data).ok()? else {
        return None;
    };
    let status = response.code?;
    let header = |name: &str| {
        response
            .headers
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case(name))
            .and_then(|h| std::str::from_utf8(h.value).ok())
            .map(str::trim)
    };
    let location = header("location").map(String::from);
    let chunked = header("transfer-encoding").is_some_and(|t| t.eq_ignore_ascii_case("chunked"));
    let length = header("content-length").and_then(|l| l.parse::<usize>().ok());
    let rest = data.get(head_len..).unwrap_or_default();
    let body = if chunked {
        dechunk(rest)
    } else {
        let end = length.map_or(rest.len(), |l| l.min(rest.len()));
        rest.get(..end).unwrap_or_default().to_vec()
    };
    let json = serde_json::from_slice(&body).unwrap_or(Value::Null);
    Some(Reply {
        status,
        json,
        location,
    })
}

/// A chunked body put back together, as far as it's whole.
fn dechunk(mut data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(line_end) = data.windows(2).position(|w| w == b"\r\n") {
        let size_text = data.get(..line_end).unwrap_or_default();
        let size_text = std::str::from_utf8(size_text).unwrap_or("");
        // A chunk size may carry extensions after a ';'.
        let size_text = size_text.split(';').next().unwrap_or("").trim();
        let Ok(size) = usize::from_str_radix(size_text, 16) else {
            break;
        };
        if size == 0 {
            break;
        }
        let start = line_end + 2;
        let Some(chunk) = start.checked_add(size).and_then(|end| data.get(start..end)) else {
            // Cut short: keep what came.
            out.extend_from_slice(data.get(start..).unwrap_or_default());
            break;
        };
        out.extend_from_slice(chunk);
        data = data.get(start + size + 2..).unwrap_or_default();
    }
    out
}

/// The port in a URL ("wss://pi.local:3443/signalk/v1/stream" → 3443; 443 or 80 by its
/// scheme when it gives none), and whether it's encrypted: `None` if it isn't a URL we use.
pub fn url_port(url: &str) -> Option<(bool, u16)> {
    let (scheme, rest) = url.split_once("://")?;
    let tls = match scheme.to_ascii_lowercase().as_str() {
        "https" | "wss" => true,
        "http" | "ws" => false,
        _ => return None,
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    // After an IPv6 address's ']', or after the last ':'.
    let after_host = authority.rsplit_once(']').map_or(authority, |(_, a)| a);
    let port = match after_host.rsplit_once(':') {
        Some((_, p)) => p.parse().ok()?,
        None if tls => 443,
        None => 80,
    };
    Some((tls, port))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn replies_are_read() {
        let r = parse_reply(
            b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 8\r\n\r\n{\"a\": 1}xyz",
        )
        .unwrap();
        assert_eq!(r.status, 200);
        assert_eq!(r.json, serde_json::json!({"a": 1}));
        let r = parse_reply(
            b"HTTP/1.1 202 Accepted\r\nTransfer-Encoding: chunked\r\n\r\n4\r\n{\"a\"\r\n4;x=1\r\n: 2}\r\n0\r\n\r\n",
        )
        .unwrap();
        assert_eq!(r.json, serde_json::json!({"a": 2}));
        let r = parse_reply(
            b"HTTP/1.1 302 Found\r\nLocation: https://pi:3443/signalk\r\nContent-Length: 0\r\n\r\n",
        )
        .unwrap();
        assert_eq!(r.location.as_deref(), Some("https://pi:3443/signalk"));
        // Not HTTP (TLS bytes, or nothing), or the head cut short.
        assert_eq!(parse_reply(b"\x15\x03\x01\x00\x02\x02\x46"), None);
        assert_eq!(parse_reply(b""), None);
        assert_eq!(parse_reply(b"HTTP/1.1 200 OK\r\nContent-"), None);
    }

    #[test]
    fn ports_come_from_urls() {
        assert_eq!(
            url_port("wss://pi.local:3443/signalk/v1/stream"),
            Some((true, 3443))
        );
        assert_eq!(url_port("https://pi/signalk"), Some((true, 443)));
        assert_eq!(url_port("ws://[fe80::1]:3000/x"), Some((false, 3000)));
        assert_eq!(url_port("ws://[fe80::1]/x"), Some((false, 80)));
        assert_eq!(url_port("ftp://pi:21"), None);
        assert_eq!(url_port("wss://pi:99999/"), None);
    }

    proptest! {
        // Hard rule 5: the server's bytes never make it panic.
        #[test]
        fn any_reply_is_safe(data in proptest::collection::vec(any::<u8>(), 0..512)) {
            let _ = parse_reply(&data);
            let _ = dechunk(&data);
        }

        #[test]
        fn any_chunked_reply_is_safe(body in "[0-9a-fA-F;\\r\\n x]{0,200}") {
            let mut data = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
            data.extend_from_slice(body.as_bytes());
            let _ = parse_reply(&data);
        }

        #[test]
        fn any_url_is_safe(url in "\\PC{0,60}") {
            let _ = url_port(&url);
        }
    }

    /// A TLS server with a certificate of its own, for one connection at a time; its
    /// fingerprint.
    async fn tls_server(reply: &'static [u8]) -> (u16, String) {
        let cert = rcgen::generate_simple_self_signed(vec!["localhost".to_string()]).unwrap();
        let der = cert.cert.der().clone();
        let fp = fingerprint(der.as_ref());
        let key = rustls::pki_types::PrivateKeyDer::Pkcs8(cert.signing_key.serialize_der().into());
        let config = rustls::ServerConfig::builder_with_provider(provider())
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![der], key)
            .unwrap();
        let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                let acceptor = acceptor.clone();
                tokio::spawn(async move {
                    if let Ok(mut tls) = acceptor.accept(tcp).await {
                        let mut buf = [0u8; 2048];
                        let _ = tls.read(&mut buf).await;
                        let _ = tls.write_all(reply).await;
                        let _ = tls.shutdown().await;
                    }
                });
            }
        });
        (port, fp)
    }

    #[tokio::test]
    async fn the_first_certificate_is_trusted_and_a_different_one_is_not() {
        let reply = b"HTTP/1.1 200 OK\r\nContent-Length: 15\r\n\r\n{\"endpoints\":1}";
        let (port, fp) = tls_server(reply).await;
        let ep = Endpoint {
            host: "localhost".into(),
            port,
            tls: true,
        };
        // First use: trusted, and its fingerprint handed back to keep.
        let (r, seen) = call(&ep, None, "GET", "/signalk", None).await.unwrap();
        assert_eq!(r.json["endpoints"], 1);
        assert_eq!(seen.as_deref(), Some(fp.as_str()));
        // The same one again.
        assert!(call(&ep, Some(&fp), "GET", "/signalk", None).await.is_ok());
        // Another server (a new certificate) where the old one was: stopped, and its
        // fingerprint said, to trust if the user says so.
        let (other, new_fp) = tls_server(reply).await;
        let moved = Endpoint {
            port: other,
            ..ep.clone()
        };
        assert_eq!(
            call(&moved, Some(&fp), "GET", "/signalk", None)
                .await
                .unwrap_err(),
            Fail::CertChanged(new_fp)
        );
        // Plain words to a TLS server aren't an HTTP reply.
        let plain = Endpoint { tls: false, ..ep };
        assert!(matches!(
            call(&plain, None, "GET", "/signalk", None).await,
            Err(Fail::NotHttp | Fail::Io(_))
        ));
    }
}
