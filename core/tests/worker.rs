//! `--target worker`: a server as a Cloudflare Worker. The built module's
//! fetch is called from Node as Cloudflare calls it (a Request, an env), and
//! a request that would wait for its answer is refused when it's built.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;

/// A server on this computer that answers every request with "far away".
fn far() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut s in listener.incoming().flatten() {
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf);
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 8\r\nconnection: close\r\n\r\nfar away");
        }
    });
    port
}

#[test]
fn a_server_answers_as_a_worker() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = root.join("tests/worker");
    let out = dir.join("out");
    let _ = std::fs::remove_dir_all(&out);
    let built = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "worker"]).arg(dir.join("api.dn")).arg("-o").arg(&out).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let toml = std::fs::read_to_string(out.join("wrangler.toml")).unwrap();
    assert!(toml.contains("main = \"worker.js\"") && toml.contains("nodejs_compat"), "{}", toml);
    let js = std::fs::read_to_string(out.join("worker.js")).unwrap();
    assert!(js.contains("export default { fetch"), "no fetch export");
    std::fs::write(out.join("package.json"), "{\"type\": \"module\"}\n").unwrap();
    let ran = Command::new("node").arg(dir.join("call.mjs")).arg(format!("http://127.0.0.1:{}/", far())).current_dir(&dir).output().expect("run node");
    let said = String::from_utf8_lossy(&ran.stdout).to_string();
    let _ = std::fs::remove_dir_all(&out);
    assert!(ran.status.success(), "{}{}", said, String::from_utf8_lossy(&ran.stderr));
    assert_eq!(
        said,
        "GET /users/7 -> 200 application/json {\"id\":\"7\",\"key\":\"k123\"}\n\
         POST /echo?q=salt%20%26%20pepper -> 200 text/plain; charset=utf-8 POST hi there salt & pepper\n\
         GET /nope -> 404 text/plain; charset=utf-8 Not found\n\
         GET /far -> 200 application/json {\"status\":200,\"body\":\"far away\"}\n\
         GET /broken -> 500 text/plain; charset=utf-8 Server error: position 4 is outside the list (it has 2 items)\n\
         GET / -> 200 text/html; charset=utf-8 <!DOCTYPE html>...\n"
    );
    assert!(String::from_utf8_lossy(&ran.stderr).contains("error in the handler: position 4"), "{}", String::from_utf8_lossy(&ran.stderr));
}

/// A Worker in front of a site (`server.pass`): packages/@damn/agent-pages
/// gives Markdown to who asks for it, and the site's own reply, bytes and
/// headers, to everyone else.
#[test]
fn a_worker_in_front_of_a_site() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let package = root.parent().unwrap().join("packages/@damn/agent-pages/agent-pages.dn");
    let specs = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["test", "--target", "js"]).arg(&package).output().unwrap();
    let said = String::from_utf8_lossy(&specs.stdout).to_string() + &String::from_utf8_lossy(&specs.stderr);
    assert!(specs.status.success() && said.contains("ALL TESTS PASSED"), "{}", said);
    let dir = root.join("tests/worker");
    let out = dir.join("front-out");
    let _ = std::fs::remove_dir_all(&out);
    let built = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "worker"]).arg(dir.join("front.dn")).arg("-o").arg(&out).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    std::fs::write(out.join("package.json"), "{\"type\": \"module\"}\n").unwrap();
    let ran = Command::new("node").arg(dir.join("front.mjs")).current_dir(&dir).output().expect("run node");
    let said = String::from_utf8_lossy(&ran.stdout).to_string();
    let _ = std::fs::remove_dir_all(&out);
    assert!(ran.status.success(), "{}{}", said, String::from_utf8_lossy(&ran.stderr));
    let missing = "\"# 404: page not found\\n\\n`/nope` isn't a page of a test site. It may have moved.\\n\\n- [Sitemap](https://site.test/sitemap.xml)\\n\"";
    let page = "\"# Hello\\n\\nTo [B](https://site.test/b/).\\n\"";
    let html = "\"<html><body><nav>menu</nav><main><h1>Hello</h1><p>To <a href='b/'>B</a>.</p></main></body></html>\"";
    let md = "text/markdown; charset=utf-8 vary=Accept cache=max-age=600 etag=null to=null";
    let site = "text/html; charset=utf-8 vary=Accept-Encoding, Accept cache=max-age=600, no-transform etag=\"1\" to=null";
    assert_eq!(
        said,
        format!(
            "GET / text/html -> 200 {site} {html}\n\
             GET / text/markdown -> 200 {md} {page}\n\
             HEAD / text/markdown -> 200 {md} \"\"\n\
             GET /nope text/markdown -> 404 {md} {missing}\n\
             GET /nope text/html -> 404 {site} \"<h1>no such page</h1>\"\n\
             GET /old/ text/markdown -> 301  vary=Accept cache=no-transform etag=null to=/new/ \"\"\n\
             GET /logo.png text/markdown -> 200 image/png vary=null cache=no-transform etag=null to=null 137,0,255\n\
             POST /send text/markdown -> 200 text/plain;charset=UTF-8 vary=null cache=no-transform etag=null to=null \"POST a body\"\n\
             packed for [\"\",null]: null, echo identity\n\
             packed for [\"gzip, br\",null]: gzip, echo gzip, br\n\
             packed for [\"gzip, br\",\"\"]: null, echo identity\n\
             packed for [\"gzip, br\",\"gzip\"]: gzip, echo gzip\n\
             a page that came unpacked: gzip\n\
             GET / text/markdown -> 200 {md} {page}\n\
             GET / text/html -> 200 {site} {html}\n"
        )
    );
}

