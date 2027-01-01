//! `server`: answer HTTP requests (decision 34). A handler is a plain
//! function from a request record to a reply, so it's tested with specs
//! like any other; `server.listen` runs it for each request that comes.
//!
//! The rules are the same on every target (Node's `http` and Dart's
//! `HttpServer` follow them):
//!
//! - The request is `{method, path, query, headers, body}`: `query` and
//!   `headers` are records of text, header names in lower case.
//! - The handler gives text (200, `text/plain`), a reply made with
//!   `server.text`, `server.html`, `server.json`, `server.response` or
//!   `server.file`, `nil` (404), or any other value, sent as JSON.
//! - An error the handler throws is printed and answered with what
//!   `onError` gives, or a plain 500, and the server goes on.
//!
//! Natively it's HTTP/1.1 on `std::net`, a request at a time, each
//! connection closed after its reply.

use crate::modules::{json_parse, json_stringify};
use crate::value::*;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::rc::Rc;

fn field(v: &V, k: &str) -> V {
    match v {
        V::Rec(r) => r.borrow().iter().find(|(n, _)| n.as_ref() == k).map(|(_, x)| x.clone()).unwrap_or(V::Nil),
        _ => V::Nil,
    }
}

/// The path of a request as it was sent (encoded), from its first line.
fn sent_path(buf: &[u8]) -> String {
    let line = buf.split(|&b| b == b'\n').next().unwrap_or(&[]);
    let target = String::from_utf8_lossy(line).split(' ').nth(1).unwrap_or("/").to_string();
    target.split('?').next().unwrap_or("/").to_string()
}

/// server.listen(port, {"GET /users/:id": f, "/health": g}): the first route
/// whose path matches the request's (each part decoded once) and whose
/// method is the request's (none: any) answers, given the request with its
/// parts as `params`. A path only other methods take is a 405 (with Allow);
/// none, a 404.
fn by_table(table: &V, req: V, raw: &str) -> R {
    let V::Rec(t) = table else { return Ok(V::Nil) };
    let method = text_of(&field(&req, "method"));
    let mut allowed: Vec<String> = Vec::new();
    let routes: Vec<(Rc<str>, V)> = t.borrow().to_vec();
    for (key, f) in routes {
        let key = key.trim();
        let (want, pattern) = match key.split_once(char::is_whitespace) {
            Some((m, p)) if m.chars().all(|c| c.is_ascii_alphabetic()) => (Some(m.to_ascii_uppercase()), p.trim()),
            _ => (None, key),
        };
        let Some(params) = route(pattern, raw) else { continue };
        if let Some(w) = &want {
            if *w != method && !(w == "GET" && method == "HEAD") {
                if !allowed.contains(w) {
                    allowed.push(w.clone());
                }
                continue;
            }
        }
        if let V::Rec(r) = &req {
            r.borrow_mut().push((Rc::from("params"), dyn_rec(params.into_iter().map(|(k, v)| (k, s(&v))).collect())));
        }
        return call(&f, vec![req]);
    }
    if !allowed.is_empty() {
        return Ok(rec(vec![("status", V::Int(405)), ("headers", rec(vec![("allow", s(&allowed.join(", ")))])), ("body", s("Method not allowed"))]));
    }
    Ok(V::Nil)
}

pub(crate) fn dyn_rec(fields: Vec<(String, V)>) -> V {
    V::Rec(Rc::new(std::cell::RefCell::new(fields.into_iter().map(|(k, v)| (Rc::from(k.as_str()), v)).collect())))
}

fn text_of(v: &V) -> String {
    match v {
        V::Str(t) => t.to_string(),
        other => show(other),
    }
}

/// A reply: `{status, headers, body}` (what the helpers make).
pub fn reply(status: i64, body: String, content_type: &str) -> V {
    rec(vec![("status", V::Int(status)), ("headers", dyn_rec(vec![("content-type".into(), s(content_type))])), ("body", string(body))])
}

fn status_arg(a: &[V], i: usize, default: i64) -> i64 {
    match a.get(i) {
        Some(V::Int(n)) => *n,
        Some(V::Float(f)) => *f as i64,
        _ => default,
    }
}

/// What a file is, by its extension.
pub fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "txt" | "md" => "text/plain; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "wasm" => "application/wasm",
        "mp4" => "video/mp4",
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// `server.route("/users/:id", "/users/42")` → `{id: "42"}`; nil if it doesn't match.
/// A last `*` takes the rest: `/files/*` gives `{"*": "a/b.txt"}`.
pub fn route(pattern: &str, path: &str) -> Option<Vec<(String, String)>> {
    let path = path.split('?').next().unwrap_or(path);
    let ps: Vec<&str> = pattern.trim_matches('/').split('/').collect();
    let xs: Vec<&str> = path.trim_matches('/').split('/').collect();
    let mut out = Vec::new();
    for (i, p) in ps.iter().enumerate() {
        if *p == "*" && i == ps.len() - 1 {
            out.push(("*".to_string(), xs.get(i..).map(|r| r.join("/")).unwrap_or_default()));
            return Some(out);
        }
        let x = xs.get(i)?;
        if let Some(name) = p.strip_prefix(':') {
            if x.is_empty() {
                return None;
            }
            out.push((name.to_string(), decode(x)));
        } else if p != x {
            return None;
        }
    }
    (ps.len() == xs.len()).then_some(out)
}

