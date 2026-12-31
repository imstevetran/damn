//! `nav`: which screen an app shows, as a path ("/", "/house/3"), with a
//! history to go back through. A web page keeps it in its address (the
//! JavaScript runtime); here (a desktop, a phone's native UI, a test) it's
//! a list in memory.

use crate::value::*;
use std::cell::RefCell;
use std::rc::Rc;

thread_local! {
    static STACK: RefCell<Vec<String>> = RefCell::new(vec!["/".to_string()]);
    // The parts of the route drawn last (nav.at).
    static PARAMS: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
    // The section to scroll to (its anchor, and whether smoothly): kept until
    // a view with that anchor is drawn, or the screen changes.
    static SECTION: RefCell<Option<(String, bool)>> = const { RefCell::new(None) };
    // The section the address would hold (nav.section()).
    static SHOWN: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// "/pricing#plans": a screen and a section of it (a view with
/// anchor="plans"); "#plans": a section of this screen.
fn split(p: &str) -> (Option<String>, Option<String>) {
    let t = p.trim();
    match t.find('#') {
        None => (Some(t.to_string()), None),
        Some(i) => {
            let section = &t[i + 1..];
            ((i > 0).then(|| t[..i].to_string()), (!section.is_empty()).then(|| section.to_string()))
        }
    }
}

/// The section to scroll to, and whether smoothly, once the drawn tree holds
/// its anchor (`drawn` says whether it does): for the UI, after it has drawn.
pub fn take_section(drawn: impl Fn(&str) -> bool) -> Option<(String, bool)> {
    SECTION.with(|s| {
        let mut s = s.borrow_mut();
        if s.as_ref().is_some_and(|(name, _)| drawn(name)) { s.take() } else { None }
    })
}

fn seek(name: Option<String>, smooth: bool) {
    SECTION.with(|s| *s.borrow_mut() = name.map(|n| (n, smooth)));
}

/// "house/3" or "/house/3/" → "/house/3"; a full address stays as it is.
fn tidy(p: &str) -> String {
    let p = p.trim();
    if p.is_empty() {
        return "/".into();
    }
    let p = if p.starts_with('/') { p.to_string() } else { format!("/{}", p) };
    if p.len() > 1 { p.trim_end_matches('/').to_string() } else { p }
}

fn text(v: Option<&V>) -> String {
    match v {
        Some(V::Str(t)) => t.to_string(),
        Some(other) => show(other),
        None => String::new(),
    }
}

/// A web address ("https://...", "mailto:..."), not a screen of the app.
fn external(t: &str) -> bool {
    let mut cs = t.chars();
    cs.next().is_some_and(|c| c.is_ascii_alphabetic())
        && t.find(':').is_some_and(|i| t[..i].chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c)))
}

/// Opens a web address in the computer's browser. (A phone's native UI opens
/// its links itself.)
fn open_url(url: &str) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(target_os = "linux", not(target_os = "android")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd").args(["/c", "start", "", url]).spawn();
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    let _ = url;
}

/// Whether there's a screen to go back to.
pub fn can_go_back() -> bool {
    STACK.with(|s| s.borrow().len() > 1)
}

/// The path shown now, without its query and decoded ("/houses/Oak%20Lane?id=7" is "/houses/Oak Lane").
pub fn path() -> String {
    decode(&raw_path())
}

/// The path shown now, as the address holds it (encoded), without its query.
fn raw_path() -> String {
    let p = full_path();
    match p.find('?') {
        Some(0) => "/".into(),
        Some(i) => p[..i].to_string(),
        None => p,
    }
}