#[test]
fn a_request_that_waits_is_refused() {
    let dir = std::env::temp_dir().join(format!("ely-worker-wait-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("wait.dn");
    std::fs::write(&file, "/// Summary: Waits for a request's answer.\nfunc handle(req: Any) -> Any {\n    http.get(\"https://example.com/\") ?? \"none\"\n}\n\nfunc main() {\n    server.listen(8080, handle)\n}\n").unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "worker"]).arg(&file).arg("-o").arg(dir.join("out")).output().unwrap();
    let said = String::from_utf8_lossy(&built.stderr).to_string();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!built.status.success());
    assert!(said.contains("`http.get` in `handle`") && said.contains("async func"), "{}", said);
}

#[test]
fn a_screen_capture_is_refused_where_there_is_no_screen() {
    // (Here with the other builds that refuse what their target can't do.)
    let dir = std::env::temp_dir().join(format!("ely-capture-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("cli.dn");
    std::fs::write(&file, "func main() {\n    screen.capture((png) -> { print(png) })\n}\n").unwrap();
    let ran = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["run", "--target", "js"]).arg(&file).output().unwrap();
    let said = String::from_utf8_lossy(&ran.stderr).to_string();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!ran.status.success());
    assert!(said.contains("`screen.capture` takes a picture of an app's screen") && said.contains("Node"), "{}", said);
}

/// Builds tests/worker/<name>.dn, runs <name>.mjs beside it, and gives what
/// it printed and the wrangler.toml.
fn run_built(name: &str, args: &[String]) -> (String, String) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/worker");
    let out = dir.join(format!("{}-out", name));
    let _ = std::fs::remove_dir_all(&out);
    let built = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "worker"]).arg(dir.join(format!("{}.dn", name))).arg("-o").arg(&out).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let toml = std::fs::read_to_string(out.join("wrangler.toml")).unwrap();
    std::fs::write(out.join("package.json"), "{\"type\": \"module\"}\n").unwrap();
    let ran = Command::new("node").arg(dir.join(format!("{}.mjs", name))).args(args).current_dir(&dir).output().expect("run node");
    let said = String::from_utf8_lossy(&ran.stdout).to_string();
    let _ = std::fs::remove_dir_all(&out);
    assert!(ran.status.success(), "{}{}", said, String::from_utf8_lossy(&ran.stderr));
    (said, toml)
}

/// What building this program as a Worker says when it's refused.
fn refused(name: &str, source: &str) -> String {
    let dir = std::env::temp_dir().join(format!("ely-worker-{}-{}", name, std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("main.dn");
    std::fs::write(&file, source).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "worker"]).arg(&file).arg("-o").arg(dir.join("out")).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!built.status.success(), "it built");
    String::from_utf8_lossy(&built.stderr).to_string()
}

#[test]
fn schedules_are_cron_triggers_and_calls_finish_after_the_reply() {
    let (said, toml) = run_built("jobs", &[format!("http://127.0.0.1:{}/", far())]);
    assert_eq!(
        said,
        "GET /quick -> quick, 0 to wait for\n\
         all done\n\
         GET / -> replied, 1 to wait for\n\
         after the reply: true\n\
         a timer after the reply\n\
         all done\n\
         tidy\n\
         */5 -> undefined, 0 to wait for\n\
         all done\n\
         report: true\n\
         8:00 -> undefined, 0 to wait for\n\
         all done\n"
    );
    assert!(toml.contains("[triggers]\ncrons = [\"*/5 * * * *\", \"0 8 * * *\"]"), "{}", toml);
    let said = refused("often", "schedule \"every 10 seconds\" func job() {\n    print(1)\n}\n\nfunc main() {\n    server.listen(8080, (req) -> { nil })\n}\n");
    assert!(said.contains("`schedule \"every 10 seconds\" func job`") && said.contains("at most once a minute"), "{}", said);
}