/// `%20` and `+` in a URL part.
pub fn decode(t: &str) -> String {
    let b = t.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    Ok(n) => {
                        out.push(n);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The reply a handler's result stands for: (status, headers, body).
pub fn to_reply(v: &V) -> (i64, Vec<(String, String)>, Vec<u8>) {
    match v {
        V::Nil => (404, vec![("content-type".into(), "text/plain; charset=utf-8".into())], b"Not found".to_vec()),
        V::Str(t) => (200, vec![("content-type".into(), "text/plain; charset=utf-8".into())], t.as_bytes().to_vec()),
        // (durable.connect's reply, to a request that isn't a WebSocket's.)
        V::Rec(_) if !matches!(field(v, "__connect"), V::Nil) => (426, vec![("content-type".into(), "text/plain; charset=utf-8".into())], b"This address is a WebSocket".to_vec()),
        // A reply record (from server.text, html, json, response or file) has
        // exactly a whole-number status, headers and a body; any other record,
        // such as {"status": "ok"}, is data, sent as JSON.
        V::Rec(r) if r.borrow().len() == 3 && matches!(field(v, "status"), V::Int(_)) && matches!(field(v, "headers"), V::Rec(_)) && r.borrow().iter().any(|(k, _)| &**k == "body") => {
            let status = match field(v, "status") {
                V::Int(n) => n,
                V::Float(f) => f as i64,
                _ => 200,
            };
            let mut headers = Vec::new();
            if let V::Rec(h) = field(v, "headers") {
                for (k, x) in h.borrow().iter() {
                    headers.push((k.to_ascii_lowercase(), text_of(x)));
                }
            }
            let body = match field(v, "body") {
                V::Nil => Vec::new(),
                V::Str(t) => t.as_bytes().to_vec(),
                // A file's bytes, as a list of numbers.
                V::List(xs) => xs.to_vec().iter().map(|x| if let V::Int(n) = x { *n as u8 } else { 0 }).collect(),
                other => {
                    if !headers.iter().any(|(k, _)| k == "content-type") {
                        headers.push(("content-type".into(), "application/json".into()));
                    }
                    json_stringify(&other).into_bytes()
                }
            };
            (status, headers, body)
        }
        other => (200, vec![("content-type".into(), "application/json".into())], json_stringify(other).into_bytes()),
    }
}

fn reason(status: i64) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        422 => "Unprocessable Entity",
        500 => "Internal Server Error",
        _ => "",
    }
}

/// The most a request's body may be unless `server.listen` says otherwise
/// (`"maxBody"`): 64 MB.
pub const MAX_BODY: usize = 64 << 20;

/// Why a request isn't answered by the handler.
#[derive(Debug, PartialEq)]
pub enum Refused {
    /// Not HTTP: a 400.
    Bad,
    /// A body past the limit: a 413.
    TooLarge,
}

/// What a connection has sent so far: a whole request (and how many bytes
/// it took), nothing yet (`Ok(None)`), or something that isn't HTTP.
pub fn parse_request(buf: &[u8]) -> Result<Option<(V, usize)>, ()> {
    parse_request_within(buf, MAX_BODY).map_err(|_| ())
}

/// parse_request with a limit on the body: a larger one is refused as soon
/// as its length is known, before it's read.
pub fn parse_request_within(buf: &[u8], max_body: usize) -> Result<Option<(V, usize)>, Refused> {
    let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") else {
        // Headers larger than this aren't a request we answer.
        return if buf.len() > 64 << 10 { Err(Refused::Bad) } else { Ok(None) };
    };
    let head = String::from_utf8_lossy(&buf[..end]);
    let mut lines = head.split("\r\n");
    let mut parts = lines.next().ok_or(Refused::Bad)?.split_whitespace();
    let method = parts.next().ok_or(Refused::Bad)?.to_string();
    let target = parts.next().ok_or(Refused::Bad)?.to_string();
    let mut headers = Vec::new();
    let mut length = 0usize;
    for h in lines {
        if let Some((k, v)) = h.split_once(':') {
            let k = k.trim().to_ascii_lowercase();
            if k == "content-length" {
                length = v.trim().parse().map_err(|_| Refused::Bad)?;
            }
            headers.push((k, s(v.trim())));
        }
    }
    if length > max_body {
        return Err(Refused::TooLarge);
    }
    let start = end + 4;
    if buf.len() < start + length {
        return Ok(None);
    }
    let body = &buf[start..start + length];
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let query: Vec<(String, V)> = query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (decode(k), s(&decode(v)))
        })
        .collect();
    let req = rec(vec![
        ("method", s(&method)),
        ("path", s(&decode(path))),
        ("query", dyn_rec(query)),
        ("headers", dyn_rec(headers)),
        // The body as text, and its exact bytes (an upload, a picture).
        ("body", string(String::from_utf8_lossy(body).into_owned())),
        ("bytes", crate::value::byte_list(&body)),
    ]);
    Ok(Some((req, start + length)))
}

/// A client's connection: plain, or HTTPS (TLS) when the server has a
/// certificate. Both are read without blocking, so a slow handshake holds
/// up no one.
enum Conn {
    Plain(TcpStream),
    #[cfg(feature = "tls")]
    Tls(Box<TlsConn>),
}

#[cfg(feature = "tls")]
struct TlsConn {
    conn: rustls::ServerConnection,
    sock: TcpStream,
}