/// %XX back to its bytes, read as UTF-8 (a `+` stays: it's a space only in a query).
fn decode(t: &str) -> String {
    let b = t.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(n) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(n);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// An address with what can't be in one encoded (spaces, accents, quotes) and
/// what's already encoded left alone, so it's safe to do twice (std/url.dn's url.safe).
pub fn safe(a: &str) -> String {
    let b = a.as_bytes();
    let hex = |c: u8| c.is_ascii_hexdigit();
    let mut out = String::with_capacity(b.len());
    for (i, &c) in b.iter().enumerate() {
        let keep = c.is_ascii_alphanumeric() || b"-._~/?#:@&=+$,;!'()*[]".contains(&c);
        if c == b'%' {
            out.push_str(if i + 2 < b.len() && hex(b[i + 1]) && hex(b[i + 2]) { "%" } else { "%25" });
        } else if keep {
            out.push(c as char);
        } else {
            out.push_str(&format!("%{:02X}", c));
        }
    }
    out
}

/// One value encoded for a query: everything but letters, digits and `- . _ ~`.
fn encode(t: &str) -> String {
    t.bytes().map(|c| if c.is_ascii_alphanumeric() || b"-._~".contains(&c) { (c as char).to_string() } else { format!("%{:02X}", c) }).collect()
}

/// An address with a query record's keys and values encoded on (nil ones left out), then made safe.
pub fn with_query(a: &str, q: Option<&V>) -> String {
    let parts: Vec<String> = match q {
        Some(V::Rec(r)) => r
            .borrow()
            .iter()
            .filter(|(_, v)| !matches!(v, V::Nil))
            .map(|(k, v)| format!("{}={}", encode(k), encode(&match v {
                V::Str(t) => t.to_string(),
                other => crate::value::show(other),
            })))
            .collect(),
        _ => Vec::new(),
    };
    if parts.is_empty() {
        return safe(a);
    }
    let (base, frag) = match a.find('#') {
        Some(h) => (&a[..h], &a[h..]),
        None => (a, ""),
    };
    let sep = if !base.contains('?') { "?" } else if base.ends_with('?') || base.ends_with('&') { "" } else { "&" };
    safe(&format!("{}{}{}{}", base, sep, parts.join("&"), frag))
}

/// The path shown now, with its query.
fn full_path() -> String {
    STACK.with(|s| s.borrow().last().cloned().unwrap_or_else(|| "/".into()))
}

/// "a=1&b=two+words" as [("a", "1"), ("b", "two words")].
fn query_of(q: &str) -> Vec<(String, String)> {
    fn dec(x: &str) -> String {
        let x = x.replace('+', " ");
        let b = x.as_bytes();
        let mut out = Vec::with_capacity(b.len());
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'%' && i + 2 < b.len() {
                if let Some(n) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    out.push(n);
                    i += 3;
                    continue;
                }
            }
            out.push(b[i]);
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    }
    q.trim_start_matches('?')
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| match p.find('=') {
            Some(i) => (dec(&p[..i]), dec(&p[i + 1..])),
            None => (dec(p), String::new()),
        })
        .collect()
}

fn path_now() -> String {
    raw_path()
}

thread_local! {
    static SIMULATED: RefCell<Option<V>> = const { RefCell::new(None) };
    static TAB_HANDLERS: RefCell<Vec<V>> = const { RefCell::new(Vec::new()) };
    static TAB_SENT: RefCell<Vec<V>> = const { RefCell::new(Vec::new()) };
}

/// `tabs`: messages between an app's tabs and windows. A native program is
/// one window, so a message reaches no other; specs simulate one.
pub fn tabs(name: &str, a: &[V]) -> Option<R> {
    Some(Ok(match name {
        "send" => {
            TAB_SENT.with(|t| t.borrow_mut().push(a.first().cloned().unwrap_or(V::Nil)));
            V::Nil
        }
        "onMessage" => {
            TAB_HANDLERS.with(|t| t.borrow_mut().push(a.first().cloned().unwrap_or(V::Nil)));
            V::Nil
        }
        "count" => V::Int(1),
        "simulate" => {
            let v = a.first().cloned().unwrap_or(V::Nil);
            let handlers = TAB_HANDLERS.with(|t| t.borrow().clone());
            for f in handlers {
                if let Err(e) = crate::value::call(&f, vec![v.clone()]) {
                    return Some(Err(e));
                }
            }
            V::Nil
        }
        "sent" => list(TAB_SENT.with(|t| t.borrow().clone())),
        _ => return None,
    }))
}

