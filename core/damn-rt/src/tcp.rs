//! `tcp`: a connection to another program ("host:port", or a Unix socket
//! as "unix:/path") that sends and receives bytes, for clients of services
//! such as memcached. `startTls` turns an open connection into TLS, with a
//! certificate of its own (a device's pairing). Each call waits for its
//! answer, as the rest of the native target does.

use crate::value::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

/// A plain connection: TCP, or a Unix socket.
trait Pipe: Read + Write + Send {
    fn wait_for(&self, d: Duration);
}

impl Pipe for TcpStream {
    fn wait_for(&self, d: Duration) {
        let _ = self.set_read_timeout(Some(d));
    }
}

#[cfg(unix)]
impl Pipe for std::os::unix::net::UnixStream {
    fn wait_for(&self, d: Duration) {
        let _ = self.set_read_timeout(Some(d));
    }
}

enum Conn {
    Plain(Box<dyn Pipe>),
    #[cfg(feature = "tls")]
    Tls(Box<rustls::StreamOwned<rustls::ClientConnection, Box<dyn Pipe>>>),
}

impl Conn {
    fn wait_for(&self, d: Duration) {
        match self {
            Conn::Plain(p) => p.wait_for(d),
            #[cfg(feature = "tls")]
            Conn::Tls(t) => t.sock.wait_for(d),
        }
    }
    fn io(&mut self) -> &mut dyn ReadWrite {
        match self {
            Conn::Plain(p) => p,
            #[cfg(feature = "tls")]
            Conn::Tls(t) => t.as_mut(),
        }
    }
}

trait ReadWrite: Read + Write {}
impl<T: Read + Write + ?Sized> ReadWrite for T {}

thread_local! {
    static CONNECTIONS: RefCell<HashMap<i64, Conn>> = RefCell::new(HashMap::new());
    static NEXT: Cell<i64> = const { Cell::new(1) };
    /// Connections `open` is still making, on threads of their own.
    static OPENING: RefCell<HashMap<i64, Opening>> = RefCell::new(HashMap::new());
}