#[cfg(feature = "tls")]
impl TlsConn {
    /// Send what TLS has to send (handshake messages, sealed data), waiting
    /// for the network when the client is slow to take it.
    fn flush_tls(&mut self) -> std::io::Result<()> {
        let until = std::time::Instant::now() + REQUEST_TIME;
        while self.conn.wants_write() {
            match self.conn.write_tls(&mut self.sock) {
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && std::time::Instant::now() < until => {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
}

impl Conn {
    fn tcp(&self) -> &TcpStream {
        match self {
            Conn::Plain(s) => s,
            #[cfg(feature = "tls")]
            Conn::Tls(t) => &t.sock,
        }
    }
    fn set_nonblocking(&self, on: bool) -> std::io::Result<()> {
        self.tcp().set_nonblocking(on)
    }
    fn set_write_timeout(&self, t: Option<std::time::Duration>) -> std::io::Result<()> {
        self.tcp().set_write_timeout(t)
    }
}

impl Read for Conn {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Conn::Plain(s) => s.read(buf),
            #[cfg(feature = "tls")]
            Conn::Tls(t) => loop {
                // What has arrived and been opened already.
                match t.conn.reader().read(buf) {
                    Ok(n) => return Ok(n),
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(e) => return Err(e),
                }
                match t.conn.read_tls(&mut t.sock) {
                    Ok(0) => return Ok(0),
                    Ok(_) => {
                        t.conn.process_new_packets().map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
                        t.flush_tls()?;
                    }
                    Err(e) => return Err(e),
                }
            },
        }
    }
}

impl Write for Conn {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            Conn::Plain(s) => s.write(buf),
            #[cfg(feature = "tls")]
            Conn::Tls(t) => {
                t.conn.writer().write_all(buf)?;
                t.flush_tls()?;
                Ok(buf.len())
            }
        }
    }
    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Conn::Plain(s) => s.flush(),
            #[cfg(feature = "tls")]
            Conn::Tls(t) => t.flush_tls(),
        }
    }
}

/// The certificate and key for HTTPS, from PEM files.
#[cfg(feature = "tls")]
fn tls_config(cert: &str, key: &str) -> Result<std::sync::Arc<rustls::ServerConfig>, String> {
    use rustls::pki_types::pem::PemObject;
    use rustls::pki_types::{CertificateDer, PrivateKeyDer};
    let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_file_iter(cert)
        .map_err(|e| format!("can't read the certificate {}: {}", cert, e))?
        .collect::<Result<_, _>>()
        .map_err(|e| format!("can't read the certificate {}: {}", cert, e))?;
    if certs.is_empty() {
        return Err(format!("there's no certificate in {}", cert));
    }
    let key = PrivateKeyDer::from_pem_file(key).map_err(|e| format!("can't read the key {}: {}", key, e))?;
    let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
    let cfg = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|e| format!("the certificate and key don't go together: {}", e))?;
    Ok(std::sync::Arc::new(cfg))
}

/// A connection whose request is still arriving. Each is read when it has
/// something, so a slow or silent one holds up no other.
struct Pending {
    stream: Conn,
    buf: Vec<u8>,
    since: std::time::Instant,
}

/// How long a connection may take to send its request.
const REQUEST_TIME: std::time::Duration = std::time::Duration::from_secs(30);

fn write_reply(stream: &mut Conn, method: &str, (status, headers, body): (i64, Vec<(String, String)>, Vec<u8>)) {
    let mut head = format!("HTTP/1.1 {} {}\r\n", status, reason(status));
    for (k, v) in &headers {
        head.push_str(&format!("{}: {}\r\n", k, v));
    }
    head.push_str(&format!("content-length: {}\r\nconnection: close\r\n\r\n", body.len()));
    let _ = stream.write_all(head.as_bytes());
    if method != "HEAD" {
        let _ = stream.write_all(&body);
    }
    let _ = stream.flush();
}

// ---------- WebSockets ----------
// `server.listen(port, handler, live)`: a request that asks to upgrade
// becomes a socket kept open; `live` gets {kind: "open" | "message" |
// "close", id, path, text} and text it gives back goes to that socket.
// `server.send(id, text)`, `server.broadcast(text)` and `server.close(id)`
// work from anywhere in the program (an HTTP handler too).

struct Socket {
    id: i64,
    path: String,
    stream: Conn,
    /// Bytes read but not yet a whole frame.
    pending: Vec<u8>,
    /// A message in parts (continuation frames) so far.
    parts: Vec<u8>,
    closed: bool,
    /// What it tells: `server.listen`'s `live`, or a durable object's.
    live: V,
}

thread_local! {
    static SOCKETS: std::cell::RefCell<Vec<Socket>> = const { std::cell::RefCell::new(Vec::new()) };
    static NEXT_ID: std::cell::Cell<i64> = const { std::cell::Cell::new(1) };
}

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut msg = data.to_vec();
    let bits = (data.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 20];
    for (i, x) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&x.to_be_bytes());
    }
    out
}

/// The answer to a WebSocket key (RFC 6455).
pub fn accept_key(key: &str) -> String {
    crate::modules::encode(&sha1(format!("{}258EAFA5-E914-47DA-95CA-C5AB0DC85B11", key.trim()).as_bytes()), "base64")
}

/// A frame from the server: not masked.
pub fn frame(opcode: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![0x80 | opcode];
    let n = payload.len();
    if n < 126 {
        out.push(n as u8);
    } else if n < 65536 {
        out.push(126);
        out.extend_from_slice(&(n as u16).to_be_bytes());
    } else {
        out.push(127);
        out.extend_from_slice(&(n as u64).to_be_bytes());
    }
    out.extend_from_slice(payload);
    out
}

