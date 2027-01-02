//! Compile pipeline: type-check → MIR → LLVM → link.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::ast;
use crate::error;
use crate::ownership;
use crate::type_checker;

use super::desugar::{desugar_contracts, desugar_destructuring, desugar_implicit_self, desugar_interface_is, fill_class_defaults, fill_prop_defaults};
use super::imports::load_with_imports;
use super::source::{has_imports, read_source};
use super::stubs::{filter_stubs, filter_stubs_raw};

pub fn check_file(file: &PathBuf, env: &str) -> error::Result<()> {
    readable_settings(file)?;
    let (_source, mut program) = if has_imports(file)? {
        let (src, p, aliases) = load_with_imports(file)?;
        (src, filter_stubs(p, &aliases, env))
    } else {
        let source = read_source(file)?;
        let program = crate::elyx::parse_file(file, &source)?;
        let program = filter_stubs_raw(program, env);
        (source, program)
    };
    super::worker::lower(&mut program, file, None)?;
    super::platform::select_platform(&mut program, None)?;
    desugar_destructuring(&mut program);
    desugar_implicit_self(&mut program);
    desugar_contracts(&mut program);
    desugar_interface_is(&mut program);
    fill_class_defaults(&mut program);
    crate::middle::hardware::lower(&mut program, Some(file.as_path()))?;

    // Check the program as written, before the native backend's rewrites.
    let mut type_checker = type_checker::TypeChecker::new();
    if let Err(first) = type_checker.check_program(&program) {
        let all = type_checker.errors();
        if all.len() > 1 {
            eprintln!("{} problems:", all.len());
            for e in all.iter().skip(1) {
                // Each with where it is (the first is shown in full below).
                let at = e.span.as_ref().and_then(crate::error::sources::locate);
                match at {
                    Some((path, line, col)) => eprintln!("  - {}:{}:{}: {}", path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), line, col, e.message),
                    None => eprintln!("  - {}", e.message),
                }
            }
            eprintln!("and first:");
        }
        return Err(first);
    }

    let mut ownership = ownership::OwnershipChecker::new();
    ownership.check_program(&program)?;
    // A component's props a use leaves out get their defaults.
    fill_prop_defaults(&mut program);

    let checks = type_checker.runtime_checks();
    if !checks.is_empty() {
        println!(
            "{} contract check{} the compiler couldn't prove; {} run when the program runs:",
            checks.len(),
            if checks.len() == 1 { "" } else { "s" },
            if checks.len() == 1 { "it will" } else { "they will" }
        );
        for c in checks {
            println!("  - {}", c);
        }
    }
    println!("Type check passed.");
    Ok(())
}

/// Every problem `check` would find in `file`, without printing anything
/// (for the language server): the type checker's, else the first from
/// loading or ownership.
pub fn diagnose(file: &PathBuf, env: &str) -> Vec<error::CompileError> {
    let loaded = (|| -> error::Result<ast::Program> {
        let mut program = if has_imports(file)? {
            let (_, p, aliases) = load_with_imports(file)?;
            filter_stubs(p, &aliases, env)
        } else {
            let source = read_source(file)?;
            filter_stubs_raw(crate::elyx::parse_file(file, &source)?, env)
        };
        super::worker::lower(&mut program, file, None)?;
        super::platform::select_platform(&mut program, None)?;
        desugar_destructuring(&mut program);
        desugar_implicit_self(&mut program);
        desugar_contracts(&mut program);
        desugar_interface_is(&mut program);
    fill_class_defaults(&mut program);
        crate::middle::hardware::lower(&mut program, Some(file.as_path()))?;
        Ok(program)
    })();
    let program = match loaded {
        Ok(p) => p,
        Err(e) => return vec![e],
    };
    let mut type_checker = type_checker::TypeChecker::new();
    if let Err(first) = type_checker.check_program(&program) {
        let all = type_checker.errors();
        return if all.is_empty() { vec![first] } else { all.to_vec() };
    }
    let mut ownership = ownership::OwnershipChecker::new();
    match ownership.check_program(&program) {
        Ok(_) => Vec::new(),
        Err(e) => vec![e],
    }
}

/// An error when the project's damn.json can't be read.
pub fn readable_settings(file: &Path) -> error::Result<()> {
    match crate::epm::manifest::unreadable(file) {
        Some((path, _, _, why)) => Err(error::CompileError::new(format!("{}: {}", path.display(), why))),
        None => Ok(()),
    }
}

/// One problem `check` found, placed: what a coding agent reads.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub file: String,
    pub line: usize,
    pub column: usize,
    pub length: usize,
    pub message: String,
    pub help: Option<String>,
    /// The line of source it's on.
    pub source: String,
}

/// The .ely and .elyx files of `paths`: files as given, folders walked
/// (leaving out hidden folders, installed packages and build output).
pub fn source_files(paths: &[PathBuf]) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
        entries.sort();
        for p in entries {
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if p.is_dir() {
                let skip = name.starts_with('.') || ["elysium_modules", "damn_modules", "node_modules", "target", "build", "dist", "out"].contains(&name.as_str()) || name.ends_with("_xcode");
                if !skip {
                    walk(&p, out);
                }
            } else if crate::driver::source::without_code_ext(&name) != name {
                out.push(p);
            }
        }
    }
    let mut out = Vec::new();
    for p in paths {
        if p.is_dir() {
            walk(p, &mut out);
        } else {
            out.push(p.clone());
        }
    }
    out
}

/// Every problem in `files`, each once (a file another imports is checked
/// with it, and its problems aren't said twice).
pub fn problems_in(files: &[PathBuf], env: &str) -> Vec<Problem> {
    crate::elyx::parsed_once(|| each_problem_in(files, env))
}

fn each_problem_in(files: &[PathBuf], env: &str) -> Vec<Problem> {
    let here = std::env::current_dir().ok().and_then(|d| d.canonicalize().ok());
    let shown = |p: &Path| -> String {
        let full = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
        here.as_ref().and_then(|h| full.strip_prefix(h).ok().map(|r| r.display().to_string())).unwrap_or_else(|| p.display().to_string())
    };
    let mut out: Vec<Problem> = Vec::new();
    // The projects' damn.json: a build would go on without its settings.
    let folders: std::collections::BTreeSet<&Path> = files.iter().filter_map(|f| f.parent()).collect();
    for folder in folders {
        let folder = if folder.as_os_str().is_empty() { Path::new(".") } else { folder };
        if let Some((path, line, column, message)) = crate::epm::manifest::unreadable(folder) {
            let source = fs::read_to_string(&path).ok().and_then(|t| t.lines().nth(line.saturating_sub(1)).map(String::from)).unwrap_or_default();
            let p = Problem { file: shown(&path), line, column, length: 1, message, help: None, source };
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    for file in files {
        let env = super::resolve_env_alias(file, env);
        for e in diagnose(file, &env) {
            let placed = e.span.as_ref().and_then(|s| error::sources::locate(s).map(|(path, line, col)| (s.file, s.length, path, line, col)));
            let p = match placed {
                Some((id, len, path, line, col)) => {
                    let source = error::sources::file(id).and_then(|(_, t)| t.lines().nth(line - 1).map(String::from)).unwrap_or_default();
                    Problem { file: shown(&path), line, column: col, length: len.max(1), message: e.message.clone(), help: e.help.clone(), source }
                }
                None => Problem { file: shown(file), line: 0, column: 0, length: 0, message: e.message.clone(), help: e.help.clone(), source: String::new() },
            };
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// `damn check` of files and folders, written `human`, `short` or `json`;
/// fails (exit 1) when there's a problem.
pub fn check_paths(paths: &[PathBuf], env: &str, format: &str) -> error::Result<()> {
    if !matches!(format, "human" | "short" | "json") {
        return Err(error::CompileError::new(format!("`{}` isn't a format check writes: use human, short or json", format)));
    }
    for p in paths {
        if !p.exists() {
            return Err(error::CompileError::new(format!("there's no file or folder `{}`", p.display())));
        }
    }
    let files = source_files(paths);
    let problems = problems_in(&files, env);
    let n = files.len();
    let files_said = format!("{} file{}", n, if n == 1 { "" } else { "s" });
    match format {
        "json" => {
            let list: Vec<serde_json::Value> = problems
                .iter()
                .map(|p| {
                    serde_json::json!({
                        "file": p.file, "line": p.line, "column": p.column, "length": p.length,
                        "message": p.message, "help": p.help, "source": p.source,
                    })
                })
                .collect();
            println!("{}", serde_json::json!({"ok": problems.is_empty(), "files": n, "problems": list}));
        }
        "short" => {
            for p in &problems {
                println!("{}:{}:{}: {}", p.file, p.line, p.column, p.message);
                if let Some(h) = &p.help {
                    println!("  fix: {}", h);
                }
            }
            if problems.is_empty() {
                println!("no problems in {}", files_said);
            } else {
                println!("{} problem{} in {}", problems.len(), if problems.len() == 1 { "" } else { "s" }, files_said);
            }
        }
        _ => {
            for p in &problems {
                eprintln!("error: {}", p.message);
                if p.line > 0 {
                    let margin = " ".repeat(p.line.to_string().len());
                    let lead: String = p.source.chars().take(p.column - 1).map(|c| if c == '\t' { '\t' } else { ' ' }).collect();
                    let len = p.length.min(p.source.chars().count().saturating_sub(p.column - 1)).max(1);
                    eprintln!("{m} --> {}:{}:{}\n{m} |\n{} | {}\n{m} | {}{}", p.file, p.line, p.column, p.line, p.source, lead, "^".repeat(len), m = margin);
                }
                if let Some(h) = &p.help {
                    eprintln!("  help: {}", h);
                }
                eprintln!();
            }
            if problems.is_empty() {
                println!("Type check passed: {}.", files_said);
            } else {
                eprintln!("{} problem{} in {}", problems.len(), if problems.len() == 1 { "" } else { "s" }, files_said);
            }
        }
    }
    if !problems.is_empty() {
        std::process::exit(1);
    }
    Ok(())
}

// ==================== JavaScript target (Phase 6) ====================

/// Load, desugar and check a program for the JavaScript backend, then write
/// it out. Returns the path written. Checking happens before the native-only
/// rewrites, so the backend sees `for` loops, records and module calls as
/// written.
pub fn build_js(file: &PathBuf, output: Option<PathBuf>, env: &str, test: bool) -> error::Result<PathBuf> {
    build_js_mapped(file, output, env, test, false)
}

/// With `inline`, the source map is inside the script and names the files
/// by their full paths (a program run here); else it's `<out>.map` beside
/// it, naming them from the program's folder.
fn build_js_mapped(file: &PathBuf, output: Option<PathBuf>, env: &str, test: bool, inline: bool) -> error::Result<PathBuf> {
    use crate::backend::sourcemap::{self, Names};
    let (program, type_checker) = load_checked(file, env, "js")?;
    let mode = if test { crate::backend::js::JsMode::Test } else { crate::backend::js::JsMode::Run };
    let home = file.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let names = if inline { Names::Absolute } else { Names::RelativeTo(&home) };
    let mapped = crate::backend::js::emit_program_mapped(&program, Some(&type_checker), mode, names);
    let out = output.unwrap_or_else(|| file.with_extension("js"));
    let mut js = mapped.code;
    if let Some(map) = mapped.map {
        if inline {
            js.push_str(&sourcemap::inline(&map));
        } else {
            let map_file = PathBuf::from(format!("{}.map", out.display()));
            write_file(&map_file, &map)?;
            js.push_str(&format!("//# sourceMappingURL={}", map_file.file_name().unwrap().to_string_lossy()));
        }
        js.push('\n');
    }
    fs::write(&out, js).map_err(|e| error::CompileError::new(format!("couldn't write {}: {}", out.display(), e)))?;
    Ok(out)
}

/// `--target worker`: a Cloudflare Worker. The program as JavaScript, as an
/// ES module whose `fetch` answers each request with the handler
/// `server.listen` gave (`main` runs on the first request); `env.get` reads
/// the Worker's variables and secrets. `dir` gets worker.js, its source map
/// and, unless there is one, a wrangler.toml to deploy it with.
pub fn build_worker(file: &PathBuf, dir: &Path, env: &str) -> error::Result<(PathBuf, super::worker::Config)> {
    use crate::backend::sourcemap::Names;
    let (program, type_checker) = load_checked(file, env, "worker")?;
    let home = file.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let config = super::worker::Config::of(file, &program)?;
    let (mapped, asks) = crate::backend::js::emit_worker_mapped(&program, Some(&type_checker), Names::RelativeTo(&home));
    let code = mapped.code;
    // A request that waits for its answer (outside an async func) needs a
    // thread to wait on, which a Worker doesn't have.
    let mut waits: Vec<String> = asks;
    let mut func = String::from("the top level");
    for line in code.lines() {
        let t = line.trim_start();
        if let Some(rest) = t.strip_prefix("function ").or_else(|| t.strip_prefix("async function ")) {
            func = rest.split('(').next().unwrap_or("").to_string();
        }
        for (m, shown) in [("__ely.http.", "http"), ("__ely.transport.", "transport")] {
            if let Some(i) = line.find(m) {
                let call: String = line[i + m.len()..].chars().take_while(|c| c.is_alphanumeric()).collect();
                let what = format!("`{}.{}` in `{}`", shown, call, func.trim_start_matches('$'));
                if !waits.contains(&what) {
                    waits.push(what);
                }
            }
        }
    }
    if !waits.is_empty() {
        return Err(error::CompileError::new(format!(
            "in a Worker, a request can't wait for its answer: {} {}. Make the function an `async func` (and the handler too), so the request goes through fetch while the Worker waits",
            waits.join(", "),
            if waits.len() == 1 { "does" } else { "do" }
        )));
    }
    fs::create_dir_all(dir).map_err(|e| error::CompileError::new(format!("couldn't make {}: {}", dir.display(), e)))?;
    let out = dir.join("worker.js");
    let mut js = String::from("// A Cloudflare Worker, made by `damn build --target worker`.\nglobalThis.__elyWorker = true;\n");
    js.push_str(&code);
    js.push_str(&config.exports());
    if let Some(map) = mapped.map {
        // The two lines put before the program move its lines down.
        let map = map.replacen("\"mappings\":\"", "\"mappings\":\";;", 1);
        write_file(&dir.join("worker.js.map"), &map)?;
        js.push_str("//# sourceMappingURL=worker.js.map\n");
    }
    fs::write(&out, js).map_err(|e| error::CompileError::new(format!("couldn't write {}: {}", out.display(), e)))?;
    let toml = dir.join("wrangler.toml");
    if !toml.exists() {
        let stem = file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "app".into());
        let name: String = stem.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
        let text = format!(
            "# Deploy with `npx wrangler deploy` here (`npx wrangler dev` runs it on this computer).\n\
             # Variables go in [vars]; secrets with `npx wrangler secret put NAME`. env.get reads both.\n\
             name = \"{}\"\n\
             main = \"worker.js\"\n\
             compatibility_date = \"2025-09-01\"\n\
             # Buffer and the parts of Node the runtime uses.\n\
             compatibility_flags = [\"nodejs_compat\"]\n\
             upload_source_maps = true\n",
            name.trim_matches('-')
        );
        write_file(&toml, &text)?;
    }
    config.write(dir)?;
    Ok((out, config))
}

/// `damn run --target worker`: the Worker on this computer, through Node,
/// as `wrangler dev` would run it: each request to the port (PORT, else
/// 8787) goes to its fetch, with this computer's environment as its env.
pub fn run_worker(file: &PathBuf, env: &str) -> error::Result<()> {
    let dir = std::env::temp_dir().join(format!("ely-worker-{}", std::process::id()));
    let (_, config) = build_worker(file, &dir, env)?;
    if config.has_durable() {
        let _ = fs::remove_dir_all(&dir);
        return Err(error::CompileError::new("a Worker with a durable class runs here with `npx wrangler dev`, in the folder `damn build --target worker` writes. (`damn run --target js` runs the program itself, its objects kept in memory)"));
    }
    write_file(&dir.join("package.json"), "{\"type\": \"module\"}\n")?;
    write_file(&dir.join("here.mjs"), &config.here(WORKER_HERE))?;
    let node = which("node").ok_or_else(|| error::CompileError::new("running a Worker here needs Node (or `npx wrangler dev` in the built folder)".to_string()))?;
    let status = Command::new(node).arg("--enable-source-maps").arg(dir.join("here.mjs")).status().map_err(|e| error::CompileError::new(format!("couldn't start node: {}", e)))?;
    let _ = fs::remove_dir_all(&dir);
    if !status.success() {
        std::process::exit(status.code().unwrap_or(1));
    }
    Ok(())
}

/// Serves a built Worker from Node (`run_worker`).
const WORKER_HERE: &str = r#"import http from "node:http";
import fs from "node:fs";
// (A Worker's clock is UTC.)
process.env.TZ = "UTC";
const { default: worker } = await import("./worker.js");
const ctx = { waitUntil() {}, passThroughOnException() {} };
// Its cron triggers, at the start of each minute.
const crons = CRONS, days = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];
const fits = (field, now, least) => field.split(",").some((part) => {
  const [range, step = 1] = part.split("/");
  const [a, b = part.includes("/") ? 99 : a] = range === "*" ? [least, 99] : range.split("-").map((x) => (days.includes(x) ? days.indexOf(x) : Number(x)));
  return now >= a && now <= b && (now - a) % step === 0;
});
const minute = () => {
  const t = new Date(), now = [t.getMinutes(), t.getHours(), t.getDate(), t.getMonth() + 1, t.getDay()];
  for (const cron of crons) if (cron.split(" ").every((f, i) => fits(f, now[i], i === 2 || i === 3 ? 1 : 0))) worker.scheduled({ cron, scheduledTime: t.getTime() }, env, ctx).catch(() => {});
  setTimeout(minute, 60000 - (Date.now() % 60000));
};
if (crons.length) setTimeout(minute, 60000 - (Date.now() % 60000));
const port = Number(process.env.PORT || 8787);
const env = Object.fromEntries(Object.entries(process.env).filter(([, v]) => typeof v === "string"));
// The files it's deployed with (damn.json's "assets"): Cloudflare serves
// them itself, and the Worker answers what isn't one.
const assets = ASSETS_FOLDER, types = { html: "text/html", css: "text/css", js: "text/javascript", json: "application/json", svg: "image/svg+xml", png: "image/png", jpg: "image/jpeg", webp: "image/webp", txt: "text/plain", md: "text/markdown", ico: "image/x-icon", wasm: "application/wasm" };
const file = (request) => {
  const p = decodeURIComponent(new URL(request.url).pathname);
  if (/^GET|HEAD$/.test(request.method) && !p.split("/").includes("..")) for (const at of [p, p + "/index.html", p + ".html"]) {
    const path = assets + "/" + at;
    if (fs.existsSync(path) && fs.statSync(path).isFile()) return new Response(fs.readFileSync(path), { headers: { "content-type": types[at.split(".").pop()] || "application/octet-stream" } });
  }
  return new Response("Not found", { status: 404 });
};
if (assets) env.ASSETS = { fetch: async (request) => file(request) };
http.createServer(async (req, res) => {
  const chunks = [];
  for await (const c of req) chunks.push(c);
  const body = Buffer.concat(chunks);
  const headers = new Headers();
  for (const [k, v] of Object.entries(req.headers)) headers.set(k, Array.isArray(v) ? v.join(", ") : String(v));
  const request = new Request("http://localhost:" + port + req.url, { method: req.method, headers, body: req.method === "GET" || req.method === "HEAD" ? undefined : body });
  const own = assets && !WORKER_FIRST ? file(request) : null;
  const reply = own && own.status === 200 ? own : await worker.fetch(request, env, ctx);
  res.writeHead(reply.status, Object.fromEntries(reply.headers));
  res.end(Buffer.from(await reply.arrayBuffer()));
}).listen(port, "127.0.0.1", () => console.log("The Worker is on http://localhost:" + port));
"#;

/// Load a program (with its imports), keep the bodies for `target`, desugar
/// what every non-native backend shares, and type-check it.
pub fn load_checked(file: &PathBuf, env: &str, target: &str) -> error::Result<(ast::Program, type_checker::TypeChecker)> {
    let mut program = if has_imports(file)? {
        let (_src, p, aliases) = load_with_imports(file)?;
        filter_stubs(p, &aliases, env)
    } else {
        let source = read_source(file)?;
        let program = crate::elyx::parse_file(file, &source)?;
        filter_stubs_raw(program, env)
    };
    super::worker::lower(&mut program, file, Some(target))?;
    super::platform::select_platform(&mut program, Some(target))?;
    // (A Worker is a program in JavaScript in everything else.)
    let target = if target == "worker" { "js" } else { target };
    refuse_screen_capture(&mut program, target)?;
    super::npm::refuse(&program, target)?;
    // ("native": the host decides, in `screen_code`. "js" runs the specs.)
    if !matches!(target, "js" | "native") {
        refuse_video(&program, target)?;
    }
    if !matches!(target, "js" | "native") {
        refuse_microphone(&program, file, target)?;
    }
    // A server's own page: built now, its files written into the program.
    if matches!(target, "js" | "native" | "dart") {
        embed_pages(&mut program, file, env)?;
    }
    desugar_destructuring(&mut program);
    desugar_implicit_self(&mut program);
    desugar_contracts(&mut program);
    desugar_interface_is(&mut program);
    fill_class_defaults(&mut program);
    crate::middle::hardware::lower(&mut program, Some(file.as_path()))?;
    let mut type_checker = type_checker::TypeChecker::new();
    type_checker.check_program(&program)?;
    // A component's props a use leaves out get their defaults.
    fill_prop_defaults(&mut program);
    // A game draws its components itself (`game.ui`): they become classes
    // whose `render` gives the view tree as data, on every target.
    if uses_game_ui(&program) {
        crate::backend::native_ui::lower_components(&mut program);
        // The classes are new expressions: the checker's types are found by
        // each expression's place, so they're checked again (otherwise one
        // could be given the type of something checked before at its place).
        // The new checker is kept even if it finds a problem: the first
        // one's places are stale now, and an expression the new one didn't
        // type is compiled the general way, which is always right.
        let mut again = type_checker::TypeChecker::new();
        let _ = again.check_program(&program);
        type_checker = again;
    }
    Ok((program, type_checker))
}

/// A `Video` view plays in a web page and in SwiftUI's apps so far: the other
/// targets refuse it when they're built.
pub(super) fn refuse_video(program: &ast::Program, target: &str) -> error::Result<()> {
    fn has(cs: &[ast::ViewChild]) -> bool {
        cs.iter().any(|c| match c {
            ast::ViewChild::View(v) => v.name == "Video" || has(&v.children),
            ast::ViewChild::If { then, els, .. } => has(then) || has(els),
            ast::ViewChild::For { body, .. } => has(body),
            ast::ViewChild::Splice { .. } => false,
        })
    }
    fn has_edit(v: &ast::ViewNode) -> bool {
        fn within(cs: &[ast::ViewChild]) -> bool {
            cs.iter().any(|c| match c {
                ast::ViewChild::View(v) => has_edit(v),
                ast::ViewChild::If { then, els, .. } => within(then) || within(els),
                ast::ViewChild::For { body, .. } => within(body),
                ast::ViewChild::Splice { .. } => false,
            })
        }
        (v.name == "Video" && v.args.iter().any(|a| matches!(a.name.as_deref(), Some("parts" | "sound")))) || within(&v.children)
    }
    let views = || program.items.iter().filter_map(|i| if let ast::Item::Component(c) = &i.value { c.view.as_ref() } else { None });
    if target == "web" {
        if views().any(has_edit) {
            return Err(error::CompileError::new("a `Video`'s `parts` and `sound` work in SwiftUI apps so far: build with --target swiftui-macos (a Mac app) or --target swiftui (an iPhone app)"));
        }
        return Ok(());
    }
    if !views().any(|v| v.name == "Video" || has(&v.children)) {
        return Ok(());
    }
    let here = match target {
        "flutter" => "a Flutter app (the default for phones, and for `damn run` of an app on a computer)",
        "compose" => "a Jetpack Compose app",
        "dart" => "a Dart program",
        _ => "a program without an app's screen",
    };
    Err(error::CompileError::new(format!(
        "`Video` doesn't play in {} yet: build with --target web, --target swiftui-macos (a Mac app) or --target swiftui (an iPhone app)",
        here
    )))
}

/// damn.json's `"permissions": {"microphone": "To record your voice."}`: why
/// the app listens (or looks: "camera"), in the words the system shows when
/// it asks.
pub(super) fn permission_reason(file: &Path, what: &str) -> Option<String> {
    let root = crate::driver::imports::find_project_root(file.canonicalize().ok()?.parent()?)?;
    let text = fs::read_to_string(crate::epm::manifest::project_file(&root)).ok()?;
    let manifest: serde_json::Value = serde_json::from_str(&text).ok()?;
    manifest["permissions"][what].as_str().map(str::trim).filter(|w| !w.is_empty()).map(String::from)
}

/// The `microphone` and `camera` modules work in a Mac app, which says why it
/// listens and looks (macOS stops an app that asks without a reason); the
/// other targets refuse them when they're built.
pub(super) fn refuse_microphone(program: &ast::Program, file: &Path, target: &str) -> error::Result<()> {
    let has = |class: &str, method: &str| program.items.iter().any(|i| matches!(&i.value, ast::Item::Class(c) if c.name.ends_with(class) && c.methods.iter().any(|m| m.name == method) && c.fields.len() == 1));
    if has("TrackingRun", "stop") && target != "swiftui-macos" {
        return Err(error::CompileError::new("`tracking` works in a Mac app so far: build with --target swiftui-macos"));
    }
    for (module, class, needs) in [("microphone", "Microphone", &["microphone"][..]), ("camera", "Camera", &["camera", "microphone"])] {
        if !has(class, "record") {
            continue;
        }
        if target != "swiftui-macos" {
            return Err(error::CompileError::new(format!("`{}` works in a Mac app so far: build with --target swiftui-macos", module)));
        }
        for what in needs {
            if permission_reason(file, what).is_none() {
                return Err(error::CompileError::new(format!(
                    "this app uses the {what}, so damn.json has to say why, in the words macOS shows when it asks: \"permissions\": {{\"{what}\": \"To record {}.\"}}",
                    if *what == "camera" { "you" } else { "your voice" }
                )));
            }
        }
    }
    Ok(())
}

/// `damn test` is running: the specs, not the app.
pub static TESTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `screen.capture` takes a picture of an app's screen, and `screen.captureDisplay`
/// asks the browser for one: a target with no screen of the app's (a program
/// on Node, natively, in Dart, on a board) refuses them when it's built.
/// Under `damn test` they give nil instead: a file's specs can run though
/// a function in it takes a picture.
fn refuse_screen_capture(program: &mut ast::Program, target: &str) -> error::Result<()> {
    use ast::Expr;
    let testing = TESTING.load(std::sync::atomic::Ordering::Relaxed);
    let mut found: Option<String> = None;
    let mut visit = |e: &mut Expr| {
        if testing {
            if let Expr::MethodCall { object, method, args } = e {
                if matches!(&object.value, Expr::Identifier(m) if m == "screen") && (method == "capture" || method == "captureDisplay") && args.len() == 1 {
                    let f = args.remove(0);
                    let nil = ast::Node::new(Expr::Literal(ast::Node::new(ast::Literal::Nil, f.span.clone())), f.span.clone());
                    *e = Expr::Call { callee: Box::new(f), args: vec![nil] };
                    return;
                }
            }
        }
        if let Expr::MethodCall { object, method, .. } = e {
            if matches!(&object.value, Expr::Identifier(m) if m == "screen") && (method == "capture" || method == "captureDisplay") {
                let ok = match method.as_str() {
                    "capture" => matches!(target, "web" | "flutter"),
                    _ => target == "web",
                };
                if !ok && found.is_none() {
                    found = Some(method.clone());
                }
            }
        }
    };
    fn view(v: &mut ast::ViewNode, f: &mut dyn FnMut(&mut ast::Expr)) {
        for a in &mut v.args {
            ast::walk_expr_mut(&mut a.value, f);
        }
        for h in &mut v.handlers {
            ast::walk_block_exprs_mut(&mut h.body, f);
        }
        children(&mut v.children, f);
    }
    fn children(cs: &mut [ast::ViewChild], f: &mut dyn FnMut(&mut ast::Expr)) {
        for c in cs {
            match c {
                ast::ViewChild::View(v) => view(v, f),
                ast::ViewChild::If { cond, then, els, .. } => {
                    ast::walk_expr_mut(cond, f);
                    children(then, f);
                    children(els, f);
                }
                ast::ViewChild::For { iter, body, .. } => {
                    ast::walk_expr_mut(iter, f);
                    children(body, f);
                }
                ast::ViewChild::Splice { expr, .. } => ast::walk_expr_mut(expr, f),
            }
        }
    }
    for item in &mut program.items {
        match &mut item.value {
            ast::Item::Function(f) => ast::walk_block_exprs_mut(&mut f.body, &mut visit),
            ast::Item::Class(c) => {
                for m in &mut c.methods {
                    ast::walk_block_exprs_mut(&mut m.body, &mut visit);
                }
            }
            ast::Item::Component(c) => {
                ast::walk_block_exprs_mut(&mut c.body, &mut visit);
                for s in &mut c.state_vars {
                    if let Some(e) = &mut s.initial_value {
                        ast::walk_expr_mut(e, &mut visit);
                    }
                }
                if let Some(v) = &mut c.view {
                    view(v, &mut visit);
                }
            }
            _ => {}
        }
    }
    let shown = match target {
        "js" => "Node",
        "native" => "a native program",
        "dart" => "a Dart program",
        "arduino" => "a board",
        "flutter" => "a Flutter app",
        t => t,
    };
    match found.as_deref() {
        Some("capture") => Err(error::CompileError::new(format!(
            "`screen.capture` takes a picture of an app's screen: it's in pages (--target web) and Flutter apps (--target flutter), and {} has no screen of its own. For a game's picture, use `game.snapshot`",
            shown
        ))),
        Some(_) => Err(error::CompileError::new(format!(
            "`screen.captureDisplay` asks the browser for a screen, window or tab (getDisplayMedia): it's in pages only (--target web), not in {}",
            shown
        ))),
        None => Ok(()),
    }
}

/// `server.page("app.dnx", req)`: the page is built for the web now, and the
/// call becomes `server._page({path: base64 of the file, ...}, req)`, so the
/// program carries its page and serves it from memory, with no folder of
/// files beside it (one .exe on a computer with no internet).
fn embed_pages(program: &mut ast::Program, file: &Path, env: &str) -> error::Result<()> {
    use ast::Expr;
    let base = file.parent().map(|d| d.to_path_buf()).unwrap_or_default();
    let mut built: std::collections::HashMap<String, Vec<(String, String)>> = std::collections::HashMap::new();
    let mut problem: Option<error::CompileError> = None;
    let mut visit = |e: &mut Expr| {
        let Expr::MethodCall { object, method, args } = e else { return };
        if method != "page" || !matches!(&object.value, Expr::Identifier(m) if m == "server") || args.len() != 2 {
            return;
        }
        let Expr::Literal(l) = &args[0].value else {
            problem.get_or_insert(error::CompileError::new("`server.page` takes the page's file as written text: `server.page(\"app.dnx\", req)`, so it can be built into the program"));
            return;
        };
        let ast::Literal::String(name) = &l.value else { return };
        if !built.contains_key(name) {
            match build_page(&base.join(name), env) {
                Ok(files) => {
                    built.insert(name.clone(), files);
                }
                Err(err) => {
                    problem.get_or_insert(error::CompileError::new(&format!("the page `{}` given to server.page doesn't build: {}", name, err.message)));
                    return;
                }
            }
        }
        let at = args[0].span.clone();
        let files = built[name].iter().map(|(path, data)| (path.clone(), ast::Node::new(Expr::Literal(ast::Node::new(ast::Literal::String(data.clone()), at.clone())), at.clone()))).collect();
        args[0] = ast::Node::new(Expr::Record(files), at);
        *method = "_page".into();
    };
    for item in &mut program.items {
        match &mut item.value {
            ast::Item::Function(f) => ast::walk_block_exprs_mut(&mut f.body, &mut visit),
            ast::Item::Class(c) => {
                for m in &mut c.methods {
                    ast::walk_block_exprs_mut(&mut m.body, &mut visit);
                }
            }
            _ => {}
        }
    }
    match problem {
        Some(p) => Err(p),
        None => Ok(()),
    }
}

/// A page built for the web, as (its path in the site, base64 of the file).
fn build_page(page: &Path, env: &str) -> error::Result<Vec<(String, String)>> {
    let dir = std::env::temp_dir().join(format!("ely-page-{}-{}", std::process::id(), content_hash(page.to_string_lossy().as_bytes())));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| error::CompileError::new(&format!("can't make a folder for the page: {}", e)))?;
    let result = build_web(&page.to_path_buf(), &dir, env, false).and_then(|_| {
        let mut files = Vec::new();
        let mut stack = vec![dir.clone()];
        while let Some(d) = stack.pop() {
            for entry in std::fs::read_dir(&d).map_err(|e| error::CompileError::new(&e.to_string()))? {
                let p = entry.map_err(|e| error::CompileError::new(&e.to_string()))?.path();
                if p.is_dir() {
                    stack.push(p);
                } else {
                    let rel = p.strip_prefix(&dir).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                    let bytes = std::fs::read(&p).map_err(|e| error::CompileError::new(&e.to_string()))?;
                    files.push((rel, base64_of(&bytes)));
                }
            }
        }
        files.sort();
        Ok(files)
    });
    let _ = std::fs::remove_dir_all(&dir);
    result
}

fn base64_of(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 4);
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Whether a program built for Windows opens a console window: yes, unless
/// its project's damn.json says `"windows": {"console": false}`.
fn windows_console(file: &Path) -> bool {
    file.canonicalize()
        .ok()
        .and_then(|f| f.parent().map(|d| d.to_path_buf()))
        .and_then(|d| crate::epm::manifest::find_project_root(&d))
        .and_then(|root| crate::epm::manifest::manifest_or_note(&root))
        .and_then(|m| m.windows)
        .map_or(true, |w| w.console)
}

/// What a page of the website's playground runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Playground {
    /// A program: what it prints is shown.
    Program,
    /// Its `spec` blocks, run as tests.
    Tests,
    /// A page: its components, or a game (as `--target web`).
    Page,
}

/// The source of one file as JavaScript, with no files read or written: the
/// compiler in a browser (the website's playground, `damn-web`). Imports
/// of other files aren't there to follow; the standard library is.
pub fn js_of_source(source: &str, what: Playground) -> error::Result<String> {
    let page = what == Playground::Page;
    let name = if source.contains("component ") || source.contains("render {") { "main.dnx" } else { "main.dn" };
    let file = PathBuf::from(name);
    let program = crate::elyx::parse_file(&file, source)?;
    let (program, aliases) = super::imports::with_std_modules(&file, source, program)?;
    let mut program = filter_stubs(program, &aliases, "local");
    super::worker::lower(&mut program, &file, Some(if page { "web" } else { "js" }))?;
    super::platform::select_platform(&mut program, Some(if page { "web" } else { "js" }))?;
    desugar_destructuring(&mut program);
    desugar_implicit_self(&mut program);
    desugar_contracts(&mut program);
    desugar_interface_is(&mut program);
    fill_class_defaults(&mut program);
    crate::middle::hardware::lower(&mut program, None)?;
    let mut type_checker = type_checker::TypeChecker::new();
    type_checker.check_program(&program)?;
    fill_prop_defaults(&mut program);
    if uses_game_ui(&program) {
        crate::backend::native_ui::lower_components(&mut program);
    }
    Ok(match what {
        Playground::Page => crate::backend::js::emit_web(&program, Some(&type_checker), crate::backend::js::WebOptions { core: Default::default(), time_travel: false }),
        Playground::Program => crate::backend::js::emit_program(&program, Some(&type_checker), crate::backend::js::JsMode::Run),
        Playground::Tests => crate::backend::js::emit_program(&program, Some(&type_checker), crate::backend::js::JsMode::Test),
    })
}

/// Does the program call `game.ui` or `game.uiLayout`?
pub(crate) fn uses_game_ui(program: &ast::Program) -> bool {
    calls_game(program, &["ui", "uiLayout"])
}

/// Does the program call one of these functions of the `game` module?
fn calls_game(program: &ast::Program, names: &[&str]) -> bool {
    let mut program = program.clone();
    let mut found = false;
    let mut look = |e: &mut ast::Expr| {
        if let ast::Expr::MethodCall { object, method, .. } = e {
            if matches!(&object.value, ast::Expr::Identifier(m) if m == "game") && names.contains(&method.as_str()) {
                found = true;
            }
        }
    };
    for item in &mut program.items {
        match &mut item.value {
            ast::Item::Function(f) => ast::walk_block_exprs_mut(&mut f.body, &mut look),
            ast::Item::Class(c) => c.methods.iter_mut().for_each(|m| ast::walk_block_exprs_mut(&mut m.body, &mut look)),
            ast::Item::Component(c) => ast::walk_block_exprs_mut(&mut c.body, &mut look),
            ast::Item::Spec(s) => s.feats.iter_mut().for_each(|f| ast::walk_block_exprs_mut(&mut f.body, &mut look)),
            _ => {}
        }
    }
    found
}

/// On Android the gamepads plugin hears only what the app's window hands it:
/// Flutter's own `MainActivity` (it's one line, and stays as it is once
/// someone has changed it) becomes one that does.
fn pads_activity(dir: &std::path::Path) -> error::Result<()> {
    let mut folders = vec![dir.join("android/app/src/main/kotlin")];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if path.file_name().is_some_and(|n| n == "MainActivity.kt") {
                let old = fs::read_to_string(&path).unwrap_or_default();
                let package = old.lines().find(|l| l.starts_with("package ")).unwrap_or_default();
                let stock = old.lines().map(str::trim).filter(|l| !l.is_empty()).count() == 3 && old.trim_end().ends_with(": FlutterActivity()");
                if stock {
                    write_file(&path, &format!("{package}\n\n{}", include_str!("../backend/flutter_game/PadsActivity.kt")))?;
                } else if !old.contains("GamepadsCompatibleActivity") {
                    eprintln!("warning: {} has code of its own, so it wasn't changed: on Android the game reads a controller's sticks once it implements GamepadsCompatibleActivity (see the gamepads package)", path.display());
                }
            }
        }
    }
    Ok(())
}

