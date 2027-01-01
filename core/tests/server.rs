//! `server.listen` serves real HTTP on every target: the example service
//! runs on Node, natively and on Dart (where they're on this computer), and
//! each one answers the same requests with the same replies.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

fn have(tool: &str) -> bool {
    Command::new(tool).arg("--version").output().is_ok()
}

/// Start an example on a free port; the port it printed.
fn start(target: &str) -> (Child, u16) {
    start_example(target, "examples/server/api.dn")
}

fn start_example(target: &str, example: &str) -> (Child, u16) {
    start_with(target, example, &[])
}

fn start_with(target: &str, example: &str, envs: &[(&str, String)]) -> (Child, u16) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_elysium"));
    cmd.args(["run", "--target", target])
        .arg(root.join(example))
        .envs(envs.iter().map(|(k, v)| (*k, v.as_str())))
        .env("PORT", "0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Its own process group, so stopping it stops what `damn run` started.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let mut child = cmd.spawn().unwrap();
    let out = child.stdout.take().unwrap();
    let mut lines = BufReader::new(out).lines();
    let port = loop {
        match lines.next() {
            Some(Ok(line)) => {
                if let Some(p) = line.strip_prefix("Listening on http://localhost:").or_else(|| line.strip_prefix("Listening on https://localhost:")) {
                    break p.trim().parse().unwrap();
                }
            }
            _ => {
                let mut err = String::new();
                let _ = child.stderr.take().unwrap().read_to_string(&mut err);
                stop(&mut child);
                panic!("the {} server didn't start: {}", target, err);
            }
        }
    };
    (child, port)
}

/// Stop the server and everything `damn run` started for it.
fn stop(child: &mut Child) {
    #[cfg(unix)]
    let _ = Command::new("kill").args(["-TERM", &format!("-{}", child.id())]).status();
    #[cfg(windows)]
    let _ = Command::new("taskkill").args(["/T", "/F", "/PID", &child.id().to_string()]).output();
    let _ = child.kill();
    let _ = child.wait();
}

/// One request: (status, content-type, body).
fn ask(port: u16, method: &str, path: &str, body: &str) -> (u16, String, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    write!(s, "{} {} HTTP/1.1\r\nhost: 127.0.0.1:{}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}", method, path, port, body.len(), body).unwrap();
    let mut text = String::new();
    s.read_to_string(&mut text).unwrap();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head.split_whitespace().nth(1).unwrap_or("0").parse().unwrap_or(0);
    let ty = head
        .lines()
        .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-type:").map(|v| v.trim().to_string()))
        .unwrap_or_default();
    (status, ty, body.to_string())
}

