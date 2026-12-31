//! What a Cloudflare Worker (`--target worker`) needs beside its code: the
//! part of wrangler.toml that comes from the program and from damn.json's
//! "worker" (cron triggers, files), and the module's exports.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::ast::{self, Expr, Item};
use crate::epm::manifest;
use crate::error::{CompileError, Result, SourceSpan};

/// The build's part of wrangler.toml is between these lines, written again
/// each time; the rest of the file is the user's.
const START: &str = "# damn:start (written by `damn build`; it replaces this part)";
const END: &str = "# damn:end";

/// The settings damn.json's "worker" takes.
const SETTINGS: &[&str] = &["assets", "durable", "migrations", "ratelimits"];

pub struct Config {
    durable: Vec<Durable>,
    /// damn.json's "migrations", as wrangler takes them.
    migrations: Vec<Value>,
    /// Each cron line with the schedules it stands for, in the program's order.
    crons: Vec<(String, Vec<String>)>,
    ratelimits: Vec<Limit>,
    /// The folder of files Cloudflare serves, and wrangler's other settings
    /// for it (`run_worker_first`, `not_found_handling`).
    assets: Option<(PathBuf, serde_json::Map<String, Value>)>,
}

/// A `durable class`: its name in the program, the class Cloudflare knows it
/// as, and the binding the Worker reaches it by.
struct Durable {
    kind: String,
    class: String,
    binding: String,
}

/// A rate limiter: `"LOGIN": {"limit": 5, "period": 60}`, and its counts' id
/// in the Cloudflare account.
struct Limit {
    name: String,
    limit: u64,
    period: u64,
    id: String,
}

impl Config {
    pub fn of(file: &Path, program: &ast::Program) -> Result<Config> {
        let Project { settings, name, root } = project(file)?;
        let mut crons: Vec<(String, Vec<String>)> = Vec::new();
        for item in &program.items {
            let Item::Function(f) = &item.value else { continue };
            let Some(spec) = &f.schedule_expr else { continue };
            let line = cron(spec).map_err(|why| CompileError::new(format!("in a Worker, `schedule \"{}\" func {}` can't run: {}", spec, f.name, why)))?;
            match crons.iter_mut().find(|(c, _)| *c == line) {
                Some((_, specs)) if specs.contains(spec) => {}
                Some((_, specs)) => specs.push(spec.clone()),
                None => crons.push((line, vec![spec.clone()])),
            }
        }
        let durable = durable(program, &settings)?;
        let migrations = migrations(&settings, &durable)?;
        Ok(Config { durable, migrations, crons, ratelimits: ratelimits(&settings, &name)?, assets: assets(&settings, &root)? })
    }

    pub fn has_durable(&self) -> bool {
        !self.durable.is_empty()
    }

    /// The end of worker.js: what Cloudflare calls.
    pub fn exports(&self) -> String {
        let mut handlers = String::from("fetch: (request, env, ctx) => __ely.workerFetch(request, env, ctx)");
        if !self.crons.is_empty() {
            let table: serde_json::Map<String, Value> = self.crons.iter().map(|(c, specs)| (c.clone(), specs.clone().into())).collect();
            handlers.push_str(&format!(", scheduled: (event, env, ctx) => __ely.workerScheduled(event, env, ctx, {})", Value::Object(table)));
        }
        let mut out = String::from("\n");
        if !self.durable.is_empty() {
            out.push_str("import { DurableObject } from \"cloudflare:workers\";\n");
        }
        for (i, d) in self.durable.iter().enumerate() {
            out.push_str(&format!("const $durable{} = __ely.durableClass(DurableObject, {}, {});\nexport {{ $durable{} as {} }};\n", i, Value::from(d.kind.as_str()), Value::from(d.binding.as_str()), i, d.class));
        }
        out.push_str(&format!("export default {{ {} }};\n", handlers));
        out
    }