/// One whole frame at the start of `buf`: (fin, opcode, payload, its length in buf).
pub fn parse_frame(buf: &[u8]) -> Option<(bool, u8, Vec<u8>, usize)> {
    if buf.len() < 2 {
        return None;
    }
    let fin = buf[0] & 0x80 != 0;
    let opcode = buf[0] & 0x0f;
    let masked = buf[1] & 0x80 != 0;
    let mut n = (buf[1] & 0x7f) as usize;
    let mut at = 2;
    if n == 126 {
        if buf.len() < 4 {
            return None;
        }
        n = u16::from_be_bytes([buf[2], buf[3]]) as usize;
        at = 4;
    } else if n == 127 {
        if buf.len() < 10 {
            return None;
        }
        n = u64::from_be_bytes(buf[2..10].try_into().ok()?) as usize;
        at = 10;
    }
    let mask = if masked {
        if buf.len() < at + 4 {
            return None;
        }
        let m = [buf[at], buf[at + 1], buf[at + 2], buf[at + 3]];
        at += 4;
        Some(m)
    } else {
        None
    };
    if buf.len() < at + n {
        return None;
    }
    let mut payload = buf[at..at + n].to_vec();
    if let Some(m) = mask {
        for (i, b) in payload.iter_mut().enumerate() {
            *b ^= m[i % 4];
        }
    }
    Some((fin, opcode, payload, at + n))
}

fn send_to(id: i64, text: &str) -> bool {
    SOCKETS.with(|ss| {
        let mut ss = ss.borrow_mut();
        match ss.iter_mut().find(|s| s.id == id && !s.closed) {
            Some(s) => {
                if s.stream.write_all(&frame(1, text.as_bytes())).is_err() {
                    s.closed = true;
                    false
                } else {
                    true
                }
            }
            None => false,
        }
    })
}

fn live_event(live: &V, kind: &str, id: i64, path: &str, text: &str) -> R {
    if matches!(live, V::Nil) {
        return Ok(V::Nil);
    }
    let ev = rec(vec![("kind", s(kind)), ("id", V::Int(id)), ("path", s(path)), ("text", s(text))]);
    match call(live, vec![ev]) {
        Ok(V::Str(reply)) if kind == "message" => {
            send_to(id, &reply);
            Ok(V::Nil)
        }
        Ok(_) => Ok(V::Nil),
        Err(Ctl::Panic(msg)) => {
            write_err(&format!("error in the socket handler: {}\n", msg));
            Ok(V::Nil)
        }
        Err(Ctl::Thrown(v)) => {
            write_err(&format!("error in the socket handler: {}\n", show(&v)));
            Ok(V::Nil)
        }
        Err(other) => Err(other),
    }
}

/// A request to upgrade, granted: the socket stays open and tells `live`.
fn open_socket(mut stream: Conn, key: &str, path: String, live: V) -> Result<(), Ctl> {
    let head = format!(
        "HTTP/1.1 101 Switching Protocols\r\nupgrade: websocket\r\nconnection: Upgrade\r\nsec-websocket-accept: {}\r\n\r\n",
        accept_key(key)
    );
    let _ = stream.set_nonblocking(false);
    if stream.write_all(head.as_bytes()).is_err() {
        return Ok(());
    }
    let _ = stream.set_nonblocking(true);
    let id = NEXT_ID.with(|n| {
        let id = n.get();
        n.set(id + 1);
        id
    });
    SOCKETS.with(|ss| ss.borrow_mut().push(Socket { id, path: path.clone(), stream, pending: Vec::new(), parts: Vec::new(), closed: false, live: live.clone() }));
    live_event(&live, "open", id, &path, "").map(|_| ())
}