#[test]
fn rate_limits_and_files_come_from_damn_json() {
    let (said, toml) = run_built("limits/limits", &[]);
    assert_eq!(said, "/?who=ann -> 200 hello\n/?who=ann -> 429 slow down\n/?who=bob -> 200 hello\n/about -> 200 the file /about.txt\n");
    assert!(toml.contains("[assets]\ndirectory = \"../public\"\nbinding = \"ASSETS\"\n"), "{}", toml);
    assert!(toml.contains("[[ratelimits]]\nname = \"SEARCH\"\nnamespace_id = \"1001\"\nsimple = { limit = 30, period = 10 }\n"), "{}", toml);
    // Elsewhere the program counts by itself, to the same limits.
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/worker/limits/limits.dn");
    for target in ["js", "native"] {
        let ran = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["test", "--target", target]).arg(&file).output().unwrap();
        let said = String::from_utf8_lossy(&ran.stdout).to_string() + &String::from_utf8_lossy(&ran.stderr);
        assert!(ran.status.success() && said.contains("ALL TESTS PASSED"), "{}: {}", target, said);
    }
    let said = refused("limit", "async func handle(req: Any) -> Any {\n    ratelimit.check(\"LOGIN\", \"x\")\n}\n\nfunc main() {\n    server.listen(8080, handle)\n}\n");
    assert!(said.contains("damn.json has no rate limit \"LOGIN\"") && said.contains("main.dn:2:"), "{}", said);
}

/// `durable class`: a Durable Object in a Worker, an object in memory on
/// Node, natively and in Dart.
#[test]
fn a_durable_class_is_a_durable_object() {
    let (said, toml) = run_built("rooms/rooms", &[]);
    let expected = "\
/say?text=one 200 {\"count\":1}
/all 200 {\"good\":true,\"bad\":false,\"lines\":[\"one\",\"a\",\"b\"]}
/set 200 [{\"key\":\"theme\",\"value\":{\"dark\":true}}]
/read?key=theme 200 {\"value\":{\"dark\":true}}
/refuse 200 refused: not today
/ws 426 This address is a WebSocket
/remind 200 ok
an alarm within 300 ms: true
subprotocol chat
subprotocol chat
ann hello Ann at /ws | Ann: hi | ring
bo hello Bo at /ws | Ann: hi
200 [\"one\",\"a\",\"b\"] 200 {\"value\":\"Bo\"} 200 {\"value\":true}
";
    assert_eq!(said, expected);
    // The names and the steps of damn.json, so it takes over a deployed class.
    assert!(toml.contains("[[durable_objects.bindings]]\nname = \"CHAT\"\nclass_name = \"ChatRoom\"\n"), "{}", toml);
    assert!(toml.contains("deleted_classes = [\"Old\"]\nrenamed_classes = [{ from = \"Lounge\", to = \"ChatRoom\" }]\ntag = \"second\"\n"), "{}", toml);
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/worker/rooms/rooms.dn");
    for target in ["js", "native"] {
        let ran = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["test", "--target", target]).arg(&file).output().unwrap();
        let said = String::from_utf8_lossy(&ran.stdout).to_string() + &String::from_utf8_lossy(&ran.stderr);
        assert!(ran.status.success() && said.contains("ALL TESTS PASSED"), "{}: {}", target, said);
    }
}

#[test]
fn a_durable_class_that_cant_work_is_refused() {
    let main = "func main() {\n    server.listen(8080, (req) -> nil)\n}\n";
    for (n, (source, why)) in [
        ("durable class R {\n    var n: Int\n}\n", "nothing gives it `n`"),
        ("durable class R {\n    func a() {\n        this.alarm(5)\n    }\n}\n", "sets when its `func alarm()` runs"),
        ("durable class R {\n    func a() -> Result<Int, String> { ok(1) }\n}\n", "gives a Result"),
        ("durable class R {\n    func a() -> Int { 1 }\n}\nfunc f() -> Any { R() }\n", "isn't made with `R(...)`"),
        ("func f() -> Any { durable.get(\"Q\", \"x\") }\n", "there's no `durable class Q`"),
        ("durable class R {\n    func a() -> Int { 1 }\n}\nfunc f(req: Any) -> Any { durable.connect(\"R\", \"x\", req) }\n", "to take a WebSocket"),
        ("durable class R {\n    func a() -> Int { 1 }\n}\nfunc f() -> Any { durable.get(\"R\", \"x\").a() }\n", "`async func`"),
    ]
    .iter()
    .enumerate()
    {
        let source = format!("{}{}", source, main.replace("nil", if source.contains("f()") { "f()" } else if source.contains("f(req") { "f(req)" } else { "nil" }));
        let said = refused(&format!("durable{}", n), &source);
        assert!(said.contains(why), "{} isn't in: {}", why, said);
    }
}