pub fn call(name: &str, a: &[V]) -> R {
    Ok(match name {
        "path" => s(&path()),
        // The query of the path given to nav.go ("/done?id=7"), as a record of text.
        "query" => {
            let p = full_path();
            let q = p.find('?').map(|i| query_of(&p[i + 1..])).unwrap_or_default();
            V::Rec(Rc::new(RefCell::new(q.into_iter().map(|(k, v)| (Rc::from(k.as_str()), s(&v))).collect())))
        }
        // A site's page for each language is a web page's: off the web, none.
        "pageLanguage" | "toLanguage" => V::Nil,
        // Leave the app for another address (a payment page, a sign-in provider): the browser opens it.
        "leave" => {
            open_url(&with_query(&text(a.first()), a.get(1)));
            V::Nil
        }
        "go" => {
            let to = with_query(&text(a.first()), a.get(1));
            if external(&to) {
                open_url(&to);
                return Ok(V::Nil);
            }
            let (path, section) = split(&to);
            let p = path.map(|p| tidy(&p)).unwrap_or_else(path_now);
            let moved = p != path_now();
            STACK.with(|s| {
                let mut s = s.borrow_mut();
                if moved {
                    s.push(p);
                }
            });
            SHOWN.with(|s| *s.borrow_mut() = section.clone());
            if section.is_some() || moved {
                seek(section, true);
            }
            V::Nil
        }
        "section" => SHOWN.with(|t| t.borrow().as_deref().map(s).unwrap_or(V::Nil)),
        "scrollTo" => {
            seek(Some(text(a.first())), true);
            V::Nil
        }
        "jumpTo" => {
            seek(Some(text(a.first())), false);
            V::Nil
        }
        "replace" => {
            let (path, section) = split(&with_query(&text(a.first()), a.get(1)));
            let p = path.map(|p| tidy(&p)).unwrap_or_else(path_now);
            if section.is_some() || p != path_now() {
                seek(section.clone(), true);
            }
            STACK.with(|s| {
                let mut s = s.borrow_mut();
                s.pop();
                s.push(p);
            });
            SHOWN.with(|s| *s.borrow_mut() = section);
            V::Nil
        }
        "back" => V::Bool(STACK.with(|s| {
            let mut s = s.borrow_mut();
            if s.len() > 1 {
                s.pop();
                SHOWN.with(|t| *t.borrow_mut() = None);
                seek(None, true);
                true
            } else {
                false
            }
        })),
        "canGoBack" => V::Bool(STACK.with(|s| s.borrow().len() > 1)),
        // On the path as the address holds it: route decodes each part once.
        "match" => match crate::server::route(&text(a.first()), &raw_path()) {
            Some(params) => V::Rec(Rc::new(RefCell::new(params.into_iter().map(|(k, v)| (Rc::from(k.as_str()), s(&v))).collect()))),
            None => V::Nil,
        },
        // Whether the path matches; if it does, its parts are nav.params() (a Router's routes).
        "at" => match crate::server::route(&text(a.first()), &raw_path()) {
            Some(params) => {
                PARAMS.with(|p| *p.borrow_mut() = params);
                V::Bool(true)
            }
            None => V::Bool(false),
        },
        "params" => V::Rec(Rc::new(RefCell::new(PARAMS.with(|p| p.borrow().iter().map(|(k, v)| (Rc::from(k.as_str()), s(v))).collect())))),
        // Popups that report back (RFC 0003): a page's for now. Natively the
        // address is the path; specs give the next result with simulatePopup.
        "returnAddress" => {
            let p = text(a.first());
            let p = if p.starts_with('/') { p } else { format!("/{}", p) };
            if by_host::here() { by_host::return_address(&p) } else { signin::return_address(&p) }
        }
        "popup" => match SIMULATED.with(|x| x.borrow_mut().take()) {
            Some(V::Nil) => err(s("closed")),
            Some(v) => ok(v),
            None if by_host::here() => by_host::popup(a)?,
            None => signin::popup(a)?,
        },
        "reply" => V::Bool(false),
        "simulatePopup" => {
            SIMULATED.with(|x| *x.borrow_mut() = Some(a.first().cloned().unwrap_or(V::Nil)));
            V::Nil
        }
        other => return panic(format!("nav has no `{}`", other)),
    })
}


/// Sign-in through the host (RFC 0003 on a phone): the return address is the
/// app's own scheme (`com.example.app:/auth/done`, as RFC 8252 says), and the
/// host shows the system's sign-in sheet (ASWebAuthenticationSession, a
/// browser that comes back through the scheme) and answers with the address
/// the provider sent it to: `{"url": "com.example.app:/auth/done?code=..."}`,
/// or `{"error": "canceled"}`.
mod by_host {
    use super::*;

    /// `com.example.app`, as a URL scheme (lowercase, no underscores).
    pub fn scheme() -> Option<String> {
        crate::screen::app_id().map(|a| a.to_lowercase().replace('_', "-"))
    }

    pub fn return_address(path: &str) -> V {
        match scheme() {
            Some(sc) => s(&format!("{}:{}", sc, path)),
            None => s(path),
        }
    }

