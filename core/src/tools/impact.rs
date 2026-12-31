//! `damn impact`: what a change touches. From git's record of the lines
//! that changed, the declarations they are in (functions, methods,
//! components, classes, enums, specs), then everything that uses those,
//! directly or through others, across the project's files, and the specs
//! among them. A coding agent reads it to know what to look at again and
//! which tests to run; `damn test --changed` runs just those specs.
//!
//! It errs on the safe side: a change outside any declaration (an import,
//! a top-level variable, the theme) counts as a change to every
//! declaration of its file.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::ast::Item;
use crate::error;

/// One declaration: where it is and what it uses.
#[derive(Debug, Clone)]
pub struct Decl {
    /// Its file, as shown (from the current folder), and its full path.
    pub file: String,
    pub path: PathBuf,
    /// `withTax`, `Cart.total`, `App` (a component), `spec "cart" / adds tax`.
    pub name: String,
    pub kind: &'static str,
    /// Its first and last lines, from 1.
    pub lines: (usize, usize),
    /// The names it refers to: `f`, `alias.f`, `Class.m`, `.m`, `Badge`.
    uses: Vec<String>,
    /// The names others call it by.
    called: Vec<String>,
}

/// What `impact` found.
#[derive(Debug, Default)]
pub struct Impact {
    pub changed: Vec<Decl>,
    /// Declarations that use a changed one (not themselves changed), nearest first.
    pub affected: Vec<Decl>,
    /// The specs among the changed and affected, with their files.
    pub specs: Vec<Decl>,
    /// Changed files that aren't Damn (a style sheet, a picture): their users count as changed.
    pub files: usize,
}

/// The lines of a file (from 1) git says changed since `since`; `None`
/// when the whole file is new.
fn changed_lines(top: &Path, file: &Path, since: &str) -> Option<Vec<(usize, usize)>> {
    let rel = file.strip_prefix(top).unwrap_or(file);
    let out = std::process::Command::new("git").args(["diff", "-U0", since, "--"]).arg(rel).current_dir(top).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    if text.contains("\nnew file mode") || text.starts_with("new file mode") {
        return None;
    }
    let mut ranges = Vec::new();
    for line in text.lines() {
        // `@@ -a,b +c,d @@`: lines c to c+d-1 are new; d = 0 means lines went just after c.
        if let Some(rest) = line.strip_prefix("@@ ") {
            if let Some(plus) = rest.split_whitespace().find(|p| p.starts_with('+')) {
                let mut it = plus[1..].split(',');
                let start: usize = it.next().and_then(|s| s.parse().ok()).unwrap_or(1);
                let count: usize = it.next().and_then(|s| s.parse().ok()).unwrap_or(1);
                ranges.push(if count == 0 { (start.max(1), start.max(1)) } else { (start, start + count - 1) });
            }
        }
    }
    Some(ranges)
}

/// The names a piece of the tree refers to, read from its printed form
/// (which covers every kind of node: bodies, markup, lambdas, specs).
fn uses_in(debug: &str) -> Vec<String> {
    let mut out = BTreeSet::new();
    let grab = |text: &str, start: &str, out: &mut BTreeSet<String>, prefix: &str| {
        let mut rest = text;
        while let Some(i) = rest.find(start) {
            rest = &rest[i + start.len()..];
            let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            if !name.is_empty() {
                out.insert(format!("{}{}", prefix, name));
            }
        }
    };
    grab(debug, "Identifier(\"", &mut out, "");
    grab(debug, "ViewNode { name: \"", &mut out, "");
    grab(debug, "method: \"", &mut out, ".");
    // `alias.f(...)`: the object, then its method.
    let mut rest = debug;
    let start = "MethodCall { object: Node { value: Identifier(\"";
    while let Some(i) = rest.find(start) {
        rest = &rest[i + start.len()..];
        let obj: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        if let Some(j) = rest.find("method: \"") {
            let m: String = rest[j + 9..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            out.insert(format!("{}.{}", obj, m));
        }
    }
    out.into_iter().collect()
}

/// A file's declarations, with the alias others import it by.
fn decls_of(path: &Path, shown: &str, aliases: &[String]) -> Vec<Decl> {
    let Ok(source) = std::fs::read_to_string(path) else { return Vec::new() };
    let Ok(program) = crate::elyx::parse_file(&path.to_path_buf(), &source) else { return Vec::new() };
    let line_of = |offset: usize| source[..offset.min(source.len())].matches('\n').count() + 1;
    let mut out = Vec::new();
    let mut add = |name: String, kind: &'static str, span: &crate::error::SourceSpan, debug: String, called: Vec<String>| {
        out.push(Decl { file: shown.to_string(), path: path.to_path_buf(), name, kind, lines: (line_of(span.offset), line_of(span.offset + span.length.max(1) - 1)), uses: uses_in(&debug), called });
    };
    let with_aliases = |n: &str| -> Vec<String> {
        let mut v = vec![n.to_string()];
        v.extend(aliases.iter().map(|a| format!("{}.{}", a, n)));
        v
    };
    for item in &program.items {
        let span = &item.span;
        match &item.value {
            Item::Function(f) if !f.name.starts_with("__") => add(f.name.clone(), "func", span, format!("{:?}", f), with_aliases(&f.name)),
            Item::Component(c) => add(c.name.clone(), "component", span, format!("{:?}", c), with_aliases(&c.name)),
            Item::Class(c) => {
                // The class (its fields, made by `Class(...)`) and each method;
                // a change anywhere in it counts for all of them.
                add(c.name.clone(), "class", span, format!("{:?}", c), with_aliases(&c.name));
                for m in &c.methods {
                    add(format!("{}.{}", c.name, m.name), "method", span, format!("{:?}", m), vec![format!("{}.{}", c.name, m.name), format!(".{}", m.name)]);
                }
            }
            Item::Enum(e) => {
                let mut called = with_aliases(&e.name);
                called.extend(e.variants.iter().map(|v| crate::ast::case_tag(&v.name).to_string()));
                add(e.name.clone(), "enum", span, format!("{:?}", e), called);
            }
            Item::Interface(i) => add(i.name.clone(), "interface", span, format!("{:?}", i), with_aliases(&i.name)),
            Item::TypeAlias(t) => add(t.name.clone(), "type", span, format!("{:?}", t), with_aliases(&t.name)),
            Item::Spec(s) => {
                for feat in &s.feats {
                    add(format!("spec \"{}\" / {}", s.name, feat.name), "spec", span, format!("{:?}", feat), Vec::new());
                }
            }
            _ => {}
        }
    }
    out
}