/// A connection being made: where its thread puts it, or why there's none
/// ("unreachable", or "untrusted" when TLS failed), which stays.
enum Opening {
    Going(std::sync::mpsc::Receiver<Result<Conn, (&'static str, String)>>),
    Failed(&'static str),
}

fn next_id() -> i64 {
    NEXT.with(|n| n.replace(n.get() + 1))
}

fn int(v: Option<&V>) -> Option<i64> {
    match v {
        Some(V::Int(n)) => Some(*n),
        Some(V::Float(f)) => Some(*f as i64),
        _ => None,
    }
}

fn wait(v: Option<&V>) -> Duration {
    Duration::from_millis(int(v).unwrap_or(10_000).max(1) as u64)
}

fn connect(address: &str, timeout: Duration) -> Result<Box<dyn Pipe>, String> {
    if let Some(path) = address.strip_prefix("unix:") {
        #[cfg(unix)]
        return std::os::unix::net::UnixStream::connect(path).map(|s| Box::new(s) as Box<dyn Pipe>).map_err(|e| e.to_string());
        #[cfg(not(unix))]
        return Err(format!("{} is a Unix socket, which this system doesn't have", path));
    }
    let addrs = address.to_socket_addrs().map_err(|e| e.to_string())?;
    let mut last = "no address".to_string();
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, timeout) {
            Ok(s) => {
                let _ = s.set_nodelay(true);
                return Ok(Box::new(s));
            }
            Err(e) => last = e.to_string(),
        }
    }
    Err(last)
}

pub fn call(name: &str, a: &[V]) -> Option<R> {
    Some(Ok(match name {
        "connect" => {
            let address = a.first().map(show).unwrap_or_default();
            match connect(&address, wait(a.get(1))) {
                Ok(s) => {
                    let id = next_id();
                    CONNECTIONS.with(|c| c.borrow_mut().insert(id, Conn::Plain(s)));
                    V::Int(id)
                }
                Err(e) => {
                    write_err(&format!("tcp connect to {} failed: {}\n", address, e));
                    V::Nil
                }
            }
        }
        // The same without waiting: a thread connects (and does the TLS
        // handshake, when options for it are given), and `opened` says how
        // it went. A program that draws goes on meanwhile.
        "open" => {
            let address = a.first().map(show).unwrap_or_default();
            let timeout = wait(a.get(1));
            let tls = a.get(2).filter(|v| !v.is_nil()).map(TlsOptions::of);
            let id = next_id();
            let (done, state) = std::sync::mpsc::channel();
            let started = std::thread::Builder::new().spawn(move || {
                let made = match connect(&address, timeout) {
                    Err(e) => Err(("unreachable", format!("tcp connect to {} failed: {}\n", address, e))),
                    Ok(p) => match &tls {
                        None => Ok(Conn::Plain(p)),
                        Some(o) => start_tls(p, o, timeout).map_err(|e| ("untrusted", format!("tcp startTls failed: {}\n", e))),
                    },
                };
                let _ = done.send(made);
            });
            let state = if started.is_ok() { Opening::Going(state) } else { Opening::Failed("unreachable") };
            OPENING.with(|o| o.borrow_mut().insert(id, state));
            V::Int(id)
        }
        "opened" => {
            let id = int(a.first()).unwrap_or(0);
            if CONNECTIONS.with(|c| c.borrow().contains_key(&id)) {
                return Some(Ok(s("open")));
            }
            OPENING.with(|o| {
                let mut o = o.borrow_mut();
                let state = match o.get(&id) {
                    None => return s("closed"),
                    Some(Opening::Failed(why)) => return s(why),
                    Some(Opening::Going(r)) => r.try_recv(),
                };
                match state {
                    Err(std::sync::mpsc::TryRecvError::Empty) => s("connecting"),
                    Ok(Ok(conn)) => {
                        o.remove(&id);
                        CONNECTIONS.with(|c| c.borrow_mut().insert(id, conn));
                        s("open")
                    }
                    Ok(Err((why, text))) => {
                        write_err(&text);
                        o.insert(id, Opening::Failed(why));
                        s(why)
                    }
                    Err(_) => s("unreachable"),
                }
            })
        }
        "send" => {
            let id = int(a.first()).unwrap_or(0);
            let bytes: Vec<u8> = match a.get(1) {
                Some(V::List(l)) => l.borrow().iter().map(|v| int(Some(v)).unwrap_or(0) as u8).collect(),
                _ => Vec::new(),
            };
            V::Bool(CONNECTIONS.with(|c| match c.borrow_mut().get_mut(&id) {
                Some(s) => {
                    let io = s.io();
                    io.write_all(&bytes).and_then(|_| io.flush()).is_ok()
                }
                None => false,
            }))
        }
        "receive" => {
            let id = int(a.first()).unwrap_or(0);
            let timeout = wait(a.get(1));
            CONNECTIONS.with(|c| match c.borrow_mut().get_mut(&id) {
                Some(s) => {
                    s.wait_for(timeout);
                    let mut buf = vec![0u8; 65536];
                    match s.io().read(&mut buf) {
                        Ok(n) => list(buf[..n].iter().map(|b| V::Int(*b as i64)).collect()),
                        Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => V::Nil,
                        Err(e) => {
                            write_err(&format!("tcp receive failed: {}\n", e));
                            V::Nil
                        }
                    }
                }
                None => V::Nil,
            })
        }
        "startTls" => {
            let id = int(a.first()).unwrap_or(0);
            let opts = a.get(1).cloned().unwrap_or(V::Nil);
            let taken = CONNECTIONS.with(|c| c.borrow_mut().remove(&id));
            match taken {
                Some(Conn::Plain(p)) => match start_tls(p, &TlsOptions::of(&opts), Duration::from_secs(10)) {
                    Ok(t) => {
                        CONNECTIONS.with(|c| c.borrow_mut().insert(id, t));
                        V::Bool(true)
                    }
                    Err(e) => {
                        write_err(&format!("tcp startTls failed: {}\n", e));
                        V::Bool(false)
                    }
                },
                Some(other) => {
                    CONNECTIONS.with(|c| c.borrow_mut().insert(id, other));
                    V::Bool(false)
                }
                None => V::Bool(false),
            }
        }
        "close" => {
            let id = int(a.first()).unwrap_or(0);
            CONNECTIONS.with(|c| c.borrow_mut().remove(&id));
            OPENING.with(|o| o.borrow_mut().remove(&id));
            V::Nil
        }
        _ => return None,
    }))
}

fn v_field(v: &V, k: &str) -> Option<V> {
    match v {
        V::Rec(r) => r.borrow().iter().find(|(key, _)| key.as_ref() == k).map(|(_, v)| v.clone()),
        _ => None,
    }
}

fn text_field(v: &V, k: &str) -> Option<String> {
    match v {
        V::Rec(r) => r.borrow().iter().find(|(key, _)| key.as_ref() == k).map(|(_, v)| show(v)).filter(|t| !t.is_empty()),
        _ => None,
    }
}

/// What `startTls` was given, as text a thread can take.
struct TlsOptions {
    #[cfg_attr(not(feature = "tls"), allow(dead_code))]
    cert: Option<String>,
    #[cfg_attr(not(feature = "tls"), allow(dead_code))]
    key: Option<String>,
    #[cfg_attr(not(feature = "tls"), allow(dead_code))]
    host: Option<String>,
    #[cfg_attr(not(feature = "tls"), allow(dead_code))]
    verify: bool,
}

impl TlsOptions {
    fn of(v: &V) -> TlsOptions {
        TlsOptions {
            cert: text_field(v, "cert"),
            key: text_field(v, "key"),
            host: text_field(v, "host"),
            verify: matches!(v_field(v, "verify"), Some(V::Bool(true))),
        }
    }
}

/// TLS over an open connection, as a client: with a certificate of its own
/// when `cert` and `key` (PEM text) are given. A device's own certificate
/// (a phone's, made at pairing) is self-signed, so the other end's
/// certificate isn't checked against the web's authorities; its handshake
/// signatures still are.
#[cfg(feature = "tls")]
fn start_tls(sock: Box<dyn Pipe>, opts: &TlsOptions, timeout: Duration) -> Result<Conn, String> {
    use rustls::pki_types::pem::PemObject;
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName};
    let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
    let versions = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_protocol_versions(&[&rustls::version::TLS12, &rustls::version::TLS13])
        .map_err(|e| e.to_string())?;
    // `verify: true` (a public server, as wss:// is): its certificate is
    // checked against the web's authorities (and ELYSIUM_CA_FILE's) and
    // the host's name. Otherwise a device's own is taken as it is.
    let builder = if opts.verify {
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        if let Ok(path) = crate::setting("ELYSIUM_CA_FILE") {
            let certs: Vec<_> = CertificateDer::pem_file_iter(&path)
                .and_then(|i| i.collect::<Result<_, _>>())
                .map_err(|e| format!("can't read the certificate in ELYSIUM_CA_FILE ({}): {}", path, e))?;
            for c in certs {
                roots.add(c).map_err(|e| format!("the certificate in ELYSIUM_CA_FILE ({}) isn't usable: {}", path, e))?;
            }
        }
        if opts.host.is_none() {
            return Err("checking a certificate needs the server's name: give host".into());
        }
        versions.with_root_certificates(roots)
    } else {
        versions.dangerous().with_custom_certificate_verifier(std::sync::Arc::new(AnyCertificate(provider)))
    };
    let config = match (&opts.cert, &opts.key) {
        (Some(cert), Some(key)) => {
            let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(cert.as_bytes()).collect::<Result<_, _>>().map_err(|e| format!("its cert: {}", e))?;
            let key = PrivateKeyDer::from_pem_slice(key.as_bytes()).map_err(|e| format!("its key: {}", e))?;
            builder.with_client_auth_cert(certs, key).map_err(|e| e.to_string())?
        }
        _ => builder.with_no_client_auth(),
    };
    let name = match opts.host.clone() {
        Some(h) => ServerName::try_from(h).map_err(|e| e.to_string())?,
        None => ServerName::IpAddress(std::net::IpAddr::from([127, 0, 0, 1]).into()),
    };
    let conn = rustls::ClientConnection::new(std::sync::Arc::new(config), name).map_err(|e| e.to_string())?;
    // The handshake has a wait of its own: the last `receive`'s may have been
    // a glance (`tcp.receive(conn, 0)`).
    sock.wait_for(timeout);
    let mut t = rustls::StreamOwned::new(conn, sock);
    while t.conn.is_handshaking() {
        t.conn.complete_io(&mut t.sock).map_err(|e| e.to_string())?;
    }
    Ok(Conn::Tls(Box::new(t)))
}

#[cfg(not(feature = "tls"))]
fn start_tls(_sock: Box<dyn Pipe>, _opts: &TlsOptions, _timeout: Duration) -> Result<Conn, String> {
    Err("this program was built without TLS".into())
}

/// Takes any certificate the other end shows, and checks its signatures.
#[cfg(feature = "tls")]
#[derive(Debug)]
struct AnyCertificate(std::sync::Arc<rustls::crypto::CryptoProvider>);

#[cfg(feature = "tls")]
impl rustls::client::danger::ServerCertVerifier for AnyCertificate {
    fn verify_server_cert(
        &self,
        _end: &rustls::pki_types::CertificateDer<'_>,
        _middle: &[rustls::pki_types::CertificateDer<'_>],
        _name: &rustls::pki_types::ServerName<'_>,
        _ocsp: &[u8],
        _now: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}