fn write_file(path: &std::path::Path, text: &str) -> error::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| error::CompileError::new(format!("couldn't create {}: {}", dir.display(), e)))?;
    }
    fs::write(path, text).map_err(|e| error::CompileError::new(format!("couldn't write {}: {}", path.display(), e)))
}

// ==================== Native target through Rust (decision 23) ====================

/// Where native builds live: the runtime crate, one folder per program, and
/// one shared Cargo target folder so the runtime is compiled once.
/// A program for Windows ends in `.exe`, or Windows won't start it.
fn with_exe(path: PathBuf, exe: &str) -> PathBuf {
    if exe.is_empty() || path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
        return path;
    }
    let mut s = path.into_os_string();
    s.push(exe);
    PathBuf::from(s)
}

/// The runtime crate and the programs' crates, in a folder of this
/// compiler's own (by a hash of its runtime's files): two compilers on one
/// computer (another version, or one being worked on) never build with each
/// other's runtime.
pub(crate) fn native_cache() -> PathBuf {
    static OWN: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let own = OWN.get_or_init(|| {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for (name, text) in crate::backend::rust::RUNTIME_FILES {
            name.hash(&mut h);
            text.hash(&mut h);
        }
        format!("rt-{:016x}", h.finish())
    });
    native_root().join(own)
}

/// Where native builds live, for every compiler.
pub(crate) fn native_root() -> PathBuf {
    elysium_cache().join("native")
}

/// The Cargo target folder all of them share, so the libraries the runtime
/// uses are compiled once (Cargo locks it while it builds).
///
/// With `ELYSIUM_NATIVE_BUILDS=n` (the test suite sets 3), up to n programs
/// build at once: each `damn` takes the first of n folders no other one
/// is using (by a lock it keeps until its program is built: free_native_target),
/// and waits for one when all are taken. Each folder compiles the runtime's libraries once.
pub(crate) fn native_target() -> PathBuf {
    let mut held = NATIVE_HELD.lock().unwrap_or_else(|e| e.into_inner());
    held.get_or_insert_with(|| {
            let first = native_root().join("target");
            let n = std::env::var("ELYSIUM_NATIVE_BUILDS").ok().and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(1).clamp(1, 8);
            if n == 1 {
                return (first, None);
            }
            let folder = |k: usize| if k == 0 { first.clone() } else { native_root().join(format!("target-{}", k)) };
            let _ = fs::create_dir_all(native_root());
            let open = |k: usize| fs::OpenOptions::new().create(true).truncate(false).write(true).open(native_root().join(format!("target-{}.lock", k))).ok();
            for k in 0..n {
                if let Some(f) = open(k) {
                    if f.try_lock().is_ok() {
                        return (folder(k), Some(f));
                    }
                }
            }
            // All taken: wait for one (a different one for each program).
            let k = std::process::id() as usize % n;
            let lock = open(k).filter(|f| f.lock().is_ok());
            (folder(k), lock)
        })
        .0
        .clone()
}

/// The build folder this `damn` took, and the lock that keeps it.
static NATIVE_HELD: std::sync::Mutex<Option<(PathBuf, Option<fs::File>)>> = std::sync::Mutex::new(None);

/// The build folder is free for the next `damn`: a program that runs on (a
/// server) must not keep others from building.
fn free_native_target() {
    *NATIVE_HELD.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Who uses the build folders now, over all the `damn`s running: each holds
/// the lock with the others from before Cargo starts until it has copied
/// what Cargo made, and a cleanup needs it alone. Without it one `damn`'s
/// cleanup could take a file another was about to read.
fn in_use_lock() -> Option<fs::File> {
    let _ = fs::create_dir_all(elysium_cache());
    fs::OpenOptions::new().create(true).truncate(false).read(true).write(true).open(elysium_cache().join(IN_USE)).ok()
}

const IN_USE: &str = "in-use.lock";

/// The cache is in use until this is dropped (one inside another is the
/// same use). The last one dropped tidies the cache up, if nobody else
/// uses it then.
pub(crate) struct CacheUse;

#[derive(Default)]
struct Use {
    depth: usize,
    lock: Option<fs::File>,
    /// What Cargo said it made or used: note_use_and_trim's.
    made: Vec<Vec<u8>>,
}

static USE: std::sync::Mutex<Use> = std::sync::Mutex::new(Use { depth: 0, lock: None, made: Vec::new() });

pub(crate) fn use_cache() -> CacheUse {
    let mut u = USE.lock().unwrap_or_else(|e| e.into_inner());
    u.depth += 1;
    if u.depth == 1 {
        u.lock = in_use_lock().filter(|f| f.lock_shared().is_ok());
    }
    CacheUse
}

impl Drop for CacheUse {
    fn drop(&mut self) {
        let mut u = USE.lock().unwrap_or_else(|e| e.into_inner());
        u.depth -= 1;
        if u.depth > 0 {
            return;
        }
        u.lock = None;
        let made = std::mem::take(&mut u.made);
        if !made.is_empty() {
            let alone = in_use_lock().filter(|f| f.try_lock().is_ok());
            note_use_and_trim(&made, alone.is_some());
        }
    }
}

/// Where Damn keeps what it builds and downloads to go faster next time.
pub fn elysium_cache() -> PathBuf {
    dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("elysium")
}

/// `damn clean`: empty the cache (it fills again as programs are built).
/// The folder, and how many bytes it held.
pub fn clean_cache() -> error::Result<(PathBuf, u64)> {
    fn size(p: &Path) -> u64 {
        match fs::symlink_metadata(p) {
            Ok(m) if m.is_dir() => fs::read_dir(p).map(|es| es.flatten().map(|e| size(&e.path())).sum()).unwrap_or(0),
            Ok(m) => m.len(),
            Err(_) => 0,
        }
    }
    let dir = elysium_cache();
    if !dir.exists() {
        return Ok((dir, 0));
    }
    // A build that's running keeps its files until it's done.
    let alone = in_use_lock();
    if let Some(f) = &alone {
        if f.try_lock().is_err() {
            eprintln!("Waiting for a build that's running...");
            let _ = f.lock();
        }
    }
    let bytes = size(&dir);
    let failed = |e: std::io::Error| error::CompileError::new(format!("couldn't empty {}: {}", dir.display(), e));
    for e in fs::read_dir(&dir).map_err(failed)?.flatten() {
        // (The lock's own file stays: a build waiting for it must find the
        // same one as the next.)
        if e.file_name() == IN_USE {
            continue;
        }
        let p = e.path();
        if e.file_type().is_ok_and(|t| t.is_dir()) { fs::remove_dir_all(&p) } else { fs::remove_file(&p) }.map_err(failed)?;
    }
    Ok((dir, bytes))
}

/// How big the shared native build folder may grow (`ELYSIUM_CACHE_MAX_GB`,
/// 2 GB if unset; 0 for no limit). Every program built adds its own files,
/// and every change to the runtime builds it again, so without one it only
/// grows (20 GB on a computer that ran the tests for a few weeks).
fn cache_cap() -> Option<u64> {
    let gb = std::env::var("ELYSIUM_CACHE_MAX_GB").ok().and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(2.0);
    (gb > 0.0).then(|| (gb * 1024.0 * 1024.0 * 1024.0) as u64)
}

/// After a build: remember which compiled files it used (Cargo lists each,
/// the ones it reused too), then, if the shared folder is past its cap,
/// take away the files used longest ago until it's at 70% of it. The
/// libraries every program uses are used by every build, so they stay; what
/// goes is programs not built for a while and the runtime's old versions.
/// Cargo builds again whatever it later needs that's gone. A build folder
/// another build is using (Cargo holds its lock) is left for next time, and
/// nothing goes unless this `damn` is the only one building (`alone`).
fn note_use_and_trim(made: &[Vec<u8>], alone: bool) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let index = native_root().join("used.tsv");
    let mut used: std::collections::HashMap<PathBuf, u64> = fs::read_to_string(&index)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .filter_map(|(t, p)| Some((PathBuf::from(p), t.parse().ok()?)))
        .collect();
    for line in made.iter().flat_map(|m| m.split(|b| *b == b'\n')) {
        let Ok(msg) = serde_json::from_slice::<serde_json::Value>(line) else { continue };
        if msg["reason"] != "compiler-artifact" {
            continue;
        }
        let files = msg["filenames"].as_array().into_iter().flatten().chain(msg["executable"].as_str().map(|_| &msg["executable"]));
        for f in files.filter_map(|f| f.as_str()) {
            used.insert(PathBuf::from(f), now);
        }
    }
    let target = native_target();
    used.retain(|p, _| p.exists());
    if alone {
        if let Some(cap) = cache_cap() {
            trim_cache(&target, cap, now, &mut used);
        }
        trim_runtimes(&native_root(), &native_cache(), now);
    }
    let text: String = used.iter().map(|(p, t)| format!("{}\t{}\n", t, p.display())).collect();
    let _ = fs::write(&index, text);
}