    pub fn popup(a: &[V]) -> R {
        let Some(scheme) = scheme() else {
            return Ok(err(s("no app to come back to: the app's host didn't say its id")));
        };
        let url = match a.first() {
            Some(V::Fun(f)) => text(Some(&(f.0)(Vec::new())?)),
            other => text(other),
        };
        let mut fields: Vec<(Rc<str>, V)> = match a.get(1) {
            Some(V::Rec(r)) => r.borrow().to_vec(),
            _ => Vec::new(),
        };
        let state = match fields.iter().find(|(k, _)| &**k == "state") {
            Some((_, V::Nil)) | None => {
                let bytes = crate::host::secure_bytes(12).unwrap_or_default();
                let st: String = bytes.iter().map(|b| format!("{:02x}", b)).collect();
                fields.retain(|(k, _)| &**k != "state");
                fields.push((Rc::from("state"), s(&st)));
                st
            }
            Some((_, v)) => text(Some(v)),
        };
        let address = with_query(&url, Some(&V::Rec(Rc::new(RefCell::new(fields.into())))));
        let Some(answer) = crate::screen::ask_host("signin", vec![("url", s(&address)), ("scheme", s(&scheme))]) else {
            return Ok(err(s("sign in from an async handler on a phone: `await nav.popup(...)` in an `async func`")));
        };
        if let Ok(V::Str(e)) = get_field_r(&answer, "error") {
            return Ok(err(s(&e)));
        }
        let came = text(get_field_r(&answer, "url").ok().as_ref());
        let rest = came.split_once(':').map(|(_, r)| r).unwrap_or("");
        let rest = rest.trim_start_matches("//");
        let rest = if rest.starts_with('/') { rest.to_string() } else { format!("/{}", rest) };
        let (raw, q) = rest.split_once('?').unwrap_or((rest.as_str(), ""));
        let raw = raw.split('#').next().unwrap_or(raw);
        let path = query_of(&format!("p={}", raw.replace('+', "%2B"))).into_iter().next().map(|(_, v)| v).unwrap_or_else(|| raw.to_string());
        let pairs = query_of(q.split('#').next().unwrap_or(q));
        if pairs.iter().find(|(k, _)| k == "state").map(|(_, v)| v.as_str()) != Some(state.as_str()) {
            return Ok(err(s("state differs")));
        }
        let query = V::Rec(Rc::new(RefCell::new(pairs.into_iter().map(|(k, v)| (Rc::from(k.as_str()), s(&v))).collect())));
        Ok(ok(rec(vec![("path", s(&path)), ("query", query)])))
    }

    /// Whether this run signs in through its host: on a phone, or (for
    /// tests, a host playing a phone) with ELYSIUM_SIGNIN=host.
    pub fn here() -> bool {
        cfg!(any(target_os = "android", target_os = "ios")) || crate::setting("ELYSIUM_SIGNIN").as_deref() == Ok("host")
    }
}

/// Sign-in on a computer (RFC 0003, as OAuth's RFC 8252 says for apps): the
/// return address is on this computer (`http://127.0.0.1:PORT/path`), the
/// popup is the system's browser, and the app waits for the provider to send
/// the browser back there.
#[cfg(not(any(target_os = "android", target_os = "ios", target_arch = "wasm32")))]
mod signin {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    thread_local! {
        static LISTENER: RefCell<Option<TcpListener>> = const { RefCell::new(None) };
        static RETURNS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    /// The port it listens on, opening it the first time.
    fn port() -> Result<u16, String> {
        LISTENER.with(|l| {
            let mut l = l.borrow_mut();
            if l.is_none() {
                *l = Some(TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?);
            }
            l.as_ref().unwrap().local_addr().map(|a| a.port()).map_err(|e| e.to_string())
        })
    }

    pub fn return_address(path: &str) -> V {
        RETURNS.with(|r| {
            let mut r = r.borrow_mut();
            if !r.iter().any(|p| p == path) {
                r.push(path.to_string());
            }
        });
        match port() {
            Ok(p) => s(&format!("http://127.0.0.1:{}{}", p, path)),
            Err(_) => s(path),
        }
    }

    /// A value for `state` no other run guesses.
    fn fresh_state() -> String {
        use std::hash::{BuildHasher, Hasher};
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        h.write_u32(std::process::id());
        format!("{:016x}", h.finish())
    }

    /// Opens the address: in the system's browser, or for tests
    /// (`ELYSIUM_BROWSER=print`) printed to standard error.
    fn browse(address: &str) {
        if crate::setting("ELYSIUM_BROWSER").as_deref() == Ok("print") {
            eprintln!("open {}", address);
        } else {
            super::open_url(address);
        }
    }