/// What changed since `since` (a commit; "HEAD" for what isn't committed)
/// in the Damn files of `files`, and everything that depends on it.
pub fn impact(files: &[PathBuf], since: &str) -> error::Result<Impact> {
    let dir = files.first().and_then(|f| f.parent()).map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
    let dir = if dir.as_os_str().is_empty() { PathBuf::from(".") } else { dir };
    let git = |args: &[&str]| std::process::Command::new("git").args(args).current_dir(&dir).output();
    let top = git(&["rev-parse", "--show-toplevel"])
        .ok()
        .filter(|o| o.status.success())
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()))
        .ok_or_else(|| error::CompileError::new("impact asks git what changed, and this folder isn't in a git repository").with_help("`git init`, or name the declarations yourself"))?;
    let top = top.canonicalize().unwrap_or(top);
    let diff = git(&["diff", "--name-only", since, "--"]).map_err(|e| error::CompileError::new(format!("couldn't run git: {}", e)))?;
    if !diff.status.success() {
        return Err(error::CompileError::new(format!("git doesn't know `{}`: {}", since, String::from_utf8_lossy(&diff.stderr).trim())));
    }
    let new = git(&["ls-files", "--others", "--exclude-standard", "--full-name"]).map(|o| o.stdout).unwrap_or_default();
    let mut touched: HashSet<PathBuf> = HashSet::new();
    let mut brand_new: HashSet<PathBuf> = HashSet::new();
    for name in String::from_utf8_lossy(&diff.stdout).lines() {
        let p = top.join(name.trim());
        touched.insert(p.canonicalize().unwrap_or(p));
    }
    for name in String::from_utf8_lossy(&new).lines() {
        let p = top.join(name.trim());
        let p = p.canonicalize().unwrap_or(p);
        brand_new.insert(p.clone());
        touched.insert(p);
    }

    // Each file once, with the aliases its importers give it, and what it imports.
    let here = std::env::current_dir().ok().and_then(|d| d.canonicalize().ok());
    let shown = |p: &Path| here.as_ref().and_then(|h| p.strip_prefix(h).ok().map(|r| r.display().to_string())).unwrap_or_else(|| p.display().to_string());
    let mut aliases: HashMap<PathBuf, Vec<String>> = HashMap::new();
    let mut imports: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
    // The files given, and the Damn files they import (packages too), each once.
    let mut all: Vec<PathBuf> = Vec::new();
    let mut queue: Vec<PathBuf> = files.iter().map(|f| f.canonicalize().unwrap_or_else(|_| f.clone())).collect();
    while let Some(f) = queue.pop() {
        if all.contains(&f) {
            continue;
        }
        all.push(f.clone());
        let Ok(source) = std::fs::read_to_string(&f) else { continue };
        let Ok(program) = crate::elyx::parse_file(&f, &source) else { continue };
        let from = f.parent().unwrap_or(Path::new("."));
        for item in &program.items {
            if let Item::Import(what, alias) = &item.value {
                if let Ok(found) = crate::driver::find_import_file(from, what) {
                    let found = found.canonicalize().unwrap_or(found);
                    if let Some(a) = alias {
                        aliases.entry(found.clone()).or_default().push(a.clone());
                    }
                    if found.extension().map_or(false, |e| crate::driver::source::is_code_ext(e)) {
                        queue.push(found.clone());
                    }
                    imports.entry(f.clone()).or_default().push(found);
                }
            }
        }
    }
    let mut decls: Vec<Decl> = Vec::new();
    let mut changed_ids: BTreeSet<usize> = BTreeSet::new();
    let mut other_files = 0;
    for f in &all {
        let start = decls.len();
        decls.extend(decls_of(f, &shown(f), aliases.get(f).map(|v| v.as_slice()).unwrap_or(&[])));
        // A file it imports that changed but isn't Damn (a style sheet): all of this file.
        let uses_changed_other = imports.get(f).map_or(false, |v| v.iter().any(|i| touched.contains(i) && !i.extension().map_or(false, |e| crate::driver::source::is_code_ext(e))));
        if uses_changed_other {
            other_files += 1;
        }
        if !touched.contains(f) && !uses_changed_other {
            continue;
        }
        let ranges = if brand_new.contains(f) || uses_changed_other { None } else { changed_lines(&top, f, since) };
        match ranges {
            None => changed_ids.extend(start..decls.len()),
            Some(r) => {
                let mut outside = false;
                for &(a, b) in &r {
                    let hit: Vec<usize> = (start..decls.len()).filter(|&i| decls[i].lines.0 <= b && a <= decls[i].lines.1).collect();
                    if hit.is_empty() {
                        outside = true;
                    }
                    changed_ids.extend(hit);
                }
                if outside {
                    changed_ids.extend(start..decls.len());
                }
            }
        }
    }

    // Who uses what: a use matches the names a declaration is called by;
    // `.m` matches a method only when one class has it, else every class's.
    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, d) in decls.iter().enumerate() {
        for n in &d.called {
            by_name.entry(n.clone()).or_default().push(i);
        }
    }
    let mut users: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, d) in decls.iter().enumerate() {
        for u in &d.uses {
            if let Some(targets) = by_name.get(u) {
                for &t in targets {
                    if t != i {
                        users.entry(t).or_default().push(i);
                    }
                }
            }
        }
    }
    let mut seen: BTreeSet<usize> = changed_ids.clone();
    let mut queue: Vec<usize> = changed_ids.iter().copied().collect();
    let mut affected: Vec<usize> = Vec::new();
    while !queue.is_empty() {
        let mut next = Vec::new();
        for i in queue {
            for &u in users.get(&i).map(|v| v.as_slice()).unwrap_or(&[]) {
                if seen.insert(u) {
                    affected.push(u);
                    next.push(u);
                }
            }
        }
        queue = next;
    }
    let pick = |ids: &mut dyn Iterator<Item = usize>| ids.map(|i| decls[i].clone()).collect::<Vec<_>>();
    let changed = pick(&mut changed_ids.iter().copied());
    let affected_d = pick(&mut affected.iter().copied());
    let specs = changed.iter().chain(affected_d.iter()).filter(|d| d.kind == "spec").cloned().collect();
    Ok(Impact { changed: changed.into_iter().filter(|d| d.kind != "spec").collect(), affected: affected_d.into_iter().filter(|d| d.kind != "spec").collect(), specs, files: other_files })
}