/// How many other compilers' runtime folders (`rt-<hash>`, 40 to 60 MB each)
/// are kept besides this one's: the ones used last, for switching back to
/// another version of Damn without building its runtime again.
const OTHER_RUNTIMES_KEPT: usize = 2;

/// One used (or made) this lately, in seconds, stays whatever the count:
/// another compiler may be building in it right now.
const RUNTIME_IN_USE: u64 = 15 * 60;

/// This compiler's runtime folder is marked as used now (its `.used` file),
/// then the other compilers' are taken away: those unused for a week, and
/// past the few used last. A compiler being worked on makes a new one with
/// each change to its runtime, so without this they pile up (33 of them,
/// 1.6 GB, in a week).
fn trim_runtimes(root: &Path, own: &Path, now: u64) {
    let _ = fs::write(own.join(".used"), now.to_string());
    let used_at = |p: &Path| -> u64 {
        fs::read_to_string(p.join(".used"))
            .ok()
            .and_then(|t| t.trim().parse().ok())
            .or_else(|| fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()))
            .unwrap_or(0)
    };
    let mut others: Vec<(u64, PathBuf)> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p != own && p.is_dir() && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("rt-")))
        .map(|p| (used_at(&p), p))
        .collect();
    others.sort_by(|a, b| b.0.cmp(&a.0));
    for (i, (when, p)) in others.iter().enumerate() {
        if now.saturating_sub(*when) < RUNTIME_IN_USE {
            continue;
        }
        if i >= OTHER_RUNTIMES_KEPT || now.saturating_sub(*when) > 7 * 24 * 3600 {
            let _ = fs::remove_dir_all(p);
        }
    }
}

/// The files Cargo locks while it builds in a folder, by its versions.
const CARGO_LOCKS: [&str; 3] = [".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock"];

/// Take the files used longest ago out of the shared build folder until
/// it's at 70% of `cap`, if it's past it, in each build folder (a profile,
/// per target) whose Cargo lock is free, holding that lock meanwhile.
fn trim_cache(target: &Path, cap: u64, now: u64, used: &mut std::collections::HashMap<PathBuf, u64>) {
    fn files(dir: &Path, out: &mut Vec<(PathBuf, u64, u64)>) {
        let Ok(es) = fs::read_dir(dir) else { return };
        for e in es.flatten() {
            let p = e.path();
            let Ok(m) = fs::symlink_metadata(&p) else { continue };
            if m.is_dir() {
                files(&p, out);
            } else if p.file_name().is_some_and(|n| !CARGO_LOCKS.iter().any(|l| n == *l) && n != "CACHEDIR.TAG") {
                let when = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
                out.push((p, m.len(), when));
            }
        }
    }
    // The build folders: target/<profile> and target/<triple>/<profile>,
    // each with Cargo's lock file in it.
    let mut folders = Vec::new();
    for e in fs::read_dir(target).into_iter().flatten().flatten() {
        let p = e.path();
        if p.join(".cargo-lock").exists() {
            folders.push(p);
        } else if p.is_dir() {
            folders.extend(fs::read_dir(&p).into_iter().flatten().flatten().map(|e| e.path()).filter(|q| q.join(".cargo-lock").exists()));
        }
    }
    let mut locks = Vec::new();
    for f in &folders {
        // Cargo's lock had one name until 2026, and two since: all three, or
        // a build that's running would lose files it's about to read.
        let held: Vec<fs::File> = CARGO_LOCKS
            .iter()
            .filter_map(|n| fs::OpenOptions::new().create(true).truncate(false).read(true).write(true).open(f.join(n)).ok())
            .filter(|l| l.try_lock().is_ok())
            .collect();
        if held.len() == CARGO_LOCKS.len() {
            locks.push((f.clone(), held));
        }
    }
    // (Looked at with the locks held: what a build has just written is new.)
    let mut all = Vec::new();
    files(target, &mut all);
    let total: u64 = all.iter().map(|f| f.1).sum();
    if total <= cap {
        return;
    }
    // Oldest use first (a file Cargo never listed: when it was written);
    // nothing used or written in the last ten minutes.
    let mut gone: Vec<(PathBuf, u64, u64)> = all
        .into_iter()
        // Only what Cargo looks for before reusing it: the compiled crates in
        // deps/ and the programs beside it. A build script's own folder
        // (build/*/out, such as SQLite's bindgen.rs) isn't checked: taking one
        // file from it leaves Cargo sure it's built and the build broken.
        .filter(|(p, _, _)| {
            locks.iter().any(|(f, _)| {
                p.strip_prefix(f).is_ok_and(|rest| {
                    let parts: Vec<_> = rest.components().collect();
                    parts.len() == 1 || (parts.len() == 2 && parts[0].as_os_str() == "deps")
                })
            })
        })
        .map(|(p, len, written)| {
            let last = used.get(&p).copied().unwrap_or(written).max(written);
            (p, len, last)
        })
        .filter(|f| now.saturating_sub(f.2) > 600)
        .collect();
    gone.sort_by_key(|f| f.2);
    let mut left = total;
    let goal = cap / 10 * 7;
    for (p, len, _) in gone {
        if left <= goal {
            break;
        }
        if fs::remove_file(&p).is_ok() {
            left = left.saturating_sub(len);
            used.remove(&p);
        }
    }
    drop(locks);
}

/// Write a file only when its text changed, so Cargo doesn't rebuild it.
fn write_if_changed(path: &std::path::Path, text: &str) -> error::Result<()> {
    if fs::read_to_string(path).map_or(false, |old| old == text) {
        return Ok(());
    }
    write_file(path, text)
}

/// Build a native program: Damn → Rust → `cargo build` (offline).
/// Returns the path of the built program.
pub fn build_native(file: &PathBuf, output: Option<PathBuf>, env: &str, test: bool) -> error::Result<PathBuf> {
    build_native_with(file, output, env, test, !test, None)
}

/// Build a native program for another computer: `x86_64-pc-windows-gnu`
/// (a `.exe`, linked with MinGW) or a Linux triple. The program's assets
/// go beside it, as for a build for this computer.
pub fn build_native_for(file: &PathBuf, output: Option<PathBuf>, env: &str, triple: &str) -> error::Result<PathBuf> {
    build_native_with(file, output, env, false, true, Some(triple))
}

/// `assets`: copy the program's `assets` folder beside the build. A
/// throwaway build that's run at once (`damn run`) reads them where
/// they are instead.
fn build_native_with(file: &PathBuf, output: Option<PathBuf>, env: &str, test: bool, assets: bool, triple: Option<&str>) -> error::Result<PathBuf> {
    use crate::backend::rust;
    let _use = use_cache();
    let (program, type_checker) = load_checked(file, env, "native")?;
    if !test {
        refuse_video(&program, "native")?;
        refuse_microphone(&program, file, "native")?;
    }
    let mode = if test { rust::RustMode::Test } else { rust::RustMode::Run };
    let mut code = rust::emit_program(&program, Some(&type_checker), mode);
    // damn.json `"windows": {"console": false}`: a Windows program with
    // no console window (other systems have none to open).
    if !test && !windows_console(file) {
        code = format!("#![windows_subsystem = \"windows\"]\n{}", code);
    }

    let name = format!("ely_{}{}", cache_name(file), if test { "_test" } else { "" });
    let app = native_cache().join("apps").join(&name);
    write_crate(&app, &name, &code, CrateKind::Bin)?;
    let exe = if triple.map_or(cfg!(windows), |t| t.contains("windows")) { ".exe" } else { "" };
    if triple.is_some_and(|t| t.ends_with("windows-gnu")) && which("x86_64-w64-mingw32-gcc").is_none() {
        return Err(error::CompileError::new(
            "a Windows program is linked with MinGW, which isn't installed (on a Mac: `brew install mingw-w64`)".to_string(),
        ));
    }
    // MinGW's C++ library (the video decoder is C++) goes inside the
    // program: Windows doesn't have it, so a `.exe` must run without it.
    let mut envs = Vec::new();
    if triple.is_some_and(|t| t.ends_with("windows-gnu")) {
        envs.push(("CXXSTDLIB_x86_64_pc_windows_gnu".to_string(), String::new()));
        envs.push((
            "CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS".to_string(),
            // The C++ library and what it uses, then the C runtime again
            // for their calls into it (the linker reads left to right).
            [
                "-static", "-Wl,-Bstatic", "-lstdc++", "-lwinpthread", "-lgcc_eh", "-lgcc", "-Wl,-Bdynamic", "-lmingwex", "-lucrt", "-lkernel32",
            ]
            .map(|a| format!("-C link-arg={a}"))
            .join(" "),
        ));
    }
    // `--release`: optimized, without symbols or debug info.
    let release = super::options::get().release && !test;
    cargo_build(&app, triple, release, &envs)?;
    let mut built = native_target();
    if let Some(t) = triple {
        built = built.join(t);
    }
    let built = built.join(if release { "release" } else { "debug" }).join(format!("{}{}", name, exe));
    let dest = output.map(|o| with_exe(o, exe)).unwrap_or_else(|| {
        let stem = file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "a".into());
        file.with_file_name(format!("{}{}", stem, exe))
    });
    fs::copy(&built, &dest).map_err(|e| error::CompileError::new(format!("couldn't write {}: {}", dest.display(), e)))?;
    // A game finds its pictures in `assets` beside the program.
    if assets {
        copy_assets(file, dest.parent().unwrap_or(Path::new(".")))?;
    }
    Ok(dest)
}

/// The wasm-bindgen this runtime is built with: its command-line tool must
/// be the same version.
const WASM_BINDGEN: &str = "0.2.131";

/// `--target webgpu`: a game as a web page that draws with WebGPU. The
/// program and the native game runtime are built for wasm32 (the same
/// drawing, input and sound as on this computer); wasm-bindgen writes the
/// glue, and the page fetches the assets before the game starts.
/// wasm-bindgen's tool, at the version the runtime is built with.
fn wasm_bindgen_tool() -> Result<PathBuf, String> {
    let tool = which("wasm-bindgen").ok_or_else(|| format!("WebGPU needs wasm-bindgen's tool: `cargo install wasm-bindgen-cli --version {WASM_BINDGEN}`"))?;
    let version = Command::new(&tool).arg("--version").output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    if !version.contains(WASM_BINDGEN) {
        return Err(format!(
            "WebGPU needs wasm-bindgen {WASM_BINDGEN}, and this computer has {}: `cargo install wasm-bindgen-cli --version {WASM_BINDGEN} --force`",
            version.trim()
        ));
    }
    Ok(tool)
}