    const DONE: &str = "<!doctype html><meta charset=\"utf-8\"><title>Done</title><body style=\"font:16px system-ui,sans-serif;padding:48px;text-align:center\"><p>You can close this window and go back to the app.</p><script>window.close()</script>";

    fn answer(mut conn: std::net::TcpStream, status: &str, body: &str) {
        let _ = write!(conn, "HTTP/1.1 {}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", status, body.len(), body);
    }

    pub fn popup(a: &[V]) -> R {
        // The address, or a function that works it out.
        let url = match a.first() {
            Some(V::Fun(f)) => text(Some(&(f.0)(Vec::new())?)),
            other => text(other),
        };
        let mut fields: Vec<(Rc<str>, V)> = match a.get(1) {
            Some(V::Rec(r)) => r.borrow().to_vec(),
            _ => Vec::new(),
        };
        let state = match fields.iter().find(|(k, _)| &**k == "state") {
            Some((_, V::Nil)) | None => {
                let st = fresh_state();
                fields.retain(|(k, _)| &**k != "state");
                fields.push((Rc::from("state"), s(&st)));
                st
            }
            Some((_, v)) => text(Some(v)),
        };
        let seconds = match a.get(2) {
            Some(V::Rec(r)) => r.borrow().iter().find(|(k, _)| &**k == "timeout").and_then(|(_, v)| match v {
                V::Int(n) => Some(*n as f64),
                V::Float(f) => Some(*f),
                _ => None,
            }),
            _ => None,
        }
        .unwrap_or(600.0)
        .max(1.0);
        if let Err(e) = port() {
            return Ok(err(s(&format!("no return address: {}", e))));
        }
        let address = with_query(&url, Some(&V::Rec(Rc::new(RefCell::new(fields.into())))));
        browse(&address);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs_f64(seconds);
        LISTENER.with(|l| {
            let l = l.borrow();
            let l = l.as_ref().unwrap();
            let _ = l.set_nonblocking(true);
            loop {
                if std::time::Instant::now() > deadline {
                    return Ok(err(s("timed out")));
                }
                let conn = match l.accept() {
                    Ok((c, _)) => c,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(50));
                        continue;
                    }
                    Err(e) => return Ok(err(s(&e.to_string()))),
                };
                let mut conn = conn;
                let _ = conn.set_nonblocking(false);
                let _ = conn.set_read_timeout(Some(std::time::Duration::from_secs(5)));
                let mut head = Vec::new();
                let mut buf = [0u8; 2048];
                while !head.windows(4).any(|w| w == b"\r\n\r\n") && head.len() < 16384 {
                    match conn.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => head.extend_from_slice(&buf[..n]),
                    }
                }
                let head = String::from_utf8_lossy(&head);
                let target = head.split_whitespace().nth(1).unwrap_or("/").to_string();
                let (raw, q) = match target.find('?') {
                    Some(i) => (&target[..i], &target[i + 1..]),
                    None => (target.as_str(), ""),
                };
                let path = query_of(&format!("p={}", raw.replace('+', "%2B"))).into_iter().next().map(|(_, v)| v).unwrap_or_else(|| raw.to_string());
                let ours = RETURNS.with(|r| {
                    let r = r.borrow();
                    r.is_empty() || r.iter().any(|p| path == *p || path.starts_with(&format!("{}/", p.trim_end_matches('/'))))
                });
                if !ours {
                    answer(conn, "404 Not Found", "");
                    continue;
                }
                let pairs = query_of(q);
                answer(conn, "200 OK", DONE);
                if pairs.iter().find(|(k, _)| k == "state").map(|(_, v)| v.as_str()) != Some(state.as_str()) {
                    return Ok(err(s("state differs")));
                }
                let query = V::Rec(Rc::new(RefCell::new(pairs.into_iter().map(|(k, v)| (Rc::from(k.as_str()), s(&v))).collect())));
                return Ok(ok(rec(vec![("path", s(&path)), ("query", query)])));
            }
        })
    }
}

/// Phones sign in through their host (by_host); in a page's WebAssembly the
/// page's own popup does.
#[cfg(any(target_os = "android", target_os = "ios", target_arch = "wasm32"))]
mod signin {
    use super::*;
    pub fn return_address(path: &str) -> V {
        s(path)
    }
    pub fn popup(_: &[V]) -> R {
        Ok(err(s("no sign-in browser here (a page signs in through its own popup)")))
    }
}