/// `damn impact`, written short (a line per file) or as JSON.
pub fn command(paths: &[PathBuf], since: &str, format: &str) -> error::Result<()> {
    let files = crate::driver::source_files(paths);
    let found = impact(&files, since)?;
    if format == "json" {
        let one = |d: &Decl| serde_json::json!({"file": d.file, "name": d.name, "kind": d.kind, "lines": [d.lines.0, d.lines.1]});
        println!(
            "{}",
            serde_json::json!({
                "changed": found.changed.iter().map(one).collect::<Vec<_>>(),
                "affected": found.affected.iter().map(one).collect::<Vec<_>>(),
                "specs": found.specs.iter().map(one).collect::<Vec<_>>(),
            })
        );
        return Ok(());
    }
    if found.changed.is_empty() && found.specs.is_empty() {
        println!("nothing changed in {} file{}", files.len(), if files.len() == 1 { "" } else { "s" });
        return Ok(());
    }
    // A line per file: `file: a, b, c` (fewest words for the most said).
    let group = |list: &[Decl]| -> Vec<String> {
        let mut order: Vec<String> = Vec::new();
        let mut by: HashMap<String, Vec<String>> = HashMap::new();
        for d in list {
            if !by.contains_key(&d.file) {
                order.push(d.file.clone());
            }
            by.entry(d.file.clone()).or_default().push(if d.kind == "spec" { d.name.clone() } else { format!("{} ({})", d.name, d.lines.0) });
        }
        order.into_iter().map(|f| format!("  {}: {}", f, by[&f].join(", "))).collect()
    };
    for (title, list) in [("changed", &found.changed), ("uses them", &found.affected), ("specs to run", &found.specs)] {
        if list.is_empty() {
            println!("{}: none", title);
        } else {
            println!("{}:", title);
            for l in group(list) {
                println!("{}", l);
            }
        }
    }
    Ok(())
}