/// A page's <Game> view renderer: the game runtime as WebAssembly with its
/// WebGPU drawing (`ely_view`, `ely_game`), with the assets the view's 3D
/// loads listed in `assets.json`. The same for every program, so it's built
/// once (and again when the runtime changes).
fn build_view_gpu(file: &Path, dir: &Path) -> Result<(), String> {
    if which("cargo").is_none() {
        return Err("WebGPU needs Rust (https://rustup.rs)".into());
    }
    let tool = wasm_bindgen_tool()?;
    let name = format!("ely_view_webgpu_{}", &native_cache().to_string_lossy().rsplit('-').next().unwrap_or_default()[..8]);
    let name = name.as_str();
    let _use = use_cache();
    let app = native_cache().join("apps").join(name);
    let rt = native_cache().join("damn-rt");
    write_runtime(&rt).map_err(|e| e.message)?;
    let manifest = format!(
        "[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[lib]\ncrate-type = [\"cdylib\"]\n\n[dependencies]\ndamn-rt = {{ path = \"../../damn-rt\", features = [\"webgpu\"] }}\nwasm-bindgen = \"={WASM_BINDGEN}\"\n\n[profile.dev]\nopt-level = 1\n\n[profile.dev.package.\"*\"]\ndebug = false\nopt-level = 2\n\n[profile.release]\nopt-level = \"s\"\nlto = true\ncodegen-units = 1\ndebug = false\nstrip = true\n\n[workspace]\n"
    );
    // Only the runtime's exports: the page's own code stays JavaScript.
    let code = "pub use damn_rt;\n";
    write_if_changed(&app.join("Cargo.toml"), &manifest).map_err(|e| e.message)?;
    write_if_changed(&app.join("src/lib.rs"), code).map_err(|e| e.message)?;
    let release = super::options::get().release;
    cargo_build(&app, Some("wasm32-unknown-unknown"), release, &[]).map_err(|e| e.message)?;
    let wasm = native_target()
        .join("wasm32-unknown-unknown")
        .join(if release { "release" } else { "debug" })
        .join(format!("{name}.wasm"));
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let out = Command::new(&tool)
        .args(["--target", "web", "--no-typescript", "--out-name", "view", "--out-dir"])
        .arg(dir)
        .arg(&wasm)
        .output()
        .map_err(|e| format!("couldn't run wasm-bindgen: {}", e))?;
    if !out.status.success() {
        return Err(format!("wasm-bindgen failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let mut files = Vec::new();
    if let Some(from) = assets_of(&file.to_path_buf()) {
        list_files(&from, "", &mut files);
    }
    files.retain(|f| ![".mp4", ".webm", ".mov", ".m4v"].iter().any(|e| f.to_lowercase().ends_with(e)));
    fs::write(dir.join("assets.json"), serde_json::to_string(&files).unwrap_or_else(|_| "[]".into())).map_err(|e| e.to_string())
}

pub fn build_webgpu(file: &PathBuf, dir: &Path, env: &str) -> error::Result<PathBuf> {
    use crate::backend::rust;
    let _use = use_cache();
    // The file named is the game: a page (no `main` of its own) isn't, even
    // when what it imports has one, or calls game.*.
    let own = crate::elyx::parse_file(file, &read_source(file)?)?;
    if !own.items.iter().any(|i| matches!(&i.value, ast::Item::Function(f) if f.name == "main")) {
        return Err(error::CompileError::new(format!(
            "--target webgpu builds a game: a file whose `func main()` calls `game.run`, and {} has no `main`. A page of components is `--target web`, where its <Game> view draws with WebGPU in browsers that have it",
            file.display()
        )));
    }
    let (program, type_checker) = load_checked(file, env, "native")?;
    refuse_video(&program, "native")?;
    refuse_microphone(&program, file, "native")?;
    let code = rust::emit_program(&program, Some(&type_checker), rust::RustMode::Run);
    if !code.contains("call_mod(\"game\"") {
        return Err(error::CompileError::new(
            "--target webgpu builds a game (a program that calls `game.run`); a page of components is `--target web`".to_string(),
        ));
    }
    let tool = which("wasm-bindgen").ok_or_else(|| {
        error::CompileError::new(format!(
            "the WebGPU build needs wasm-bindgen's tool: `cargo install wasm-bindgen-cli --version {WASM_BINDGEN}`"
        ))
    })?;
    let version = Command::new(&tool).arg("--version").output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    if !version.contains(WASM_BINDGEN) {
        return Err(error::CompileError::new(format!(
            "the WebGPU build needs wasm-bindgen {WASM_BINDGEN}, and this computer has {}: `cargo install wasm-bindgen-cli --version {WASM_BINDGEN} --force`",
            version.trim()
        )));
    }
    let name = format!("ely_{}_webgpu", cache_name(file));
    let app = native_cache().join("apps").join(&name);
    let rt = native_cache().join("damn-rt");
    write_runtime(&rt)?;
    // The page starts the program once its assets are in (`ely_start`).
    let code = format!(
        "{code}\n#[wasm_bindgen::prelude::wasm_bindgen]\npub fn ely_start() {{\n    main()\n}}\n"
    );
    let manifest = format!(
        "[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[lib]\ncrate-type = [\"cdylib\"]\n\n[dependencies]\ndamn-rt = {{ path = \"../../damn-rt\", features = [\"webgpu\"] }}\nwasm-bindgen = \"={WASM_BINDGEN}\"\n\n[profile.dev]\nopt-level = 1\n\n[profile.dev.package.\"*\"]\ndebug = false\nopt-level = 2\n\n[profile.release]\nopt-level = \"s\"\nlto = true\ncodegen-units = 1\ndebug = false\nstrip = true\n\n[workspace]\n"
    );
    write_if_changed(&app.join("Cargo.toml"), &manifest)?;
    write_if_changed(&app.join("src/lib.rs"), &code)?;
    let release = super::options::get().release;
    cargo_build(&app, Some("wasm32-unknown-unknown"), release, &[])?;
    let wasm = native_target()
        .join("wasm32-unknown-unknown")
        .join(if release { "release" } else { "debug" })
        .join(format!("{name}.wasm"));
    fs::create_dir_all(dir).map_err(|e| error::CompileError::new(format!("couldn't create {}: {}", dir.display(), e)))?;
    let out = Command::new(&tool)
        .args(["--target", "web", "--no-typescript", "--out-name", "game", "--out-dir"])
        .arg(dir)
        .arg(&wasm)
        .output()
        .map_err(|e| error::CompileError::new(format!("couldn't run wasm-bindgen: {}", e)))?;
    if !out.status.success() {
        return Err(error::CompileError::new(format!("wasm-bindgen failed: {}", String::from_utf8_lossy(&out.stderr).trim())));
    }
    // A background task (`spawn`) is a worker with its own copy of the module.
    let task = dir.join("task.js");
    let worker = r#"// A background task of the game: the same module, run in a Web Worker.
import init, { ely_task, ely_task_message } from "./game.js";
const ready = init();
self.onmessage = async (e) => {
  await ready;
  const m = String(e.data);
  if (m.startsWith("t:")) self.postMessage(ely_task(m));
  else ely_task_message(m);
};
"#;
    fs::write(&task, worker).map_err(|e| error::CompileError::new(format!("couldn't write {}: {}", task.display(), e)))?;
    // The assets, and the list the page fetches.
    let _ = fs::remove_dir_all(dir.join("assets"));
    copy_assets(file, dir)?;
    let mut files = Vec::new();
    if let Some(from) = assets_of(file) {
        list_files(&from, "", &mut files);
    }
    let title = file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "game".into());
    let project = file
        .canonicalize()
        .ok()
        .and_then(|f| f.parent().map(Path::to_path_buf))
        .and_then(|d| crate::epm::manifest::find_project_root(&d))
        .and_then(|root| crate::epm::manifest::manifest_or_note(&root).map(|m| (root, m)));
    let picture = project.as_ref().and_then(|(root, m)| m.ui.browser.launch.as_ref().map(|p| root.join(p)));
    let picture = match picture {
        Some(p) => Some(copy_launch_picture(&p, dir)?),
        None => None,
    };
    let (launch_style, launch) = launch_screen(&program, &title, picture, ("#000000", "#e8e6f0"));
    // Videos aren't fetched first: a <video> streams them as they play.
    let list = files
        .iter()
        .filter(|f| ![".mp4", ".webm", ".mov", ".m4v"].iter().any(|e| f.to_lowercase().ends_with(e)))
        .map(|f| format!("{:?}", f))
        .collect::<Vec<_>>()
        .join(",");
    let index = dir.join("index.html");
    let page = format!(
        r#"<!DOCTYPE html>
<html>
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>
  html, body {{ margin: 0; height: 100%; background: #000; display: flex; align-items: center; justify-content: center; }}
  canvas {{ display: block; outline: none; touch-action: none; }}
  #why {{ color: #ccc; font: 16px system-ui, sans-serif; max-width: 32em; padding: 1em; text-align: center; }}
  {launch_style}
</style>
</head>
<body>
{launch}
<script type="module">
import init, {{ ely_asset, ely_drawn, ely_start }} from "./game.js";
const launch = document.getElementById("ely-launch");
const why = (text) => {{
  launch.remove();
  const p = document.createElement("p");
  p.id = "why";
  p.textContent = text;
  document.body.append(p);
}};
if (!navigator.gpu) {{
  why("This game draws with WebGPU, which this browser doesn't have. Try a recent Chrome, Edge or Safari.");
}} else {{
  // The assets folder, fetched all at once (while the game's code loads)
  // before the game starts.
  const loading = Promise.all([{list}].map(async (name) => {{
    const res = await fetch("assets/" + name);
    if (!res.ok) return [name, null];
    let file = await res.blob();
    // The game reads PNG and JPEG: the browser makes a PNG of the others.
    if (/\.(webp|gif|bmp|avif)$/i.test(name)) {{
      try {{
        const img = await createImageBitmap(file), c = document.createElement("canvas");
        c.width = img.width; c.height = img.height;
        c.getContext("2d").drawImage(img, 0, 0);
        file = (await new Promise((done) => c.toBlob(done))) ?? file;
      }} catch {{}}
    }}
    return [name, new Uint8Array(await file.arrayBuffer())];
  }}));
  await init();
  for (const [name, bytes] of await loading) if (bytes) ely_asset(name, bytes);
  ely_start();
  // The launch screen shows until the first frame is done.
  const shown = () => {{
    if (!ely_drawn()) return void requestAnimationFrame(shown);
    launch.style.opacity = "0";
    setTimeout(() => launch.remove(), 260);
  }};
  requestAnimationFrame(shown);
  // The canvas takes the keys.
  document.querySelector("canvas")?.focus();
}}
</script>
</body>
</html>
"#
    );
    fs::write(&index, page).map_err(|e| error::CompileError::new(format!("couldn't write {}: {}", index.display(), e)))?;
    Ok(index)
}

/// The files under `dir`, as paths relative to it with `/`.
fn list_files(dir: &Path, rel: &str, into: &mut Vec<String>) {
    let mut entries: Vec<_> = fs::read_dir(dir).into_iter().flatten().flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if e.path().is_dir() {
            list_files(&e.path(), &format!("{rel}{name}/"), into);
        } else {
            into.push(format!("{rel}{name}"));
        }
    }
}

/// The `assets` folder beside a program (pictures for `game.image`), if it has one.
/// A short hash of a file's bytes (FNV-1a), for its address: a rebuilt page
/// names a changed file differently, so no browser keeps an old copy.
pub(crate) fn content_hash(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{:010x}", h & 0xff_ffff_ffff)
}

/// A preload and an @font-face for each font file of `assets` whose family
/// (its file name) the page's first draw uses.
fn first_draw_fonts(file: &Path, drawn: &str) -> String {
    let Some(from) = assets_of(file) else { return String::new() };
    let mut out = String::new();
    for (path, v) in asset_versions(file) {
        let p = Path::new(&path);
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        let (mime, format) = match ext.as_str() {
            "woff2" => ("font/woff2", "woff2"),
            "woff" => ("font/woff", "woff"),
            "ttf" => ("font/ttf", "truetype"),
            "otf" => ("font/otf", "opentype"),
            _ => continue,
        };
        let name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if name.is_empty() || !(drawn.contains(&format!("\"{}\"", name)) || drawn.contains(&format!("&quot;{}&quot;", name))) {
            continue;
        }
        let url = format!("{}?v={}", path, v);
        let bytes = fs::read(from.join(path.trim_start_matches("assets/"))).unwrap_or_default();
        let weight = if font_is_variable(&bytes) { "font-weight:1 1000;" } else { "" };
        out.push_str(&format!(
            "<link rel=\"preload\" href=\"{}\" as=\"font\" type=\"{}\" crossorigin><style data-ely-font>@font-face{{font-family:\"{}\";src:url(\"{}\") format(\"{}\");{}font-display:block}}</style>",
            escape_html(&url), mime, name.replace('"', ""), url, format, weight
        ));
    }
    out
}

/// Whether a font file (TrueType, OpenType, WOFF or WOFF2) has every weight
/// in it: an `fvar` table.
pub(crate) fn font_is_variable(b: &[u8]) -> bool {
    let u16at = |i: usize| b.get(i..i + 2).map(|s| u16::from_be_bytes([s[0], s[1]]) as usize);
    let tag = |i: usize| b.get(i..i + 4) == Some(b"fvar".as_slice());
    match b.get(0..4) {
        Some(b"wOFF") => {
            let n = u16at(12).unwrap_or(0);
            (0..n).any(|k| tag(44 + k * 20))
        }
        Some(b"wOF2") => {
            let n = u16at(12).unwrap_or(0);
            let mut i = 48;
            // UIntBase128: up to five bytes, seven bits each.
            let base128 = |i: &mut usize| -> Option<u32> {
                let mut v: u32 = 0;
                for _ in 0..5 {
                    let byte = *b.get(*i)?;
                    *i += 1;
                    v = (v << 7) | (byte & 0x7f) as u32;
                    if byte & 0x80 == 0 {
                        return Some(v);
                    }
                }
                None
            };
            for _ in 0..n {
                let Some(&flags) = b.get(i) else { return false };
                i += 1;
                let known = (flags & 63) as usize;
                if known == 63 {
                    if tag(i) {
                        return true;
                    }
                    i += 4;
                } else if known == 47 {
                    return true;
                }
                if base128(&mut i).is_none() {
                    return false;
                }
                let version = flags >> 6;
                let transformed = if known == 10 || known == 11 { version != 3 } else { version != 0 };
                if transformed && base128(&mut i).is_none() {
                    return false;
                }
            }
            false
        }
        Some(_) => {
            let n = u16at(4).unwrap_or(0);
            (0..n).any(|k| tag(12 + k * 16))
        }
        None => false,
    }
}

/// Each asset's path ("assets/fonts/Geist.ttf") and its content's hash.
fn asset_versions(file: &Path) -> Vec<(String, String)> {
    fn walk(dir: &Path, rel: &str, out: &mut Vec<(String, String)>) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let path = e.path();
            if path.is_dir() {
                walk(&path, &format!("{}{}/", rel, name), out);
            } else if let Ok(bytes) = fs::read(&path) {
                out.push((format!("{}{}", rel, name), content_hash(&bytes)));
            }
        }
    }
    let mut out = Vec::new();
    if let Some(from) = assets_of(file) {
        walk(&from, "assets/", &mut out);
    }
    out
}

/// A program's `assets` folder: beside its file, else at the top of its
/// project (where `damn new game` makes it).
pub(crate) fn assets_of(file: &Path) -> Option<PathBuf> {
    let here = file.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let dir = here.join("assets");
    if dir.is_dir() {
        return Some(dir);
    }
    let top = super::imports::find_project_root(&fs::canonicalize(here).ok()?)?.join("assets");
    top.is_dir().then_some(top)
}

/// Copy a program's `assets` folder into `into/assets`, and return the
/// folders copied (relative, like `assets/ships/`), for a Flutter pubspec.
pub(crate) fn copy_assets(file: &Path, into: &Path) -> error::Result<Vec<String>> {
    let Some(from) = assets_of(file) else { return Ok(Vec::new()) };
    let to = into.join("assets");
    if fs::canonicalize(&from).ok() == fs::canonicalize(&to).ok() {
        return Ok(Vec::new());
    }
    let mut dirs = Vec::new();
    copy_tree(&from, &to, "assets/", &mut dirs)?;
    Ok(dirs)
}

fn copy_tree(from: &Path, to: &Path, rel: &str, dirs: &mut Vec<String>) -> error::Result<()> {
    let fail = |e: std::io::Error| error::CompileError::new(format!("couldn't copy the assets to {}: {}", to.display(), e));
    fs::create_dir_all(to).map_err(fail)?;
    dirs.push(rel.to_string());
    let mut entries: Vec<_> = fs::read_dir(from).map_err(fail)?.filter_map(|e| e.ok()).collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let path = e.path();
        if path.is_dir() {
            copy_tree(&path, &to.join(&name), &format!("{}{}/", rel, name), dirs)?;
        } else {
            fs::copy(&path, to.join(&name)).map_err(fail)?;
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum CrateKind {
    Bin,
    /// A core module: a dynamic library (and a static one), or `.wasm`.
    Lib,
}

/// The runtime crate, next to the generated crates in `dir`'s parent.
fn write_runtime(dir: &std::path::Path) -> error::Result<()> {
    for (name, text) in crate::backend::rust::RUNTIME_FILES {
        write_if_changed(&dir.join(name), text)?;
    }
    Ok(())
}

/// A generated crate in `dir`, using the runtime at `../damn-rt`.
pub(crate) fn write_crate(dir: &std::path::Path, name: &str, code: &str, kind: CrateKind) -> error::Result<()> {
    let parent = dir.parent().expect("a crate folder has a parent");
    let rt = if parent.ends_with("apps") { parent.parent().unwrap().join("damn-rt") } else { parent.join("damn-rt") };
    write_runtime(&rt)?;
    let rel = if parent.ends_with("apps") { "../../damn-rt" } else { "../damn-rt" };
    let (lib, main) = match kind {
        CrateKind::Bin => ("", "src/main.rs"),
        CrateKind::Lib => ("[lib]\ncrate-type = [\"cdylib\", \"staticlib\"]\n\n", "src/lib.rs"),
    };
    // A game opens a window and draws with the GPU (decision 26).
    // Turn on what the program uses: a window and the GPU for a game, HTTPS
    // for a server.
    let mut wanted: Vec<&str> = Vec::new();
    if code.contains("call_mod(\"game\"") {
        wanted.push("\"game\"");
    }
    if code.contains("call_mod(\"server\"") || code.contains("call_mod(\"mqtt\"") || code.contains("\"startTls\"") {
        wanted.push("\"tls\"");
    }
    // RSA keys and certificates build rsa and rcgen; random bytes need neither.
    if code.contains("call_mod(\"crypto\", \"rsaKeys\"") || code.contains("call_mod(\"crypto\", \"certificate\"") || code.contains("call_mod(\"crypto\", \"verify\"") {
        wanted.push("\"crypto\"");
    }
    if code.contains("call_mod(\"sqlite\"") {
        wanted.push("\"sqlite\"");
    }
    let features = if wanted.is_empty() { String::new() } else { format!(", features = [{}]", wanted.join(", ")) };
    // A native screen answers the Compose host through JNI on Android.
    let android = if code.contains("Java_dev_elysium_screen_Core_start") {
        "\n[target.'cfg(target_os = \"android\")'.dependencies]\njni = \"0.21\"\n"
    } else {
        ""
    };
    // A program on a computer or a board is built for speed; a library for
    // a phone app (Flutter, Compose, SwiftUI) for size, since it ships
    // inside the app.
    let opt = if matches!(kind, CrateKind::Lib) { "\"s\"" } else { "3" };
    // Libraries are built without debug info: smaller and faster to build.
    let manifest = format!(
        "[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n{lib}[dependencies]\ndamn-rt = {{ path = \"{rel}\"{features} }}\n{android}\n[profile.dev]\nopt-level = 1\n\n[profile.dev.package.\"*\"]\ndebug = false\n\n[profile.release]\nopt-level = {opt}\nlto = true\ncodegen-units = 1\ndebug = false\nstrip = true\n\n[workspace]\n"
    );
    write_if_changed(&dir.join("Cargo.toml"), &manifest)?;
    write_if_changed(&dir.join(main), code)
}

/// `cargo build --offline` in a generated crate, with the shared target folder.
pub(crate) fn cargo_build(dir: &std::path::Path, triple: Option<&str>, release: bool, envs: &[(String, String)]) -> error::Result<()> {
    let _use = use_cache();
    match cargo_build_once(dir, triple, release, envs, true) {
        // Something outside took a file away while Cargo was using it (a
        // cleanup by hand or by an older `damn`): Cargo makes it again.
        Err(e) if e.message.starts_with(LOST) => cargo_build_once(dir, triple, release, envs, true),
        // A crate the runtime needs isn't downloaded yet (the first game
        // build fetches wgpu and winit): fetch it once, then build again.
        Err(e)
            if e.message.contains("failed to download")
                || e.message.contains("attempting to make an HTTP request")
                || e.message.contains("you're using offline mode") =>
        {
            eprintln!("Downloading the Rust crates this program needs (once)...");
            cargo_build_once(dir, triple, release, envs, false)
        }
        other => other,
    }
}

/// A file Cargo had made was gone when it needed it.
const LOST: &str = "a file in the build cache went missing while building";

/// Cargo's errors name a file of its own folder that isn't there: nothing's
/// wrong with the program.
fn lost_a_file(errors: &str, target: &Path) -> bool {
    let target = target.display().to_string();
    let lines: Vec<&str> = errors.lines().collect();
    lines.iter().enumerate().any(|(i, l)| {
        l.contains(&target) && lines[i..lines.len().min(i + 5)].iter().any(|l| l.contains("No such file or directory") || l.contains("os error 2)") || l.contains("os error 3)"))
    })
}

fn cargo_build_once(dir: &std::path::Path, triple: Option<&str>, release: bool, envs: &[(String, String)], offline: bool) -> error::Result<()> {
    let mut cmd = Command::new("cargo");
    cmd.arg("build");
    if offline {
        cmd.arg("--offline");
    }
    // Each compiled file it used goes to stdout as JSON (to keep the cache
    // under its cap); problems still go to stderr, one line each.
    cmd.args(["--quiet", "--message-format=json-diagnostic-short,json-render-diagnostics"]);
    if release {
        cmd.arg("--release");
    }
    if let Some(t) = triple {
        cmd.args(["--target", t]);
    }
    // A release build doesn't carry this computer's paths (they'd name you
    // in every panic message): your home folder becomes `~`.
    let mut envs = envs.to_vec();
    if release {
        if let Some(home) = dirs::home_dir() {
            let remap = format!("--remap-path-prefix={}=~", home.display());
            match envs.iter_mut().find(|(k, _)| k.starts_with("CARGO_TARGET_") && k.ends_with("_RUSTFLAGS")) {
                Some((_, v)) => {
                    v.push(' ');
                    v.push_str(&remap);
                }
                None => envs.push(("RUSTFLAGS".to_string(), remap)),
            }
        }
    }
    // Incremental compilation saves nothing on these programs (a rebuild of
    // a 350-line game takes the same second either way, most of it linking),
    // but its cache grows with every program built: 11 GB after a while.
    // Off, unless you set CARGO_INCREMENTAL yourself.
    if std::env::var_os("CARGO_INCREMENTAL").is_none() {
        cmd.env("CARGO_INCREMENTAL", "0");
    }
    let out = cmd
        .current_dir(dir)
        .env("CARGO_TARGET_DIR", native_target())
        .envs(envs.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .output()
        .map_err(|e| error::CompileError::new(format!("couldn't start cargo (is Rust installed?): {}", e)))?;
    if out.status.success() {
        USE.lock().unwrap_or_else(|e| e.into_inner()).made.push(out.stdout);
        return Ok(());
    }
    let text = String::from_utf8_lossy(&out.stderr);
    if let Some(t) = triple {
        if text.contains("may not be installed") || text.contains("can't find crate for `core`") || text.contains("can't find crate for `std`") {
            return Err(error::CompileError::new(format!(
                "Rust can't build for {t} yet. Add it once with:\n  rustup target add {t}"
            )));
        }
    }
    // Offline, Cargo picks only from crates it has: one that isn't there yet
    // shows as a version it can't choose ("failed to select a version for
    // `log`"), with the reminder about offline mode on a line of its own.
    if offline && (text.contains("offline mode") || text.contains("failed to select a version")) {
        return Err(error::CompileError::new(format!("you're using offline mode:\n{}", text.trim_end())));
    }
    let first: Vec<&str> = text.lines().filter(|l| l.contains("error")).take(8).collect();
    if lost_a_file(&text, &native_target()) {
        return Err(error::CompileError::new(format!("{LOST} (build again; if it stays, `damn clean` empties the cache):\n{}", text.trim_end())));
    }
    // A version Cargo can't choose: its whole explanation, not a compiler bug.
    if text.contains("failed to select a version") {
        return Err(error::CompileError::new(format!("cargo couldn't choose versions for what the runtime needs:\n{}", text.trim_end())));
    }
    if text.contains("failed to download") || text.contains("attempting to make an HTTP request") || text.contains("failed to get `") {
        return Err(error::CompileError::new(format!("cargo couldn't download what the runtime needs (are you online?):\n{}", first.join("\n"))));
    }
    Err(error::CompileError::new(format!(
        "the native backend made Rust that doesn't build (a compiler bug; --target js runs it). The Rust is in {}:\n{}",
        dir.join("src").display(),
        first.join("\n")
    )))
}

/// The component an app shows: `App`, else the last one (as on the web).
pub fn root_component(program: &ast::Program) -> Option<String> {
    program
        .items
        .iter()
        .filter_map(|i| match &i.value {
            ast::Item::Component(c) => Some(c.name.clone()),
            _ => None,
        })
        .fold(None, |found: Option<String>, n| if found.as_deref() == Some("App") { found } else { Some(n) })
}

/// The Rust code of a native screen (decision 33): the program with its
/// components as classes, and the C functions its host calls.
pub fn screen_code(file: &PathBuf, env: &str, time_travel: bool, host: &str) -> error::Result<String> {
    use crate::backend::{native_ui, rust};
    let (mut program, type_checker) = load_checked(file, env, "native")?;
    if host == "compose" {
        refuse_video(&program, host)?;
    }
    // ("screen" is the tests' own driver.)
    if host != "screen" {
        refuse_microphone(&program, file, host)?;
    }
    let root = root_component(&program).ok_or_else(|| {
        error::CompileError::new("a native screen needs a `component` to show: add `component App { ... }`")
    })?;
    native_ui::lower_components(&mut program);
    Ok(rust::emit_screen(&program, Some(&type_checker), &root, time_travel))
}

/// `damn build --target screen`: the app without a host, a program that
/// answers the host's calls on standard input (`start`, `event <id> <name>
/// <value>`), one line of JSON each. Tests drive apps with it.
pub fn build_screen_driver(file: &PathBuf, output: Option<PathBuf>, env: &str) -> error::Result<PathBuf> {
    let _use = use_cache();
    let code = format!("{}
fn main() {{
    __drive();
}}
", screen_code(file, env, true, "screen")?);
    let name = format!("ely_{}_screen", cache_name(file));
    let app = native_cache().join("apps").join(&name);
    write_crate(&app, &name, &code, CrateKind::Bin)?;
    cargo_build(&app, None, false, &[])?;
    let exe = if cfg!(windows) { ".exe" } else { "" };
    let built = native_target().join("debug").join(format!("{}{}", name, exe));
    let dest = with_exe(output.unwrap_or_else(|| file.with_extension("screen")), exe);
    fs::copy(&built, &dest).map_err(|e| error::CompileError::new(format!("couldn't write {}: {}", dest.display(), e)))?;
    Ok(dest)
}

/// The module name of a core file: `pricing.dn` → `pricing`.
pub fn core_name(file: &std::path::Path) -> String {
    flutter_name(&file.to_path_buf())
}

/// A core module's program, its Rust library code, and its exported functions.
/// Only data crosses into a core module, so a signature that takes or gives
/// a class, an enum or a function is an error here, before anything is built.
/// A core module's Rust code, its exported functions (with their parameter
/// names), and its `.d.ts` for the web.
pub fn core_library(file: &PathBuf, env: &str) -> error::Result<(String, Vec<(String, Vec<String>)>, String)> {
    use crate::backend::rust;
    let (program, type_checker) = load_checked(file, env, "native")?;
    refuse_video(&program, "native")?;
    refuse_microphone(&program, file, "native")?;
    let own: HashSet<String> = {
        let source = read_source(file)?;
        let p = crate::elyx::parse_file(file, &source)?;
        p.items
            .iter()
            .filter_map(|i| match &i.value {
                ast::Item::Function(f) => Some(f.name.clone()),
                _ => None,
            })
            .collect()
    };
    let not_data: HashSet<String> = program
        .items
        .iter()
        .filter_map(|i| match &i.value {
            ast::Item::Class(c) => Some(c.name.clone()),
            ast::Item::Enum(e) => Some(e.name.clone()),
            _ => None,
        })
        .collect();
    fn bad(t: &ast::TypeExpr, not_data: &HashSet<String>) -> Option<String> {
        use ast::TypeExpr::*;
        match t {
            Named(n) if not_data.contains(n) => Some(n.clone()),
            Function(..) => Some(rust::type_text(t)),
            Generic(_, ts) | Union(ts) | Tuple(ts) => ts.iter().find_map(|t| bad(t, not_data)),
            Array(t) | Option(t) => bad(t, not_data),
            Result(a, b) => bad(a, not_data).or_else(|| bad(b, not_data)),
            Record(fs) => fs.iter().find_map(|(_, t)| bad(t, not_data)),
            _ => None,
        }
    }
    let mut names = Vec::new();
    let mut typed = Vec::new();
    for f in rust::exported_functions(&program) {
        if !own.contains(&f.name) {
            continue;
        }
        // A parameter can be a function the app passes (a callback) whose
        // own parameters and result are data; nothing else can be a function.
        let params = f.params.iter().filter_map(|p| p.type_ann.as_ref()).flat_map(|t| match t {
            ast::TypeExpr::Function(ps, r, _) => ps.iter().chain(std::iter::once(&**r)).collect::<Vec<_>>(),
            t => vec![t],
        });
        for t in params.chain(f.return_type.as_ref()) {
            if let Some(b) = bad(t, &not_data) {
                return Err(error::CompileError::new(format!(
                    "{}: `{}` is called from the app, so only data can cross: numbers, text, Bool, nil, and lists and records of them, and functions of them passed in. It uses `{}`; make the function `private`, or pass the data it needs",
                    file.display(),
                    f.name,
                    b
                )));
            }
        }
        names.push((f.name.clone(), f.params.iter().map(|p| p.name.clone()).collect()));
        let (ptys, ret) = type_checker.signature_of(&f.name).unwrap_or((Vec::new(), crate::middle::type_checker::Type::Unknown));
        let ts = |t: Option<&crate::middle::type_checker::Type>| t.map(crate::backend::bindings::ts_type).unwrap_or_else(|| "unknown".into());
        typed.push((
            f.name.clone(),
            f.params.iter().enumerate().map(|(i, p)| (p.name.clone(), ts(ptys.get(i)))).collect(),
            ts(Some(&ret)),
        ));
    }
    let dts = crate::backend::bindings::dts(&core_name(file), &typed);
    Ok((rust::emit_library(&program, Some(&type_checker), &core_name(file)), names, dts))
}

/// `damn build --target lib`: a core module as a library for this computer,
/// with Dart bindings (`core_<m>.dart`) that open it.
pub fn build_lib(file: &PathBuf, output: Option<PathBuf>, env: &str) -> error::Result<PathBuf> {
    let _use = use_cache();
    let (code, _, _) = core_library(file, env)?;
    let m = core_name(file);
    let name = format!("ely_core_{}", m);
    let dir = native_cache().join("apps").join(&name);
    write_crate(&dir, &name, &code, CrateKind::Lib)?;
    cargo_build(&dir, None, true, &[])?;
    let ext = if cfg!(target_os = "macos") { "dylib" } else if cfg!(windows) { "dll" } else { "so" };
    let prefix = if cfg!(windows) { "" } else { "lib" };
    let built = native_target().join("release").join(format!("{}{}.{}", prefix, name, ext));
    let out_dir = output.unwrap_or_else(|| file.with_file_name(format!("{}_lib", m)));
    fs::create_dir_all(&out_dir).map_err(|e| error::CompileError::new(format!("couldn't create {}: {}", out_dir.display(), e)))?;
    let lib = out_dir.join(format!("{}{}.{}", prefix, name, ext));
    fs::copy(&built, &lib).map_err(|e| error::CompileError::new(format!("couldn't write {}: {}", lib.display(), e)))?;
    let abs = lib.canonicalize().unwrap_or(lib.clone());
    let dart = crate::backend::bindings::dart(&m, crate::backend::bindings::DartLoad::Path(&abs.to_string_lossy()));
    write_file(&out_dir.join(format!("core_{}.dart", m)), &dart)?;
    write_file(&out_dir.join("elysium_rt.dart"), crate::backend::dart::RUNTIME)?;
    Ok(lib)
}

/// `damn build --target wasm32`: a core module as WebAssembly for the
/// browser, `<m>.wasm`, with `<m>.js` (an ES module) to load and call it.
pub fn build_wasm(file: &PathBuf, output: Option<PathBuf>, env: &str) -> error::Result<PathBuf> {
    let _use = use_cache();
    let (code, functions, dts) = core_library(file, env)?;
    let m = core_name(file);
    let name = format!("ely_core_{}", m);
    let dir = native_cache().join("apps").join(&name);
    write_crate(&dir, &name, &code, CrateKind::Lib)?;
    cargo_build(&dir, Some("wasm32-unknown-unknown"), true, &[])?;
    let built = native_target().join("wasm32-unknown-unknown/release").join(format!("{}.wasm", name));
    let out_dir = output.unwrap_or_else(|| file.with_file_name(format!("{}_wasm", m)));
    fs::create_dir_all(&out_dir).map_err(|e| error::CompileError::new(format!("couldn't create {}: {}", out_dir.display(), e)))?;
    let wasm = out_dir.join(format!("{}.wasm", m));
    fs::copy(&built, &wasm).map_err(|e| error::CompileError::new(format!("couldn't write {}: {}", wasm.display(), e)))?;
    write_file(&out_dir.join(format!("{}.js", m)), &crate::backend::bindings::js(&m, &functions))?;
    write_file(&out_dir.join(format!("{}.d.ts", m)), &dts)?;
    Ok(wasm)
}

/// Build natively and run, returning the program's exit code.
/// A native program built for running now, and how to start it (its
/// assets are read where they are). For `damn dev`, which restarts it.
pub(crate) fn native_for_dev(file: &PathBuf, env: &str, dest: &Path) -> error::Result<Command> {
    let exe = build_native_with(file, Some(dest.to_path_buf()), env, false, false, None)?;
    let mut cmd = Command::new(&exe);
    if let Some(assets) = assets_of(file) {
        cmd.env("ELYSIUM_ASSETS", assets);
    }
    cmd.env("ELYSIUM_APP", app_name(file));
    Ok(cmd)
}

/// The name a program's data folder (storage) goes by when `damn run`
/// runs it: its source file's, whatever the temporary build is called.
fn app_name(file: &Path) -> String {
    file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "app".into())
}

/// Remove what earlier runs left in the temporary folder: a run stopped by
/// Ctrl-C, a time limit or a closed window never gets to remove its own
/// build. Only this kind's (`elysium-native-…`), and only those over a day
/// old, so a program still running keeps its file.
fn sweep_old_runs(prefix: &str) {
    let Ok(entries) = fs::read_dir(std::env::temp_dir()) else { return };
    let day = std::time::Duration::from_secs(24 * 60 * 60);
    for e in entries.flatten() {
        if !e.file_name().to_string_lossy().starts_with(prefix) {
            continue;
        }
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > day);
        if old {
            let p = e.path();
            let _ = if p.is_dir() { fs::remove_dir_all(&p) } else { fs::remove_file(&p) };
        }
    }
}

/// Run a program to its end. When `damn run` is told to stop (SIGTERM, or
/// its terminal closing), the program is told too: a server left behind
/// would hold its port.
fn run_to_end(cmd: &mut Command) -> std::io::Result<std::process::ExitStatus> {
    #[cfg(unix)]
    {
        use std::sync::atomic::{AtomicI32, Ordering};
        static CHILD: AtomicI32 = AtomicI32::new(0);
        extern "C" fn pass_on(signal: libc::c_int) {
            let pid = CHILD.load(Ordering::SeqCst);
            if pid > 0 {
                // SAFETY: kill may be called from a signal handler.
                unsafe { libc::kill(pid, signal) };
            }
        }
        let mut child = cmd.spawn()?;
        CHILD.store(child.id() as i32, Ordering::SeqCst);
        for signal in [libc::SIGTERM, libc::SIGHUP] {
            // SAFETY: the handler only reads an atomic and calls kill.
            unsafe { libc::signal(signal, pass_on as extern "C" fn(libc::c_int) as libc::sighandler_t) };
        }
        let status = child.wait();
        CHILD.store(0, Ordering::SeqCst);
        for signal in [libc::SIGTERM, libc::SIGHUP] {
            // SAFETY: back to what a signal does by itself.
            unsafe { libc::signal(signal, libc::SIG_DFL) };
        }
        status
    }
    #[cfg(not(unix))]
    cmd.status()
}

pub fn run_native_status(file: &PathBuf, env: &str, test: bool) -> error::Result<i32> {
    sweep_old_runs("elysium-native-");
    let dest = std::env::temp_dir().join(format!("elysium-native-{}", std::process::id()));
    let exe = build_native_with(file, Some(dest.clone()), env, test, false, None)?;
    let mut cmd = Command::new(&exe);
    if let Some(assets) = assets_of(file) {
        cmd.env("ELYSIUM_ASSETS", assets);
    }
    cmd.env("ELYSIUM_APP", app_name(file));
    free_native_target();
    let status = run_to_end(&mut cmd).map_err(|e| error::CompileError::new(format!("couldn't run {}: {}", exe.display(), e)))?;
    let _ = fs::remove_file(&exe);
    Ok(status.code().unwrap_or(1))
}

pub fn run_native(file: &PathBuf, env: &str, test: bool) -> error::Result<()> {
    let code = run_native_status(file, env, test)?;
    if code != 0 {
        std::process::exit(code);
    }
    Ok(())
}

// ==================== Dart and Flutter targets (Phase 7) ====================

/// Build for the Dart command line: `<dir>/main.dart` and its runtime.
pub fn build_dart(file: &PathBuf, dir: &std::path::Path, env: &str, test: bool) -> error::Result<PathBuf> {
    use crate::backend::dart;
    let (program, type_checker) = load_checked(file, env, "dart")?;
    let mode = if test { dart::DartMode::Test } else { dart::DartMode::Run };
    let code = dart::emit_program(&program, Some(&type_checker), mode);
    let main = dir.join("main.dart");
    write_file(&main, &code)?;
    write_file(&dir.join("elysium_rt.dart"), dart::RUNTIME)?;
    Ok(main)
}

/// Build for Dart and run it with `dart run`, returning its exit code.
pub fn run_dart_status(file: &PathBuf, env: &str, test: bool) -> error::Result<i32> {
    sweep_old_runs("elysium-dart-");
    let dir = std::env::temp_dir().join(format!("elysium-dart-{}", std::process::id()));
    let main = build_dart(file, &dir, env, test)?;
    let status = run_to_end(Command::new("dart").args(["run", "--offline"]).arg(&main).env("ELYSIUM_APP", app_name(file)).envs(assets_of(file).map(|d| ("ELYSIUM_ASSETS", d))))
        .map_err(|e| error::CompileError::new(format!("couldn't start dart (is the Dart or Flutter SDK installed?): {}", e)))?;
    let _ = fs::remove_dir_all(&dir);
    Ok(status.code().unwrap_or(1))
}

pub fn run_dart(file: &PathBuf, env: &str, test: bool) -> error::Result<()> {
    let code = run_dart_status(file, env, test)?;
    if code != 0 {
        std::process::exit(code);
    }
    Ok(())
}

/// The Flutter project name for a source file: `todo_app.dnx` → `todo_app`.
/// A program's crate in the build cache: its name and a hash of where it
/// is and of this compiler's runtime, so two programs with the same file name,
/// or one built by two versions of Damn at once, don't share one.
fn cache_name(file: &PathBuf) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    file.canonicalize().unwrap_or_else(|_| file.clone()).hash(&mut h);
    native_cache().hash(&mut h);
    format!("{}_{:08x}", flutter_name(file), h.finish() as u32)
}

pub(crate) fn flutter_name(file: &PathBuf) -> String {
    let stem = file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "app".into());
    let mut n: String = stem
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
        .collect();
    if n.is_empty() || n.chars().next().unwrap().is_ascii_digit() {
        n = format!("app_{}", n);
    }
    n
}

/// Does the program show components (a UI app)? `.elyx` files always do.
/// A desktop build of a UI app is a Flutter desktop app (decision 27).
pub fn has_components(file: &PathBuf) -> bool {
    let Ok(source) = read_source(file) else { return file.extension().map_or(false, |e| crate::driver::source::is_markup_ext(e)) };
    match crate::elyx::parse_file(file, &source) {
        // A game that draws its components (`game.ui`) is a game.
        Ok(p) if uses_game_ui(&p) => false,
        // So is one that opens a game's window and has no component of its own.
        Ok(p) if calls_game(&p, &["run"]) && !p.items.iter().any(|i| matches!(i.value, ast::Item::Component(_))) => false,
        Ok(p) => file.extension().map_or(false, |e| crate::driver::source::is_markup_ext(e)) || p.items.iter().any(|i| matches!(i.value, ast::Item::Component(_))),
        Err(_) => file.extension().map_or(false, |e| crate::driver::source::is_markup_ext(e)),
    }
}

/// Add a platform's folder (`macos`, `windows`, `linux`) to a Flutter project once.
pub fn flutter_platform(dir: &Path, platform: &str) -> error::Result<()> {
    if dir.join(platform).exists() {
        return Ok(());
    }
    let status = Command::new("flutter")
        .args(["create", "--no-pub", "--platforms", platform, "."])
        .current_dir(dir)
        .stdout(std::process::Stdio::null())
        .status()
        .map_err(|e| error::CompileError::new(format!("couldn't start flutter (is the Flutter SDK installed?): {}", e)))?;
    if !status.success() {
        return Err(error::CompileError::new(format!("`flutter create --platforms {}` failed", platform)));
    }
    let _ = fs::remove_dir_all(dir.join("test"));
    // A Mac app runs in a sandbox: it goes online only if it says so.
    for name in ["DebugProfile", "Release"] {
        let path = dir.join(format!("macos/Runner/{}.entitlements", name));
        if let Ok(text) = fs::read_to_string(&path) {
            if !text.contains("com.apple.security.network.client") {
                write_file(&path, &text.replacen("<dict>\n", "<dict>\n\t<key>com.apple.security.network.client</key>\n\t<true/>\n", 1))?;
            }
        }
    }
    Ok(())
}

/// Build a Flutter project in `dir`: the program in `lib/`, and (the first
/// time) the iOS and Android folders from `flutter create`.
pub fn build_flutter(file: &PathBuf, dir: &std::path::Path, env: &str) -> error::Result<PathBuf> {
    use crate::backend::dart;
    let (program, type_checker) = load_checked(file, env, "flutter")?;
    super::native_ui::note_page_only_events(file, "Flutter");
    // A component to show, or a `main` that runs a game (decision 26).
    let shows = program.items.iter().any(|i| match &i.value {
        ast::Item::Component(_) => true,
        ast::Item::Function(f) => f.name == "main",
        _ => false,
    });
    if !shows {
        return Err(error::CompileError::new(
            "a Flutter app needs a `component` to show, or a `main` (a game). Add `component App { ... }`, or use --target dart for a program without a screen",
        ));
    }
    // `ui.mobile` in damn.json: the app's name and id; `core`: its core modules.
    let project = file
        .canonicalize()
        .ok()
        .and_then(|f| f.parent().map(|d| d.to_path_buf()))
        .and_then(|d| crate::epm::manifest::find_project_root(&d))
        .and_then(|root| crate::epm::manifest::manifest_or_note(&root).map(|m| (root, m)));
    let mobile = project.as_ref().map(|(_, m)| m.ui.mobile.clone()).unwrap_or_default();
    if !mobile.target.is_empty() && mobile.target != "flutter" && mobile.target != "native" {
        return Err(error::CompileError::new(format!(
            "damn.json: `ui.mobile.target` is \"{}\": use \"flutter\" (Flutter's widgets) or \"native\" (SwiftUI and Jetpack Compose)",
            mobile.target
        )));
    }
    let name = mobile.name.as_deref().map(|n| flutter_name(&PathBuf::from(n))).unwrap_or_else(|| flutter_name(file));
    let org = mobile.org.clone().unwrap_or_else(|| "com.example".into());
    if !dir.join("pubspec.yaml").exists() {
        let status = Command::new("flutter")
            .args(["create", "--no-pub", "--platforms", "ios,android", "--org", &org, "--project-name", &name])
            .arg(dir)
            .stdout(std::process::Stdio::null())
            .status()
            .map_err(|e| error::CompileError::new(format!("couldn't start flutter (is the Flutter SDK installed?): {}", e)))?;
        if !status.success() {
            return Err(error::CompileError::new("`flutter create` failed"));
        }
        let _ = fs::remove_dir_all(dir.join("test"));
    }
    let core = match &project {
        Some((root, m)) if !m.core.is_empty() => flutter_core(file, root, &m.core, dir, &name, env)?,
        _ => std::collections::HashMap::new(),
    };
    // Components that may not show at first go in deferred libraries,
    // lib/lazy_<Name>.dart (Flutter web loads each as a file of its own).
    let flutter = dart::emit_flutter(&program, Some(&type_checker), core, true);
    if let Ok(entries) = fs::read_dir(dir.join("lib")) {
        for e in entries.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with("lazy_") && n.ends_with(".dart") && !flutter.libraries.iter().any(|(f, _)| *f == n) {
                let _ = fs::remove_file(e.path());
            }
        }
    }
    for (file, code) in &flutter.libraries {
        write_file(&dir.join("lib").join(file), code)?;
    }
    let mut code = flutter.main;
    // Videos (decision 30) play in the platform's player: the app gets the
    // video_player plugin and the file that hands it to the game.
    let videos = code.contains("$ely.call(\"game\", \"video\"");
    if videos {
        code = code
            .replacen("import 'elysium_ui.dart' as $ui;\n", "import 'elysium_ui.dart' as $ui;\nimport 'elysium_video.dart';\n", 1)
            .replacen("void main() {\n", "void main() {\n  $ui.gameVideos = AppVideos();\n", 1);
        write_file(&dir.join("lib/elysium_video.dart"), include_str!("../backend/flutter_game/elysium_video.dart"))?;
        let pubspec_path = dir.join("pubspec.yaml");
        let pubspec = fs::read_to_string(&pubspec_path).map_err(|e| error::CompileError::new(format!("couldn't read {}: {}", pubspec_path.display(), e)))?;
        if !pubspec.contains("\n  video_player:") {
            write_file(&pubspec_path, &pubspec.replacen("\ndependencies:\n", "\ndependencies:\n  video_player: ^2.10.0\n", 1))?;
        }
    }
    // Game controllers (issue 22) are read through each platform's own API:
    // apps that read them (game.pad*, or `input`'s controls) get the gamepads
    // plugin and the file that hands it to the game.
    let pads = std::iter::once(&code).chain(flutter.libraries.iter().map(|(_, c)| c)).any(|c| c.contains("$ely.call(\"game\", \"pad"));
    if pads {
        code = code
            .replacen("import 'elysium_ui.dart' as $ui;\n", "import 'elysium_ui.dart' as $ui;\nimport 'elysium_pads.dart';\n", 1)
            .replacen("void main() {\n", "void main() {\n  $ui.gamePads = AppPads();\n", 1);
        write_file(&dir.join("lib/elysium_pads.dart"), include_str!("../backend/flutter_game/elysium_pads.dart"))?;
        let pubspec_path = dir.join("pubspec.yaml");
        let pubspec = fs::read_to_string(&pubspec_path).map_err(|e| error::CompileError::new(format!("couldn't read {}: {}", pubspec_path.display(), e)))?;
        if !pubspec.contains("\n  gamepads:") {
            write_file(&pubspec_path, &pubspec.replacen("\ndependencies:\n", "\ndependencies:\n  gamepads: ^0.1.16\n", 1))?;
        }
        pads_activity(dir)?;
    } else {
        let _ = fs::remove_file(dir.join("lib/elysium_pads.dart"));
    }
    // files.pick may open the camera: iOS asks the user first, with a
    // reason the app's Info.plist gives.
    let picks = std::iter::once(&code).chain(flutter.libraries.iter().map(|(_, c)| c)).any(|c| c.contains("$ely.call(\"files\", \"pick"));
    let plist_path = dir.join("ios/Runner/Info.plist");
    if picks {
        if let Ok(plist) = fs::read_to_string(&plist_path) {
            if !plist.contains("NSCameraUsageDescription") {
                let plist = plist.replacen("<dict>\n", "<dict>\n\t<key>NSCameraUsageDescription</key>\n\t<string>To take a photo for the app.</string>\n", 1);
                write_file(&plist_path, &plist)?;
            }
        }
    }
    // Android lets a release build online only if its manifest says so.
    let online = std::iter::once(&code)
        .chain(flutter.libraries.iter().map(|(_, c)| c))
        .any(|c| ["http", "pagesocket", "tcp"].iter().any(|m| c.contains(&format!("$ely.call(\"{}\"", m))));
    let manifest_path = dir.join("android/app/src/main/AndroidManifest.xml");
    if online {
        if let Ok(manifest) = fs::read_to_string(&manifest_path) {
            if !manifest.contains("android.permission.INTERNET") {
                write_file(&manifest_path, &manifest.replacen("    <application", "    <uses-permission android:name=\"android.permission.INTERNET\" />\n    <application", 1))?;
            }
        }
    }
    if let Some(o) = super::orientation::of(file) {
        super::orientation::flutter(dir, o, code.contains("$ely.call(\"game\""))?;
    }
    // Storage (decision 33) keeps its texts in shared_preferences: the app
    // gets the plugin, and reads what's kept before it starts.
    if code.contains("$ely.call(\"storage\"") {
        code = code
            .replacen("import 'elysium_ui.dart' as $ui;\n", "import 'elysium_ui.dart' as $ui;\nimport 'elysium_storage.dart';\n", 1)
            .replacen("void main() {\n", "Future<void> main() async {\n  await useAppStorage();\n", 1);
        write_file(&dir.join("lib/elysium_storage.dart"), include_str!("../backend/flutter_game/elysium_storage.dart"))?;
        let pubspec_path = dir.join("pubspec.yaml");
        let pubspec = fs::read_to_string(&pubspec_path).map_err(|e| error::CompileError::new(format!("couldn't read {}: {}", pubspec_path.display(), e)))?;
        if !pubspec.contains("\n  shared_preferences:") {
            write_file(&pubspec_path, &pubspec.replacen("\ndependencies:\n", "\ndependencies:\n  shared_preferences: ^2.5.3\n", 1))?;
        }
    }
    write_file(&dir.join("lib/main.dart"), &code)?;
    write_file(&dir.join("lib/elysium_rt.dart"), dart::RUNTIME)?;
    write_file(&dir.join("lib/elysium_ui.dart"), dart::UI_RUNTIME)?;
    // Pictures for game.image, listed in the pubspec so Flutter bundles them.
    let dirs = copy_assets(file, dir)?;
    if !dirs.is_empty() {
        let pubspec_path = dir.join("pubspec.yaml");
        let pubspec = fs::read_to_string(&pubspec_path).map_err(|e| error::CompileError::new(format!("couldn't read {}: {}", pubspec_path.display(), e)))?;
        if !pubspec.contains("\n  assets:\n") {
            let list: String = dirs.iter().map(|d| format!("    - {}\n", d)).collect();
            let pubspec = match pubspec.find("\nflutter:\n") {
                Some(i) => format!("{}\nflutter:\n  assets:\n{}{}", &pubspec[..i], list, &pubspec[i + "\nflutter:\n".len()..]),
                None => format!("{}\nflutter:\n  assets:\n{}", pubspec, list),
            };
            write_file(&pubspec_path, &pubspec)?;
        }
    }
    // A game gets its sound from a small plugin in the project (decision 28),
    // and an app that shares a file or copies a picture its platform code.
    if code.contains("$ely.call(\"game\"") || code.contains("$ely.call(\"share\"") || code.contains("$ely.call(\"clipboard\"") {
        flutter_game_plugin(dir)?;
    }
    Ok(dir.to_path_buf())
}

