//! `damn bug`: what a project does when Damn itself is wrong.
//!
//! 1. `damn bug new repro.dn --expect "..."` keeps a small program that
//!    shows the bug, with what it should print, in `damn-bugs/<id>/`, and
//!    writes the issue to file at github.com/imstevetran/damn (the user
//!    files it: the project's own code never leaves without them).
//! 2. Meanwhile the project works around it, marking each place with
//!    `// damn-bug: <id>`.
//! 3. `damn bug check` runs each kept program on the Damn installed now:
//!    when it prints what it should, the bug is fixed, and it lists the
//!    workarounds to take out.
//! 4. `damn bug contribute <id>`: how to fix it in Damn itself, with the
//!    kept program as the test.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::error;

const REPO: &str = "https://github.com/imstevetran/damn";
const FOLDER: &str = "damn-bugs";

fn fail(msg: String) -> error::CompileError {
    error::CompileError::new(msg)
}

/// The project folder: where damn.json is, or here.
fn project() -> PathBuf {
    let here = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    super::imports::find_project_root(&here).unwrap_or(here)
}

/// A name for the bug's folder from its title: `field-default-in-another-file`.
fn slug(title: &str) -> String {
    let mut out = String::new();
    for c in title.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
        if out.len() >= 48 {
            break;
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "bug".into()
    } else {
        out
    }
}

/// What `damn run --target <target> <file>` prints (out and errors), and
/// whether it ended well; stopped after `seconds`.
fn run(file: &Path, target: &str, seconds: u64) -> (String, bool) {
    let Ok(exe) = std::env::current_exe() else { return ("couldn't find the damn program".into(), false) };
    let dir = file.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
    let child = Command::new(exe)
        .args(["run", "--target", target])
        .arg(file.file_name().unwrap_or_default())
        .current_dir(&dir)
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let Ok(mut child) = child else { return ("couldn't start damn".into(), false) };
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() > Duration::from_secs(seconds) => {
                let _ = child.kill();
                let _ = child.wait();
                return (format!("(stopped after {} s)", seconds), false);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return (e.to_string(), false),
        }
    }
    match child.wait_with_output() {
        Ok(o) => {
            let mut text = String::from_utf8_lossy(&o.stdout).to_string();
            let err = String::from_utf8_lossy(&o.stderr);
            if !err.trim().is_empty() {
                text.push_str(&err);
            }
            (text, o.status.success())
        }
        Err(e) => (e.to_string(), false),
    }
}

/// Output compared as lines, ignoring spaces at their ends and blank lines at the end.
fn same(a: &str, b: &str) -> bool {
    let lines = |s: &str| s.lines().map(|l| l.trim_end().to_string()).collect::<Vec<_>>().join("\n").trim_end().to_string();
    lines(a) == lines(b)
}

fn platform() -> String {
    format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)
}

/// The issue's text: what it's about, the program, what it should print and what it printed.
fn report(title: &str, code: &str, ext: &str, target: &str, expected: &str, got: &str) -> String {
    format!(
        "## {title}\n\n\
         Damn {version} on {platform}, `damn run --target {target}`.\n\n\
         ### The program\n\n```{lang}\n{code}\n```\n\n\
         ### What it should print\n\n```text\n{expected}\n```\n\n\
         ### What it prints\n\n```text\n{got}\n```\n\n\
         (Kept by `damn bug new`: `damn bug check` runs it again on each new Damn.)\n",
        title = title,
        version = env!("CARGO_PKG_VERSION"),
        platform = platform(),
        target = target,
        lang = ext,
        code = code.trim_end(),
        expected = expected.trim_end(),
        got = got.trim_end(),
    )
}

