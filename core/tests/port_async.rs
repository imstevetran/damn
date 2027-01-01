//! A package's async functions, ported by `damn add`, run against a server
//! here: `await`, `fetch`, one module's function awaited in another, a
//! default in the options, `try`. What the porter can't read yet throws, and
//! the rest of the package works.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;

fn has(tool: &str) -> bool {
    Command::new(tool).arg("--version").output().is_ok_and(|o| o.status.success())
}

/// A server that answers with what it was sent, as JSON; `/bad` with a 500.
fn server() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let (mut first, mut length, mut auth, mut kind) = (String::new(), 0usize, String::new(), String::new());
                if reader.read_line(&mut first).unwrap_or(0) == 0 {
                    return;
                }
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                        break;
                    }
                    if let Some((k, v)) = line.trim().split_once(':') {
                        match k.to_ascii_lowercase().as_str() {
                            "content-length" => length = v.trim().parse().unwrap(),
                            "authorization" => auth = v.trim().to_string(),
                            "content-type" => kind = v.trim().to_string(),
                            _ => {}
                        }
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let to = match first.split(' ').nth(1).unwrap() {
                    "/see" => "HTTP/1.1 302 Found\r\nLocation: /".to_string(),
                    "/keep" => "HTTP/1.1 307 Keep\r\nLocation: back".to_string(),
                    "/away" => format!("HTTP/1.1 308 Away\r\nLocation: http://localhost:{}/", port),
                    _ => String::new(),
                };
                if !to.is_empty() {
                    let mut stream = stream;
                    let _ = write!(stream, "{}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", to);
                    return;
                }
                let (status, text) = match first.contains("/bad") {
                    true => ("500 Oops", "no".to_string()),
                    false => {
                        let sent: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                        let method = first.split(' ').next().unwrap();
                        ("200 OK", serde_json::json!({"name": sent["name"], "sent": format!("{} {} {}", method, auth, kind)}).to_string())
                    }
                };
                let mut stream = stream;
                let _ = write!(stream, "HTTP/1.1 {}\r\nContent-Length: {}\r\nX-Made-By: here\r\nConnection: close\r\n\r\n{}", status, text.len(), text);
            });
        }
    });
    port
}

const INDEX: &str = r#"
import { label, twice } from './help.js'
export { twice as double } from './help.js'

export async function post(url: string, token: string, body: object) {
  const r = await fetch(url, { method: "POST", headers: { Authorization: `Bearer ${token}`, "Content-Type": "application/json" }, body: JSON.stringify(body) });
  if (!r.ok) throw new Error(`failed: ${r.status} ${await r.text()}`);
  return r.json();
}
export async function ensure(url: string, names: string[]) {
  const made: string[] = [];
  for (const n of names) {
    const reply = await post(url, "t", { name: label(n) });
    made.push((await twice(reply.name)) + made.length);
  }
  return made;
}
export const quiet = async (url: string, { token = 'none' }: { token?: string } = {}) => {
  try {
    const { name, sent } = await post(url, token, { name: 'q' });
    return name + ' ' + sent;
  } catch (e) {
    return 'caught ' + (e as Error).message;
  }
}
export async function madeBy(url: string) {
  const r = await fetch(url);
  return [r.headers.get('X-Made-By'), r.headers.get('nothing') === null, r.headers.has('nothing'), r.status];
}
// A redirect to this site keeps the token; one elsewhere doesn't.
export async function moved(url: string, path: string) {
  const r = await fetch(url + path, { method: 'POST', headers: { Authorization: 'secret', 'Content-Type': 'text/x' }, body: '{"name":"m"}' });
  return [r.redirected, r.url === url, (await r.json()).sent];
}
export async function all(url: string, names: string[]) {
  return Promise.all(names.map(async (n) => post(url, 't', { name: n })));
}
export function later(url: string) {
  return post(url, 't', {}).then((r) => r.name);
}
export function plain(n: string) { return label(n) + '!'; }
"#;

/// A chosen function called, patterns as a lambda's parameters, `Object.entries`.
const CALL: &str = r#"
type Meta = Record<string, string | undefined>;
export function rows(meta: Meta) {
  return Object.entries(meta)
    .filter((e): e is [string, string] => e[1] !== undefined && e[1] !== '')
    .map(([k, v]) => `${k}=${v}`).join(',');
}
export function rows2(meta: Meta) {
  return Object.entries(meta).filter(([, v]) => Boolean(v)).map(([k, v], i) => `${i}${k}=${v}`).join(',');
}
export function fmt(x: string) { return { title: x, body: x + "!" }; }
export async function make(input: string, options: { format?: (x: string) => { title: string; body: string } }) {
  const { title, body } = (options.format ?? fmt)(input);
  return title + body;
}
export function pick(loud: boolean, x: string) { return (loud ? fmt : (s: string) => ({ title: s }))(x).title; }
export function back(o: Meta) { return Object.fromEntries(Object.entries(o).map(([k, v = 'none']) => [k.toUpperCase(), v])); }
export function total(xs: { n: number, tag?: { name: string } }[]) { return xs.reduce((t, { n, tag: { name } = { name: '-' } }) => t + n + name, ''); }
export function vals(o: Meta) { return [Object.values(o), Object.entries(['x', 'y']), Object.entries({})]; }
"#;