    /// The script that serves the Worker on this computer, with its triggers.
    pub fn here(&self, script: &str) -> String {
        let crons: Vec<&String> = self.crons.iter().map(|(c, _)| c).collect();
        let assets = self.assets.as_ref().map(|(folder, _)| folder.to_string_lossy().to_string());
        let first = self.assets.as_ref().is_some_and(|(_, more)| more.get("run_worker_first").is_some_and(|v| *v == Value::Bool(true)));
        script
            .replace("CRONS", &serde_json::to_string(&crons).unwrap_or_default())
            .replace("ASSETS_FOLDER", &serde_json::to_string(&assets).unwrap_or_default())
            .replace("WORKER_FIRST", if first { "true" } else { "false" })
    }

    /// The tables of wrangler.toml the program and damn.json ask for: each
    /// table's name, and its text.
    fn tables(&self, dir: &Path) -> Vec<(&'static str, String)> {
        let mut tables = Vec::new();
        if let Some((folder, more)) = &self.assets {
            let mut text = format!("# The files Cloudflare serves; the program reads them with http.fetch(\"GET\", \"assets:/...\").\n[assets]\ndirectory = {}\nbinding = \"ASSETS\"\n", toml_text(&from(dir, folder)));
            for (k, v) in more {
                // (Text, true or false, and lists of text are written alike in JSON and TOML.)
                text.push_str(&format!("{} = {}\n", k, v));
            }
            tables.push(("assets", text));
        }
        if !self.crons.is_empty() {
            let list: Vec<String> = self.crons.iter().map(|(c, _)| toml_text(c)).collect();
            tables.push(("triggers", format!("# The program's schedules, in UTC.\n[triggers]\ncrons = [{}]\n", list.join(", "))));
        }
        if !self.durable.is_empty() {
            let bindings: Vec<String> = self.durable.iter().map(|d| format!("[[durable_objects.bindings]]\nname = {}\nclass_name = {}\n", toml_text(&d.binding), toml_text(&d.class))).collect();
            tables.push(("durable_objects", format!("# The program's durable classes.\n{}", bindings.join("\n"))));
        }
        if !self.migrations.is_empty() {
            let steps: Vec<String> = self
                .migrations
                .iter()
                .map(|m| {
                    let fields: Vec<String> = m.as_object().into_iter().flatten().map(|(k, v)| format!("{} = {}\n", k, toml_value(v))).collect();
                    format!("[[migrations]]\n{}", fields.concat())
                })
                .collect();
            tables.push(("migrations", steps.join("\n")));
        }
        for l in &self.ratelimits {
            tables.push(("ratelimits", format!("[[ratelimits]]\nname = {}\nnamespace_id = {}\nsimple = {{ limit = {}, period = {} }}\n", toml_text(&l.name), toml_text(&l.id), l.limit, l.period)));
        }
        tables
    }

    /// Put them in the wrangler.toml in `dir`, in the build's own part.
    pub fn write(&self, dir: &Path) -> Result<()> {
        let path = dir.join("wrangler.toml");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let (own, before) = split(&text);
        let mut tables = self.tables(dir);
        // Cloudflare keeps the triggers it has when none are given: a program
        // that had schedules says it has none now.
        if self.crons.is_empty() && before.contains("[triggers]") {
            tables.push(("triggers", "[triggers]\ncrons = []\n".into()));
        }
        // A table the user wrote stays theirs (TOML takes each once).
        tables.retain(|(name, text)| {
            let theirs = own.lines().any(|l| table_name(l).is_some_and(|t| t == *name || t.starts_with(&format!("{}.", name))));
            if theirs {
                println!("wrangler.toml has its own [{}], left as it is. The program asks for:\n{}", name, text);
            }
            !theirs
        });
        for json in ["wrangler.json", "wrangler.jsonc"] {
            if !tables.is_empty() && dir.join(json).exists() {
                println!("{} is there too, and wrangler reads it before wrangler.toml: it needs what's in wrangler.toml", json);
            }
        }
        let mut out = own.trim_end().to_string();
        out.push('\n');
        if !tables.is_empty() {
            let parts: Vec<String> = tables.into_iter().map(|(_, t)| t).collect();
            out.push_str(&format!("\n{}\n{}{}\n", START, parts.join("\n"), END));
        }
        if out != text {
            std::fs::write(&path, out).map_err(|e| CompileError::new(format!("couldn't write {}: {}", path.display(), e)))?;
        }
        Ok(())
    }
}