/// `%`-encodes text for a link's query.
fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// `damn bug new`: keep the program, run it, and write the issue.
pub fn new(file: &Path, expect: Option<&str>, expect_file: Option<&Path>, title: Option<&str>, target: &str) -> error::Result<()> {
    let code = std::fs::read_to_string(file).map_err(|e| fail(format!("couldn't read {}: {}", file.display(), e)))?;
    let expected = match (expect, expect_file) {
        (Some(t), _) => t.replace("\\n", "\n"),
        (None, Some(f)) => std::fs::read_to_string(f).map_err(|e| fail(format!("couldn't read {}: {}", f.display(), e)))?,
        (None, None) => return Err(fail("say what the program should print: --expect \"3\" (\\n between lines) or --expect-file expected.txt".into())),
    };
    let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("dn").to_string();
    let title = title.map(str::to_string).unwrap_or_else(|| file.file_stem().and_then(|s| s.to_str()).unwrap_or("bug").replace(['-', '_'], " "));
    let root = project();
    let base = slug(&title);
    let mut id = base.clone();
    let mut n = 2;
    while root.join(FOLDER).join(&id).exists() {
        id = format!("{}-{}", base, n);
        n += 1;
    }
    let dir = root.join(FOLDER).join(&id);
    std::fs::create_dir_all(&dir).map_err(|e| fail(e.to_string()))?;
    let repro = dir.join(format!("repro.{}", ext));
    std::fs::write(&repro, &code).map_err(|e| fail(e.to_string()))?;
    std::fs::write(dir.join("expected.txt"), format!("{}\n", expected.trim_end())).map_err(|e| fail(e.to_string()))?;
    let (got, _) = run(&repro, target, 300);
    if same(&got, &expected) {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(fail(format!(
            "on this Damn ({}) it already prints what it should, so there's nothing to report. If it fails only inside your project, make the program smaller until it fails on its own.",
            env!("CARGO_PKG_VERSION")
        )));
    }
    let body = report(&title, &code, &ext, target, &expected, &got);
    std::fs::write(dir.join("report.md"), &body).map_err(|e| fail(e.to_string()))?;
    let info = serde_json::json!({
        "title": title,
        "target": target,
        "found_in": env!("CARGO_PKG_VERSION"),
        "issue": serde_json::Value::Null,
    });
    std::fs::write(dir.join("bug.json"), serde_json::to_string_pretty(&info).unwrap() + "\n").map_err(|e| fail(e.to_string()))?;
    let link = format!("{}/issues/new?title={}&body={}", REPO, encode(&title), encode(&body));
    println!("Kept in {}/{}/: the program, what it should print, and report.md.", FOLDER, id);
    println!();
    println!("It prints:\n{}", got.trim_end());
    println!();
    println!("1. File it (it's public: check report.md shows nothing private first):");
    if link.len() <= 7000 {
        println!("   {}", link);
    } else {
        println!("   {}/issues/new, with {}/{}/report.md as the text", REPO, FOLDER, id);
    }
    println!("   then: damn bug link {} <the issue's address>", id);
    println!("2. Work around it meanwhile, and mark each place with a comment:");
    println!("   // damn-bug: {}", id);
    println!("3. After each Damn update: damn bug check");
    println!("4. Fix it in Damn yourself: damn bug contribute {}", id);
    Ok(())
}

/// `damn bug link <id> <url>`: the issue it was filed as.
pub fn link(id: &str, url: &str) -> error::Result<()> {
    let path = project().join(FOLDER).join(id).join("bug.json");
    let text = std::fs::read_to_string(&path).map_err(|_| fail(format!("there's no bug `{}` in {}/ (damn bug list)", id, FOLDER)))?;
    let mut info: serde_json::Value = serde_json::from_str(&text).map_err(|e| fail(e.to_string()))?;
    info["issue"] = serde_json::Value::String(url.to_string());
    std::fs::write(&path, serde_json::to_string_pretty(&info).unwrap() + "\n").map_err(|e| fail(e.to_string()))?;
    println!("{} is {}", id, url);
    Ok(())
}

/// Each kept bug: its id, folder and bug.json.
fn kept(root: &Path) -> Vec<(String, PathBuf, serde_json::Value)> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(root.join(FOLDER)) else { return out };
    for e in entries.flatten() {
        let dir = e.path();
        let Ok(text) = std::fs::read_to_string(dir.join("bug.json")) else { continue };
        let info = serde_json::from_str(&text).unwrap_or(serde_json::Value::Null);
        out.push((e.file_name().to_string_lossy().to_string(), dir, info));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// The `damn-bug: <id>` comments in the project's source: id, file, line.
fn marks(root: &Path) -> Vec<(String, PathBuf, usize)> {
    let mut out = Vec::new();
    fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, PathBuf, usize)>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if p.is_dir() {
                if !name.starts_with('.') && !matches!(name.as_str(), "damn_modules" | "elysium_modules" | "node_modules" | "target" | "build" | "damn-bugs") {
                    walk(&p, root, out);
                }
                continue;
            }
            if !matches!(p.extension().and_then(|x| x.to_str()), Some("dn" | "dnx" | "ely" | "elyx")) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&p) else { continue };
            for (i, line) in text.lines().enumerate() {
                if let Some(at) = line.find("damn-bug:") {
                    let id: String = line[at + 9..].trim().chars().take_while(|c| !c.is_whitespace()).collect();
                    if !id.is_empty() {
                        out.push((id, p.strip_prefix(root).unwrap_or(&p).to_path_buf(), i + 1));
                    }
                }
            }
        }
    }
    walk(root, root, &mut out);
    out
}

