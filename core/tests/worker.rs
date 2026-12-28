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
    let built = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "worker"]).arg(dir.join("api.ely")).arg("-o").arg(&out).output().unwrap();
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

#[test]
fn a_request_that_waits_is_refused() {
    let dir = std::env::temp_dir().join(format!("ely-worker-wait-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("wait.ely");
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
    let file = dir.join("cli.ely");
    std::fs::write(&file, "func main() {\n    screen.capture((png) -> { print(png) })\n}\n").unwrap();
    let ran = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["run", "--target", "js"]).arg(&file).output().unwrap();
    let said = String::from_utf8_lossy(&ran.stderr).to_string();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!ran.status.success());
    assert!(said.contains("`screen.capture` takes a picture of an app's screen") && said.contains("Node"), "{}", said);
}