/// wrangler.toml without the build's part, and that part.
fn split(text: &str) -> (String, String) {
    let Some(a) = text.find("# damn:start") else { return (text.to_string(), String::new()) };
    let b = text[a..].find(END).map(|i| a + i + END.len()).unwrap_or(text.len());
    (format!("{}\n\n{}", text[..a].trim_end(), text[b..].trim_start()), text[a..b].to_string())
}

/// `[a.b]` or `[[a.b]]`: the table a line starts.
fn table_name(line: &str) -> Option<&str> {
    let t = line.trim().strip_prefix('[')?.trim_start_matches('[');
    t.split(']').next().map(str::trim)
}

/// A value of damn.json in TOML, on one line.
fn toml_value(v: &Value) -> String {
    match v {
        Value::Array(xs) => format!("[{}]", xs.iter().map(toml_value).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => format!("{{ {} }}", o.iter().map(|(k, v)| format!("{} = {}", k, toml_value(v))).collect::<Vec<_>>().join(", ")),
        other => other.to_string(),
    }
}

fn toml_text(s: &str) -> String {
    // (A JSON string is a TOML one.)
    Value::from(s).to_string()
}

/// The project a file is in: its folder, its name and damn.json's "worker".
#[derive(Default)]
struct Project {
    root: PathBuf,
    name: String,
    settings: serde_json::Map<String, Value>,
}

fn project(file: &Path) -> Result<Project> {
    let root = std::fs::canonicalize(file).ok().and_then(|f| f.parent().and_then(manifest::find_project_root));
    let Some(root) = root else { return Ok(Project::default()) };
    let json: Value = std::fs::read_to_string(manifest::project_file(&root)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    let name = json["name"].as_str().unwrap_or_default().to_string();
    match json.get("worker") {
        None => Ok(Project { root, name, ..Default::default() }),
        Some(Value::Object(o)) => {
            if let Some(k) = o.keys().find(|k| !SETTINGS.contains(&k.as_str())) {
                return Err(CompileError::new(format!("damn.json's \"worker\" has no setting {:?}. It takes: {}", k, SETTINGS.join(", "))));
            }
            Ok(Project { root, name, settings: o.clone() })
        }
        Some(_) => Err(CompileError::new("damn.json's \"worker\" is a record of settings: {\"worker\": {}}")),
    }
}

/// What the program writes for Cloudflare, checked and put in plain Damn,
/// on every target (`target` as `select_platform` takes it).
pub fn lower(program: &mut ast::Program, file: &Path, target: Option<&str>) -> Result<()> {
    super::desugar::storage_session(program)?;
    super::durable::lower(program, target == Some("worker"))?;
    let mut limits: Vec<(String, SourceSpan)> = Vec::new();
    each_expr(program, &mut |e, at| {
        let Expr::Call { callee, args } = e else { return };
        if !matches!(&callee.value, Expr::Identifier(n) if n == "ratelimit_check") {
            return;
        }
        if let Some(name) = args.first().and_then(|a| written(&a.value)) {
            limits.push((name, at.clone()));
        }
    });
    if !limits.is_empty() {
        let Project { settings, name, .. } = project(file)?;
        let known = ratelimits(&settings, &name)?;
        if let Some((name, at)) = limits.into_iter().find(|(n, _)| !known.iter().any(|l| l.name == *n)) {
            return Err(CompileError::with_span(format!("damn.json has no rate limit \"{}\": add {{\"worker\": {{\"ratelimits\": {{\"{}\": {{\"limit\": 100, \"period\": 60}}}}}}}}", name, name), at));
        }
    }
    Ok(())
}

/// The text of a string written out.
pub(super) fn written(e: &Expr) -> Option<String> {
    match e {
        Expr::Literal(l) => match &l.value {
            ast::Literal::String(s) => Some(s.clone()),
            _ => None,
        },
        _ => None,
    }
}

/// The program's durable classes, with damn.json's names for them:
/// `"durable": {"Room": {"class": "ChatRoom", "binding": "CHAT"}}`.
fn durable(program: &ast::Program, settings: &serde_json::Map<String, Value>) -> Result<Vec<Durable>> {
    let given = settings.get("durable").and_then(Value::as_object).cloned().unwrap_or_default();
    let wrong = |what: String| CompileError::new(format!("damn.json's \"durable\": {}. It names the program's durable classes: {{\"Room\": {{\"class\": \"ChatRoom\", \"binding\": \"CHAT\"}}}}", what));
    let mut all: Vec<Durable> = Vec::new();
    let mut names: Vec<&String> = Vec::new();
    for item in &program.items {
        let Item::Class(c) = &item.value else { continue };
        let Some(name) = &c.durable else { continue };
        let rule = given.get(name).cloned().unwrap_or_else(|| serde_json::json!({}));
        if let Some(k) = rule.as_object().ok_or_else(|| wrong(format!("{} isn't a record", name)))?.keys().find(|k| *k != "class" && *k != "binding") {
            return Err(wrong(format!("{} has no setting {:?}", name, k)));
        }
        let word = |k: &str, or: String| -> Result<String> {
            let v = match rule.get(k) {
                None => return Ok(or),
                Some(v) => v.as_str().unwrap_or_default(),
            };
            let fits = v.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && v.chars().next().is_some_and(|c| !c.is_ascii_digit());
            if fits { Ok(v.to_string()) } else { Err(wrong(format!("the {} of {} is a name in letters, digits and _", k, name))) }
        };
        let d = Durable { kind: c.name.clone(), class: word("class", name.clone())?, binding: word("binding", shout(name))? };
        if let Some(other) = all.iter().find(|o| o.class == d.class || o.binding == d.binding) {
            return Err(wrong(format!("{} and {} have the same class or binding", other.kind, d.kind)));
        }
        names.push(name);
        all.push(d);
    }
    if let Some(k) = given.keys().find(|k| !names.contains(k)) {
        return Err(wrong(format!("the program has no `durable class {}`", k)));
    }
    Ok(all)
}

/// `ChatRoom` as a binding: `CHAT_ROOM`.
fn shout(name: &str) -> String {
    let mut out = String::new();
    let mut before = ' ';
    for c in name.chars() {
        if c.is_uppercase() && before.is_lowercase() {
            out.push('_');
        }
        out.extend(c.to_uppercase());
        before = c;
    }
    out
}

/// The steps that made the Worker's durable classes on Cloudflare. A deployed
/// Worker's steps can't change, so damn.json's are used as they are, and
/// have to make every class; with none, one step makes them all.
fn migrations(settings: &serde_json::Map<String, Value>, durable: &[Durable]) -> Result<Vec<Value>> {
    let classes: Vec<&str> = durable.iter().map(|d| d.class.as_str()).collect();
    let Some(given) = settings.get("migrations") else {
        return Ok(if classes.is_empty() { Vec::new() } else { vec![serde_json::json!({"tag": "v1", "new_sqlite_classes": classes})] });
    };
    let wrong = |what: String| CompileError::new(format!("damn.json's \"migrations\": {}", what));
    let steps = given.as_array().ok_or_else(|| wrong("it's a list of wrangler's migrations: [{\"tag\": \"v1\", \"new_sqlite_classes\": [\"Room\"]}]".into()))?;
    let mut there: Vec<String> = Vec::new();
    let mut keyed: Vec<String> = Vec::new();
    for step in steps {
        let tag = step.get("tag").and_then(Value::as_str).ok_or_else(|| wrong("each has a \"tag\"".into()))?;
        let list = |k: &str| -> Vec<Value> { step.get(k).and_then(Value::as_array).cloned().unwrap_or_default() };
        if let Some(k) = step.as_object().into_iter().flatten().map(|(k, _)| k).find(|k| !["tag", "new_classes", "new_sqlite_classes", "renamed_classes", "deleted_classes", "transferred_classes"].contains(&k.as_str())) {
            return Err(wrong(format!("the step {:?} has {:?}, which wrangler doesn't take", tag, k)));
        }
        let texts = |k: &str| list(k).iter().filter_map(|v| v.as_str().map(String::from)).collect::<Vec<_>>();
        there.extend(texts("new_sqlite_classes"));
        keyed.extend(texts("new_classes"));
        for r in list("renamed_classes") {
            let (from, to) = (r["from"].as_str().unwrap_or_default(), r["to"].as_str().unwrap_or_default());
            for names in [&mut there, &mut keyed] {
                names.iter_mut().filter(|n| *n == from).for_each(|n| *n = to.to_string());
            }
        }
        there.extend(list("transferred_classes").iter().filter_map(|r| r["to"].as_str().map(String::from)));
        let gone = texts("deleted_classes");
        there.retain(|n| !gone.contains(n));
        keyed.retain(|n| !gone.contains(n));
    }
    for c in classes {
        if keyed.iter().any(|n| n == c) {
            return Err(wrong(format!("{} was made with \"new_classes\", so it keeps its data in Cloudflare's older key-value storage. A Damn durable class needs one made with \"new_sqlite_classes\"", c)));
        }
        if !there.iter().any(|n| n == c) {
            return Err(wrong(format!("no step makes the class {}. Add one at the end, with a tag of its own: {{\"tag\": \"v{}\", \"new_sqlite_classes\": [\"{}\"]}}", c, steps.len() + 1, c)));
        }
    }
    Ok(steps.clone())
}

/// Every expression of the program, views and specs too, with the statement
/// (or the definition) it's in, for errors.
pub(super) fn each_expr(program: &mut ast::Program, f: &mut dyn FnMut(&mut Expr, &SourceSpan)) {
    type Visit<'a> = &'a mut dyn FnMut(&mut Expr, &SourceSpan);
    fn block(b: &mut ast::Block, f: Visit) {
        for s in &mut b.statements {
            let at = s.span.clone();
            ast::walk_stmt_exprs_mut(&mut s.value, &mut |e| f(e, &at));
        }
    }
    fn view(v: &mut ast::ViewNode, at: &SourceSpan, f: Visit) {
        for a in &mut v.args {
            ast::walk_expr_mut(&mut a.value, &mut |e| f(e, at));
        }
        for h in &mut v.handlers {
            block(&mut h.body, f);
        }
        children(&mut v.children, at, f);
    }
    fn children(cs: &mut [ast::ViewChild], at: &SourceSpan, f: Visit) {
        for c in cs {
            match c {
                ast::ViewChild::View(v) => view(v, at, f),
                ast::ViewChild::If { cond, then, els, .. } => {
                    ast::walk_expr_mut(cond, &mut |e| f(e, at));
                    children(then, at, f);
                    children(els, at, f);
                }
                ast::ViewChild::For { iter, body, .. } => {
                    ast::walk_expr_mut(iter, &mut |e| f(e, at));
                    children(body, at, f);
                }
                ast::ViewChild::Splice { expr, .. } => ast::walk_expr_mut(expr, &mut |e| f(e, at)),
            }
        }
    }
    for item in &mut program.items {
        let at = item.span.clone();
        match &mut item.value {
            Item::Function(g) => block(&mut g.body, f),
            Item::Class(c) => c.methods.iter_mut().for_each(|m| block(&mut m.body, f)),
            Item::Worker(w) => block(&mut w.body, f),
            Item::Spec(s) => s.feats.iter_mut().for_each(|t| block(&mut t.body, f)),
            Item::Component(c) => {
                for st in &mut c.state_vars {
                    if let Some(e) = &mut st.initial_value {
                        ast::walk_expr_mut(e, &mut |e| f(e, &at));
                    }
                }
                block(&mut c.body, f);
                if let Some(v) = &mut c.view {
                    view(v, &at, f);
                }
            }
            _ => {}
        }
    }
}

/// The rate limits of the project `file` is in, for the `ratelimit` module.
pub fn ratelimits_json(file: &Path) -> Result<String> {
    let Project { settings, name, .. } = project(file)?;
    let all: serde_json::Map<String, Value> = ratelimits(&settings, &name)?.into_iter().map(|l| (l.name, serde_json::json!({"limit": l.limit, "period": l.period}))).collect();
    Ok(Value::Object(all).to_string())
}

/// `"assets": "public"`, or `{"directory": "public", "run_worker_first": true}`.
fn assets(settings: &serde_json::Map<String, Value>, root: &Path) -> Result<Option<(PathBuf, serde_json::Map<String, Value>)>> {
    let Some(given) = settings.get("assets") else { return Ok(None) };
    let wrong = |what: &str| CompileError::new(format!("damn.json's \"assets\" {}. It's a folder of the project (\"public\"), or a record with wrangler's settings too: {{\"directory\": \"public\", \"run_worker_first\": true}}", what));
    let (name, more) = match given {
        Value::String(s) => (s.clone(), Default::default()),
        Value::Object(o) => {
            let mut more = o.clone();
            let Some(Value::String(s)) = more.remove("directory") else { return Err(wrong("has no directory")) };
            if let Some(k) = more.keys().find(|k| !["run_worker_first", "not_found_handling", "html_handling"].contains(&k.as_str())) {
                return Err(wrong(&format!("has no setting {:?}", k)));
            }
            (s, more)
        }
        _ => return Err(wrong("isn't a folder")),
    };
    let folder = root.join(&name);
    if !folder.is_dir() {
        return Err(wrong(&format!("names {:?}, which isn't a folder of the project", name)));
    }
    Ok(Some((folder, more)))
}

/// `to` as wrangler.toml in `dir` names it.
fn from(dir: &Path, to: &Path) -> String {
    let (Ok(dir), Ok(to)) = (dir.canonicalize(), to.canonicalize()) else { return to.to_string_lossy().to_string() };
    let same = dir.components().zip(to.components()).take_while(|(a, b)| a == b).count();
    let mut out: Vec<String> = dir.components().skip(same).map(|_| "..".to_string()).collect();
    out.extend(to.components().skip(same).map(|c| c.as_os_str().to_string_lossy().to_string()));
    if out.is_empty() { ".".into() } else { out.join("/") }
}

fn ratelimits(settings: &serde_json::Map<String, Value>, project: &str) -> Result<Vec<Limit>> {
    let Some(given) = settings.get("ratelimits") else { return Ok(Vec::new()) };
    let wrong = |what: String| CompileError::new(format!("damn.json's \"ratelimits\": {}. One is written {{\"LOGIN\": {{\"limit\": 5, \"period\": 60}}}}", what));
    let mut limits = Vec::new();
    for (name, rule) in given.as_object().ok_or_else(|| wrong("it's a record of limits by name".into()))? {
        let number = |k: &str| rule.get(k).and_then(Value::as_u64).filter(|n| *n > 0).ok_or_else(|| wrong(format!("{} needs a {}, a whole number", name, k)));
        let (limit, period) = (number("limit")?, number("period")?);
        if period != 10 && period != 60 {
            return Err(wrong(format!("the period of {} is {} seconds, and Cloudflare counts over 10 or 60", name, period)));
        }
        // Limiters with one id share their counts in the whole account, so
        // each gets its own from the names, unless the project says one.
        let id = match rule.get("id") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            _ => (project.bytes().chain(name.bytes()).fold(0x811c9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x01000193)) >> 1).max(1).to_string(),
        };
        if id.parse::<u64>().map_or(true, |n| n == 0) {
            return Err(wrong(format!("the id of {} is a whole number above 0", name)));
        }
        limits.push(Limit { name: name.clone(), limit, period, id });
    }
    Ok(limits)
}