/// `elysium_game/`: a Flutter plugin with the platform code games need
/// (sound). It starts from `flutter create --template=plugin`, so its build
/// files match the installed Flutter, and gets Damn's code in place of
/// the template's.
fn flutter_game_plugin(dir: &Path) -> error::Result<()> {
    let plugin = dir.join("elysium_game");
    if !plugin.join("pubspec.yaml").exists() {
        let status = Command::new("flutter")
            .args(["create", "--no-pub", "--template=plugin", "--org", "dev.elysium", "--platforms", "ios,android,macos", "elysium_game"])
            .current_dir(dir)
            .stdout(std::process::Stdio::null())
            .status()
            .map_err(|e| error::CompileError::new(format!("couldn't start flutter: {}", e)))?;
        if !status.success() {
            return Err(error::CompileError::new("`flutter create --template=plugin` failed"));
        }
        // Keep only the build files: the template's example, tests and
        // generated messages are replaced by the files below.
        for gone in ["example", "test", "pigeon", "lib", "android/src/test"] {
            let _ = fs::remove_dir_all(plugin.join(gone));
        }
        for os in ["ios", "macos"] {
            let src = plugin.join(os).join("elysium_game/Sources/elysium_game");
            let _ = fs::remove_file(src.join("Messages.g.swift"));
        }
        let _ = fs::remove_file(plugin.join("android/src/main/kotlin/dev/elysium/elysium_game/Messages.g.kt"));
    }
    write_file(&plugin.join("lib/elysium_game.dart"), include_str!("../backend/flutter_game/elysium_game.dart"))?;
    // Its file provider (ElysiumFiles), for share.file and clipboard.copyPicture.
    write_file(
        &plugin.join("android/src/main/AndroidManifest.xml"),
        "<manifest xmlns:android=\"http://schemas.android.com/apk/res/android\"\n  package=\"dev.elysium.elysium_game\">\n  <application>\n    <provider\n      android:name=\"dev.elysium.elysium_game.ElysiumFiles\"\n      android:authorities=\"${applicationId}.elysium.files\"\n      android:exported=\"false\"\n      android:grantUriPermissions=\"true\" />\n  </application>\n</manifest>\n",
    )?;
    write_file(
        &plugin.join("android/src/main/kotlin/dev/elysium/elysium_game/ElysiumGamePlugin.kt"),
        include_str!("../backend/flutter_game/ElysiumGamePlugin.kt"),
    )?;
    for os in ["ios", "macos"] {
        write_file(
            &plugin.join(os).join("elysium_game/Sources/elysium_game/ElysiumGamePlugin.swift"),
            include_str!("../backend/flutter_game/ElysiumGamePlugin.swift"),
        )?;
        // files.pick's pickers (iOS only; empty on a Mac).
        write_file(&plugin.join(os).join("elysium_game/Sources/elysium_game/ElysiumPicker.swift"), include_str!("../backend/ios/ElysiumPicker.swift"))?;
    }
    let pubspec_path = dir.join("pubspec.yaml");
    let pubspec = fs::read_to_string(&pubspec_path).map_err(|e| error::CompileError::new(format!("couldn't read {}: {}", pubspec_path.display(), e)))?;
    if !pubspec.contains("\n  elysium_game:") {
        let pubspec = pubspec.replacen("\ndependencies:\n", "\ndependencies:\n  elysium_game:\n    path: elysium_game\n", 1);
        write_file(&pubspec_path, &pubspec)?;
    }
    Ok(())
}