/// Read what the open sockets have sent; run `live` for each message.
fn serve_sockets() -> Result<bool, Ctl> {
    let mut events: Vec<(V, &'static str, i64, String, String)> = Vec::new();
    let mut busy = false;
    SOCKETS.with(|ss| {
        let mut ss = ss.borrow_mut();
        for sk in ss.iter_mut() {
            let mut buf = [0u8; 16384];
            loop {
                match sk.stream.read(&mut buf) {
                    Ok(0) => {
                        sk.closed = true;
                        break;
                    }
                    Ok(n) => {
                        busy = true;
                        sk.pending.extend_from_slice(&buf[..n]);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_) => {
                        sk.closed = true;
                        break;
                    }
                }
            }
            while let Some((fin, op, payload, used)) = parse_frame(&sk.pending) {
                sk.pending.drain(..used);
                match op {
                    0 | 1 | 2 => {
                        sk.parts.extend_from_slice(&payload);
                        if fin {
                            let text = String::from_utf8_lossy(&std::mem::take(&mut sk.parts)).into_owned();
                            events.push((sk.live.clone(), "message", sk.id, sk.path.clone(), text));
                        }
                    }
                    8 => {
                        let _ = sk.stream.write_all(&frame(8, &[]));
                        sk.closed = true;
                    }
                    9 => {
                        let _ = sk.stream.write_all(&frame(10, &payload));
                    }
                    _ => {}
                }
            }
        }
        for sk in ss.iter().filter(|s| s.closed) {
            events.push((sk.live.clone(), "close", sk.id, sk.path.clone(), String::new()));
        }
        ss.retain(|s| !s.closed);
    });
    for (live, kind, id, path, text) in events {
        live_event(&live, kind, id, &path, &text)?;
    }
    Ok(busy)
}

/// What the reply depends on in a request: its method, and the part of the
/// body it asks for (`Range`, and `If-Range`: only if the file is the same).
#[derive(Clone)]
struct Ask {
    method: String,
    range: String,
    if_range: String,
    /// It asks to be a WebSocket: its key, and its path.
    socket: Option<(String, String)>,
    /// The request as the handler got it (for `onError`).
    req: V,
}

impl Ask {
    fn of(req: &V) -> Ask {
        let headers = field(req, "headers");
        let h = |k: &str| match field(&headers, k) {
            V::Nil => String::new(),
            v => text_of(&v),
        };
        let socket = h("upgrade").eq_ignore_ascii_case("websocket").then(|| (h("sec-websocket-key"), text_of(&field(req, "path"))));
        Ask { method: text_of(&field(req, "method")), range: h("range"), if_range: h("if-range"), socket, req: req.clone() }
    }
}

/// A `Range: bytes=a-b` the reply can give, for a body of `len` bytes: the
/// first and last byte, or `Err(())` when it starts past the end (a 416).
/// `None`: the whole body (no range, several ranges, or one it can't read).
pub fn byte_range(range: &str, len: usize) -> Option<Result<(usize, usize), ()>> {
    let spec = range.trim().strip_prefix("bytes=")?.trim();
    if spec.contains(',') {
        return None;
    }
    let (a, b) = spec.split_once('-')?;
    let (a, b) = (a.trim(), b.trim());
    if a.is_empty() {
        // The last n bytes.
        let n: usize = b.parse().ok()?;
        if n == 0 {
            return Some(Err(()));
        }
        return Some(Ok((len.saturating_sub(n), len.checked_sub(1)?)));
    }
    let first: usize = a.parse().ok()?;
    if first >= len {
        return Some(Err(()));
    }
    let last = if b.is_empty() { len - 1 } else { b.parse::<usize>().ok()?.min(len - 1) };
    if last < first {
        return None;
    }
    Some(Ok((first, last)))
}

/// A whole reply cut to the range the request asks for: a 206 with that
/// part, a 416 for a range past the end, or the reply as it was. An
/// `If-Range` that isn't the reply's ETag or Last-Modified gets it all.
pub fn ranged(ask_range: &str, if_range: &str, (status, mut headers, body): (i64, Vec<(String, String)>, Vec<u8>)) -> (i64, Vec<(String, String)>, Vec<u8>) {
    if status != 200 || ask_range.is_empty() || headers.iter().any(|(k, _)| k == "content-range" || k == "content-encoding") {
        return (status, headers, body);
    }
    if !if_range.is_empty() && !headers.iter().any(|(k, v)| (k == "etag" || k == "last-modified") && v == if_range) {
        return (status, headers, body);
    }
    match byte_range(ask_range, body.len()) {
        None => (status, headers, body),
        Some(Err(())) => {
            headers.retain(|(k, _)| k != "content-type");
            headers.push(("content-range".into(), format!("bytes */{}", body.len())));
            (416, headers, Vec::new())
        }
        Some(Ok((a, b))) => {
            headers.push(("content-range".into(), format!("bytes {}-{}/{}", a, b, body.len())));
            (206, headers, body[a..=b].to_vec())
        }
    }
}

/// server.file's headers: its type, and what a client that carries on a
/// download checks it by (an ETag of its size and time, Last-Modified).
fn file_headers(path: &str, len: usize) -> Vec<(String, V)> {
    let mut h = vec![("content-type".to_string(), s(content_type(path)))];
    if let Some(secs) = std::fs::metadata(path).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()) {
        h.push(("etag".into(), s(&format!("\"{:x}-{:x}\"", len, secs))));
        h.push(("last-modified".into(), s(&http_date(secs))));
    }
    h.push(("accept-ranges".into(), s("bytes")));
    h
}

/// A time as HTTP writes it: `Sun, 06 Nov 1994 08:49:37 GMT`.
pub fn http_date(secs: u64) -> String {
    let days = (secs / 86400) as i64;
    let (h, m, sec) = ((secs % 86400) / 3600, (secs % 3600) / 60, secs % 60);
    // Civil date from days since 1970 (Howard Hinnant's algorithm).
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if mo <= 2 { 1 } else { 0 };
    let wd = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][(days.rem_euclid(7)) as usize];
    let mn = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][(mo - 1) as usize];
    format!("{}, {:02} {} {} {:02}:{:02}:{:02} GMT", wd, d, mn, y, h, m, sec)
}

/// The reply to a request whose handler failed: what the server's `onError`
/// gives for it, or a plain 500. What went wrong is printed and told to the
/// program, never sent: it's not the client's to read.
fn failed(kind: &str, msg: &str, ask: &Ask, on_error: &V) -> (i64, Vec<(String, String)>, Vec<u8>) {
    write_err(&format!("error in the handler: {}\n", msg));
    if matches!(on_error, V::Nil) {
        tell_error(kind, msg);
        forget_trace();
    } else {
        let told = error_record(kind, msg);
        forget_trace();
        match call(on_error, vec![ask.req.clone(), told]) {
            Ok(V::Nil) => {}
            Ok(v) => {
                let (status, headers, body) = to_reply(&v);
                // (Given as text or data, with no status of its own.)
                return (if status == 200 { 500 } else { status }, headers, body);
            }
            Err(Ctl::Panic(m)) => write_err(&format!("error in the handler: {}\n", m)),
            Err(Ctl::Thrown(v)) => write_err(&format!("error in the handler: {}\n", show(&v))),
            Err(_) => {}
        }
        forget_trace();
    }
    (500, vec![("content-type".into(), "text/plain; charset=utf-8".into())], b"Internal Server Error".to_vec())
}