const DAYS: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];

/// A schedule as a cron trigger's line (UTC), or why it can't be one. The
/// schedules are the runtime's (`cronOf` and `intervalMs` in js_runtime.js);
/// one that starts over each hour or day has to fit in it evenly.
fn cron(spec: &str) -> std::result::Result<String, String> {
    let s = spec.trim().to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
    let words: Vec<&str> = s.split(' ').collect();
    // Cron already. (Cloudflare counts the week's days from 1, cron from 0: named, they're the same.)
    if words.len() == 5 && s.chars().all(|c| c.is_ascii_digit() || "*,/- ".contains(c)) {
        if words[2] != "*" && words[4] != "*" {
            return Err("it names days of the month and days of the week together. Write it as two schedules".into());
        }
        return Ok(format!("{} {} {} {} {}", words[0], words[1], words[2], words[3], days(words[4]).ok_or("its days of the week aren't 0 to 7")?));
    }
    match s.as_str() {
        "minutely" => return Ok("* * * * *".into()),
        "hourly" => return Ok("0 * * * *".into()),
        "daily" => return Ok("0 0 * * *".into()),
        "weekly" => return Ok("0 0 * * SUN".into()),
        "monthly" | "every month" => return Ok("0 0 1 * *".into()),
        _ => {}
    }
    if let ["every", rest @ ..] = words.as_slice() {
        let (n, unit) = match rest {
            [unit] => (Some(1), *unit),
            [n, unit] => (n.parse::<u64>().ok(), *unit),
            _ => (None, ""),
        };
        let seconds = match unit.trim_end_matches('s') {
            "second" => 1,
            "minute" => 60,
            "hour" => 3600,
            "day" => 86400,
            "week" => 604800,
            _ => 0,
        };
        if let (Some(n), true) = (n, seconds > 0) {
            return every(n * seconds);
        }
    }
    // "at 17:30 [on monday]", "every monday [at 9:00]", "daily at 8am".
    let (when, time) = match s.strip_prefix("at ") {
        Some(rest) => match rest.split_once(" every ").or_else(|| rest.split_once(" on ")) {
            Some((time, when)) => (when, time),
            None => ("daily", rest),
        },
        None => s.split_once(" at ").unwrap_or((s.as_str(), "0:00")),
    };
    let when = when.strip_prefix("every ").unwrap_or(when);
    let day = match when.trim_end_matches('s') {
        "day" | "daily" => Some("*".to_string()),
        "weekday" => Some("MON-FRI".into()),
        "weekend" => Some("SAT,SUN".into()),
        d => DAYS.iter().find(|n| d.len() > 3 && d.ends_with("day") && d.to_uppercase().starts_with(**n)).map(|n| n.to_string()),
    };
    match (day, clock(time)) {
        (Some(day), Some((h, m))) => Ok(format!("{} {} * * {}", m, h, day)),
        _ => Err("it isn't a schedule Damn knows, like \"every 5 minutes\", \"daily at 08:00\" or \"*/5 * * * *\"".into()),
    }
}