/// `damn bug list`: the kept bugs and the places that work around them.
pub fn list() -> error::Result<()> {
    let root = project();
    let bugs = kept(&root);
    let marked = marks(&root);
    if bugs.is_empty() && marked.is_empty() {
        println!("No Damn bugs kept here. When Damn does something wrong: damn bug new repro.dn --expect \"...\"");
        return Ok(());
    }
    for (id, _, info) in &bugs {
        let issue = info["issue"].as_str().unwrap_or("not filed yet");
        println!("{}  ({}, found in {}): {}", id, info["target"].as_str().unwrap_or("js"), info["found_in"].as_str().unwrap_or("?"), issue);
        for (_, file, line) in marked.iter().filter(|(m, _, _)| m == id) {
            println!("    worked around at {}:{}", file.display(), line);
        }
    }
    for (id, file, line) in marked.iter().filter(|(m, _, _)| !bugs.iter().any(|(b, _, _)| b == m)) {
        println!("{}:{} marks `{}`, which isn't kept in {}/", file.display(), line, id, FOLDER);
    }
    Ok(())
}

/// `damn bug check`: each kept program on the Damn installed now.
pub fn check(only: Option<&str>) -> error::Result<()> {
    let root = project();
    let bugs: Vec<_> = kept(&root).into_iter().filter(|(id, _, _)| only.is_none_or(|o| o == id)).collect();
    if bugs.is_empty() {
        return Err(fail(match only {
            Some(id) => format!("there's no bug `{}` in {}/ (damn bug list)", id, FOLDER),
            None => format!("no bugs are kept in {}/", FOLDER),
        }));
    }
    let marked = marks(&root);
    let mut open = 0;
    println!("Damn {}:", env!("CARGO_PKG_VERSION"));
    for (id, dir, info) in &bugs {
        let target = info["target"].as_str().unwrap_or("js");
        let Some(repro) = ["repro.dn", "repro.dnx", "repro.ely", "repro.elyx"].iter().map(|f| dir.join(f)).find(|p| p.exists()) else { continue };
        let expected = std::fs::read_to_string(dir.join("expected.txt")).unwrap_or_default();
        let (got, _) = run(&repro, target, 300);
        if same(&got, &expected) {
            println!("  fixed: {}", id);
            let places: Vec<_> = marked.iter().filter(|(m, _, _)| m == id).collect();
            if places.is_empty() {
                println!("    nothing here is marked `damn-bug: {}`", id);
            }
            for (_, file, line) in places {
                println!("    take the workaround out at {}:{}, then run the project's specs", file.display(), line);
            }
            println!("    then delete {}/{}/", FOLDER, id);
        } else {
            open += 1;
            let issue = info["issue"].as_str().map(|u| format!(" ({})", u)).unwrap_or_else(|| " (not filed yet: see its report.md)".into());
            println!("  still there: {}{}", id, issue);
        }
    }
    if open > 0 {
        println!();
        println!("A newer Damn may have the fix: brew upgrade damn, npm install -g damn-lang@latest, or the install script again (https://damnlang.org); then damn bug check.");
    }
    Ok(())
}

/// `damn bug contribute <id>`: fixing it in Damn, with the kept program as its test.
pub fn contribute(id: &str) -> error::Result<()> {
    let dir = project().join(FOLDER).join(id);
    if !dir.join("bug.json").exists() {
        return Err(fail(format!("there's no bug `{}` in {}/ (damn bug list)", id, FOLDER)));
    }
    let name = id.replace('-', "_");
    println!("Fixing `{}` in Damn (ask the user before opening the pull request):", id);
    println!("1. git clone {} && cd damn/core", REPO);
    println!("2. The kept program becomes a test:");
    println!("     cp {}/repro.dn examples/{}.dn", dir.display(), name);
    println!("     cp {}/expected.txt tests/js_expected/{}.out", dir.display(), name);
    println!("   (it must print the same on js, native and dart; the tests check that)");
    println!("3. Fix it: the compiler is Rust (src/), the runtimes are src/backend/*.js and *.dart.");
    println!("   AGENTS.md and CONTRIBUTING.md in the repository say where things are.");
    println!("4. cargo build -p damn, then ./target/debug/damn run --target js examples/{}.dn,", name);
    println!("   and cargo test (the whole suite) before you commit.");
    println!("5. A pull request that names the issue{}.",
        std::fs::read_to_string(dir.join("bug.json")).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|v| v["issue"].as_str().map(|u| format!(" ({})", u))).unwrap_or_default());
    println!("Meanwhile keep the workaround: damn bug check says when a release has the fix.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_comparing() {
        assert_eq!(slug("Field default in another file!"), "field-default-in-another-file");
        assert_eq!(slug("??"), "bug");
        assert!(same("3\n", "3"));
        assert!(same("a  \nb\n\n", "a\nb"));
        assert!(!same("3", "4"));
        assert_eq!(encode("a b&c"), "a%20b%26c");
    }
}