/// Write what a handler gave (or the reply to its error) to its client.
fn answer(mut stream: Conn, ask: &Ask, on_error: &V, out: R) -> Result<(), Ctl> {
    // `durable.connect`: the socket is the durable object's.
    if let (Ok(v), Some((key, path))) = (&out, &ask.socket) {
        let live = field(v, "__connect");
        if !matches!(live, V::Nil) {
            return open_socket(stream, key, path.clone(), live);
        }
    }
    let method = ask.method.as_str();
    let out = match out {
        Ok(v) => to_reply(&v),
        Err(Ctl::Panic(msg)) => failed("panic", &msg, ask, on_error),
        Err(Ctl::Thrown(v)) => failed("thrown", &message_of(&v), ask, on_error),
        Err(other) => return Err(other),
    };
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(30)));
    let out = if method == "GET" { ranged(&ask.range, &ask.if_range, out) } else { out };
    write_reply(&mut stream, method, out);
    Ok(())
}

/// `server.listen(port, handler, live?)`: answer requests (and keep
/// WebSockets open) until the program is stopped. In place of the port, a
/// record `{port, cert, key}` serves HTTPS with that certificate and key
/// (PEM files). Only this computer reaches it, unless `host` (or the HOST
/// variable) opens it up: `"0.0.0.0"` for every network.
fn listen(a: &[V]) -> R {
    let mut host = std::env::var("HOST").ok().filter(|h| !h.is_empty()).unwrap_or_else(|| "127.0.0.1".to_string());
    let mut max_body = MAX_BODY;
    let on_error = a.first().map(|o| field(o, "onError")).unwrap_or(V::Nil);
    let (port, cert, key) = match a.first() {
        Some(r @ V::Rec(_)) => {
            if let V::Str(h) = field(r, "host") {
                host = h.to_string();
            }
            match field(r, "maxBody") {
                V::Int(n) if n >= 0 => max_body = n as usize,
                V::Float(f) if f >= 0.0 => max_body = f as usize,
                _ => {}
            }
            let port = match field(r, "port") {
                V::Int(n) => n,
                V::Float(f) => f as i64,
                _ if !matches!(field(r, "cert"), V::Nil) => 443,
                _ => 8080,
            };
            let text = |k: &str| match field(r, k) {
                V::Nil => None,
                v => Some(text_of(&v)),
            };
            (port, text("cert"), text("key"))
        }
        _ => (status_arg(a, 0, 8080), None, None),
    };
    #[cfg(feature = "tls")]
    let tls = match (&cert, &key) {
        (Some(c), Some(k)) => match tls_config(c, k) {
            Ok(cfg) => Some(cfg),
            Err(e) => return panic(e),
        },
        (None, None) => None,
        _ => return panic("HTTPS needs both a cert and a key".to_string()),
    };
    #[cfg(not(feature = "tls"))]
    if cert.is_some() || key.is_some() {
        return panic("HTTPS isn't available in this build".to_string());
    }
    let handler = a.get(1).cloned().unwrap_or(V::Nil);
    let live = a.get(2).cloned().unwrap_or(V::Nil);
    let listener = match TcpListener::bind((host.as_str(), port as u16)) {
        Ok(l) => l,
        // The program ends here, as on Node and Dart: a timer or a schedule
        // would keep it running, serving nobody.
        Err(e) => {
            if let Err(e) = panic::<V>(format!("can't listen on port {}: {}", port, e)) {
                crate::value::report(e);
            }
            let _ = std::io::stdout().flush();
            std::process::exit(1);
        }
    };
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(port as u16);
    let scheme = if cert.is_some() { "https" } else { "http" };
    print(vec![s(&format!("Listening on {}://localhost:{}", scheme, port))])?;
    let _ = std::io::stdout().flush();
    let _ = listener.set_nonblocking(true);
    let mut pending: Vec<Pending> = Vec::new();
    let mut running: Vec<(crate::fiber::Turn, Conn, Ask)> = Vec::new();
    loop {
        let mut busy = serve_sockets()?;
        busy |= crate::modules::run_due();
        // New connections: kept until their request has arrived.
        loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    busy = true;
                    let _ = stream.set_nonblocking(true);
                    #[cfg(feature = "tls")]
                    let stream = match &tls {
                        Some(cfg) => match rustls::ServerConnection::new(cfg.clone()) {
                            Ok(conn) => Conn::Tls(Box::new(TlsConn { conn, sock: stream })),
                            Err(_) => continue,
                        },
                        None => Conn::Plain(stream),
                    };
                    #[cfg(not(feature = "tls"))]
                    let stream = Conn::Plain(stream);
                    pending.push(Pending { stream, buf: Vec::new(), since: std::time::Instant::now() });
                }
                Err(_) => break,
            }
        }
        let mut ready = Vec::new();
        let mut i = 0;
        while i < pending.len() {
            let p = &mut pending[i];
            let mut chunk = [0u8; 16384];
            let mut gone = false;
            loop {
                match p.stream.read(&mut chunk) {
                    Ok(0) => {
                        gone = true;
                        break;
                    }
                    Ok(n) => {
                        busy = true;
                        p.buf.extend_from_slice(&chunk[..n]);
                        // A big upload that keeps coming has time to finish.
                        p.since = std::time::Instant::now();
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_) => {
                        gone = true;
                        break;
                    }
                }
            }
            match parse_request_within(&p.buf, max_body) {
                Ok(Some((req, _))) => {
                    let raw = sent_path(&p.buf);
                    ready.push((pending.swap_remove(i), req, raw))
                }
                Ok(None) if !gone && p.since.elapsed() < REQUEST_TIME => i += 1,
                Ok(None) => {
                    pending.swap_remove(i);
                }
                Err(why) => {
                    let bad = pending.swap_remove(i);
                    let mut bad = bad;
                    let _ = bad.stream.set_nonblocking(false);
                    let (status, text) = match why {
                        Refused::Bad => (400, "Bad request".to_string()),
                        Refused::TooLarge => (413, format!("The request is larger than this server takes ({} bytes)", max_body)),
                    };
                    write_reply(&mut bad.stream, "GET", (status, vec![("content-type".into(), "text/plain; charset=utf-8".into()), ("connection".into(), "close".into())], text.into_bytes()));
                }
            }
        }
        for (conn, req, raw) in ready {
            let stream = conn.stream;
            let method = text_of(&field(&req, "method"));
            let headers = field(&req, "headers");
            let upgrade = text_of(&field(&headers, "upgrade")).eq_ignore_ascii_case("websocket");
            if upgrade && !matches!(live, V::Nil) {
                open_socket(stream, &text_of(&field(&headers, "sec-websocket-key")), text_of(&field(&req, "path")), live.clone())?;
                continue;
            }
            // The handler runs as a turn: an `async func` handler that waits
            // (`wait`, `http`) steps aside, and the loop goes on serving.
            let h = handler.clone();
            let ask = Ask::of(&req);
            let (turn, done) = crate::fiber::Turn::start(move || if matches!(h, V::Rec(_)) { by_table(&h, req, &raw) } else { call(&h, vec![req]) });
            match done {
                Some(out) => answer(stream, &ask, &on_error, out)?,
                None => running.push((turn, stream, ask)),
            }
        }
        let mut i = 0;
        while i < running.len() {
            match running[i].0.poll() {
                Some(out) => {
                    busy = true;
                    let (_, stream, ask) = running.swap_remove(i);
                    answer(stream, &ask, &on_error, out)?;
                }
                None => i += 1,
            }
        }
        if !busy {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
}