/// The core modules of a Flutter app (decision 24): each becomes a Rust
/// crate in `elysium_core/`, built by `hook/build.dart` for the platform
/// Flutter builds for, and called through `lib/core_<m>.dart`. Returns the
/// app's names for their functions.
fn flutter_core(
    file: &PathBuf,
    root: &Path,
    core: &[String],
    dir: &Path,
    package: &str,
    env: &str,
) -> error::Result<std::collections::HashMap<String, (String, String)>> {
    use crate::backend::bindings;
    // How the app imports each file: `import "./pricing.dn" as pricing`.
    let source = read_source(file)?;
    let entry = crate::elyx::parse_file(file, &source)?;
    let here = file.canonicalize().ok().and_then(|f| f.parent().map(|d| d.to_path_buf())).unwrap_or_default();
    let mut map = std::collections::HashMap::new();
    let mut modules = Vec::new();
    for rel in core {
        let core_file = root.join(rel);
        let wanted = core_file.canonicalize().map_err(|_| {
            error::CompileError::new(format!("damn.json: the core module {} doesn't exist", core_file.display()))
        })?;
        let (code, names, _) = core_library(&wanted, env)?;
        let m = core_name(&wanted);
        write_crate(&dir.join("elysium_core").join(&m), &format!("ely_core_{}", m), &code, CrateKind::Lib)?;
        write_file(&dir.join(format!("lib/core_{}.dart", m)), &bindings::dart(&m, bindings::DartLoad::Asset { package }))?;
        for (local, there) in core_names(&entry, &here, &wanted, &names) {
            map.insert(local, (m.clone(), there));
        }
        modules.push(m);
    }
    let cargo = Command::new("sh")
        .args(["-c", "command -v cargo"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| "cargo".into());
    write_if_changed(&dir.join("hook/build.dart"), &flutter_hook(&modules, &cargo))?;
    // The hook's packages.
    let pubspec_path = dir.join("pubspec.yaml");
    let mut pubspec = fs::read_to_string(&pubspec_path).map_err(|e| error::CompileError::new(format!("couldn't read {}: {}", pubspec_path.display(), e)))?;
    if !pubspec.contains("\n  hooks:") {
        pubspec = pubspec.replacen("\ndependencies:\n", "\ndependencies:\n  hooks: ^2.2.0\n  code_assets: ^2.2.0\n", 1);
        write_file(&pubspec_path, &pubspec)?;
    }
    Ok(map)
}

fn flutter_hook(modules: &[String], cargo: &str) -> String {
    let list = modules.iter().map(|m| format!("'{}'", m)).collect::<Vec<_>>().join(", ");
    format!(
        r#"// Generated by Damn: builds the app's core modules (the Rust crates in
// elysium_core/) for the platform Flutter is building for.
import 'dart:io';

import 'package:code_assets/code_assets.dart';
import 'package:hooks/hooks.dart';

const modules = [{list}];
const cargo = {cargo:?};

void main(List<String> args) async {{
  await build(args, (input, output) async {{
    if (!input.config.buildCodeAssets) return;
    final code = input.config.code;
    final os = code.targetOS;
    final arch = code.targetArchitecture;
    final env = <String, String>{{}};
    final String triple;
    if (os == OS.iOS) {{
      final sim = code.iOS.targetSdk == IOSSdk.iPhoneSimulator;
      triple = arch == Architecture.x64 ? 'x86_64-apple-ios' : (sim ? 'aarch64-apple-ios-sim' : 'aarch64-apple-ios');
      final v = code.iOS.deploymentVersion;
      env['IPHONEOS_DEPLOYMENT_TARGET'] = '${{v.major}}.${{v.minor}}';
    }} else if (os == OS.android) {{
      final (t, clang) = switch (arch) {{
        Architecture.arm64 => ('aarch64-linux-android', 'aarch64-linux-android'),
        Architecture.arm => ('armv7-linux-androideabi', 'armv7a-linux-androideabi'),
        Architecture.x64 => ('x86_64-linux-android', 'x86_64-linux-android'),
        Architecture.ia32 => ('i686-linux-android', 'i686-linux-android'),
        _ => throw UnsupportedError('Android on $arch'),
      }};
      triple = t;
      final bin = File.fromUri(code.cCompiler!.compiler).parent.path;
      final api = code.android.targetNdkApi < 21 ? 21 : code.android.targetNdkApi;
      env['CARGO_TARGET_${{t.toUpperCase().replaceAll('-', '_')}}_LINKER'] = '$bin/$clang$api-clang';
    }} else if (os == OS.macOS) {{
      triple = arch == Architecture.x64 ? 'x86_64-apple-darwin' : 'aarch64-apple-darwin';
      final v = code.macOS.deploymentVersion;
      env['MACOSX_DEPLOYMENT_TARGET'] = '${{v.major}}.${{v.minor}}';
    }} else if (os == OS.linux) {{
      triple = arch == Architecture.arm64 ? 'aarch64-unknown-linux-gnu' : 'x86_64-unknown-linux-gnu';
    }} else if (os == OS.windows) {{
      triple = arch == Architecture.arm64 ? 'aarch64-pc-windows-msvc' : 'x86_64-pc-windows-msvc';
    }} else {{
      throw UnsupportedError('core modules on $os');
    }}
    final target = input.outputDirectoryShared.resolve('cargo/');
    env['CARGO_TARGET_DIR'] = target.toFilePath();
    // Only what cargo needs: Xcode's build settings (SDKROOT, LD, ...) would
    // otherwise reach the build scripts Rust compiles for this computer.
    for (final k in ['PATH', 'HOME', 'USER', 'TMPDIR', 'LANG', 'CARGO_HOME', 'RUSTUP_HOME', 'RUSTUP_TOOLCHAIN']) {{
      final v = Platform.environment[k];
      if (v != null) env[k] = v;
    }}
    for (final m in modules) {{
      final crate = input.packageRoot.resolve('elysium_core/$m/');
      final r = await Process.run(
        File(cargo).existsSync() ? cargo : 'cargo',
        ['build', '--offline', '--release', '--quiet', '--target', triple],
        workingDirectory: crate.toFilePath(),
        environment: env,
        includeParentEnvironment: false,
      );
      if (r.exitCode != 0) {{
        throw Exception('Building the core module $m for $triple failed. If Rust can\'t build for it yet, run `rustup target add $triple`.\n${{r.stderr}}');
      }}
      final lib = switch (os) {{
        OS.windows => 'ely_core_$m.dll',
        OS.macOS || OS.iOS => 'libely_core_$m.dylib',
        _ => 'libely_core_$m.so',
      }};
      output.assets.code.add(CodeAsset(
        package: input.packageName,
        name: 'elysium_$m',
        linkMode: DynamicLoadingBundled(),
        file: target.resolve('$triple/release/$lib'),
      ));
      output.dependencies.add(crate.resolve('src/lib.rs'));
      output.dependencies.add(crate.resolve('Cargo.toml'));
    }}
  }});
}}
"#
    )
}

/// The app's names for a core module's functions: `pricing_total` when the
/// app says `import "./pricing.dn" as pricing`.
fn core_names(entry: &ast::Program, here: &Path, wanted: &Path, names: &[(String, Vec<String>)]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for item in &entry.items {
        if let ast::Item::Import(path, alias) = &item.value {
            if here.join(path).canonicalize().ok().as_deref() == Some(wanted) {
                for (n, _) in names {
                    let local = alias.as_ref().map(|a| format!("{}_{}", a, n)).unwrap_or_else(|| n.clone());
                    out.push((local, n.clone()));
                }
            }
        }
    }
    out
}

/// `damn build --target web`: a page (`index.html` + `app.js`) that shows
/// the program's root component; core modules come along as `.wasm`.
/// `time_travel` makes a development page (`damn run` / `damn dev`):
/// with time travel, and not minified. Otherwise the page is minified.
/// The check at the start of a page with `domains`: on another site it
/// says so and stops (a module that throws runs nothing more). It keeps a
/// copied page from working as it is on someone else's site; it isn't a
/// lock someone determined can't remove.
fn domain_lock(domains: &[String]) -> String {
    let list: Vec<String> = domains.iter().map(|d| crate::backend::js::js_string(&d.trim().to_ascii_lowercase())).collect();
    format!(
        "{{const h=location.hostname.toLowerCase();if(![{}].some(d=>d.startsWith(\"*.\")?h===d.slice(2)||h.endsWith(d.slice(1)):h===d)&&h!==\"localhost\"&&h!==\"127.0.0.1\"&&h!==\"[::1]\"){{document.body.textContent=\"This app runs on its own site.\";throw new Error(\"this page isn't on its own site\")}}}}\n",
        list.join(",")
    )
}

pub fn build_web(file: &PathBuf, dir: &Path, env: &str, time_travel: bool) -> error::Result<PathBuf> {
    use crate::backend::js;
    let (mut program, type_checker) = load_checked(file, env, "web")?;
    // Each language but the default in a file of its own (a dev page, only
    // served here, keeps them all in app.js).
    let texts = if time_travel { Vec::new() } else { split_languages(&mut program) };
    let shows = program.items.iter().any(|i| match &i.value {
        ast::Item::Component(_) => true,
        ast::Item::Function(f) => f.name == "main",
        _ => false,
    });
    if !shows {
        return Err(error::CompileError::new(
            "a web page needs a `component` to show, or a `main` (a game). Add `component App { ... }`",
        ));
    }
    let project = file
        .canonicalize()
        .ok()
        .and_then(|f| f.parent().map(|d| d.to_path_buf()))
        .and_then(|d| crate::epm::manifest::find_project_root(&d))
        .and_then(|root| crate::epm::manifest::manifest_or_note(&root).map(|m| (root, m)));
    let mut core = std::collections::HashMap::new();
    if let Some((root, m)) = project.as_ref().filter(|(_, m)| !m.core.is_empty()) {
        let source = read_source(file)?;
        let entry = crate::elyx::parse_file(file, &source)?;
        let here = file.canonicalize().ok().and_then(|f| f.parent().map(|d| d.to_path_buf())).unwrap_or_default();
        for rel in &m.core {
            let wanted = root.join(rel).canonicalize().map_err(|_| {
                error::CompileError::new(format!("damn.json: the core module {} doesn't exist", root.join(rel).display()))
            })?;
            let (_, names, _) = core_library(&wanted, env)?;
            build_wasm(&wanted, Some(dir.to_path_buf()), env)?;
            let module = core_name(&wanted);
            for (local, there) in core_names(&entry, &here, &wanted, &names) {
                core.insert(local, (module.clone(), there));
            }
        }
    }
    // The page's browser tools show the .ely files through app.js.map.
    let home = file.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let names = crate::backend::sourcemap::Names::RelativeTo(&home);
    // A page to put online doesn't carry its source: its source maps hold
    // the .ely files themselves, so they're kept in Damn's cache for
    // reading crash reports, unless `--source-maps` asks for them in the
    // page. (A development build is only served here: it keeps them.)
    let _ = fs::create_dir_all(dir);
    let private_maps = (!time_travel && !super::options::get().source_maps).then(|| {
        // One folder per page: its name, and a hash of where it's written.
        use std::hash::{Hash, Hasher};
        let stem = file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "app".into());
        let mut h = std::collections::hash_map::DefaultHasher::new();
        fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf()).hash(&mut h);
        native_root().with_file_name("sourcemaps").join(format!("{}-{:08x}", stem, h.finish() as u32))
    });
    if let Some(keep) = &private_maps {
        let _ = fs::remove_dir_all(keep);
        fs::create_dir_all(keep).map_err(|e| error::CompileError::new(format!("couldn't create {}: {}", keep.display(), e)))?;
    }
    for old in ["app.js.map"] {
        let _ = fs::remove_file(dir.join(old));
    }
    // Lazy files from an earlier build go: this build writes its own.
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            let old_text = || fs::read_to_string(e.path()).is_ok_and(|t| t.starts_with(TEXT_FILE));
            if n.starts_with("lazy-") && (n.ends_with(".js") || n.ends_with(".js.map")) || n.starts_with("text-") && n.ends_with(".js") && old_text() {
                let _ = fs::remove_file(e.path());
            }
        }
    }
    let (mut code, map) = if time_travel {
        let mapped = js::emit_web_mapped(&program, Some(&type_checker), js::WebOptions { core, time_travel }, names);
        (mapped.code, mapped.map)
    } else {
        let (lines, chunks) = js::emit_web_split(&program, Some(&type_checker), js::WebOptions { core, time_travel }, names, true);
        let mut versions = Vec::new();
        for chunk in chunks {
            let small = crate::backend::minify::minify(&chunk.lines.code).map_err(error::CompileError::new)?;
            let mut code = small.code;
            if !code.ends_with('\n') {
                code.push('\n');
            }
            if !chunk.lines.files.is_empty() {
                let map = chunk.lines.map_for(&small.points);
                match &private_maps {
                    None => {
                        write_file(&dir.join(format!("{}.map", chunk.file)), &map)?;
                        code.push_str(&format!("//# sourceMappingURL={}.map\n", chunk.file));
                    }
                    Some(keep) => write_file(&keep.join(format!("{}.map", chunk.file)), &map)?,
                }
            }
            versions.push((chunk.file.clone(), content_hash(code.as_bytes())));
            write_file(&dir.join(&chunk.file), &code)?;
        }
        let small = crate::backend::minify::minify(&lines.code).map_err(error::CompileError::new)?;
        let map = (!lines.files.is_empty()).then(|| lines.map_for(&small.points));
        // Each file the page loads later is named with its content's hash, so a
        // browser never runs an old copy from its cache after a rebuild.
        let mut code = small.code;
        for (file, v) in &versions {
            code = code.replace(&format!("\"./{}\"", file), &format!("\"./{}?v={}\"", file, v));
        }
        (code, map)
    };
    if !code.ends_with('\n') {
        code.push('\n');
    }
    // (The lines put before the program from here on are counted in its source map.)
    let own_lines = code.matches('\n').count();
    // A page that only runs on its own site (damn.json: ui.browser.domains).
    let domains = project.as_ref().map(|(_, m)| m.ui.browser.domains.clone()).unwrap_or_default();
    if !domains.is_empty() && !time_travel {
        code = format!("{}{}", domain_lock(&domains), code);
    }
    // The assets' hashes, for the runtime to add to their addresses.
    let assets = asset_versions(file);
    if !assets.is_empty() {
        let pairs: Vec<String> = assets.iter().map(|(k, v)| format!("{}:\"{}\"", serde_json::to_string(k).unwrap_or_default(), v)).collect();
        code = format!("globalThis.__elyV={{{}}};\n{}", pairs.join(","), code);
    }
    // A <Game> view draws with WebGPU where the browser has it: the game
    // runtime as WebAssembly, in gpu/ (the same for every program).
    let _ = fs::remove_dir_all(dir.join("gpu"));
    // (`.view("Game"`: a release build has shortened the module's name.)
    if code.contains(".view(\"Game\"") && project.as_ref().map_or(true, |(_, m)| m.ui.browser.webgpu != Some(false)) {
        match build_view_gpu(file, &dir.join("gpu")) {
            Ok(()) => code = format!("globalThis.__elyGpu=\"gpu/view.js\";\n{}", code),
            // (Without Rust or wasm-bindgen here, the canvas is what this
            // computer can make. A build to ship that could have had the
            // renderer and doesn't isn't the one that was asked for.)
            Err(why) if super::options::get().release && which("cargo").is_some() && wasm_bindgen_tool().is_ok() => {
                return Err(error::CompileError::new(format!(
                    "the <Game> view's WebGPU renderer didn't build: {why}\n(`\"ui\": {{\"browser\": {{\"webgpu\": false}}}}` in damn.json ships the page without it, drawing on a 2D canvas)"
                )));
            }
            Err(why) => eprintln!("note: the <Game> view draws on a 2D canvas: {}", why),
        }
    }
    // The languages' files, named with their content's hash for the page and
    // for `locale.set`.
    let mut text_files: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    for (lang, text) in &texts {
        let name = format!("text-{}.js", lang);
        write_file(&dir.join(&name), text)?;
        text_files.insert(lang.clone(), format!("./{}?v={}", name, content_hash(text.as_bytes())));
    }
    if !text_files.is_empty() {
        code = format!("globalThis.__elyTextFiles={};\n{}", serde_json::to_string(&text_files).unwrap_or_default(), code);
    }
    if let Some(map) = map {
        let before = ";".repeat(code.matches('\n').count() - own_lines);
        let map = map.replacen("\"mappings\":\"", &format!("\"mappings\":\"{}", before), 1);
        match &private_maps {
            None => {
                write_file(&dir.join("app.js.map"), &map)?;
                code.push_str("//# sourceMappingURL=app.js.map\n");
            }
            Some(keep) => {
                write_file(&keep.join("app.js.map"), &map)?;
                println!("The source maps (they hold your source) are kept in {}, not in the page", keep.display());
            }
        }
    }
    let app_version = content_hash(code.as_bytes());
    write_file(&dir.join("app.js"), &code)?;
    copy_assets(file, dir)?;
    // npm packages used as they are (React components): bundled into
    // npm.js (and npm.css), loaded before app.js.
    let (npm_head, npm_script) = if super::npm::imports(&program).is_empty() {
        let _ = fs::remove_file(dir.join("npm.js"));
        let _ = fs::remove_file(dir.join("npm.css"));
        (String::new(), String::new())
    } else {
        let css = super::npm::bundle(file, &program, dir, super::options::get().release)?;
        let v = |name: &str| fs::read(dir.join(name)).map(|b| content_hash(&b)).unwrap_or_default();
        (
            if css { format!("\n<link rel=\"stylesheet\" href=\"./npm.css?v={}\">", v("npm.css")) } else { String::new() },
            format!("<script src=\"./npm.js?v={}\"></script>\n", v("npm.js")),
        )
    };
    // The project's name (for its entry and any other page of it); a file
    // outside a project, its own name. A `Screen`'s title then names the tab.
    let title = project
        .as_ref()
        .map(|(_, m)| m.name.clone())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
    let picture = project.as_ref().and_then(|(root, m)| m.ui.browser.launch.as_ref().map(|p| root.join(p)));
    // ui.browser.paths: screens at real paths (example.com/house/3). The
    // page's files are then found from the site's root at any path.
    // `--paths` or `--hash` choose for this build.
    let opts = super::options::get();
    let paths = opts.paths.unwrap_or_else(|| project.as_ref().is_some_and(|(_, m)| m.ui.browser.paths));
    // The folder it's served from: "/" (the root), or "/docs/".
    let base = {
        let b = opts.base.clone().or_else(|| project.as_ref().and_then(|(_, m)| m.ui.browser.base.clone())).unwrap_or_else(|| "/".into());
        let b = b.trim().trim_matches('/');
        if b.is_empty() { "/".to_string() } else { format!("/{}/", b) }
    };
    let picture = match picture {
        Some(p) => Some(copy_launch_picture(&p, dir)?),
        None => None,
    };
    let (launch_style, launch) = launch_screen(&program, &title, picture, ("#ffffff", "#1c1917"));
    // damn.json's `languages`, more than one: a page for each, the first
    // at the site's root and the others in their folders (example.com/es/),
    // each drawn in its language, with its title and description from the
    // messages' `page.title` and `page.description`, and links between them.
    let languages: Vec<String> = project.as_ref().map(|(_, m)| m.languages.clone()).unwrap_or_default();
    let several = languages.len() > 1;
    let messages: serde_json::Value = if several { serde_json::from_str(&super::imports::messages_json(file)?).unwrap_or_default() } else { serde_json::Value::Null };
    // ui.browser.offline: a service worker that keeps the page's files.
    // (A dev page is only served here, and always new.)
    let offline = project.as_ref().and_then(|(_, m)| m.ui.browser.offline).filter(|_| !time_travel);
    let mut web_app = false;
    if let Some((root, m)) = &project {
        if let Some(public) = &m.ui.browser.public {
            web_app = root.join(public).join("manifest.webmanifest").is_file();
            if m.ui.browser.offline.is_some() && root.join(public).join("sw.js").exists() {
                return Err(error::CompileError::new("damn.json: ui.browser.offline has the build write sw.js, and ui.browser.public has one of its own: keep one of them"));
            }
            copy_public(&root.join(public), dir)?;
            if let (true, Some(o)) = (web_app, m.orientation) {
                super::orientation::web(dir, o)?;
            }
        }
    }
    if !web_app && project.as_ref().is_some_and(|(_, m)| matches!(m.orientation, Some(o) if o != crate::epm::manifest::Orientation::Any)) {
        eprintln!("note: damn.json's \"orientation\" does nothing on this web page: a browser follows it only in an installed app, whose manifest.webmanifest goes in the ui.browser.public folder (phone builds follow it as it is)");
    }
    let pages: Vec<(String, Option<String>)> = if several {
        languages.iter().enumerate().map(|(k, l)| (l.clone(), (k > 0).then(|| l.clone()))).collect()
    } else {
        vec![(languages.first().cloned().unwrap_or_else(|| "en".to_string()), None)]
    };
    for (_, folder) in &pages {
        if let Some(f) = folder {
            if f.is_empty() || !f.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') || BUILT_FILES.contains(&f.as_str()) {
                return Err(error::CompileError::new(format!("damn.json: languages has {:?}, which can't be a folder of the site: give a language tag such as \"es\" or \"pt-BR\"", f)));
            }
        }
    }
    let (launch_all, title_all) = (launch, title);
    let cloudflare = match project.as_ref().and_then(|(_, m)| m.ui.browser.host.as_deref()) {
        None | Some("") => false,
        Some(h) if h.eq_ignore_ascii_case("cloudflare") => true,
        Some(h) => return Err(error::CompileError::new(format!("damn.json: ui.browser.host is {:?}: leave it out, or write \"cloudflare\"", h))),
    };
    let mut index = dir.join("index.html");
    for (lang, folder) in &pages {
        let page_dir = match folder {
            Some(f) => {
                let d = dir.join(f);
                fs::create_dir_all(&d).map_err(|e| error::CompileError::new(format!("couldn't make {}: {}", d.display(), e)))?;
                d
            }
            None => dir.to_path_buf(),
        };
        let page_base = match folder {
            Some(f) => format!("{}{}/", base, f),
            None => base.clone(),
        };
        // A message of this language's (`page.title` as a key, or a path).
        let said = |key: &str| -> Option<String> {
            let book = &messages["messages"][lang.as_str()];
            if let Some(t) = book[key].as_str() {
                return Some(t.to_string());
            }
            let mut at = book;
            for part in key.split('.') {
                at = &at[part];
            }
            at.as_str().map(String::from)
        };
        let launch = launch_all.clone();
        let title = said("page.title").unwrap_or_else(|| title_all.clone());
        // The app's first draw, in the page itself: what shows while the code
        // loads, the same as what the app then draws, so a splash doesn't move.
        // Left out (the launch screen shows instead) without Node, or when that
        // draw read the window's size or saved storage, which differ by visitor.
        let (first, for_crawlers) = first_draw(&dir.join("app.js"), several.then_some(lang.as_str()));
        let (head_extra, app_div, launch, title) = match first {
            Some(d) => {
                // The UI runtime's own style goes when the app draws (it adds its
                // own); a named one (the theme's) the app finds and keeps.
                let mut css: String = d.head.iter().map(|(id, css)| {
                    let css = css.replace("</", "<\\/");
                    if id.is_empty() { format!("<style data-ely-pre>{}</style>", css) } else { format!("<style id=\"{}\">{}</style>", escape_html(id), css) }
                }).collect();
                // The font files the first draw uses load with the page, so its
                // text doesn't move when they come.
                css.push_str(&first_draw_fonts(file, &format!("{}{}", css, d.html)));
                let div = format!("<div id=\"app\" class=\"{}\">{}</div>", escape_html(&d.cls), d.html);
                // A screen other than the first one's address: its own draw is
                // different, so the launch screen shows instead until the code has loaded.
                let (launch, check) = if d.address {
                    (
                        launch.replacen("<div id=\"ely-launch\"", "<div id=\"ely-launch\" hidden", 1),
                        format!(
                            "\n<script>{{const p=decodeURI({}).replace(/\\/+$/,\"\");if(p&&p!==\"/\"){{document.getElementById(\"app\").textContent=\"\";document.getElementById(\"ely-launch\").hidden=false}}}}</script>",
                            if paths { format!("location.pathname.slice({})", page_base.len() - 1) } else { "location.hash.slice(1).replace(/#.*$/,\"\")".to_string() }
                        ),
                    )
                } else {
                    (String::new(), String::new())
                };
                let title = if d.title.is_empty() { title } else { d.title.clone() };
                (css, format!("{}{}", div, check), launch, title)
            }
            None => (String::new(), "<div id=\"app\"></div>".to_string(), launch, title),
        };
        // A first draw that read the window's size isn't shown (a visitor's
        // differs), but its text is what the page says: in <noscript>, for the
        // search engines and AI crawlers that don't run the page's code.
        let app_div = match for_crawlers {
            Some(html) if !html.trim().is_empty() => format!("{}\n<noscript>{}</noscript>", app_div, html),
            _ => app_div,
        };
        // ui.browser.head: description, canonical address, link previews,
        // structured data and analytics; ui.browser.public: files at the root.
        let seo = match &project {
            Some((root, m)) => match &m.ui.browser.head {
                Some(h) => {
                    // This language's description and address.
                    let mut h = h.clone();
                    if let Some(d) = said("page.description") {
                        h.description = Some(d);
                    }
                    let home = h.canonical.as_deref().map(str::trim).filter(|c| !c.is_empty()).map(|c| format!("{}/", c.trim_end_matches('/')));
                    if let (Some(f), Some(c)) = (folder, &home) {
                        h.canonical = Some(format!("{}{}/", c, f));
                    }
                    let mut tags = page_head(root, &h, &title, &m.name, dir)?;
                    if several {
                        tags.push_str(&format!("\n<meta property=\"og:locale\" content=\"{}\">", escape_html(&lang.replace('-', "_"))));
                        // Each language's page, for the search engines (their
                        // addresses must be whole: with a canonical one).
                        if let Some(c) = &home {
                            for (k, l) in languages.iter().enumerate() {
                                let href = if k == 0 { c.clone() } else { format!("{}{}/", c, l) };
                                tags.push_str(&format!("\n<link rel=\"alternate\" hreflang=\"{}\" href=\"{}\">", escape_html(l), escape_html(&href)));
                            }
                            tags.push_str(&format!("\n<link rel=\"alternate\" hreflang=\"x-default\" href=\"{}\">", escape_html(c)));
                        }
                    }
                    tags
                }
                None => String::new(),
            },
            None => String::new(),
        };
        let html = format!(
            "<!DOCTYPE html>\n<html lang=\"{}\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">{}{}\n<title>{}</title>{}\n<style>{}</style>{}{}\n</head>\n<body>\n{}\n{}\n{}{}<script type=\"module\" src=\"./app.js?v={}\"></script>\n<script type=\"module\">{}</script>{}\n</body>\n</html>\n",
            escape_html(lang),
            // A language's folder finds the site's files at its root.
            if paths { format!("\n<base href=\"{}\">\n<meta name=\"ely-paths\" content=\"{}\">", base, base) } else if folder.is_some() { "\n<base href=\"../\">".to_string() } else { String::new() },
            if several { format!("\n<meta name=\"ely-languages\" content=\"{}\">", escape_html(&languages[1..].join(" "))) } else { String::new() },
            escape_html(&title),
            seo,
            launch_style,
            head_extra,
            // The app's name and icons, for installing it, from the public folder.
            if web_app { format!("{}\n<link rel=\"manifest\" href=\"./manifest.webmanifest\">", npm_head) } else { npm_head.clone() },
            launch,
            app_div,
            npm_script,
            // This page's language, before the app asks for its text.
            text_files.get(lang).map(|f| format!("<script src=\"{}\"></script>\n", f)).unwrap_or_default(),
            app_version,
            // After app.js (modules run in order): the app has drawn, so the launch screen fades out.
            "const l=document.getElementById(\"ely-launch\");if(l){l.style.opacity=\"0\";setTimeout(()=>l.remove(),260)}",
            // Once the page has loaded; an app left open looks for a new version when it's shown again.
            if offline == Some(true) { "\n<script>if(navigator.serviceWorker)addEventListener(\"load\",()=>navigator.serviceWorker.register(\"./sw.js\").then((r)=>document.addEventListener(\"visibilitychange\",()=>{if(!document.hidden)r.update().catch(()=>{})})).catch(()=>{}))</script>" } else { "" }
        );
        let page = page_dir.join("index.html");
        write_file(&page, &html)?;
        // The same page at /lang-es/ too, for _redirects to serve a screen of
        // /es/ from: Cloudflare refuses a rule to /es/index.html itself (it
        // drops "index.html" from addresses, so that rule would loop).
        if let (Some(f), true) = (folder, paths) {
            let copy = dir.join(format!("lang-{}", f));
            fs::create_dir_all(&copy).map_err(|e| error::CompileError::new(format!("couldn't make {}: {}", copy.display(), e)))?;
            write_file(&copy.join("index.html"), &html)?;
        }
        if folder.is_none() {
            index = page;
            // A host serves the page at any path: GitHub Pages and others serve
            // 404.html for a path with no file, Netlify and Cloudflare Pages read
            // _redirects. (Other hosts: send every path without a file to index.html.)
            if paths {
                if !cloudflare {
                    write_file(&dir.join("404.html"), &html)?;
                }
                let mut rules: String = pages.iter().filter_map(|(_, f)| f.as_ref()).map(|f| format!("{}{}/*  {}lang-{}/  200\n", base, f, base, f)).collect();
                if cloudflare {
                    let _ = fs::remove_file(dir.join("404.html"));
                } else {
                    rules.push_str(&format!("{}*  {}index.html  200\n", base, base));
                }
                if rules.is_empty() {
                    let _ = fs::remove_file(dir.join("_redirects"));
                } else {
                    write_file(&dir.join("_redirects"), &rules)?;
                }
            } else {
                for old in ["404.html", "_redirects"] {
                    let _ = fs::remove_file(dir.join(old));
                }
            }
        }
    }
    let own_pages: Vec<String> = pages.iter().map(|(_, f)| f.as_ref().map(|f| format!("{}/", f)).unwrap_or_default()).collect();
    write_offline(dir, offline, paths, &format!("app.js?v={}", app_version), &own_pages, &asset_versions(file))?;
    Ok(index)
}