const APP: &str = r##"import "#/poster" as poster

async func main() {
    let url = "http://127.0.0.1:PORT/"
    try {
        print(js.get(await poster.post(url, "tok", {"name": "x"}), "sent"))
        print(await poster.ensure(url, ["a", " b "]))
        print(await poster.quiet(url, nil))
        print(await poster.quiet(url + "bad", {"token": "z"}))
        print(json.stringify(await poster.madeBy(url)))
        print(json.stringify(await poster.moved(url, "see")))
        print(json.stringify(await poster.moved(url, "keep")))
        print(json.stringify(await poster.moved(url, "away")))
        print(await poster.double("ab"))
        print(poster.plain("p"))
    } catch e {
        print("failed: " + e.message)
    }
    try {
        print(await poster.all(url, ["a"]))
    } catch e {
        print(string.contains(e.message, "isn't ported yet"))
    }
    try {
        print(poster.later(url))
    } catch e {
        print(string.contains(e.message, "isn't ported yet"))
    }
}
"##;

const CALL_APP: &str = r##"import "#/call" as call

async func main() throws {
    let meta = {"a": "1", "b": nil, "c": "", "d": "4"}
    print(call.rows(meta))
    print(call.rows2(meta))
    print(await call.make("t", {}))
    print(await call.make("t", {"format": (x: Any) -> { return {"title": "<", "body": x} }}))
    print(call.pick(true, "p"))
    print(call.pick(false, "q"))
    print(call.back({"x": "1", "y": "2"}))
    print(call.total([{"n": 1, "tag": {"name": "a"}}, {"n": 2}]))
    print(call.vals({"x": "1", "y": "2"}))
}
"##;

const CALL_PRINTS: &str = "a=1,d=4\n0a=1,1d=4\ntt!\n<t\np\nq\n{\"X\": \"1\", \"Y\": \"2\"}\n1a2-\n[[\"1\", \"2\"], [[\"0\", \"x\"], [\"1\", \"y\"]], []]\n";

const PRINTS: &str = "POST Bearer tok application/json\n[\"AA0\", \"BB1\"]\nq POST Bearer none application/json\ncaught failed: 500 no\n[\"here\",true,false,200]\n[true,true,\"GET secret \"]\n[true,false,\"POST secret text/x\"]\n[true,false,\"POST  text/x\"]\nabab\nP!\ntrue\ntrue\n";

#[test]
fn async_functions_and_fetch() {
    let root = std::env::temp_dir().join(format!("ely-port-async-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (pkg, app) = (root.join("poster"), root.join("app"));
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(pkg.join("package.json"), r#"{"name":"poster","version":"1.0.0","license":"MIT","type":"module","main":"./src/index.ts"}"#).unwrap();
    std::fs::write(pkg.join("src/index.ts"), INDEX).unwrap();
    std::fs::write(pkg.join("src/help.ts"), "export function label(n: string): string { return n.trim().toUpperCase(); }\nexport async function twice(s: string): Promise<string> { return s + s; }\n").unwrap();
    let call = root.join("call");
    std::fs::create_dir_all(&call).unwrap();
    std::fs::write(call.join("package.json"), r#"{"name":"call","version":"1.0.0","license":"MIT","main":"index.ts"}"#).unwrap();
    std::fs::write(call.join("index.ts"), CALL).unwrap();
    std::fs::write(app.join("calls.dn"), CALL_APP).unwrap();
    std::fs::write(app.join("damn.json"), r#"{"name": "app"}"#).unwrap();
    std::fs::write(app.join("app.dn"), APP.replace("PORT", &server().to_string())).unwrap();
    let damn = |args: &[&str], dir: &Path| {
        let o = Command::new(env!("CARGO_BIN_EXE_damn")).args(args).current_dir(dir).output().unwrap();
        (o.status.success(), String::from_utf8_lossy(&o.stdout).to_string(), String::from_utf8_lossy(&o.stderr).to_string())
    };
    let (ok, out, err) = damn(&["add", "../poster", "--private"], &app);
    assert!(ok && out.contains("await poster.post(") && err.contains("Left out 2"), "{}{}", out, err);
    let (ok, out, err) = damn(&["add", "../call", "--private"], &app);
    assert!(ok && !err.contains("Left out"), "{}{}", out, err);
    std::thread::scope(|s| {
        for (target, there) in [("native", true), ("js", has("node")), ("dart", has("dart"))] {
            if there {
                let (damn, app) = (&damn, &app);
                s.spawn(move || {
                    let (_, out, err) = damn(&["run", "--target", target, "app.dn"], app);
                    assert_eq!(out, PRINTS, "{}: {}", target, err);
                    let (_, out, err) = damn(&["run", "--target", target, "calls.dn"], app);
                    assert_eq!(out, CALL_PRINTS, "{}: {}", target, err);
                });
            }
        }
    });
    let _ = std::fs::remove_dir_all(&root);
}