/// An interval as cron.
fn every(seconds: u64) -> std::result::Result<String, String> {
    if seconds < 60 {
        return Err("Cloudflare runs a cron trigger at most once a minute. Use \"every minute\" or longer (inside a durable class, `this.alarm(ms)` can come sooner)".into());
    }
    let minutes = seconds / 60;
    let step = |n: u64| if n == 1 { "*".to_string() } else { format!("*/{}", n) };
    if seconds % 60 == 0 {
        match minutes {
            m if m < 60 && 60 % m == 0 => return Ok(format!("{} * * * *", step(m))),
            m if m < 1440 && m % 60 == 0 && 1440 % m == 0 => return Ok(format!("0 {} * * *", step(m / 60))),
            1440 => return Ok("0 0 * * *".into()),
            10080 => return Ok("0 0 * * SUN".into()),
            _ => {}
        }
    }
    Err("a cron trigger follows the clock, so the time between runs has to divide an hour or a day evenly (1, 2, 3, 4, 5, 6, 10, 12, 15, 20 or 30 minutes; 1, 2, 3, 4, 6, 8 or 12 hours; a day; a week)".into())
}

/// "8:00", "17:30", "8am", "5:15 pm" as hours and minutes.
fn clock(time: &str) -> Option<(u32, u32)> {
    let t = time.trim();
    let (t, half) = match (t.strip_suffix("am"), t.strip_suffix("pm")) {
        (Some(t), _) => (t.trim_end(), Some(0)),
        (_, Some(t)) => (t.trim_end(), Some(12)),
        _ => (t, None),
    };
    let (h, m) = t.split_once(':').unwrap_or((t, "00"));
    let (mut h, m): (u32, u32) = (h.parse().ok()?, if m.len() == 2 { m.parse().ok()? } else { return None });
    match half {
        Some(12) if h < 12 => h += 12,
        Some(0) if h == 12 => h = 0,
        _ => {}
    }
    (h < 24 && m < 60).then_some((h, m))
}