/// `sw.js`, the page's service worker (ui.browser.offline): it keeps the
/// files the build wrote, under this version. With `false`, one that removes
/// itself and what it kept.
fn write_offline(dir: &Path, offline: Option<bool>, paths: bool, app: &str, pages: &[String], assets: &[(String, String)]) -> error::Result<()> {
    const HEAD: &str = "// The page's service worker";
    let sw = dir.join("sw.js");
    match offline {
        None => {
            if fs::read_to_string(&sw).is_ok_and(|t| t.starts_with(HEAD)) {
                let _ = fs::remove_file(&sw);
            }
            return Ok(());
        }
        Some(false) => {
            return write_file(&sw, &format!("{HEAD} is gone (damn.json: ui.browser.offline is false): this one takes the\n// last one and what it kept away from the browsers that have it.\nself.addEventListener(\"install\", () => self.skipWaiting());\nself.addEventListener(\"activate\", (e) => e.waitUntil((async () => {{\n  const mine = \"damn-offline:\" + new URL(\"./\", self.location).href + \":\";\n  for (const name of await caches.keys()) if (name.startsWith(mine)) await caches.delete(name);\n  await self.registration.unregister();\n}})()));\n"));
        }
        Some(true) => {}
    }
    // What only hosts, search engines and developers read stays out, and
    // videos, which are streamed.
    let skip = |f: &str| {
        let top = !f.contains('/');
        let ends = |xs: &[&str]| xs.iter().any(|x| f.to_lowercase().ends_with(x));
        ends(&[".map", ".mp4", ".webm", ".mov", ".m4v"]) || f.starts_with("lang-") && f.ends_with("/index.html") || top && (f.starts_with('_') || ["404.html", "sw.js", "CNAME", "licenses.txt", "robots.txt", "llms.txt", "llms-full.txt"].contains(&f) || f.starts_with("sitemap"))
    };
    let mut files = Vec::new();
    list_files(dir, "", &mut files);
    let mut whole = String::new();
    let mut list = Vec::new();
    for f in files.iter().filter(|f| !skip(f)) {
        let bytes = fs::read(dir.join(f)).map_err(|e| error::CompileError::new(format!("couldn't read {}: {}", f, e)))?;
        let hash = content_hash(&bytes);
        whole.push_str(&format!("{} {}\n", f, hash));
        // The address the page asks for it at. (`#` and `%` in a name are
        // written as an address has them.)
        let name = f.strip_suffix("index.html").filter(|d| d.is_empty() || d.ends_with('/')).unwrap_or(f);
        let address = name.replace('%', "%25").replace('#', "%23").replace('?', "%3F");
        let script = !f.contains('/') && f.ends_with(".js") && (f == "app.js" || f == "npm.js" || f.starts_with("lazy-") || f.starts_with("text-"));
        let versioned = script || f == "npm.css" || assets.iter().any(|(a, _)| a == f);
        list.push(serde_json::json!([
            if versioned { format!("{}?v={}", address, &hash) } else { address },
            if script { hash } else { String::new() }
        ]));
    }
    let code = include_str!("../backend/offline.js")
        .replace("__FILES__", &serde_json::Value::from(list).to_string())
        .replace("__PAGES__", &serde_json::json!(pages).to_string())
        .replace("__APP__", app)
        .replace("__VERSION__", &content_hash(whole.as_bytes()))
        .replace("__PATHS__", if paths { "true" } else { "false" });
    write_file(&sw, &code)
}

/// How a language's file (`text-es.js`) starts.
const TEXT_FILE: &str = "(globalThis.__elyText||(globalThis.__elyText={}))[";

/// Takes every language but the default out of the program's messages (the
/// string std/locale reads them from), and gives each one's file: a visitor
/// then loads the text of one language, not of them all.
fn split_languages(program: &mut ast::Program) -> Vec<(String, String)> {
    let mut files: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    for item in &mut program.items {
        let ast::Item::Function(f) = &mut item.value else { continue };
        ast::walk_block_exprs_mut(&mut f.body, &mut |e| {
            let ast::Expr::Literal(l) = e else { return };
            let ast::Literal::String(s) = &mut l.value else { return };
            if !s.starts_with("{\"default\":") {
                return;
            }
            let Ok(mut all) = serde_json::from_str::<serde_json::Value>(s) else { return };
            let default = all["default"].as_str().unwrap_or_default().to_string();
            let listed: Vec<String> = all["languages"].as_array().map(|l| l.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
            let Some(books) = all["messages"].as_object_mut() else { return };
            let named = |l: &str| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
            for lang in books.keys().cloned().collect::<Vec<_>>() {
                // (One damn.json doesn't list can't be chosen: it's left out.)
                if lang == default || !named(&lang) && listed.contains(&lang) {
                    continue;
                }
                if let (Some(book), true) = (books.remove(&lang), listed.contains(&lang)) {
                    files.insert(lang.clone(), format!("{}{}]={};\n", TEXT_FILE, serde_json::json!(lang), book));
                }
            }
            *s = all.to_string();
        });
    }
    files.into_iter().collect()
}

/// A page's first draw, as `prerender.js` takes it on Node.
struct FirstDraw {
    html: String,
    cls: String,
    head: Vec<(String, String)>,
    title: String,
    address: bool,
}

/// Runs the built app.js once on Node, against a stand-in for the page, and
/// gives its first draw: nil without Node, when it fails, or when that draw
/// read what differs between visitors (the window's size, saved storage,
/// today's date or the time zone). A draw that read the window's size or
/// the clock gives its markup still, for crawlers.
fn first_draw(app_js: &Path, lang: Option<&str>) -> (Option<FirstDraw>, Option<String>) {
    if std::env::var_os("ELYSIUM_NO_PRERENDER").is_some() {
        return (None, None);
    }
    let Some(v) = prerender(app_js, lang) else { return (None, None) };
    if v["ok"] != true {
        return (None, None);
    }
    let html = v["html"].as_str().unwrap_or_default().to_string();
    if v["reads"]["storage"] == true {
        return (None, None);
    }
    // The screen the app settles on (after a splash), when it's another:
    // what crawlers that don't run the page's code read.
    let settled = v["settled"].as_str().map(String::from).filter(|s| !s.trim().is_empty());
    if v["reads"]["screen"] == true || v["reads"]["clock"] == true {
        return (None, Some(settled.unwrap_or(html)));
    }
    let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    let Some(head) = v["head"].as_array() else { return (None, None) };
    let draw = FirstDraw {
        html,
        cls: text("cls"),
        head: head.iter().map(|h| (h["id"].as_str().unwrap_or_default().to_string(), h["css"].as_str().unwrap_or_default().to_string())).collect(),
        title: text("title"),
        address: v["reads"]["address"] == true,
    };
    (Some(draw), settled)
}

/// What prerender.js says of the built app.js on Node (None without Node).
fn prerender(app_js: &Path, lang: Option<&str>) -> Option<serde_json::Value> {
    use std::io::Write;
    let mut node = Command::new("node");
    if let Some(l) = lang {
        node.env("ELY_PRERENDER_LANG", l);
    }
    let mut child = node
        .arg("-")
        .arg(app_js)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    child.stdin.take()?.write_all(include_str!("../backend/prerender.js").as_bytes()).ok()?;
    // At most 20 seconds: the app's timers run after its first draw, and
    // one that never ends mustn't hold the build.
    let mut stdout = child.stdout.take()?;
    let (send, got) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = std::io::Read::read_to_end(&mut stdout, &mut text);
        let _ = send.send(text);
    });
    let text = match got.recv_timeout(std::time::Duration::from_secs(20)) {
        Ok(t) => t,
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
    };
    let _ = child.wait();
    serde_json::from_slice(&text).ok()
}

/// The files a web build writes at the site's root.
const BUILT_FILES: [&str; 8] = ["index.html", "404.html", "_redirects", "app.js", "app.js.map", "npm.js", "npm.css", "gpu"];

/// damn.json's `ui.browser.public`: its files, as they are, at the
/// page's root (`robots.txt`, `sitemap.xml`, `llms.txt`). The build's own
/// files (`index.html`, `app.js`...) can't be among them.
fn copy_public(from: &Path, to: &Path) -> error::Result<()> {
    const BUILT: [&str; 8] = BUILT_FILES;
    if !from.is_dir() {
        return Err(error::CompileError::new(format!("damn.json: ui.browser.public names {}, which isn't a folder", from.display())));
    }
    fn walk(from: &Path, to: &Path, top: bool, built: &[&str]) -> error::Result<()> {
        let entries = fs::read_dir(from).map_err(|e| error::CompileError::new(format!("couldn't read {}: {}", from.display(), e)))?;
        for entry in entries.flatten() {
            let name = entry.file_name();
            let n = name.to_string_lossy();
            // (A hidden file isn't the site's, but `.well-known/` is.)
            if n.starts_with('.') && n != ".well-known" {
                continue;
            }
            if top && built.contains(&n.as_ref()) {
                return Err(error::CompileError::new(format!("damn.json: ui.browser.public has {}, a file the build writes itself", n)));
            }
            let (src, dst) = (entry.path(), to.join(&name));
            if src.is_dir() {
                fs::create_dir_all(&dst).map_err(|e| error::CompileError::new(format!("couldn't create {}: {}", dst.display(), e)))?;
                walk(&src, &dst, false, built)?;
            } else {
                fs::copy(&src, &dst).map_err(|e| error::CompileError::new(format!("couldn't copy {}: {}", src.display(), e)))?;
            }
        }
        Ok(())
    }
    walk(from, to, true, &BUILT)
}

/// damn.json's `ui.browser.head` as tags: the description, the canonical
/// address, Open Graph and Twitter's link previews (their title is the
/// page's), JSON-LD, and Google Analytics' and Clarity's scripts.
fn page_head(root: &Path, h: &crate::epm::manifest::PageHead, title: &str, site: &str, dir: &Path) -> error::Result<String> {
    let fail = |m: String| error::CompileError::new(format!("damn.json: ui.browser.head: {}", m));
    let mut out = String::new();
    let meta = |out: &mut String, attr: &str, key: &str, value: &str| {
        out.push_str(&format!("\n<meta {}=\"{}\" content=\"{}\">", attr, key, escape_html(value)));
    };
    let canonical = h.canonical.as_deref().map(str::trim).filter(|c| !c.is_empty());
    if let Some(c) = canonical {
        if !(c.starts_with("https://") || c.starts_with("http://")) {
            return Err(fail(format!("canonical is {:?}: give the page's whole address, such as https://example.com/", c)));
        }
    }
    // The picture: a web address as it is; a file of the project copied
    // next to the page, at the canonical address's site when there is one.
    let image = match h.image.as_deref().map(str::trim).filter(|i| !i.is_empty()) {
        None => None,
        Some(i) if i.starts_with("https://") || i.starts_with("http://") => Some(i.to_string()),
        Some(i) => {
            let file = root.join(i);
            let name = file.file_name().ok_or_else(|| fail(format!("image {:?} names no file", i)))?.to_string_lossy().to_string();
            fs::copy(&file, dir.join(&name)).map_err(|e| fail(format!("the image {}: {}", file.display(), e)))?;
            Some(match canonical {
                Some(c) => format!("{}/{}", c.trim_end_matches('/'), name),
                None => name,
            })
        }
    };
    if let Some(d) = &h.description {
        meta(&mut out, "name", "description", d);
    }
    if let Some(c) = canonical {
        out.push_str(&format!("\n<link rel=\"canonical\" href=\"{}\">", escape_html(c)));
    }
    meta(&mut out, "property", "og:type", "website");
    meta(&mut out, "property", "og:title", title);
    if !site.is_empty() {
        meta(&mut out, "property", "og:site_name", site);
    }
    if let Some(d) = &h.description {
        meta(&mut out, "property", "og:description", d);
    }
    if let Some(c) = canonical {
        meta(&mut out, "property", "og:url", c);
    }
    if let Some(i) = &image {
        meta(&mut out, "property", "og:image", i);
    }
    meta(&mut out, "name", "twitter:card", if image.is_some() { "summary_large_image" } else { "summary" });
    meta(&mut out, "name", "twitter:title", title);
    if let Some(d) = &h.description {
        meta(&mut out, "name", "twitter:description", d);
    }
    if let Some(i) = &image {
        meta(&mut out, "name", "twitter:image", i);
    }
    if let Some(t) = &h.twitter {
        meta(&mut out, "name", "twitter:site", t);
    }
    if let Some(j) = &h.jsonld {
        let file = root.join(j);
        let text = fs::read_to_string(&file).map_err(|e| fail(format!("the JSON-LD file {}: {}", file.display(), e)))?;
        let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| fail(format!("{} isn't JSON: {}", file.display(), e)))?;
        // One line, and nothing in it can end the script.
        let one = serde_json::to_string(&value).unwrap_or_default().replace("</", "<\\/");
        out.push_str(&format!("\n<script type=\"application/ld+json\">{}</script>", one));
    }
    if let Some(a) = &h.analytics {
        let id_ok = |id: &str| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        if let Some(g) = a.google.as_deref().map(str::trim) {
            if !id_ok(g) {
                return Err(fail(format!("analytics.google is {:?}: give the measurement id, such as G-XXXXXXX", g)));
            }
            out.push_str(&format!(
                "\n<script async src=\"https://www.googletagmanager.com/gtag/js?id={g}\"></script>\n<script>window.dataLayer=window.dataLayer||[];function gtag(){{dataLayer.push(arguments)}}gtag(\"js\",new Date());gtag(\"config\",\"{g}\")</script>"
            ));
        }
        if let Some(c) = a.clarity.as_deref().map(str::trim) {
            if !id_ok(c) {
                return Err(fail(format!("analytics.clarity is {:?}: give the project id Clarity shows", c)));
            }
            out.push_str(&format!(
                "\n<script>(function(c,l,a,r,i,t,y){{c[a]=c[a]||function(){{(c[a].q=c[a].q||[]).push(arguments)}};t=l.createElement(r);t.async=1;t.src=\"https://www.clarity.ms/tag/\"+i;y=l.getElementsByTagName(r)[0];y.parentNode.insertBefore(t,y)}})(window,document,\"clarity\",\"script\",\"{c}\")</script>"
            ));
        }
    }
    Ok(out)
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;")
}