fn check(target: &str) {
    let (mut child, port) = start(target);
    let result = std::panic::catch_unwind(|| {
        assert_eq!(ask(port, "GET", "/todos", ""), (200, "application/json".into(), r#"{"todos":["Buy milk","Write the report"],"count":2}"#.into()));
        assert_eq!(ask(port, "POST", "/todos", "Call Ann"), (201, "application/json".into(), r#"{"added":"Call Ann","count":3}"#.into()));
        assert_eq!(ask(port, "POST", "/todos", "").0, 400);
        // A record with a "status" of its own is data, not a reply.
        assert_eq!(ask(port, "GET", "/health", ""), (200, "application/json".into(), r#"{"status":"ok","todos":3}"#.into()));
        assert_eq!(ask(port, "GET", "/hello/Le%20Na?loud=yes", "").2, "HELLO, LE NA!");
        let (st, ty, body) = ask(port, "GET", "/", "");
        assert_eq!((st, ty.as_str(), body.as_str()), (200, "text/html; charset=utf-8", "<h1>To do</h1><p>3 things</p>"));
        assert_eq!(ask(port, "GET", "/nope", "").0, 404);
        // A client that connects and sends nothing (as browsers do, to be
        // ready) holds up no one else, and neither does one sending slowly.
        let _silent = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let mut slow = TcpStream::connect(("127.0.0.1", port)).unwrap();
        slow.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        write!(slow, "GET /todos HTTP/1.1\r\nhost: local").unwrap();
        let started = std::time::Instant::now();
        assert_eq!(ask(port, "GET", "/nope", "").0, 404);
        assert!(started.elapsed() < Duration::from_secs(3), "a silent client held up a request for {:?}", started.elapsed());
        write!(slow, "host\r\nconnection: close\r\n\r\n").unwrap();
        let mut text = String::new();
        slow.read_to_string(&mut text).unwrap();
        assert!(text.starts_with("HTTP/1.1 200"), "{}", text);
    });
    stop(&mut child);
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

/// A WebSocket client: the handshake, masked text frames out, frames in.
struct Ws(TcpStream, Vec<u8>);

impl Ws {
    fn open(port: u16, path: &str) -> Ws {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        write!(s, "GET {} HTTP/1.1\r\nhost: localhost\r\nupgrade: websocket\r\nconnection: Upgrade\r\nsec-websocket-key: dGhlIHNhbXBsZSBub25jZQ==\r\nsec-websocket-version: 13\r\n\r\n", path).unwrap();
        let mut head = Vec::new();
        let mut b = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            s.read_exact(&mut b).unwrap();
            head.push(b[0]);
        }
        let head = String::from_utf8_lossy(&head).to_ascii_lowercase();
        assert!(head.starts_with("http/1.1 101"), "{}", head);
        // The answer RFC 6455 gives for this key.
        assert!(head.contains("s3pplmbitxaq9kygzzhzrbk+xoo="), "{}", head);
        Ws(s, Vec::new())
    }

    fn send(&mut self, text: &str) {
        let mask = [7u8, 1, 9, 3];
        let mut f = vec![0x81, 0x80 | text.len() as u8];
        f.extend_from_slice(&mask);
        f.extend(text.bytes().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        self.0.write_all(&f).unwrap();
    }

    /// The next text message.
    fn next(&mut self) -> String {
        loop {
            if self.1.len() >= 2 {
                let n = (self.1[1] & 0x7f) as usize;
                let (at, n) = if n == 126 && self.1.len() >= 4 { (4, u16::from_be_bytes([self.1[2], self.1[3]]) as usize) } else { (2, n) };
                if self.1.len() >= at + n {
                    let op = self.1[0] & 0x0f;
                    let text = String::from_utf8_lossy(&self.1[at..at + n]).into_owned();
                    self.1.drain(..at + n);
                    if op == 1 {
                        return text;
                    }
                    continue;
                }
            }
            let mut buf = [0u8; 4096];
            let n = self.0.read(&mut buf).unwrap();
            assert!(n > 0, "the socket closed");
            self.1.extend_from_slice(&buf[..n]);
        }
    }
}

fn chat(target: &str) {
    let (mut child, port) = start_example(target, "examples/server/chat.dn");
    let result = std::panic::catch_unwind(|| {
        let mut ann = Ws::open(port, "/room");
        assert_eq!(ann.next(), "welcome, you are #1");
        assert_eq!(ann.next(), "#1 joined (1 here)");
        let mut bo = Ws::open(port, "/room");
        assert_eq!(bo.next(), "welcome, you are #2");
        assert_eq!(bo.next(), "#2 joined (2 here)");
        assert_eq!(ann.next(), "#2 joined (2 here)");
        // HTTP still answers while sockets are open.
        assert_eq!(ask(port, "GET", "/people", "").2, r#"{"people":2}"#);
        ann.send("hello there");
        assert_eq!(ann.next(), "#1: hello there");
        assert_eq!(bo.next(), "#1: hello there");
        // Text the live function gives back goes to that socket only.
        bo.send("/who");
        assert_eq!(bo.next(), "2 here");
        assert_eq!(ask(port, "POST", "/announce", "closing soon").2, r#"{"sent":2}"#);
        assert_eq!(ann.next(), "announcement: closing soon");
        assert_eq!(bo.next(), "announcement: closing soon");
        drop(bo);
        assert_eq!(ann.next(), "#2 left");
    });
    stop(&mut child);
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

#[test]
fn websockets_on_node() {
    if have("node") {
        chat("js");
    }
}

#[test]
fn websockets_natively() {
    if have("cargo") {
        chat("native");
    }
}

#[test]
fn websockets_on_dart() {
    if have("dart") {
        chat("dart");
    }
}

/// Damn's own WebSocket client (`websocket`, written in Damn over `tcp`)
/// in the chat room: the handshake, text out and back, a long frame, the
/// close handshake, and a function for each message. Over TLS (wss://)
/// the server's certificate is checked: refused until its authority is
/// trusted (DAMN_CA_FILE), natively and on Node.
fn websocket_client(target: &str, secure: bool) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let tls = root.join("tests/tls");
    let envs: Vec<(&str, String)> = if secure {
        vec![("CERT", tls.join("mqtt-broker.pem").to_string_lossy().to_string()), ("KEY", tls.join("mqtt-broker-key.pem").to_string_lossy().to_string())]
    } else {
        vec![]
    };
    let (mut child, port) = start_with("js", "examples/server/chat.dn", &envs);
    let result = std::panic::catch_unwind(|| {
        let url = format!("{}://localhost:{}/room", if secure { "wss" } else { "ws" }, port);
        let run = |trust: bool| {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_elysium"));
            cmd.args(["run", "--target", target]).arg(root.join("examples/websocket_client.dn")).arg("--").arg(&url);
            if trust {
                cmd.env("DAMN_CA_FILE", tls.join("mqtt-ca.pem"));
            }
            let out = cmd.output().unwrap();
            (out.status.code(), String::from_utf8_lossy(&out.stdout).to_string())
        };
        if secure {
            let (code, text) = run(false);
            assert_eq!(code, Some(1), "{}", text);
            assert!(text.contains("couldn't connect: the TLS handshake with localhost failed"), "{}", text);
        }
        let (code, text) = run(secure);
        assert_eq!(code, Some(0), "{}", text);
        let n = 1;
        let expected = format!(
            "welcome, you are #{a}\n#{a} joined (1 here)\n#{a}: hello from Damn\n1 here\nlong message back: 303 characters\nquiet: true\nclosed: true, code 1000\nbad address: a WebSocket address starts with ws:// or wss://, not http://localhost/room\nheard 1: we...\nheard 2: #{b}...\nheard 3: #{b}...\nlistener closed after 3 messages\n",
            a = n,
            b = n + 1
        );
        assert_eq!(text, expected);
    });
    stop(&mut child);
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

/// websocket.connectLater: the program goes on while it connects, and its
/// function gets the socket, open or saying why not.
fn websocket_later(target: &str, secure: bool) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let tls = root.join("tests/tls");
    let envs: Vec<(&str, String)> = if secure {
        vec![("CERT", tls.join("mqtt-broker.pem").to_string_lossy().to_string()), ("KEY", tls.join("mqtt-broker-key.pem").to_string_lossy().to_string())]
    } else {
        vec![]
    };
    let (mut child, port) = start_with("js", "examples/server/chat.dn", &envs);
    let result = std::panic::catch_unwind(|| {
        let url = format!("{}://localhost:{}/room", if secure { "wss" } else { "ws" }, port);
        let run = |trust: bool| {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_elysium"));
            cmd.args(["run", "--target", target]).arg(root.join("examples/websocket_later.dn")).arg("--").arg(&url);
            if trust {
                cmd.env("DAMN_CA_FILE", tls.join("mqtt-ca.pem"));
            }
            String::from_utf8_lossy(&cmd.output().unwrap().stdout).to_string()
        };
        if secure {
            assert_eq!(run(false), "the program goes on\ncouldn't connect: the TLS handshake with localhost failed (its certificate, or TLS isn't here)\n");
        }
        assert_eq!(
            run(secure),
            "the program goes on\nwelcome, you are #1\n#1 joined (1 here)\n#1: hello from Damn\nclosed\nno server: couldn't connect to localhost:1\nbad address: a WebSocket address starts with ws:// or wss://, not http://localhost/room\n"
        );
    });
    stop(&mut child);
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

#[test]
fn a_websocket_connects_later_on_every_target() {
    if !have("node") {
        return;
    }
    websocket_later("js", false);
    websocket_later("js", true);
    if have("cargo") {
        websocket_later("native", false);
        websocket_later("native", true);
    }
    if have("dart") {
        websocket_later("dart", false);
    }
}

#[test]
fn a_websocket_client_on_node() {
    if have("node") {
        websocket_client("js", false);
        websocket_client("js", true);
    }
}

#[test]
fn a_websocket_client_natively() {
    if have("cargo") && have("node") {
        websocket_client("native", false);
        websocket_client("native", true);
    }
}

#[test]
fn a_websocket_client_on_dart() {
    if have("dart") && have("node") {
        websocket_client("dart", false);
    }
}

/// A game captured with no window (`DAMN_GAME_CAPTURE`) is online too: its
/// timers run and the room's messages arrive between its frames. Skipped
/// without a GPU.
#[test]
fn a_captured_game_hears_the_room() {
    if !have("cargo") || !have("node") {
        return;
    }
    let work = std::env::temp_dir().join(format!("damn-online-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap();
    let (mut child, port) = start_with("js", "examples/server/chat.dn", &[]);
    let source = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/screens/online_game.dn")).unwrap();
    std::fs::write(work.join("online.dn"), source.replace("localhost:8080", &format!("localhost:{port}"))).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_elysium"))
        .args(["run", "--target", "native"])
        .arg(work.join("online.dn"))
        .env("DAMN_GAME_CAPTURE", work.join("shot.bmp"))
        .env("DAMN_GAME_FRAMES", "60")
        .output();
    // With no GPU (a Mac has no Vulkan) the game says so and the program
    // ends, though a timer and a connection are open: it ran on for ever.
    #[cfg(target_os = "macos")]
    {
        let without = Command::new(env!("CARGO_BIN_EXE_elysium"))
            .args(["run", "--target", "native"])
            .arg(work.join("online.dn"))
            .env("DAMN_GAME_CAPTURE", work.join("none.bmp"))
            .env("DAMN_GAME_FRAMES", "2")
            .env("WGPU_BACKEND", "vulkan")
            .output()
            .unwrap();
        assert!(!without.status.success() && String::from_utf8_lossy(&without.stderr).contains("no GPU"), "{without:?}");
    }
    stop(&mut child);
    let out = out.unwrap();
    let (text, err) = (String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string());
    let shot = std::fs::read(work.join("shot.bmp"));
    let _ = std::fs::remove_dir_all(&work);
    if err.contains("no GPU") || err.contains("no device") {
        eprintln!("no GPU here; skipping the captured online game");
        return;
    }
    assert!(text.starts_with("open: true\nheard welcome, you are #1\nheard #1 joined (1 here)\nheard #1: hello from a game\na timer ran between frames: true\n"), "{text}{err}");
    // The first pixel (blue, green, red): the game drew what it had heard.
    assert_eq!(&shot.unwrap()[54..57], &[0, 255, 0]);
}

/// Serve a folder's files on a free port, on a thread, for the rest of the test.
fn serve_folder(dir: &Path) -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let served = dir.to_path_buf();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut line = String::new();
            if BufReader::new(&stream).read_line(&mut line).is_err() {
                continue;
            }
            let path = line.split_whitespace().nth(1).unwrap_or("/").split('?').next().unwrap_or("").trim_start_matches('/').to_string();
            let (status, body) = match std::fs::read(served.join(&path)) {
                Ok(b) => ("200 OK", b),
                Err(_) => ("404 Not Found", Vec::new()),
            };
            let kind = match path.rsplit('.').next() {
                Some("html") => "text/html",
                Some("js") => "text/javascript",
                Some("wasm") => "application/wasm",
                _ => "application/octet-stream",
            };
            let _ = write!(stream, "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", status, kind, body.len());
            let _ = stream.write_all(&body);
        }
    });
    port
}

/// The same game as a WebGPU page: `websocket` goes over the browser's own
/// there. Skipped without Chrome, Node, wasm-bindgen's tool or WebGPU.
#[test]
fn a_webgpu_game_hears_the_room() {
    let Some(chrome) = chrome() else { return };
    if !have("node") || !have("cargo") {
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("damn-online-gpu-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap();
    let (mut child, port) = start_with("js", "examples/server/chat.dn", &[]);
    let source = std::fs::read_to_string(root.join("tests/screens/online_game.dn")).unwrap();
    // (A page's main ends at once, and its frames go on.)
    std::fs::write(work.join("online.dn"), source.replace("localhost:8080", &format!("localhost:{port}")).replace("    process.exit(0)\n", "")).unwrap();
    let build = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "webgpu"]).arg(work.join("online.dn")).arg("-o").arg(work.join("site")).output().unwrap();
    let err = String::from_utf8_lossy(&build.stderr).to_string();
    if err.contains("needs wasm-bindgen") || err.contains("wasm32-unknown-unknown") {
        eprintln!("{}; skipping", err.trim());
        stop(&mut child);
        let _ = std::fs::remove_dir_all(&work);
        return;
    }
    let site = serve_folder(&work.join("site"));
    let out = Command::new("node")
        .arg(root.join("tests/web/webgpu.mjs"))
        .arg(&chrome)
        .arg(format!("http://127.0.0.1:{site}/index.html"))
        .arg(work.join("profile"))
        .arg("[[10,10]]")
        .output();
    stop(&mut child);
    let _ = std::fs::remove_dir_all(&work);
    assert!(build.status.success(), "{err}");
    let report = String::from_utf8_lossy(&out.unwrap().stdout).trim().to_string();
    if report.contains("\"adapter\":false") {
        eprintln!("Chrome has no WebGPU adapter here; skipping ({report})");
        return;
    }
    assert!(report.contains("\"errors\":[]") && report.contains("\"pixels\":[[0,255,0]]"), "{report}");
}

/// In a web page, `websocket` goes over the browser's own WebSocket:
/// examples/live_room.dnx joins the chat room in headless Chrome, gets the
/// room's messages through listen, sends one, and leaves. Skipped without
/// Chrome or Node.
#[test]
fn a_websocket_client_in_a_page() {
    let Some(chrome) = chrome() else { return };
    if !have("node") {
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("damn-live-room-{}", std::process::id()));
    let dir = work.join("page");
    let build = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "web"]).arg(root.join("examples/live_room.dnx")).arg("-o").arg(&dir).output().unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let (mut child, port) = start_example("js", "examples/server/chat.dn");
    let result = std::panic::catch_unwind(|| {
        std::fs::copy(root.join("tests/web/harness.html"), dir.join("test.html")).unwrap();
        std::fs::write(
            dir.join("app.test.js"),
            format!(
                "export const address = \"/test.html#/?port={}\";\n\
                 const wait = async (f, what) => {{ for (let i = 0; i < 100; i++) {{ if (f()) return; await new Promise((r) => setTimeout(r, 50)); }} throw new Error(what + \": \" + JSON.stringify(texts())); }};\n\
                 const texts = () => [...document.querySelectorAll(\"p\")].map((p) => p.textContent);\n\
                 export default async (t) => {{\n\
                   await wait(() => texts().includes(\"#1 joined (1 here)\"), \"the welcome and the join\");\n\
                   t.eq(texts().slice(0, 2), [\"welcome, you are #1\", \"#1 joined (1 here)\"], \"what the room said first\");\n\
                   t.click(\"Say hello\");\n\
                   await wait(() => texts().includes(\"#1: hello from the page\"), \"the page's own message, back from the room\");\n\
                   t.click(\"Leave\");\n\
                   await wait(() => texts().includes(\"(the room closed)\"), \"the close\");\n\
                   t.click(\"Come back\");\n\
                   await wait(() => texts().includes(\"(back)\") && texts().includes(\"#2 joined (1 here)\"), \"back, with connectLater\");\n\
                 }};\n",
                port
            ),
        )
        .unwrap();
        let page_port = serve_folder(&dir);
        let out = Command::new("node")
            .arg(root.join("tests/web/drive.mjs"))
            .arg(&chrome)
            .arg(format!("http://127.0.0.1:{}/test.html", page_port))
            .arg(work.join("profile"))
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "PASS");
    });
    stop(&mut child);
    let _ = std::fs::remove_dir_all(&work);
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

/// Chrome, where the machine has it.
fn chrome() -> Option<std::path::PathBuf> {
    let mac = std::path::PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome");
    if mac.exists() {
        return Some(mac);
    }
    ["google-chrome", "chromium", "chromium-browser"].iter().map(std::path::PathBuf::from).find(|p| Command::new(p).arg("--version").output().map_or(false, |o| o.status.success()))
}

/// Passkeys end to end: examples/server/passkeys in headless Chrome with a
/// virtual authenticator. The page makes a passkey, the server checks it
/// (its CBOR, its COSE key, the challenge, origin and site), and the
/// passkey then signs in twice (the signature checked with crypto.verify,
/// and its counter going on). Skipped without Chrome or Node.
fn passkeys(target: &str) {
    let Some(chrome) = chrome() else { return };
    if !have("node") {
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let profile = std::env::temp_dir().join(format!("damn-passkeys-{}-{}", target, std::process::id()));
    let (mut child, port) = start_example(target, "examples/server/passkeys/server.dn");
    let result = std::panic::catch_unwind(|| {
        let out = Command::new("node")
            .arg(root.join("tests/web/drive.mjs"))
            .arg(&chrome)
            .arg(format!("http://localhost:{}/", port))
            .arg(&profile)
            .env("DRIVE_AUTHENTICATOR", "1")
            .env("DRIVE_SCRIPT", root.join("tests/web/passkeys.drive.js"))
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "PASS");
    });
    stop(&mut child);
    let _ = std::fs::remove_dir_all(&profile);
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

#[test]
fn passkeys_with_a_server_on_node() {
    passkeys("js");
}

#[test]
fn passkeys_with_a_native_server() {
    if have("cargo") {
        passkeys("native");
    }
}

/// The headers of a reply, lowercased ("allow: GET, POST").
fn head_of(port: u16, method: &str, path: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    write!(s, "{} {} HTTP/1.1\r\nhost: 127.0.0.1:{}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n", method, path, port).unwrap();
    let mut text = String::new();
    s.read_to_string(&mut text).unwrap();
    text.split_once("\r\n\r\n").map(|(h, _)| h).unwrap_or(&text).to_ascii_lowercase()
}

/// A handler that fails: `onError` makes the reply (a 500 unless it says
/// another status), and the error's own words never reach the client.
fn errors(target: &str) {
    let (mut child, port) = start_example(target, "examples/server/errors.dn");
    let result = std::panic::catch_unwind(|| {
        let plain = (500, "text/plain; charset=utf-8".to_string(), "Internal Server Error".to_string());
        assert_eq!(ask(port, "GET", "/ok", "").2, "a");
        assert_eq!(ask(port, "GET", "/index", ""), (503, "application/json".into(), r#"{"error":"Something broke","at":"/index","kind":"panic"}"#.into()));
        assert!(head_of(port, "GET", "/index").contains("access-control-allow-origin: *"), "{}", head_of(port, "GET", "/index"));
        assert_eq!(ask(port, "GET", "/later", ""), (503, "application/json".into(), r#"{"error":"Something broke","at":"/later","kind":"thrown"}"#.into()));
        assert_eq!(ask(port, "GET", "/throws", ""), (500, "application/json".into(), r#"{"sorry":true}"#.into()));
        assert_eq!(ask(port, "GET", "/plain", ""), plain);
        assert_eq!(ask(port, "GET", "/worse", ""), plain);
        assert_eq!(ask(port, "GET", "/ok", "").0, 200);
    });
    stop(&mut child);
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

#[test]
fn errors_on_node() {
    if have("node") {
        errors("js");
    }
}

#[test]
fn errors_natively() {
    if have("cargo") {
        errors("native");
    }
}

#[test]
fn errors_on_dart() {
    if have("dart") {
        errors("dart");
    }
}

/// A route table: each method and path its own function, the path's parts
/// decoded once, a 405 with Allow for a path only other methods take, and a
/// 404 for none.
fn routes(target: &str) {
    let (mut child, port) = start_example(target, "examples/server/routes.dn");
    let result = std::panic::catch_unwind(|| {
        assert_eq!(ask(port, "GET", "/notes", ""), (200, "application/json".into(), r#"{"notes":["Buy milk"]}"#.into()));
        assert_eq!(ask(port, "POST", "/notes", "Call Ann"), (201, "application/json".into(), r#"{"added":"Call Ann"}"#.into()));
        assert_eq!(ask(port, "GET", "/notes/1", "").2, r#"{"note":"Call Ann"}"#);
        assert_eq!(ask(port, "GET", "/notes/9", "").0, 404);
        assert_eq!(ask(port, "GET", "/hello/Le%20Na", "").2, "Hello, Le Na!");
        assert_eq!(ask(port, "POST", "/hello/50%2525", "").2, "Hello, 50%25!");
        assert_eq!(ask(port, "DELETE", "/notes", "").0, 405);
        assert!(head_of(port, "DELETE", "/notes").contains("allow: get, post"), "{}", head_of(port, "DELETE", "/notes"));
        assert_eq!(ask(port, "GET", "/nowhere", "").0, 404);
    });
    stop(&mut child);
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

/// A server that carries its page (server.page): "/" and a screen's path
/// are its index.html, its script is served with its type, an unknown file
/// is a 404, and the program's own routes still answer.
fn page(target: &str) {
    let (mut child, port) = start_example(target, "examples/server/page/server.dn");
    let result = std::panic::catch_unwind(|| {
        let (st, ty, html) = ask(port, "GET", "/", "");
        assert_eq!((st, ty.as_str()), (200, "text/html; charset=utf-8"), "{}", html);
        assert!(html.contains("<script"), "the page's index.html: {}", html);
        assert_eq!(ask(port, "GET", "/notes/3", "").2, html, "a screen's path is the page too");
        let script = html.split("src=\"").nth(1).and_then(|r| r.split('"').next()).unwrap_or("").trim_start_matches("./").to_string();
        let (st, ty, js) = ask(port, "GET", &format!("/{}", script), "");
        assert_eq!((st, ty.as_str()), (200, "text/javascript; charset=utf-8"), "{}", script);
        assert!(js.len() > 1000, "the page's script");
        assert_eq!(ask(port, "GET", "/nothing.png", "").0, 404);
        assert_eq!(ask(port, "GET", "/api/notes", ""), (200, "application/json".into(), r#"{"notes":["Buy milk"]}"#.into()));
        assert_eq!(ask(port, "POST", "/", "").0, 404, "only GET and HEAD are the page's");
    });
    stop(&mut child);
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

#[test]
fn page_on_node() {
    if have("node") {
        page("js");
    }
}

#[test]
fn page_natively() {
    if have("cargo") {
        page("native");
    }
}

#[test]
fn page_on_dart() {
    if have("dart") {
        page("dart");
    }
}

/// http.fetch against the route table: the status, headers and body of a
/// 201, a 404 and a 405 (an answer, not nil), and nil only with no answer.
fn fetches(target: &str) {
    let (mut child, port) = start_example("js", "examples/server/routes.dn");
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = Command::new(env!("CARGO_BIN_EXE_elysium"))
        .args(["run", "--target", target])
        .arg(root.join("examples/server/fetch.dn"))
        .env("SERVER", format!("http://127.0.0.1:{}", port))
        .output()
        .unwrap();
    stop(&mut child);
    let text = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    assert_eq!(
        text,
        "201 application/json {\"added\":\"Eggs\"}\n404\n405 allow: GET, POST\n200 {\"notes\":[\"Buy milk\",\"Eggs\"]}\ntrue\n",
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn fetches_on_node() {
    if have("node") {
        fetches("js");
    }
}

#[test]
fn fetches_natively() {
    if have("node") && have("cargo") {
        fetches("native");
    }
}

#[test]
fn fetches_on_dart() {
    if have("node") && have("dart") {
        fetches("dart");
    }
}

/// tcp.startTls: a connection made TLS after it opens, with a certificate
/// of its own, reads the HTTPS example's page.
fn tls_on_an_open_connection(target: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let cert = root.join("tests/tls/cert.pem").to_string_lossy().to_string();
    let key = root.join("tests/tls/key.pem").to_string_lossy().to_string();
    let (mut child, port) = start_with("js", "examples/server/secure.dn", &[("CERT", cert.clone()), ("KEY", key.clone())]);
    let out = Command::new(env!("CARGO_BIN_EXE_elysium"))
        .args(["run", "--target", target])
        .arg(root.join("examples/server/tls_client.dn"))
        .env("SERVER", format!("localhost:{}", port))
        .env("CERT", &cert)
        .env("KEY", &key)
        .output()
        .unwrap();
    stop(&mut child);
    assert_eq!(String::from_utf8_lossy(&out.stdout), "secure: true\nthe page came\n", "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn tls_on_an_open_connection_natively() {
    if have("cargo") && have("node") {
        tls_on_an_open_connection("native");
    }
}

#[test]
fn tls_on_an_open_connection_on_node() {
    if have("node") {
        tls_on_an_open_connection("js");
    }
}

/// tcp.connect("unix:/path"): a Unix socket, here one that echoes.
#[cfg(unix)]
fn unix_socket(target: &str) {
    use std::io::{Read, Write};
    let path = std::env::temp_dir().join(format!("ely-echo-{}-{}.sock", target, std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
    std::thread::spawn(move || {
        if let Ok((mut s, _)) = listener.accept() {
            let mut buf = [0u8; 4096];
            if let Ok(n) = s.read(&mut buf) {
                let _ = s.write_all(&buf[..n]);
            }
        }
    });
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = Command::new(env!("CARGO_BIN_EXE_elysium"))
        .args(["run", "--target", target])
        .arg(root.join("examples/server/tls_client.dn"))
        .env("SERVER", format!("unix:{}", path.display()))
        .env("PLAIN", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(String::from_utf8_lossy(&out.stdout), "echoed\n", "{}", String::from_utf8_lossy(&out.stderr));
}

#[cfg(unix)]
#[test]
fn unix_sockets_natively() {
    if have("cargo") {
        unix_socket("native");
    }
}

#[cfg(unix)]
#[test]
fn unix_sockets_on_node() {
    if have("node") {
        unix_socket("js");
    }
}

#[test]
fn routes_on_node() {
    if have("node") {
        routes("js");
    }
}

#[test]
fn routes_natively() {
    if have("cargo") {
        routes("native");
    }
}

#[test]
fn routes_on_dart() {
    if have("dart") {
        routes("dart");
    }
}

#[test]
fn serves_on_node() {
    if !have("node") {
        return;
    }
    check("js");
}

#[test]
fn serves_natively() {
    if !have("cargo") {
        return;
    }
    check("native");
}

#[test]
fn serves_on_dart() {
    if !have("dart") {
        return;
    }
    check("dart");
}

/// An `async func` handler that waits holds up no other request: a quick
/// one is answered at once, two slow ones wait side by side, and a handler
/// can ask its own server (a plain one would wait for itself forever).
/// The handlers share the program's top-level values.
fn waits(target: &str) {
    let (mut child, port) = start_example(target, "examples/server/waits.dn");
    let result = std::panic::catch_unwind(|| {
        // Warm up (the first request on Node and Dart loads the handler).
        assert_eq!(ask(port, "GET", "/quick", "").2, "quick");
        let slow = std::thread::spawn(move || ask(port, "GET", "/slow", "").2);
        std::thread::sleep(Duration::from_millis(100));
        let started = std::time::Instant::now();
        assert_eq!(ask(port, "GET", "/quick", "").2, "quick");
        assert!(started.elapsed() < Duration::from_millis(300), "/quick waited for /slow: {:?}", started.elapsed());
        assert_eq!(slow.join().unwrap(), "slow");

        let started = std::time::Instant::now();
        let both: Vec<_> = (0..2).map(|_| std::thread::spawn(move || ask(port, "GET", "/slow", "").2)).collect();
        for t in both {
            assert_eq!(t.join().unwrap(), "slow");
        }
        assert!(started.elapsed() < Duration::from_millis(950), "two slow requests took {:?}", started.elapsed());

        assert_eq!(ask(port, "GET", "/both", "").2, "both: slow");
        // quick, slow, quick, slow, slow, both and its own slow, and this one.
        assert_eq!(ask(port, "GET", "/served", "").2, r#"{"served":8}"#);
    });
    stop(&mut child);
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

#[test]
fn async_handlers_on_node() {
    if have("node") {
        waits("js");
    }
}

#[test]
fn async_handlers_natively() {
    if have("cargo") && have("curl") {
        waits("native");
    }
}

#[test]
fn async_handlers_on_dart() {
    if have("dart") {
        waits("dart");
    }
}

/// Whether this curl speaks HTTP/2 (its features list HTTP2).
fn curl_has_http2() -> bool {
    Command::new("curl").arg("--version").output().map(|o| String::from_utf8_lossy(&o.stdout).contains("HTTP2")).unwrap_or(false)
}

/// HTTPS with no proxy: the server is given a certificate and key, and curl
/// (trusting that certificate) gets the page. A client that connects and
/// never starts the handshake holds up no one, and one speaking plain HTTP
/// to the HTTPS port is turned away while the server goes on.
fn secure(target: &str, h2: bool) {
    let tls = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/tls");
    let cert = tls.join("cert.pem").to_string_lossy().to_string();
    let key = tls.join("key.pem").to_string_lossy().to_string();
    let (mut child, port) = start_with(target, "examples/server/secure.dn", &[("CERT", cert.clone()), ("KEY", key)]);
    let result = std::panic::catch_unwind(|| {
        let get = |path: &str| {
            let out = Command::new("curl")
                .args(["-sS", "--max-time", "20", "--cacert", &cert])
                .arg(format!("https://localhost:{}{}", port, path))
                .output()
                .unwrap();
            assert!(out.status.success(), "curl failed: {}", String::from_utf8_lossy(&out.stderr));
            String::from_utf8_lossy(&out.stdout).to_string()
        };
        assert_eq!(get("/"), "Hello over HTTPS");
        // A client that offers HTTP/2 (as every browser does) gets it where
        // the target speaks it, and one that asks for HTTP/1.1 still gets that.
        if h2 && curl_has_http2() {
            let version = |flag: &str| {
                let out = Command::new("curl")
                    .args(["-sS", "--max-time", "20", "--cacert", &cert, flag, "-w", "\n%{http_version}"])
                    .arg(format!("https://localhost:{}/", port))
                    .output()
                    .unwrap();
                assert!(out.status.success(), "curl {} failed: {}", flag, String::from_utf8_lossy(&out.stderr));
                String::from_utf8_lossy(&out.stdout).to_string()
            };
            assert_eq!(version("--http2"), "Hello over HTTPS\n2");
            assert_eq!(version("--http1.1"), "Hello over HTTPS\n1.1");
        }
        let _silent = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let mut plain = TcpStream::connect(("127.0.0.1", port)).unwrap();
        plain.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        write!(plain, "GET / HTTP/1.1\r\nhost: localhost\r\n\r\n").unwrap();
        let mut back = Vec::new();
        let _ = plain.read_to_end(&mut back);
        assert!(!String::from_utf8_lossy(&back).contains("Hello over HTTPS"));
        let started = std::time::Instant::now();
        assert_eq!(get("/"), "Hello over HTTPS");
        assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
    });
    stop(&mut child);
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

#[test]
fn https_on_node() {
    if have("node") && have("curl") {
        secure("js", true);
    }
}

#[test]
fn https_natively() {
    if have("cargo") && have("curl") {
        secure("native", false);
    }
}

#[test]
fn https_on_dart() {
    if have("dart") && have("curl") {
        secure("dart", false);
    }
}

/// One request with bytes: (status, headers in lower case, body bytes).
fn ask_bytes(port: u16, method: &str, path: &str, headers: &[(&str, &str)], body: &[u8]) -> (u16, String, Vec<u8>) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    let mut head = format!("{} {} HTTP/1.1\r\nhost: 127.0.0.1:{}\r\ncontent-length: {}\r\nconnection: close\r\n", method, path, port, body.len());
    for (k, v) in headers {
        head.push_str(&format!("{}: {}\r\n", k, v));
    }
    head.push_str("\r\n");
    s.write_all(head.as_bytes()).unwrap();
    // A server may refuse a big body before it's all sent.
    let _ = s.write_all(body);
    let mut raw = Vec::new();
    let _ = s.read_to_end(&mut raw);
    let end = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap_or(raw.len());
    let head = String::from_utf8_lossy(&raw[..end]).to_ascii_lowercase();
    let status = head.split_whitespace().nth(1).unwrap_or("0").parse().unwrap_or(0);
    (status, head, raw.get(end + 4..).unwrap_or(&[]).to_vec())
}

/// Files both ways on one target: bytes that arrive as they were sent (all
/// 256 values), a form with a file, a body past the limit (413), a part of a
/// file (Range, 206), downloads that carry on and try again, and a tus
/// upload that goes on after a refused part. `/check` is the program's own
/// client side, so both ends are the target's.
fn files(target: &str) {
    let dir = std::env::temp_dir().join(format!("elysium-files-{}-{}", target, std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let example = root.join("examples/server/files.dn");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_elysium"));
    cmd.args(["run", "--target", target]).arg(&example).current_dir(&dir).env("PORT", "0").stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let mut child = cmd.spawn().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let port: u16 = loop {
        match lines.next() {
            Some(Ok(line)) => {
                if let Some(p) = line.strip_prefix("Listening on http://localhost:") {
                    break p.trim().parse().unwrap();
                }
            }
            _ => {
                let mut err = String::new();
                let _ = child.stderr.take().unwrap().read_to_string(&mut err);
                stop(&mut child);
                panic!("the {} server didn't start: {}", target, err);
            }
        }
    };
    let result = std::panic::catch_unwind(|| {
        let every: Vec<u8> = (0..=255u8).cycle().take(2048).collect();
        let (st, _, body) = ask_bytes(port, "POST", "/echo", &[("content-type", "application/octet-stream")], &every);
        assert_eq!(st, 200);
        assert_eq!(body, every, "the bytes came back changed");
        let big = vec![7u8; 1_100_000];
        assert_eq!(ask_bytes(port, "POST", "/echo", &[], &big).0, 413);
        let (st, head, body) = ask_bytes(port, "GET", "/blob", &[("range", "bytes=10-19")], &[]);
        assert_eq!(st, 206, "{}", head);
        assert!(head.contains("content-range: bytes 10-19/2048"), "{}", head);
        assert_eq!(body, (10..20u8).collect::<Vec<_>>());
        assert_eq!(ask_bytes(port, "GET", "/blob", &[("range", "bytes=5000-")], &[]).0, 416);
        let (st, _, report) = ask_bytes(port, "GET", "/check", &[], &[]);
        assert_eq!(st, 200);
        assert_eq!(
            String::from_utf8_lossy(&report),
            "echo: 200, same bytes\n\
             form: note Lunch, 12.50; photo receipt.png image/png 1024 bytes, sum 71403859\n\
             download: 200, 2048 bytes, sum 978501396\n\
             carried on: 200, 2048 bytes, sum 978501396\n\
             tried again: 200, 512 bytes, sum 706462238\n\
             upload: 200, 10240 bytes, refused once: true\n\
             uploaded file: 10240 bytes, sum 396058890"
        );
    });
    stop(&mut child);
    let _ = std::fs::remove_dir_all(&dir);
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

#[test]
fn files_on_node() {
    if !have("node") {
        return;
    }
    files("js");
}

#[test]
fn files_natively() {
    if !have("cargo") {
        return;
    }
    files("native");
}

#[test]
fn files_on_dart() {
    if !have("dart") {
        return;
    }
    files("dart");
}

/// Stopping `damn run` stops the server it runs (left behind, it would hold
/// its port), and a server on a taken port ends the program, timers or not.
#[cfg(unix)]
#[test]
fn a_stopped_or_failed_server_ends() {
    for target in ["js", "native", "dart"] {
        if (target == "js" && !have("node")) || (target == "dart" && !have("dart")) {
            continue;
        }
        let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = taken.local_addr().unwrap().port();
        let dir = std::env::temp_dir().join(format!("damn-taken-{}-{}", target, std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("taken.dn");
        std::fs::write(&src, format!("func main() {{\n    timer.every(50, () -> {{}})\n    server.listen({}, (req) -> nil)\n}}\n", port)).unwrap();
        let (tell, told) = std::sync::mpsc::channel();
        let file = src.clone();
        std::thread::spawn(move || {
            let _ = tell.send(Command::new(env!("CARGO_BIN_EXE_elysium")).args(["run", "--target", target]).arg(&file).output().unwrap());
        });
        // (A first native build can take minutes while the whole suite runs.)
        let out = told.recv_timeout(Duration::from_secs(600)).unwrap_or_else(|_| panic!("{}: still running on a taken port", target));
        let err = String::from_utf8_lossy(&out.stderr).to_string();
        assert!(out.status.code() == Some(1) && err.contains("can't listen on port"), "{}: {} {}", target, out.status, err);
        let _ = std::fs::remove_dir_all(&dir);

        // Only `damn run` itself is told to stop.
        let (mut child, port) = start(target);
        let _ = Command::new("kill").args(["-TERM", &child.id().to_string()]).status();
        let ended = (0..100).any(|_| {
            std::thread::sleep(Duration::from_millis(100));
            TcpStream::connect(("127.0.0.1", port)).is_err()
        });
        stop(&mut child);
        assert!(ended, "{}: the server went on after `damn run` was stopped", target);
    }
}