/// Cron's days of the week (0 to 7, both ends Sunday) by name.
fn days(field: &str) -> Option<String> {
    if field == "*" {
        return Some("*".into());
    }
    let mut on = [false; 7];
    for part in field.split(',') {
        let (range, step) = match part.split_once('/') {
            Some((r, s)) => (r, Some(s.parse::<usize>().ok().filter(|s| *s > 0)?)),
            None => (part, None),
        };
        let (a, b) = match range.split_once('-') {
            _ if range == "*" => (0, 6),
            Some((a, b)) => (a.parse().ok()?, b.parse().ok()?),
            None => {
                let a: usize = range.parse().ok()?;
                (a, if step.is_some() { 6 } else { a })
            }
        };
        if a > 7 || b > 7 || a > b {
            return None;
        }
        for d in (a..=b).step_by(step.unwrap_or(1)) {
            on[d % 7] = true;
        }
    }
    let names: Vec<&str> = (0..7).filter(|d| on[*d]).map(|d| DAYS[d]).collect();
    Some(names.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedules_as_cron_lines() {
        for (spec, line) in [
            ("every minute", "* * * * *"),
            ("every 5 minutes", "*/5 * * * *"),
            ("every 120 seconds", "*/2 * * * *"),
            ("hourly", "0 * * * *"),
            ("every 6 hours", "0 */6 * * *"),
            ("daily", "0 0 * * *"),
            ("daily at 08:00", "0 8 * * *"),
            ("at 5:15 pm", "15 17 * * *"),
            ("at 10:30 on monday", "30 10 * * MON"),
            ("every wednesday", "0 0 * * WED"),
            ("weekdays at 9am", "0 9 * * MON-FRI"),
            ("weekly", "0 0 * * SUN"),
            ("*/5 * * * *", "*/5 * * * *"),
            ("0 9 * * 1-5", "0 9 * * MON,TUE,WED,THU,FRI"),
            ("0 9 * * 0", "0 9 * * SUN"),
            ("0 9 * * 5-7", "0 9 * * SUN,FRI,SAT"),
        ] {
            assert_eq!(cron(spec).as_deref(), Ok(line), "{}", spec);
        }
        assert!(cron("every 10 seconds").unwrap_err().contains("once a minute"));
        assert!(cron("every 45 minutes").unwrap_err().contains("evenly"));
        assert!(cron("every 2 weeks").is_err());
        assert!(cron("0 0 1 * 1").unwrap_err().contains("two schedules"));
        assert!(cron("now and then").unwrap_err().contains("isn't a schedule"));
    }

    #[test]
    fn the_users_part_of_wrangler_toml_stays() {
        let dir = std::env::temp_dir().join(format!("damn-wrangler-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("wrangler.toml");
        std::fs::write(&path, "name = \"mine\"\n\n[vars]\nA = \"1\"\n").unwrap();
        let with = Config { durable: vec![], migrations: vec![], crons: vec![("* * * * *".into(), vec!["every minute".into()])], ratelimits: vec![], assets: None };
        with.write(&dir).unwrap();
        let once = std::fs::read_to_string(&path).unwrap();
        assert!(once.starts_with("name = \"mine\"\n\n[vars]\nA = \"1\"\n") && once.contains("crons = [\"* * * * *\"]"), "{}", once);
        with.write(&dir).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), once);
        // Without its schedules, the Worker says so: Cloudflare would keep them.
        Config { durable: vec![], migrations: vec![], crons: vec![], ratelimits: vec![], assets: None }.write(&dir).unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("crons = []"));
        // A table the user writes is theirs.
        std::fs::write(&path, "name = \"mine\"\n[triggers]\ncrons = [\"1 2 3 4 *\"]\n").unwrap();
        with.write(&dir).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!text.contains("damn:start") && text.contains("1 2 3 4 *"), "{}", text);
    }
}