/// A theme block's colours (`theme { background: "#f6f1e7", ... }`), by role.
fn theme_colors(program: &ast::Program, name: &str) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    for item in &program.items {
        let ast::Item::Function(f) = &item.value else { continue };
        if f.name != name {
            continue;
        }
        for st in &f.body.statements {
            let e = match &st.value {
                ast::Stmt::Expr(e) | ast::Stmt::Return(Some(e)) => e,
                _ => continue,
            };
            if let ast::Expr::Record(fields) = &e.value {
                for (k, v) in fields {
                    if let ast::Expr::Literal(l) = &v.value {
                        if let ast::Literal::String(s) = &l.value {
                            out.insert(k.clone(), s.clone());
                        }
                    }
                }
            }
        }
    }
    out
}

/// damn.json's `ui.browser.launch`, put in the build; its name there.
fn copy_launch_picture(p: &Path, dir: &Path) -> error::Result<String> {
    let name = p.file_name().ok_or_else(|| error::CompileError::new("damn.json: ui.browser.launch names no file"))?;
    fs::copy(p, dir.join(name)).map_err(|e| error::CompileError::new(format!("damn.json: the launch picture {}: {}", p.display(), e)))?;
    Ok(name.to_string_lossy().to_string())
}

/// The launch screen: in the page itself, so it shows at once, before the
/// code has loaded, in the theme's colours (its dark ones in dark mode), with
/// the launch picture or the app's name; the app fades it out when it starts.
/// `or` is its background and text without a theme.
fn launch_screen(program: &ast::Program, title: &str, picture: Option<String>, or: (&str, &str)) -> (String, String) {
    let safe = |c: &str| c.chars().all(|ch| ch.is_ascii_alphanumeric() || "#(),.% ".contains(ch));
    let pick = |t: &std::collections::HashMap<String, String>, roles: &[&str], or: &str| {
        roles.iter().find_map(|r| t.get(*r).filter(|c| safe(c)).cloned()).unwrap_or_else(|| or.to_string())
    };
    let light = theme_colors(program, "theme_light");
    let dark = theme_colors(program, "theme_dark");
    let mut style = format!(
        "#ely-launch{{position:fixed;inset:0;z-index:2147483647;display:flex;align-items:center;justify-content:center;background:{};color:{};font:600 28px/1.2 {};transition:opacity .25s}}#ely-launch img{{max-width:40vw;max-height:40vh}}",
        pick(&light, &["background", "surface"], or.0),
        pick(&light, &["primary", "text"], or.1),
        pick(&light, &["font"], "system-ui, sans-serif")
    );
    if !dark.is_empty() {
        style.push_str(&format!(
            "@media (prefers-color-scheme: dark){{#ely-launch{{background:{};color:{}}}}}",
            pick(&dark, &["background", "surface"], "#111111"),
            pick(&dark, &["primary", "text"], "#f5f5f4")
        ));
    }
    let mark = match picture {
        Some(p) => format!("<img src=\"./{}\" alt=\"{}\">", escape_html(&p), escape_html(title)),
        None => format!("<div>{}</div>", escape_html(title)),
    };
    (style, format!("<div id=\"ely-launch\" aria-hidden=\"true\">{}</div>", mark))
}

/// The Content-Type of a file a page loads.
pub(crate) fn content_type(file: &Path) -> &'static str {
    match file.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") | Some("mjs") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("css") => "text/css; charset=utf-8",
        Some("json") | Some("map") => "application/json",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("svg") => "image/svg+xml",
        Some("wav") => "audio/wav",
        Some("mp3") => "audio/mpeg",
        Some("mp4" | "m4v") => "video/mp4",
        Some("mov") => "video/quicktime",
        Some("webm") => "video/webm",
        _ => "application/octet-stream",
    }
}

/// Serve a built page on this computer until stopped (`damn run --target web`).
/// Pages that load modules or `.wasm` can't be opened as files.
pub fn serve_dir(dir: &Path) -> error::Result<()> {
    let listener = (8090..8190)
        .find_map(|port| std::net::TcpListener::bind(("127.0.0.1", port)).ok())
        .ok_or_else(|| error::CompileError::new("no free port between 8090 and 8189 to serve the page on"))?;
    let addr = listener.local_addr().map_err(|e| error::CompileError::new(e.to_string()))?;
    println!("Serving {} at http://{}/ (stop with Ctrl-C)", dir.display(), addr);
    let root = dir.canonicalize().map_err(|e| error::CompileError::new(e.to_string()))?;
    for stream in listener.incoming().flatten() {
        // Each on its own thread: a browser may hold a video's open.
        let root = root.clone();
        std::thread::spawn(move || serve_one(stream, &root));
    }
    Ok(())
}

/// One request of `serve_dir`: the file, or the part of it asked for (a
/// browser seeks in a video with `Range`), read as it's sent.
fn serve_one(mut stream: std::net::TcpStream, root: &Path) {
    use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
    let mut line = String::new();
    let mut range = None;
    {
        let mut head = BufReader::new(&stream);
        if head.read_line(&mut line).is_err() {
            return;
        }
        let mut h = String::new();
        while head.read_line(&mut h).is_ok_and(|n| n > 2) {
            if let Some((k, v)) = h.split_once(':') {
                if k.eq_ignore_ascii_case("range") {
                    range = Some(v.trim().to_string());
                }
            }
            h.clear();
        }
    }
    let path = line.split_whitespace().nth(1).unwrap_or("/").split('?').next().unwrap_or("/").to_string();
    let rel = if path.ends_with('/') { format!("{}index.html", path) } else { path };
    let file = root.join(rel.trim_start_matches('/'));
    let inside = file.canonicalize().map_or(false, |f| f.starts_with(root));
    let size = fs::metadata(&file).ok().filter(|m| inside && m.is_file()).map(|m| m.len());
    let opened = size.and_then(|n| fs::File::open(&file).ok().map(|f| (f, n)));
    let Some((mut f, size)) = opened else {
        let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: 9\r\nConnection: close\r\n\r\nnot found");
        return;
    };
    let common = format!("Content-Type: {}\r\nAccept-Ranges: bytes\r\nCache-Control: no-store\r\nConnection: close\r\n", content_type(&file));
    let (from, len, head) = match range.as_deref().map(|r| byte_range(r, size)) {
        Some(Some((a, b))) => (a, b - a + 1, format!("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {}-{}/{}\r\n", a, b, size)),
        Some(None) if range.as_deref().is_some_and(|r| r.starts_with("bytes=") && !r.contains(',')) => {
            let _ = stream.write_all(format!("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", size).as_bytes());
            return;
        }
        _ => (0, size, "HTTP/1.1 200 OK\r\n".to_string()),
    };
    if f.seek(SeekFrom::Start(from)).is_err() || stream.write_all(format!("{}{}Content-Length: {}\r\n\r\n", head, common, len).as_bytes()).is_err() {
        return;
    }
    if !line.starts_with("HEAD") {
        let _ = std::io::copy(&mut f.take(len), &mut stream);
    }
}

/// `bytes=5-9`, `bytes=5-` or `bytes=-5` (the last five) of a file of `size`:
/// the first and last byte, or None when there's no such part.
fn byte_range(r: &str, size: u64) -> Option<(u64, u64)> {
    let (a, b) = r.strip_prefix("bytes=")?.split_once('-')?;
    let (a, b) = match (a.trim(), b.trim()) {
        ("", n) => (size.saturating_sub(n.parse::<u64>().ok().filter(|n| *n > 0)?), size.checked_sub(1)?),
        (a, "") => (a.parse().ok()?, size.checked_sub(1)?),
        (a, b) => (a.parse().ok()?, b.parse::<u64>().ok()?.min(size.checked_sub(1)?)),
    };
    (a <= b && a < size).then_some((a, b))
}

/// Build for JavaScript and run it with Node, passing on its exit code.
pub fn run_js(file: &PathBuf, env: &str, test: bool) -> error::Result<()> {
    let code = run_js_status(file, env, test)?;
    if code != 0 {
        std::process::exit(code);
    }
    Ok(())
}

/// Build for JavaScript, run it with Node, and return its exit code.
pub fn run_js_status(file: &PathBuf, env: &str, test: bool) -> error::Result<i32> {
    let out = std::env::temp_dir().join(format!("elysium-run-{}.js", std::process::id()));
    build_js_mapped(file, Some(out.clone()), env, test, true)?;
    if !test {
        if let Some(warning) = Command::new("node").arg("--version").output().ok().and_then(|o| node_advisory(String::from_utf8_lossy(&o.stdout).trim())) {
            eprintln!("{}", warning);
        }
    }
    // Errors then name the .ely lines (through the source map).
    let status = run_to_end(Command::new("node").arg("--enable-source-maps").arg(&out).env("ELYSIUM_APP", app_name(file)).envs(assets_of(file).map(|d| ("ELYSIUM_ASSETS", d))))
        .map_err(|e| error::CompileError::new(format!("couldn't start node (is Node.js installed?): {}", e)))?;
    let _ = fs::remove_file(&out);
    Ok(status.code().unwrap_or(1))
}

/// A warning for a Node.js with a known critical hole, from `node --version`:
/// Node 26 before 26.15.1 (and 27 alphas before 27.0.0-alpha.0.4.0) have
/// CVE-2026-143945, a use-after-free in `JSON.parse` that one request can
/// reach, so a server run on them can be crashed or taken over.
pub(crate) fn node_advisory(version: &str) -> Option<String> {
    let v = version.trim().trim_start_matches('v');
    let (main, pre) = v.split_once('-').map_or((v, None), |(m, p)| (m, Some(p)));
    let n: Vec<u64> = main.split('.').map(|x| x.parse().unwrap_or(0)).collect();
    let (major, minor, patch) = (n.first().copied()?, n.get(1).copied().unwrap_or(0), n.get(2).copied().unwrap_or(0));
    let affected = match (major, pre) {
        (26, _) => (minor, patch) < (15, 1),
        (27, Some(p)) if p.starts_with("alpha") => {
            let a: Vec<u64> = p.trim_start_matches("alpha").trim_start_matches('.').split('.').map(|x| x.parse().unwrap_or(0)).collect();
            a < vec![0, 4, 0]
        }
        _ => false,
    };
    affected.then(|| {
        format!(
            "warning: Node.js {} has CVE-2026-143945, a critical hole in JSON.parse that one request can reach. Update Node.js to 26.15.1 or later before running a server on it.",
            version.trim()
        )
    })
}

/// The path of a program on the PATH, if it's there.
/// Where `program` is on PATH (`program.exe` on Windows), if it is.
pub(crate) fn which(program: &str) -> Option<PathBuf> {
    let names = if cfg!(windows) { vec![format!("{program}.exe"), program.to_string()] } else { vec![program.to_string()] };
    std::env::var_os("PATH").and_then(|paths| std::env::split_paths(&paths).flat_map(|d| names.iter().map(move |n| d.join(n))).find(|p| p.is_file()))
}

#[cfg(test)]
mod node_tests {
    use super::node_advisory;

    #[test]
    fn a_node_with_the_json_parse_hole_is_named() {
        assert!(node_advisory("v26.12.1").is_some());
        assert!(node_advisory("v26.15.0").is_some());
        assert!(node_advisory("v27.0.0-alpha.0.3.0").is_some());
        assert!(node_advisory("v26.15.1").is_none());
        assert!(node_advisory("v26.16.0").is_none());
        assert!(node_advisory("v27.0.0-alpha.0.4.0").is_none());
        assert!(node_advisory("v22.23.1").is_none());
        assert!(node_advisory("v24.1.0").is_none());
        assert!(node_advisory("").is_none());
    }
}

/// `--target rust`: the program as a Cargo crate in `dir` that Rust code
/// depends on or runs. `src/lib.rs` is the program with a typed public
/// function for each public Damn function; `src/main.rs`, when there's a
/// `main`, runs it; `damn-rt/` is the runtime it needs, beside it, so the
/// crate builds on its own (`cargo build`, `cargo run`). Returns the crate's
/// package name.
pub fn build_rust(file: &PathBuf, dir: &Path, env: &str) -> error::Result<String> {
    use crate::backend::rust;
    let (program, type_checker) = load_checked(file, env, "native")?;
    refuse_video(&program, "native")?;
    refuse_microphone(&program, file, "native")?;
    let has_main = program.items.iter().any(|i| matches!(&i.value, ast::Item::Function(f) if f.name == "main"));
    let docs = fs::read_to_string(file).map(|text| doc_comments(&text)).unwrap_or_default();
    let code = rust::emit_rust_crate(&program, Some(&type_checker), has_main, &docs);
    let stem = file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "app".into());
    let mut name: String = stem.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
    if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) {
        name = format!("ely_{}", name);
    }
    // The runtime as its own crate beside the program's; its warnings are
    // the compiler's business, not the crate user's.
    let rt = dir.join("damn-rt");
    write_runtime(&rt)?;
    let lib = rt.join("src/lib.rs");
    if let Ok(text) = fs::read_to_string(&lib) {
        if !text.starts_with("#![allow(warnings)]") {
            write_if_changed(&lib, &format!("#![allow(warnings)]\n{}", text))?;
        }
    }
    let mut wanted: Vec<&str> = Vec::new();
    if code.contains("call_mod(\"game\"") {
        wanted.push("\"game\"");
    }
    if code.contains("call_mod(\"server\"") || code.contains("call_mod(\"mqtt\"") || code.contains("\"startTls\"") {
        wanted.push("\"tls\"");
    }
    // RSA keys and certificates build rsa and rcgen; random bytes need neither.
    if code.contains("call_mod(\"crypto\", \"rsaKeys\"") || code.contains("call_mod(\"crypto\", \"certificate\"") || code.contains("call_mod(\"crypto\", \"verify\"") {
        wanted.push("\"crypto\"");
    }
    if code.contains("call_mod(\"sqlite\"") {
        wanted.push("\"sqlite\"");
    }
    let features = if wanted.is_empty() { String::new() } else { format!(", features = [{}]", wanted.join(", ")) };
    let bin = if has_main { format!("\n[[bin]]\nname = \"{name}\"\npath = \"src/main.rs\"\n") } else { String::new() };
    let manifest = format!(
        "# Written by `damn build --target rust` from {source}: change the\n# Damn source and build again rather than editing this crate.\n[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[lib]\npath = \"src/lib.rs\"\n{bin}\n[dependencies]\ndamn-rt = {{ path = \"damn-rt\"{features} }}\n\n[profile.release]\nopt-level = 3\nlto = true\ncodegen-units = 1\n\n[workspace]\n",
        source = file.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
    );
    write_if_changed(&dir.join("Cargo.toml"), &manifest)?;
    write_if_changed(&dir.join("src/lib.rs"), &code)?;
    let main_rs = dir.join("src/main.rs");
    if has_main {
        write_if_changed(&main_rs, &format!("// Runs the program: its top level, then `main`.\nfn main() {{\n    {name}::run()\n}}\n"))?;
    } else if main_rs.exists() {
        let _ = fs::remove_file(&main_rs);
    }
    // A game finds its pictures in `assets` beside where it runs.
    copy_assets(file, dir)?;
    Ok(name)
}

/// `damn run --target rust`: the crate built (in the cache) and its
/// binary run, as `cargo run` in it would.
pub fn run_rust(file: &PathBuf, env: &str) -> error::Result<()> {
    let dir = native_root().with_file_name("rust").join(cache_name(file));
    let name = build_rust(file, &dir, env)?;
    if !dir.join("src/main.rs").exists() {
        return Err(error::CompileError::new("--target rust runs a program with a `main`; this one is a library (use `damn build --target rust`)".to_string()));
    }
    let release = super::options::get().release;
    cargo_build(&dir, None, release, &[])?;
    let exe = native_target().join(if release { "release" } else { "debug" }).join(format!("{}{}", name, std::env::consts::EXE_SUFFIX));
    let status = run_to_end(&mut Command::new(&exe)).map_err(|e| error::CompileError::new(format!("couldn't run {}: {}", exe.display(), e)))?;
    std::process::exit(status.code().unwrap_or(1));
}

/// Each `///` comment in a source file, by the name of the function or enum
/// it stands above (the parser doesn't keep them).
fn doc_comments(text: &str) -> std::collections::HashMap<String, String> {
    let mut docs = std::collections::HashMap::new();
    let mut pending: Vec<&str> = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if let Some(doc) = t.strip_prefix("///") {
            pending.push(doc.trim());
            continue;
        }
        if !pending.is_empty() {
            let words: Vec<&str> = t.split(|c: char| c.is_whitespace() || c == '(' || c == '{' || c == '<').filter(|w| !w.is_empty()).collect();
            if let Some(i) = words.iter().position(|w| *w == "func" || *w == "enum") {
                if let Some(name) = words.get(i + 1) {
                    docs.insert(name.to_string(), pending.join("\n"));
                }
            }
        }
        pending.clear();
    }
    docs
}

#[cfg(test)]
mod cache_tests {
    #[test]
    fn a_lost_file_isnt_the_programs_fault() {
        let target = std::path::Path::new("/c/native/target");
        let lost = "error: could not parse/generate dep info at: /c/native/target/wasm32-unknown-unknown/release/deps/ely_view_webgpu.d\n\nCaused by:\n  No such file or directory (os error 2)\n";
        assert!(super::lost_a_file(lost, target));
        assert!(!super::lost_a_file("src/main.rs:3:5: error[E0308]: mismatched types\n", target));
        assert!(!super::lost_a_file("error: couldn't read `src/a.png`: No such file or directory (os error 2)\n", target));
    }

    use super::trim_cache;
    use std::fs;
    use std::time::{Duration, SystemTime};

    #[test]
    fn trimming_takes_compiled_crates_and_leaves_build_script_output() {
        let target = std::env::temp_dir().join(format!("ely-trim-{}", std::process::id()));
        let _ = fs::remove_dir_all(&target);
        let debug = target.join("debug");
        fs::create_dir_all(debug.join("deps")).unwrap();
        fs::create_dir_all(debug.join("build/libsqlite3-sys-1/out")).unwrap();
        fs::write(debug.join(".cargo-lock"), "").unwrap();
        let old = SystemTime::now() - Duration::from_secs(3600);
        let files = [debug.join("deps/libold.rlib"), debug.join("oldapp"), debug.join("build/libsqlite3-sys-1/out/bindgen.rs")];
        for f in &files {
            fs::write(f, vec![0u8; 1000]).unwrap();
            fs::File::options().write(true).open(f).unwrap().set_modified(old).unwrap();
        }
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs();
        // A build is running there, with an old Cargo or a new one: nothing goes.
        for name in super::CARGO_LOCKS {
            let lock = fs::File::create(debug.join(name)).unwrap();
            lock.lock().unwrap();
            trim_cache(&target, 100, now, &mut std::collections::HashMap::new());
            assert!(files.iter().all(|f| f.exists()), "{name} is held");
            lock.unlock().unwrap();
        }
        // (A program another test starts right now has a copy of the locks for
        // a moment: the next cleanup does it.)
        for _ in 0..100 {
            trim_cache(&target, 100, now, &mut std::collections::HashMap::new());
            if !files[0].exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!files[0].exists() && !files[1].exists(), "the old crate and program go");
        assert!(files[2].exists(), "a build script's output stays");
        let _ = fs::remove_dir_all(&target);
    }
}

#[cfg(test)]
mod runtime_cache_tests {
    use super::trim_runtimes;
    use std::fs;

    /// Other compilers' runtime folders: the two used last stay, older ones
    /// and ones unused for a week go, and this compiler's is marked as used.
    #[test]
    fn old_runtime_folders_go() {
        let root = std::env::temp_dir().join(format!("ely-rt-trim-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let now = 10_000_000u64;
        let day = 24 * 3600;
        let made = |name: &str, used: Option<u64>| {
            let p = root.join(name);
            fs::create_dir_all(&p).unwrap();
            if let Some(t) = used {
                fs::write(p.join(".used"), t.to_string()).unwrap();
            }
            p
        };
        let own = made("rt-own", None);
        let a = made("rt-a", Some(now - 60));
        let b = made("rt-b", Some(now - day));
        let c = made("rt-c", Some(now - 2 * day));
        let d = made("rt-d", Some(now - 3 * day));
        let other = made("target", None);
        trim_runtimes(&root, &own, now);
        assert_eq!(fs::read_to_string(own.join(".used")).unwrap(), now.to_string());
        assert!(a.exists() && b.exists(), "the two used last stay");
        assert!(!c.exists() && !d.exists(), "the others go");
        assert!(other.exists(), "and nothing that isn't a runtime folder");
        // One unused for a week goes, even among the last two.
        fs::write(b.join(".used"), (now - 8 * day).to_string()).unwrap();
        trim_runtimes(&root, &own, now);
        assert!(a.exists() && !b.exists());
        let _ = fs::remove_dir_all(&root);
    }
}