pub fn call_module(name: &str, a: &[V]) -> Option<R> {
    Some(match name {
        "listen" => listen(a),
        "text" => Ok(reply(status_arg(a, 1, 200), a.first().map(text_of).unwrap_or_default(), "text/plain; charset=utf-8")),
        "html" => Ok(reply(status_arg(a, 1, 200), a.first().map(text_of).unwrap_or_default(), "text/html; charset=utf-8")),
        "json" => Ok(reply(status_arg(a, 1, 200), json_stringify(a.first().unwrap_or(&V::Nil)), "application/json")),
        "response" => {
            let mut headers = vec![];
            if let Some(V::Rec(h)) = a.get(2) {
                for (k, v) in h.borrow().iter() {
                    headers.push((k.to_string(), s(&text_of(v))));
                }
            }
            Ok(rec(vec![("status", V::Int(status_arg(a, 0, 200))), ("headers", dyn_rec(headers)), ("body", a.get(1).cloned().unwrap_or(V::Nil))]))
        }
        // (Only a Cloudflare Worker has a site behind it.)
        "pass" => Ok(V::Nil),
        "file" => {
            let path = a.first().map(text_of).unwrap_or_default();
            Ok(match std::fs::read(&path) {
                Ok(bytes) if !path.split('/').any(|p| p == "..") => rec(vec![
                    ("status", V::Int(200)),
                    ("headers", dyn_rec(file_headers(&path, bytes.len()))),
                    ("body", crate::value::byte_list(&bytes)),
                ]),
                _ => V::Nil,
            })
        }
        // server.page's files, built into the program: the one a GET asks for,
        // index.html for "/" and for a path with no file of its own (a
        // screen's path), or nil (for the program's own routes).
        "_page" => {
            let (files, req) = (a.first().cloned().unwrap_or(V::Nil), a.get(1).cloned().unwrap_or(V::Nil));
            let method = text_of(&field(&req, "method"));
            if method != "GET" && method != "HEAD" {
                return Some(Ok(V::Nil));
            }
            let path = text_of(&field(&req, "path")).trim_start_matches('/').to_string();
            let has = |k: &str| !matches!(field(&files, k), V::Nil);
            let key = if path.is_empty() {
                Some("index.html".to_string())
            } else if has(&path) {
                Some(path.clone())
            } else if path.rsplit('/').next().unwrap_or("").contains('.') {
                None
            } else {
                Some("index.html".to_string())
            };
            Ok(match key.filter(|k| has(k)) {
                Some(k) => match crate::modules::from_b64(&field(&files, &k)) {
                    Some(bytes) => rec(vec![
                        ("status", V::Int(200)),
                        ("headers", dyn_rec(vec![("content-type".into(), s(content_type(&k)))])),
                        ("body", crate::value::byte_list(&bytes)),
                    ]),
                    None => V::Nil,
                },
                None => V::Nil,
            })
        }
        "route" => Ok(match route(&a.first().map(text_of).unwrap_or_default(), &a.get(1).map(text_of).unwrap_or_default()) {
            Some(params) => dyn_rec(params.into_iter().map(|(k, v)| (k, s(&v))).collect()),
            None => V::Nil,
        }),
        "parseJson" => Ok(json_parse(&a.first().map(text_of).unwrap_or_default())),
        "send" => Ok(V::Bool(send_to(match a.first() { Some(V::Int(n)) => *n, Some(V::Float(f)) => *f as i64, _ => -1 }, &a.get(1).map(text_of).unwrap_or_default()))),
        "broadcast" => {
            let text = a.first().map(text_of).unwrap_or_default();
            let ids: Vec<i64> = SOCKETS.with(|ss| ss.borrow().iter().filter(|s| !s.closed).map(|s| s.id).collect());
            Ok(V::Int(ids.into_iter().filter(|id| send_to(*id, &text)).count() as i64))
        }
        "close" => {
            let id = match a.first() { Some(V::Int(n)) => *n, Some(V::Float(f)) => *f as i64, _ => -1 };
            Ok(V::Bool(SOCKETS.with(|ss| {
                let mut ss = ss.borrow_mut();
                match ss.iter_mut().find(|s| s.id == id && !s.closed) {
                    Some(sk) => {
                        let _ = sk.stream.write_all(&frame(8, &[]));
                        sk.closed = true;
                        true
                    }
                    None => false,
                }
            })))
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn ranges_cut_a_reply() {
        let whole = || (200, vec![("etag".to_string(), "\"a\"".to_string())], b"0123456789".to_vec());
        assert_eq!(super::ranged("bytes=2-4", "", whole()).2, b"234");
        assert_eq!(super::ranged("bytes=7-", "", whole()).0, 206);
        assert_eq!(super::ranged("bytes=7-", "", whole()).2, b"789");
        assert_eq!(super::ranged("bytes=-3", "", whole()).2, b"789");
        assert_eq!(super::ranged("bytes=10-", "", whole()).0, 416);
        // A changed file: all of it again.
        assert_eq!(super::ranged("bytes=2-", "\"b\"", whole()).0, 200);
        assert_eq!(super::ranged("bytes=2-", "\"a\"", whole()).0, 206);
        assert_eq!(super::ranged("bytes=0-1,4-5", "", whole()).0, 200);
        assert_eq!(super::http_date(784111777), "Sun, 06 Nov 1994 08:49:37 GMT");
    }

    use super::*;

    #[test]
    fn routes_match_and_take_parameters() {
        assert_eq!(route("/users/:id", "/users/42"), Some(vec![("id".into(), "42".into())]));
        assert_eq!(route("/users/:id", "/users/42/posts"), None);
        assert_eq!(route("/users/:id", "/users/"), None);
        assert_eq!(route("/", "/"), Some(vec![]));
        assert_eq!(route("/files/*", "/files/a/b.txt"), Some(vec![("*".into(), "a/b.txt".into())]));
        assert_eq!(route("/a/:x", "/a/hello%20there?x=1"), Some(vec![("x".into(), "hello there".into())]));
        assert_eq!(decode("a+b%2Fc%"), "a b/c%");
    }

    #[test]
    fn requests_arrive_in_pieces() {
        let whole = b"POST /a%20b?x=1 HTTP/1.1\r\nHost: h\r\nContent-Length: 5\r\n\r\nhello";
        for cut in [0, 10, 40, whole.len() - 1] {
            assert!(matches!(parse_request(&whole[..cut]), Ok(None)), "{}", cut);
        }
        let (req, used) = parse_request(whole).unwrap().unwrap();
        assert_eq!(used, whole.len());
        assert_eq!(text_of(&field(&req, "path")), "/a b");
        assert_eq!(text_of(&field(&req, "body")), "hello");
        assert_eq!(text_of(&field(&field(&req, "query"), "x")), "1");
        assert!(parse_request(b"\r\n\r\n").is_err());
        assert!(matches!(parse_request_within(b"POST / HTTP/1.1\r\ncontent-length: 11\r\n\r\n", 10), Err(Refused::TooLarge)));
        assert!(parse_request(b"GET / HTTP/1.1\r\ncontent-length: x\r\n\r\n").is_err());
    }

    #[test]
    fn websocket_handshake_and_frames() {
        // The example from RFC 6455.
        assert_eq!(accept_key("dGhlIHNhbXBsZSBub25jZQ=="), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
        let f = frame(1, b"hi");
        assert_eq!(f, vec![0x81, 2, b'h', b'i']);
        // A masked frame from a client.
        let mask = [1u8, 2, 3, 4];
        let mut c = vec![0x81, 0x80 | 5];
        c.extend_from_slice(&mask);
        c.extend(b"hello".iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        assert_eq!(parse_frame(&c), Some((true, 1, b"hello".to_vec(), c.len())));
        assert_eq!(parse_frame(&c[..4]), None);
        let long = frame(1, &vec![b'x'; 300]);
        assert_eq!(parse_frame(&long).unwrap().2.len(), 300);
    }

    #[test]
    fn replies_from_what_handlers_give() {
        assert_eq!(to_reply(&V::Nil).0, 404);
        let (st, h, b) = to_reply(&s("hi"));
        assert_eq!((st, b), (200, b"hi".to_vec()));
        assert!(h[0].1.starts_with("text/plain"));
        let (st, h, b) = to_reply(&rec(vec![("a", V::Int(1))]));
        assert_eq!((st, h[0].1.as_str(), b), (200, "application/json", b"{\"a\":1}".to_vec()));
        let (st, _, b) = to_reply(&reply(201, "made".into(), "text/plain"));
        assert_eq!((st, b), (201, b"made".to_vec()));
    }
}
