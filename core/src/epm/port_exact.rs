//! `damn port <package>`: port a JavaScript package to Damn exactly,
//! with its tests, so the result runs (and passes its own tests) with no
//! edits by hand.
//!
//! The port works on the parsed program (swc), not on its text. Every value
//! is `Any`, as in JavaScript, and where Damn and JavaScript mean
//! different things (`+` on text, `/`, truthiness, `typeof`, regular
//! expressions) the port calls the `js` module, which gives JavaScript's
//! meaning on every target. Something the port can't carry over exactly
//! stops it, with the file and line, instead of writing code that's wrong.
//!
//! Tests written with mocha (`describe`/`it`) and expect.js become `spec`
//! and `feat` blocks with `expect`.

use crate::error::{CompileError, Result};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use swc_core::common::{FileName, SourceMap, Span, Spanned};
use swc_core::ecma::ast::*;
use swc_core::ecma::parser::{EsSyntax, Parser, StringInput, Syntax};

/// Port the package in `dir` into `out`: `<name>.ely` and, if it has
/// tests, `<name>_test.dn`. Returns the files written.
pub fn port_package(dir: &Path, out: &Path) -> Result<Vec<PathBuf>> {
    KEEP_ASYNC.with(|k| k.set(true));
    let ported = port_package_either(dir, out);
    KEEP_ASYNC.with(|k| k.set(false));
    ported.or_else(|_| port_package_without_async(dir, out))
}

/// Port it with every async function left out: what a package gets whose
/// async code is used in a way the porter can't read yet.
pub fn port_package_without_async(dir: &Path, out: &Path) -> Result<Vec<PathBuf>> {
    port_package_either(dir, out)
}

fn port_package_either(dir: &Path, out: &Path) -> Result<Vec<PathBuf>> {
    match port_package_from(dir, out, None) {
        // Another build of the package may port where its main one doesn't: a
        // UMD or wrapped CommonJS bundle has an ES module beside it, and
        // code that needs Node's own modules has one for browsers.
        Err(e) => {
            let manifest: serde_json::Value = std::fs::read_to_string(dir.join("package.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(serde_json::Value::Null);
            let mut first = e;
            for (build, file) in other_builds(&manifest, dir) {
                match port_package_from(dir, out, Some(&file)) {
                    Ok(files) => {
                        eprintln!("  Its main file doesn't port yet: this is its build for {} ({}).", build, file.trim_start_matches("./"));
                        return Ok(files);
                    }
                    // (What stops the module says more than what stops its wrapper.)
                    Err(e) if first.message.contains("doesn't export a function") => first = e,
                    Err(_) => {}
                }
            }
            Err(first)
        }
        r => r,
    }
}

fn port_package_from(dir: &Path, out: &Path, entry_file: Option<&str>) -> Result<Vec<PathBuf>> {
    let fail = |m: String| CompileError::new(m);
    let manifest: serde_json::Value = std::fs::read_to_string(dir.join("package.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(serde_json::Value::Null);
    let package = manifest["name"].as_str().map(String::from).unwrap_or_else(|| {
        dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "lib".into())
    });
    let name = identifier_for(&package);
    let named = entry_file.or(named_main(&manifest)).unwrap_or("index.js");
    let main = match main_at(dir, named) {
        Some(f) => f,
        None => match source_entry(dir, &manifest, named) {
            Some(f) => {
                eprintln!("  Its main file ({}) is made by a build step and isn't here: porting its source ({}).", named.trim_start_matches("./"), file_label(&f, dir));
                f
            }
            None if manifest["main"].is_null() && named == "index.js" => {
                return Err(fail(format!("`{}` has no main file: its package.json names none, and it has no index.js", package)));
            }
            None => {
                return Err(fail(format!(
                    "`{}`'s main file is {}, which isn't there. If a build step makes it, commit it, or point `main` in package.json at the source (like src/index.ts)",
                    package,
                    named.trim_start_matches("./")
                )))
            }
        },
    };
    let source = std::fs::read_to_string(&main).map_err(|e| fail(format!("couldn't read {}: {}", main.display(), e)))?;

    // A package that ships only a minified bundle, with a source map that
    // holds its own sources (TypeScript, often): those are ported instead.
    let unpacked = original_sources(dir, &main, &source);
    let bundle = canonical(&main);
    let (lib_dir, main) = match &unpacked {
        Some((root, entry)) => {
            eprintln!("  {} was built from the sources in its source map: porting those ({}).", file_label(&main, dir), file_label(entry, root));
            (root.clone(), entry.clone())
        }
        None => (dir.to_path_buf(), main),
    };
    // The main file and every file it requires, each its own module.
    let mut modules = Modules { dir: lib_dir.clone(), package: name.clone(), done: HashMap::new(), stack: Vec::new(), code: Vec::new(), outlines: HashMap::new(), outlining: 0, left_out: Vec::new(), inherits: false, left_out_funcs: Vec::new() };
    modules.inherits = package_inherits(&lib_dir);
    ARRAY_FIELDS.with(|a| a.borrow_mut().clear());
    LEFT_OUT_ASYNC.with(|l| l.borrow_mut().clear());
    // (By its full path, as what requires it finds it: on Windows, or through
    // a symlink, the two differ, and it would be ported twice.)
    let lib = modules.port(&canonical(&main), &name);
    if let Some((root, _)) = &unpacked {
        let _ = std::fs::remove_dir_all(root);
    }
    let lib = lib?;
    ARRAY_FIELDS.with(|a| a.borrow_mut().clear());
    let mut left_async: Vec<String> = LEFT_OUT_ASYNC.with(|l| std::mem::take(&mut *l.borrow_mut()));
    let mut seen = HashSet::new();
    left_async.retain(|l| seen.insert(l.clone()));
    if !left_async.is_empty() {
        eprintln!("  Left out {} of the package's async parts (what they use isn't ported yet; they throw when they run):", left_async.len());
        for a in &left_async {
            eprintln!("    {}", a);
        }
    }
    if !modules.left_out_funcs.is_empty() {
        eprintln!("  Left out {} of the package's functions (they use a browser's or Node's own API, and throw when called):", modules.left_out_funcs.len());
        for f in &modules.left_out_funcs {
            eprintln!("    {}", f);
        }
    }
    if !modules.left_out.is_empty() {
        eprintln!("  Left out {} of the package's modules (what they use isn't ported yet):", modules.left_out.len());
        for m in &modules.left_out {
            eprintln!("    {}", m);
        }
    }
    // A test that imports another entry of the package (`../dedupe.js`,
    // `classnames/bind`) tests that file: it's ported too, as `<name>_<file>`.
    let tests = test_files(dir, &manifest);
    let mut libs = Vec::new();
    let mut requires: Vec<HashMap<String, Rc<Library>>> = Vec::new();
    for test in &tests {
        let text = std::fs::read_to_string(test).unwrap_or_default();
        // What else it requires of the package, or of its own folder (a
        // fixture: `require('../fixtures/comparisons.js')`): ported too.
        let mut found = HashMap::new();
        for spec in required_specs(&text) {
            let Some(file) = spec.starts_with('.').then(|| test.parent().and_then(|p| file_at(&p.join(&spec)))).flatten() else { continue };
            let js = file.extension().is_some_and(|e| e == "js" || e == "cjs" || e == "mjs");
            if !js || file == canonical(test) || !file.starts_with(canonical(dir)) || tests.iter().any(|t| canonical(t) == file) {
                continue;
            }
            // The minified bundle the library was ported from the sources of.
            if unpacked.is_some() && file == bundle {
                found.insert(spec, lib.clone());
                continue;
            }
            let module = modules.module_for(&file);
            match modules.port(&file, &module) {
                Ok(l) => {
                    found.insert(spec, l);
                }
                Err(e) => {
                    let why: Vec<&str> = e.message.lines().take(2).collect();
                    eprintln!("  {} (which {} requires) doesn't port yet: {}", file_label(&file, dir), file_label(test, dir), why.join("\n    "));
                }
            }
        }
        requires.push(found);
        let other = other_entry(&text, test, dir, &package, if unpacked.is_some() { &bundle } else { &main });
        libs.push(match other {
            Some(file) => {
                let stem = file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                match modules.port(&file, &format!("{}_{}", name, identifier_for(&stem))) {
                    Ok(l) => Some(l),
                    Err(e) => {
                        let why: Vec<&str> = e.message.lines().collect();
                        eprintln!("  The tests in {} weren't ported: they test {}, which doesn't port yet: {}", file_label(test, dir), file_label(&file, dir), why.join("\n    "));
                        None
                    }
                }
            }
            // It tests a source file the published package leaves out.
            None if absent_entry(&text, test, &package, &main) => {
                eprintln!("  The tests in {} weren't ported: they test a file the package doesn't include.", file_label(test, dir));
                None
            }
            None => Some(lib.clone()),
        });
    }
    std::fs::create_dir_all(out).map_err(|e| fail(format!("couldn't create {}: {}", out.display(), e)))?;
    let mut written = Vec::new();
    // What a program calls takes its arguments as a program gives them.
    let named = forwarded_names(&modules.code, &lib.module);
    if let Some(entry) = modules.code.iter_mut().find(|(m, ..)| *m == lib.module) {
        entry.2 = named;
    }
    let mut listed: HashSet<String> = HashSet::new();
    if let Some(entry) = modules.code.iter_mut().find(|(m, ..)| *m == lib.module) {
        let (code, renamed) = everyday_arguments(&entry.2);
        entry.2 = code;
        listed = renamed;
    }
    for (module, _, code, _) in modules.code.iter_mut() {
        if *module != lib.module {
            *code = call_listed(code, &lib.module, &listed);
        }
    }
    for (module, file, code, owner) in &modules.code {
        let path = out.join(format!("{}.dn", module));
        let header = match owner == &package {
            true => format!("// {} — `{}` of the JavaScript package `{}`, ported by `damn port`.\n\n", module, file, package),
            false => format!("// {} — `{}` of the JavaScript package `{}` (a dependency of `{}`), ported by `damn port`.\n\n", module, file, owner, package),
        };
        std::fs::write(&path, format!("{}{}", header, code)).map_err(|e| fail(format!("couldn't write {}: {}", path.display(), e)))?;
        written.push(path);
    }

    let several = tests.len() > 1;
    for ((test, lib), required) in tests.iter().zip(&libs).zip(&requires) {
        let Some(lib) = lib else { continue };
        let text = std::fs::read_to_string(test).map_err(|e| fail(format!("couldn't read {}: {}", test.display(), e)))?;
        // A test file that can't be ported is left out (and said so): the
        // library's port stands on its own; fewer of its tests check it.
        let mut classes: Vec<(String, Rc<Library>)> = modules.done.values().filter(|l| !l.classes.is_empty()).map(|l| (format!("c_{}", identifier_for(&l.module)), l.clone())).collect();
        classes.sort_by(|a, b| a.0.cmp(&b.0));
        classes.dedup_by(|a, b| a.0 == b.0);
        let files = TestFiles { here: test.parent().map(Path::to_path_buf), package: Some(dir.to_path_buf()) };
        let code = match port_tests_in(&text, &file_label(test, dir), lib, required, &classes, &files) {
            Ok(code) => code,
            Err(e) => {
                let first = e.message.lines().take(3).collect::<Vec<_>>().join("\n    ");
                eprintln!("  The tests in {} weren't ported: {}", file_label(test, dir), first);
                continue;
            }
        };
        let code = call_listed(&code, &name, &listed);
        // One test file: `<name>_test.dn`; several: `<name>_<file>_test.dn`.
        let file = if several {
            let under = test.strip_prefix(dir.join("test")).map(|r| r.with_extension("")).unwrap_or_else(|_| PathBuf::from(test.file_stem().unwrap_or_default()));
            let stem = under.display().to_string().replace(['/', '\\'], "_");
            out.join(format!("{}_{}_test.dn", name, identifier_for(&stem)))
        } else {
            out.join(format!("{}_test.dn", name))
        };
        std::fs::write(&file, format!("// The tests of `{}`, ported by `damn port`.\n\n{}", package, code))
            .map_err(|e| fail(format!("couldn't write {}: {}", file.display(), e)))?;
        written.push(file);
    }
    Ok(written)
}

/// The entry module with a function that only calls another module's
/// (`func chunk(a0: Any, a1: Any)`, `return m_chunk.chunk(a0, a1)`) taking
/// that one's parameter names: what an editor and `damn add` show.
fn forwarded_names(code: &[(String, String, String, String)], entry: &str) -> String {
    let Some(text) = code.iter().find(|(m, ..)| m == entry).map(|(_, _, c, _)| c) else { return String::new() };
    let aliases: HashMap<&str, &str> = text
        .lines()
        .filter_map(|l| l.strip_prefix("import \"./")?.split_once(".dn\" as "))
        .map(|(module, alias)| (alias.trim(), module))
        .collect();
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut at = 0;
    while at < lines.len() {
        let line = lines[at];
        at += 1;
        let renamed = (|| {
            let (head, rest) = line.split_once("(a0: Any")?;
            let (_, after) = rest.split_once(')')?;
            let body = *lines.get(at)?;
            let (call, given) = body.trim_start().strip_suffix(')')?.split_once('(')?;
            let (alias, f) = call.rsplit(' ').next()?.split_once('.')?;
            let count = given.split(", ").filter(|g| *g != "arguments_").count();
            let listed = given.ends_with("arguments_");
            // (Only the parameters passed on as they are.)
            let plain = given.split(", ").enumerate().all(|(i, g)| g == "arguments_" || g == format!("a{}", i));
            let module = aliases.get(alias)?;
            let source = code.iter().find(|(m, ..)| m == module).map(|(_, _, c, _)| c)?;
            let start = format!("func {}(", f);
            let theirs = source.lines().find_map(|l| l.strip_prefix(start.as_str()).or_else(|| l.strip_prefix("async func ")?.strip_prefix(&start[5..])))?.split_once(')')?.0;
            let names: Vec<String> = theirs
                .split(", ")
                .filter(|p| *p != "arguments_: Any")
                .map(|p| {
                    let n = p.strip_suffix(": Any").unwrap_or(p);
                    // (`size_` is a parameter the port copies to change; `func_` a word of Damn's.)
                    let short = n.trim_end_matches('_');
                    if short.is_empty() || short == "this" || escape_name(short) != short { n.to_string() } else { short.to_string() }
                })
                .collect();
            let mut seen = HashSet::new();
            let usable = plain && names.len() == count && names.iter().all(|n| n.chars().all(|c| c.is_alphanumeric() || c == '_') && !aliases.contains_key(n.as_str()) && seen.insert(n.clone()));
            if !usable {
                return None;
            }
            let typed: Vec<String> = names.iter().map(|n| format!("{}: Any", n)).chain(listed.then(|| "arguments_: Any".to_string())).collect();
            let passed: Vec<String> = names.iter().cloned().chain(listed.then(|| "arguments_".to_string())).collect();
            let indent = &body[..body.len() - body.trim_start().len()];
            let called = body.trim_start().split_once('(')?.0;
            Some((format!("{}({}){}", head, typed.join(", "), after), format!("{}{}({})", indent, called, passed.join(", "))))
        })();
        match renamed {
            Some((signature, body)) => {
                out.push(signature);
                out.push(body);
                at += 1;
            }
            None => out.push(line.to_string()),
        }
    }
    out.push(String::new());
    out.join("\n")
}

/// The package's module with its public functions called as JavaScript calls
/// them: an argument may be left out (`chunk(xs)`), and a function that takes
/// any number takes them one by one (`add(6, 4)`, `merge(a, b, c)`). The port
/// of the second kind itself takes them as a list and is named `add_args`;
/// gives those functions' names too.
fn everyday_arguments(code: &str) -> (String, HashSet<String>) {
    // `func name(a: Any, arguments_: Any) throws -> Any {`, as the porter writes it.
    fn public(line: &str) -> Option<(&str, &str, Vec<&str>, &str)> {
        let (kind, rest) = match line.strip_prefix("async func ") {
            Some(r) => ("async func ", r),
            None => ("func ", line.strip_prefix("func ")?),
        };
        let (name, rest) = rest.split_once('(')?;
        let (params, after) = rest.split_once(')')?;
        let params: Vec<&str> = if params.is_empty() { vec![] } else { params.split(", ").map(|p| p.strip_suffix(": Any")).collect::<Option<_>>()? };
        (after.ends_with("-> Any {") && params.first() != Some(&"this_")).then_some((kind, name, params, after))
    }
    let lines: Vec<&str> = code.lines().collect();
    let listed: HashSet<String> = lines.iter().filter_map(|l| public(l)).filter(|(_, _, ps, _)| ps.last() == Some(&"arguments_")).map(|(_, n, ..)| n.to_string()).collect();
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        let Some((kind, name, params, after)) = public(line) else {
            out.push_str(line);
            out.push('\n');
            continue;
        };
        if !listed.contains(name) {
            let params: Vec<String> = params.iter().map(|p| format!("{}: Any = nil", p)).collect();
            let _ = writeln!(out, "{}{}({}){}", kind, name, params.join(", "), after);
            continue;
        }
        let named = &params[..params.len() - 1];
        // `function f(a, ...rest)` reads only what comes after `a`; one that
        // reads `arguments` may ask how many there are.
        let body = lines[i + 1..].iter().take_while(|l| **l != "}");
        let rest = format!("js.slice(arguments_, {}, nil)", named.len());
        let only_rest = body.filter(|l| l.contains("arguments_")).all(|l| l.replace(&rest, "").find("arguments_").is_none());
        let wait = if kind.starts_with("async") { "await " } else { "" };
        if only_rest {
            let takes: String = named.iter().map(|p| format!("{}: Any = nil, ", p)).collect();
            let given: String = named.iter().map(|p| format!("{}, ", p)).collect();
            let _ = writeln!(out, "{}{}({}...more: Any){}\n    return {}{}({}[{}...more])\n}}\n", kind, name, takes, after, wait, name, given, given);
        } else {
            let given: String = (0..named.len()).map(|k| format!("js.get(arguments_, {}), ", k)).collect();
            let _ = writeln!(out, "{}{}(...arguments_: Any){}\n    return {}{}({}arguments_)\n}}\n", kind, name, after, wait, name, given);
        }
        let _ = writeln!(out, "/// Summary: `{}`, given its arguments as a list (last).\n{}", name, line);
    }
    // Everything in the module but the new functions' own names calls the lists' ones.
    let code = rename_words(&out, &|word, before| listed.contains(word) && before != Some('.'));
    let mut fixed = String::new();
    for line in code.lines() {
        match public_rest(line) {
            true => fixed.push_str(&line.replacen("_args(", "(", 1)),
            false => fixed.push_str(line),
        }
        fixed.push('\n');
    }
    (fixed, listed)
}

/// Whether a line starts one of `everyday_arguments`' functions: one that takes any number.
fn public_rest(line: &str) -> bool {
    (line.starts_with("func ") || line.starts_with("async func ")) && (line.contains("...more: Any)") || line.contains("(...arguments_: Any)"))
}

/// A module's calls of another one's functions that take a list (`m.add([6, 4])`): `m.add_args([6, 4])`.
fn call_listed(code: &str, module: &str, listed: &HashSet<String>) -> String {
    let from = format!("import \"./{}.dn\" as ", module);
    let Some(alias) = code.lines().find_map(|l| l.strip_prefix(from.as_str())).map(|a| format!("{}.", a.trim())) else { return code.to_string() };
    if listed.is_empty() {
        return code.to_string();
    }
    let mut out = String::new();
    for (at, piece) in code.split(alias.as_str()).enumerate() {
        if at > 0 {
            out.push_str(&alias);
            let end = piece.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(piece.len());
            let own = code.as_bytes().get((piece.as_ptr() as usize - code.as_ptr() as usize).wrapping_sub(alias.len() + 1)).is_none_or(|b| !b.is_ascii_alphanumeric() && *b != b'_' && *b != b'.');
            if own && listed.contains(&piece[..end]) {
                out.push_str(&piece[..end]);
                out.push_str("_args");
                out.push_str(&piece[end..]);
                continue;
            }
        }
        out.push_str(piece);
    }
    out
}

/// `code` with `_args` after each name `which` picks (given the character
/// before it too), outside text and comments.
fn rename_words(code: &str, which: &dyn Fn(&str, Option<char>) -> bool) -> String {
    let mut out = String::with_capacity(code.len());
    let mut chars = code.char_indices().peekable();
    let mut before = None;
    while let Some((i, c)) = chars.next() {
        let start = i;
        let mut end = i + c.len_utf8();
        if c == '"' {
            let mut escaped = false;
            for (j, d) in chars.by_ref() {
                end = j + d.len_utf8();
                match d {
                    _ if escaped => escaped = false,
                    '\\' => escaped = true,
                    '"' => break,
                    _ => {}
                }
            }
        } else if c == '/' && code[end..].starts_with('/') {
            while let Some((j, d)) = chars.next_if(|(_, d)| *d != '\n') {
                end = j + d.len_utf8();
            }
        } else if c.is_alphanumeric() || c == '_' {
            while let Some((j, d)) = chars.next_if(|(_, d)| d.is_alphanumeric() || *d == '_') {
                end = j + d.len_utf8();
            }
        }
        out.push_str(&code[start..end]);
        if (c.is_alphabetic() || c == '_') && which(&code[start..end], before) {
            out.push_str("_args");
        }
        before = code[start..end].chars().last();
    }
    out
}

/// A file as it's named inside `dir`, with `/` on every system.
fn file_label(file: &Path, dir: &Path) -> String {
    let inside = file.strip_prefix(dir).map(Path::to_path_buf).ok().or_else(|| {
        // One of them canonical (`\\?\D:\...` on Windows), the other not.
        Some(file.canonicalize().ok()?.strip_prefix(dir.canonicalize().ok()?).ok()?.to_path_buf())
    });
    let Some(inside) = inside else { return file.display().to_string() };
    inside.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}

/// `left-pad` → `leftPad`, `@scope/ms` → `ms`.
fn identifier_for(package: &str) -> String {
    let base = package.rsplit('/').next().unwrap_or(package);
    let mut out = String::new();
    let mut upper = false;
    for c in base.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(if upper { c.to_ascii_uppercase() } else { c });
            upper = false;
        } else {
            upper = !out.is_empty();
        }
    }
    if out.is_empty() || out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert_str(0, "lib");
    }
    escape_name(&out)
}

/// The package's test files: those its `test` script names, or the usual places.
pub fn test_files(dir: &Path, manifest: &serde_json::Value) -> Vec<PathBuf> {
    let script = manifest["scripts"]["test"].as_str().unwrap_or("");
    let named: Vec<PathBuf> = script
        .split(|c: char| c.is_whitespace() || c == '&' || c == ';')
        .filter(|w| w.ends_with(".js"))
        .map(|w| dir.join(w))
        .filter(|p| p.is_file())
        .collect();
    if !named.is_empty() {
        return named;
    }
    // mocha with no files named runs `test/*.js`.
    if script.contains("mocha") && dir.join("test").is_dir() {
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir.join("test"))
            .map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "js")).collect())
            .unwrap_or_default();
        files.sort();
        if !files.is_empty() {
            return files;
        }
    }
    // tap with no files named runs every file under `test/` (its fixtures
    // and helpers are what the tests require, not tests).
    if script.split(|c: char| c.is_whitespace() || c == '&' || c == ';').next() == Some("tap") && dir.join("test").is_dir() {
        fn walk(folder: &Path, out: &mut Vec<PathBuf>) {
            let Ok(d) = std::fs::read_dir(folder) else { return };
            for e in d.flatten() {
                let p = e.path();
                let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                if n.starts_with('_') || n.starts_with('.') || n.contains("fixture") || n.contains("helper") || n == "node_modules" || n.contains("snapshot") {
                    continue;
                }
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "js" || x == "cjs" || x == "mjs") {
                    out.push(p);
                }
            }
        }
        let mut files = Vec::new();
        walk(&dir.join("test"), &mut files);
        files.sort();
        if !files.is_empty() {
            return files;
        }
    }
    let one: Vec<PathBuf> = ["test.js", "tests.js", "test.mjs", "test/index.js", "test/test.js"].iter().map(|f| dir.join(f)).filter(|p| p.is_file()).take(1).collect();
    if !one.is_empty() {
        return one;
    }
    // ava, jest, vitest and node's test runner: `test/*.js`, `__tests__/*.js`,
    // `*.test.js` and `*.spec.js` (not in node_modules).
    let js = |p: &Path| p.extension().is_some_and(|x| x == "js" || x == "mjs" || x == "cjs");
    let mut found: Vec<PathBuf> = Vec::new();
    for folder in ["test", "tests", "__tests__"] {
        if let Ok(d) = std::fs::read_dir(dir.join(folder)) {
            found.extend(d.flatten().map(|e| e.path()).filter(|p| p.is_file() && js(p)));
        }
    }
    for folder in [dir.to_path_buf(), dir.join("src"), dir.join("lib")] {
        if let Ok(d) = std::fs::read_dir(&folder) {
            found.extend(d.flatten().map(|e| e.path()).filter(|p| {
                let n = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                p.is_file() && js(p) && (n.contains(".test.") || n.contains(".spec."))
            }));
        }
    }
    // A test folder's helpers and fixtures aren't tests.
    found.retain(|p| {
        let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        !n.starts_with('_') && !n.contains("fixture") && !n.contains("helper") && !n.contains("setup")
    });
    found.sort();
    found.dedup();
    found
}

// ---------------------------------------------------------------- parsing

fn parse(source: &str, label: &str) -> Result<(Script, Arc<SourceMap>)> {
    parse_as(source, label, false)
}

/// Parse a file; `keep`: its own async functions stay async (a package's
/// code), rather than throw (a test file's, which can't wait yet).
fn parse_as(source: &str, label: &str, keep: bool) -> Result<(Script, Arc<SourceMap>)> {
    // TypeScript is ported as the JavaScript it runs as (its lines kept).
    let stripped = if super::strip_types::is_typescript(label) { Some(super::strip_types::strip_types(source, label)?) } else { None };
    let source = stripped.as_deref().unwrap_or(source);
    // An ES module (`import`, `export`) is ported as the CommonJS it means.
    let converted = esm_to_cjs(source, label)?;
    let source = converted.as_deref().unwrap_or(source);
    let cm: Arc<SourceMap> = Default::default();
    let fm = cm.new_source_file(FileName::Custom(label.to_string()).into(), source.to_string());
    let syntax = Syntax::Es(EsSyntax { allow_return_outside_function: true, ..Default::default() });
    let mut parser = Parser::new(syntax, StringInput::from(&*fm), None);
    let mut script = parser.parse_script().map_err(|e| {
        let line = cm.lookup_char_pos(e.span().lo).line;
        CompileError::new(format!("{}:{}: this JavaScript doesn't parse: {}", label, line, e.kind().msg()))
    })?;
    use swc_core::ecma::visit::VisitMutWith;
    script.visit_mut_with(&mut NameParens);
    names_of_modules(&mut script);
    passed_on_exports(&mut script);
    whole_module_passed_on(&mut script);
    class_variables(&mut script);
    compiled_classes(&mut script);
    exported_constructors(&mut script);
    borrowed_prototypes(&mut script);
    oddly_named_methods(&mut script);
    methods_given(&mut script);
    functions_given_this(&mut script);
    functions_calling_themselves(&mut script);
    statics_first(&mut script);
    engine_features(&mut script);
    exported_alias(&mut script);
    module_keys(&mut script);
    object_accessors(&mut script);
    named_builtins(&mut script);
    babel_helpers(&mut script);
    script.visit_mut_with(&mut WrittenDefaults);
    own_errors(&mut script);
    borrowed(&mut script);
    script.visit_mut_with(&mut PatternAssigns(0));
    script.visit_mut_with(&mut DefinedValues);
    script.visit_mut_with(&mut ShortCircuits(0));
    script.visit_mut_with(&mut LogicalAssigns);
    script.visit_mut_with(&mut EmptyPrototypes);
    script.visit_mut_with(&mut InOrder);
    script.visit_mut_with(&mut PrivateNames);
    ArrayFields::gather(&script);
    let mut left = AsyncLeftOut { cm: cm.clone(), label: label.to_string(), places: Vec::new() };
    if keep {
        if fetches(&mut script) {
            let fm = cm.new_source_file(FileName::Custom(label.to_string()).into(), FETCH.to_string());
            let mut parser = Parser::new(syntax, StringInput::from(&*fm), None);
            if let Ok(helper) = parser.parse_script() {
                script.body.extend(helper.body);
            }
        }
        for s in &mut script.body {
            match own_async(s) {
                // What's async inside it is left out as anywhere else.
                Some(OwnAsync::Function(f)) => {
                    returned_calls(f.body.iter_mut().flat_map(|b| &mut b.stmts));
                    f.visit_mut_children_with(&mut left)
                }
                Some(OwnAsync::Arrow(a)) => {
                    match &mut *a.body {
                        BlockStmtOrExpr::BlockStmt(b) => returned_calls(b.stmts.iter_mut()),
                        BlockStmtOrExpr::Expr(e) => awaited(e),
                    }
                    a.visit_mut_children_with(&mut left)
                }
                None => s.visit_mut_with(&mut left),
            }
        }
    } else {
        script.visit_mut_with(&mut left);
    }
    if !left.places.is_empty() {
        // One function that throws, which every left-out part calls.
        let stub = format!("function {}(what) {{ throw new Error(what + \" isn't ported yet: a ported package doesn't run async code\"); }}", ASYNC_STUB);
        let fm = cm.new_source_file(FileName::Custom(label.to_string()).into(), stub);
        let mut parser = Parser::new(syntax, StringInput::from(&*fm), None);
        if let Ok(decl) = parser.parse_script() {
            script.body.splice(0..0, decl.body);
        }
        LEFT_OUT_ASYNC.with(|l| l.borrow_mut().extend(left.places));
    }
    Ok((script, cm))
}

const ASYNC_STUB: &str = "damnAsyncNotPorted";

thread_local! {
    /// Whether the package's async functions are ported as async (see `port_package`).
    static KEEP_ASYNC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

enum OwnAsync<'a> {
    Function(&'a mut Function),
    Arrow(&'a mut ArrowExpr),
}

/// `async function f() {...}`, `const f = async () => ...` or `exports.f =
/// async function () {...}` at the top of a file: one that can be ported as
/// an `async func`. (Not one that uses `this`, or a generator.)
fn own_async(s: &mut Stmt) -> Option<OwnAsync<'_>> {
    match s {
        Stmt::Decl(Decl::Fn(f)) if f.function.is_async && !f.function.is_generator && !uses_this(&f.function) => Some(OwnAsync::Function(&mut f.function)),
        Stmt::Decl(Decl::Var(v)) if v.decls.len() == 1 => match v.decls[0].init.as_deref_mut() {
            Some(e) => own_async_value(e),
            None => None,
        },
        Stmt::Expr(e) => match &mut *e.expr {
            Expr::Assign(a) if matches!(&a.left, AssignTarget::Simple(SimpleAssignTarget::Member(m)) if is_exports(&m.obj) || matches!(&*m.obj, Expr::Ident(o) if &*o.sym == "module")) => own_async_value(&mut a.right),
            _ => None,
        },
        _ => None,
    }
}

fn own_async_value(e: &mut Expr) -> Option<OwnAsync<'_>> {
    match e {
        Expr::Fn(f) if f.function.is_async && !f.function.is_generator && !uses_this(&f.function) => Some(OwnAsync::Function(&mut f.function)),
        Expr::Arrow(a) if a.is_async && !a.is_generator && !arrow_uses_this(a) => Some(OwnAsync::Arrow(a)),
        _ => None,
    }
}

fn arrow_uses_this(a: &ArrowExpr) -> bool {
    struct Finder(bool);
    impl swc_core::ecma::visit::Visit for Finder {
        fn visit_this_expr(&mut self, _: &ThisExpr) {
            self.0 = true;
        }
    }
    use swc_core::ecma::visit::VisitWith;
    let mut f = Finder(false);
    a.visit_with(&mut f);
    f.0
}

/// `return f()` in an async function waits for f, as `return await f()` does.
/// (Inside a `try` it doesn't: its `catch` isn't for what f throws. Left as
/// it is, and refused if f is async.)
fn returned_calls<'a>(stmts: impl Iterator<Item = &'a mut Stmt>) {
    struct Returns;
    impl swc_core::ecma::visit::VisitMut for Returns {
        fn visit_mut_function(&mut self, _: &mut Function) {}
        fn visit_mut_arrow_expr(&mut self, _: &mut ArrowExpr) {}
        fn visit_mut_try_stmt(&mut self, _: &mut TryStmt) {}
        fn visit_mut_return_stmt(&mut self, r: &mut ReturnStmt) {
            r.arg.iter_mut().for_each(awaited);
        }
    }
    use swc_core::ecma::visit::VisitMutWith;
    for s in stmts {
        s.visit_mut_with(&mut Returns);
    }
}

fn awaited(e: &mut Box<Expr>) {
    if matches!(e.unwrap_parens(), Expr::Call(_)) {
        let span = e.span();
        *e = Box::new(Expr::Await(AwaitExpr { span, arg: e.clone() }));
    }
}

/// `fetch`, for a package's async functions, over Damn's `http.fetch`
/// (`damnHttp`, which only this calls): the parts of a response that don't
/// stream. Its `text()` and `json()` give their value at once, which
/// `await` takes as it is.
const FETCH: &str = r#"
async function damnFetch(url, options) {
  const given = options || {};
  const named = given.headers || {};
  const headers = {};
  let typed = false;
  for (const k of Object.keys(named)) {
    headers[k] = String(named[k]);
    if (k.toLowerCase() === 'content-type') typed = true;
  }
  let body = given.body === null ? undefined : given.body;
  if (typeof body === 'string' && !typed) headers['Content-Type'] = 'text/plain;charset=UTF-8';
  let method = given.method ? String(given.method) : 'GET';
  if (/^(get|post|put|delete|head|options)$/i.test(method)) method = method.toUpperCase();
  let at = String(url);
  let reply = damnHttp(method, at, body, headers);
  let hops = 0;
  // A redirect is followed, as fetch does: http.fetch gives it as it is.
  while (reply && given.redirect !== 'manual' && [301, 302, 303, 307, 308].indexOf(reply.status) >= 0 && reply.headers['location']) {
    if (given.redirect === 'error' || hops >= 20) throw new TypeError('fetch failed');
    hops = hops + 1;
    const to = String(reply.headers['location']);
    const origin = at.split('/').slice(0, 3).join('/');
    let next = '';
    if (/^[a-z][a-z0-9+.-]*:/i.test(to)) next = to;
    else if (to.startsWith('//')) next = at.split('/')[0] + to;
    else if (to.startsWith('/')) next = origin + to;
    else if (to.startsWith('?')) next = at.split('#')[0].split('?')[0] + to;
    else {
      const path = at.split('#')[0].split('?')[0];
      next = (path === origin ? origin + '/' : path.slice(0, path.lastIndexOf('/') + 1)) + to;
    }
    const status = reply.status;
    if ((status === 303 && method !== 'HEAD') || ((status === 301 || status === 302) && method === 'POST')) {
      method = 'GET';
      body = undefined;
      for (const k of Object.keys(headers)) {
        if (k.toLowerCase().startsWith('content-')) delete headers[k];
      }
    }
    // (What signs it in stays with the site it was for.)
    if (next.split('/').slice(0, 3).join('/') !== origin) {
      for (const k of Object.keys(headers)) {
        if (['authorization', 'cookie', 'proxy-authorization'].indexOf(k.toLowerCase()) >= 0) delete headers[k];
      }
    }
    at = next;
    reply = damnHttp(method, at, body, headers);
  }
  if (!reply) throw new TypeError('fetch failed');
  const text = reply.body;
  const sent = reply.headers;
  return {
    ok: reply.status >= 200 && reply.status < 300,
    status: reply.status,
    statusText: '',
    url: at,
    redirected: hops > 0,
    headers: {
      get: (name) => { const v = sent[String(name).toLowerCase()]; return v === undefined ? null : v; },
      has: (name) => sent[String(name).toLowerCase()] !== undefined
    },
    text: () => text,
    json: () => JSON.parse(text)
  };
}
"#;

/// Calls of the global `fetch` (`globalThis.fetch` too) become calls of
/// `damnFetch`. Whether there were any.
fn fetches(script: &mut Script) -> bool {
    use swc_core::ecma::visit::VisitMutWith;
    struct Fetches(bool);
    impl swc_core::ecma::visit::VisitMut for Fetches {
        fn visit_mut_call_expr(&mut self, c: &mut CallExpr) {
            if let Callee::Expr(callee) = &mut c.callee {
                let global = match callee.unwrap_parens() {
                    Expr::Ident(i) => &*i.sym == "fetch",
                    Expr::Member(m) => matches!((&*m.obj, &m.prop), (Expr::Ident(o), MemberProp::Ident(p)) if matches!(&*o.sym, "globalThis" | "window" | "self") && &*p.sym == "fetch"),
                    _ => false,
                };
                if global {
                    self.0 = true;
                    **callee = Expr::Ident(Ident::new_no_ctxt("damnFetch".into(), c.span));
                }
            }
            c.visit_mut_children_with(self);
        }
    }
    if bound_names(&*script).contains("fetch") {
        return false;
    }
    let mut f = Fetches(false);
    script.visit_mut_with(&mut f);
    f.0
}

/// The first of `names` (`post`, `api.post`: async functions) that `code`
/// calls without waiting for it.
fn unawaited(code: &str, names: &HashSet<String>) -> Option<String> {
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '.';
    for name in names {
        for (at, _) in code.match_indices(&format!("{}(", name)) {
            let before = &code[..at];
            if before.ends_with(word) || before.ends_with("await ") || before.ends_with("async func ") {
                continue;
            }
            return Some(name.clone());
        }
    }
    None
}

thread_local! {
    /// Names given an array that also get named fields (`this.tokens = []`,
    /// then `this.tokens.links = {}`), in any file of the package being ported.
    static ARRAY_FIELDS: std::cell::RefCell<HashSet<String>> = std::cell::RefCell::new(HashSet::new());
}

/// The names (`tokens`) of arrays a package gives named fields, as
/// JavaScript lets it: their fields are read and set through `js.get` and
/// `js.set`, which keep them beside the list.
struct ArrayFields {
    arrays: HashSet<String>,
    fielded: HashSet<String>,
}

impl ArrayFields {
    fn name_of(e: &Expr) -> Option<String> {
        match e.unwrap_parens() {
            Expr::Ident(i) => Some(i.sym.to_string()),
            Expr::Member(m) => match &m.prop {
                MemberProp::Ident(p) => Some(p.sym.to_string()),
                _ => None,
            },
            _ => None,
        }
    }

    fn gather(script: &Script) {
        use swc_core::ecma::visit::VisitWith;
        let mut f = ArrayFields { arrays: HashSet::new(), fielded: HashSet::new() };
        script.visit_with(&mut f);
        let both: Vec<String> = f.arrays.intersection(&f.fielded).cloned().collect();
        ARRAY_FIELDS.with(|a| a.borrow_mut().extend(both));
    }

    /// Whether `obj.prop` is a named field of such an array.
    fn holds(obj: &Expr, prop: &MemberProp) -> bool {
        let MemberProp::Ident(p) = prop else { return false };
        if &*p.sym == "length" {
            return false;
        }
        Self::name_of(obj).is_some_and(|n| ARRAY_FIELDS.with(|a| a.borrow().contains(&n)))
    }
}

impl swc_core::ecma::visit::Visit for ArrayFields {
    fn visit_assign_expr(&mut self, a: &AssignExpr) {
        use swc_core::ecma::visit::VisitWith;
        if let AssignTarget::Simple(t) = &a.left {
            let target = match t {
                SimpleAssignTarget::Ident(i) => Some(i.id.sym.to_string()),
                SimpleAssignTarget::Member(m) => Self::name_of(&Expr::Member(m.clone())),
                _ => None,
            };
            if let (Some(n), Expr::Array(_)) = (&target, a.right.unwrap_parens()) {
                self.arrays.insert(n.clone());
            }
            if let SimpleAssignTarget::Member(m) = t {
                if matches!(&m.prop, MemberProp::Ident(p) if &*p.sym != "length") {
                    if let Some(n) = Self::name_of(&m.obj) {
                        self.fielded.insert(n);
                    }
                }
            }
        }
        a.visit_children_with(self);
    }

    fn visit_var_declarator(&mut self, d: &VarDeclarator) {
        use swc_core::ecma::visit::VisitWith;
        if let (Pat::Ident(i), Some(init)) = (&d.name, &d.init) {
            if matches!(init.unwrap_parens(), Expr::Array(_)) {
                self.arrays.insert(i.id.sym.to_string());
            }
        }
        d.visit_children_with(self);
    }
}

thread_local! {
    /// The async parts the last port left out (`file:line: what`), for its report.
    static LEFT_OUT_ASYNC: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// An async function or arrow, and a call of `Promise.resolve`, `reject`,
/// `all` and the like: ported as a call that throws, saying so, so the rest
/// of the package (marked's synchronous parse, say) ports and runs exactly.
/// A generator is left as it is (and refused).
struct AsyncLeftOut {
    cm: Arc<SourceMap>,
    label: String,
    places: Vec<String>,
}

impl AsyncLeftOut {
    fn throwing(&mut self, span: Span, what: &str) -> Expr {
        let line = self.cm.lookup_char_pos(span.lo).line;
        let text = format!("{} ({}:{})", what, self.label, line);
        self.places.push(format!("{}:{}: {}", self.label, line, what));
        Expr::Call(CallExpr {
            span,
            callee: Callee::Expr(Box::new(Expr::Ident(Ident::new_no_ctxt(ASYNC_STUB.into(), span)))),
            args: vec![ExprOrSpread { spread: None, expr: Box::new(Expr::Lit(Lit::Str(Str { span, value: text.into(), raw: None }))) }],
            ..Default::default()
        })
    }

    fn body(&mut self, span: Span, what: &str) -> BlockStmt {
        let call = self.throwing(span, what);
        BlockStmt { span, stmts: vec![Stmt::Return(ReturnStmt { span, arg: Some(Box::new(call)) })], ..Default::default() }
    }
}

impl swc_core::ecma::visit::VisitMut for AsyncLeftOut {
    fn visit_mut_function(&mut self, f: &mut Function) {
        if f.is_async && !f.is_generator {
            f.is_async = false;
            f.body = Some(self.body(f.span, "an async function"));
            return;
        }
        use swc_core::ecma::visit::VisitMutWith;
        f.visit_mut_children_with(self);
    }

    fn visit_mut_arrow_expr(&mut self, a: &mut ArrowExpr) {
        if a.is_async && !a.is_generator {
            a.is_async = false;
            a.body = Box::new(BlockStmtOrExpr::BlockStmt(self.body(a.span, "an async function")));
            return;
        }
        use swc_core::ecma::visit::VisitMutWith;
        a.visit_mut_children_with(self);
    }

    fn visit_mut_expr(&mut self, e: &mut Expr) {
        if let Expr::Call(c) = e {
            if let Callee::Expr(callee) = &c.callee {
                if let Expr::Member(m) = &**callee {
                    if let (Expr::Ident(o), MemberProp::Ident(p)) = (&*m.obj, &m.prop) {
                        if &*o.sym == "Promise" && matches!(&*p.sym, "resolve" | "reject" | "all" | "allSettled" | "race" | "any") {
                            let what = format!("Promise.{}", p.sym);
                            *e = self.throwing(c.span, &what);
                            return;
                        }
                    }
                }
            }
        }
        use swc_core::ecma::visit::VisitMutWith;
        e.visit_mut_children_with(self);
    }
}

/// A test whose `||`, `&&`, `??` or `?:` has a change (or a call before `?.`)
/// in the part that might not run, as the statements it means:
/// `if ((cap = a()) || (cap = b())) S` is `let t = (cap = a()); if (!t) { t =
/// (cap = b()) } if (t) S`. A `while`'s test runs at the top of each turn
/// (`while (true) { ...; if (!t) break; body }`), and a declaration's value
/// before it. `(c ? f : g)(x)` (x worked out without a change) is `c ? f(x) :
/// g(x)`. What else the porter reads as it was is left as it was.
struct ShortCircuits(usize);

impl ShortCircuits {
    /// Something that changes a value, or calls before a `?.`.
    fn effect(e: &Expr) -> bool {
        use swc_core::ecma::visit::{Visit, VisitWith};
        struct Find(bool);
        impl Visit for Find {
            fn visit_opt_chain_expr(&mut self, o: &OptChainExpr) {
                let mut tests = Vec::new();
                without_optional(o, &mut tests);
                if !tests.iter().all(pure) {
                    self.0 = true;
                }
                o.visit_children_with(self);
            }
            fn visit_function(&mut self, _: &Function) {}
            fn visit_arrow_expr(&mut self, _: &ArrowExpr) {}
        }
        let mut f = Find(false);
        e.visit_with(&mut f);
        f.0 || changes_something(e)
    }

    /// Whether a test has such a part.
    fn needs(e: &Expr) -> bool {
        match e.unwrap_parens() {
            Expr::Bin(b) if matches!(b.op, BinaryOp::LogicalAnd | BinaryOp::LogicalOr | BinaryOp::NullishCoalescing) => Self::effect(&b.right) || Self::needs(&b.left),
            Expr::Bin(b) => Self::needs(&b.left) || (!Self::effect(&b.left) && Self::needs(&b.right)),
            Expr::Unary(u) if u.op == UnaryOp::Bang => Self::needs(&u.arg),
            Expr::Cond(c) => Self::effect(&c.cons) || Self::effect(&c.alt) || Self::needs(&c.test),
            _ => false,
        }
    }

    fn name(&mut self, span: swc_core::common::Span) -> Ident {
        self.0 += 1;
        Ident::new_no_ctxt(format!("__test{}", self.0).into(), span)
    }

    fn assign(t: &Ident, v: Expr) -> Stmt {
        let span = t.span;
        Stmt::Expr(ExprStmt {
            span,
            expr: Box::new(Expr::Assign(AssignExpr { span, op: AssignOp::Assign, left: AssignTarget::Simple(SimpleAssignTarget::Ident(t.clone().into())), right: Box::new(v) })),
        })
    }

    fn declare(t: &Ident, v: Option<Expr>) -> Stmt {
        let span = t.span;
        Stmt::Decl(Decl::Var(Box::new(VarDecl {
            span,
            ctxt: Default::default(),
            kind: VarDeclKind::Let,
            declare: false,
            decls: vec![VarDeclarator { span, name: Pat::Ident(t.clone().into()), init: v.map(Box::new), definite: false }],
        })))
    }

    fn block(stmts: Vec<Stmt>, span: swc_core::common::Span) -> Box<Stmt> {
        Box::new(Stmt::Block(BlockStmt { span, ctxt: Default::default(), stmts }))
    }

    /// The statements that work `e` out, into `out`, and what then stands for it.
    fn lower(&mut self, e: &Expr, out: &mut Vec<Stmt>) -> Expr {
        if !Self::needs(e) {
            return e.clone();
        }
        let span = e.span();
        match e.unwrap_parens() {
            Expr::Bin(b) if matches!(b.op, BinaryOp::LogicalAnd | BinaryOp::LogicalOr | BinaryOp::NullishCoalescing) => {
                let left = self.lower(&b.left, out);
                if !Self::effect(&b.right) {
                    return Expr::Bin(BinExpr { span, op: b.op, left: Box::new(left), right: b.right.clone() });
                }
                let t = self.name(span);
                out.push(Self::declare(&t, Some(left)));
                let mut inner = Vec::new();
                let right = self.lower(&b.right, &mut inner);
                inner.push(Self::assign(&t, right));
                let read = Box::new(Expr::Ident(t.clone()));
                let test = match b.op {
                    BinaryOp::LogicalAnd => read,
                    BinaryOp::LogicalOr => Box::new(Expr::Unary(UnaryExpr { span, op: UnaryOp::Bang, arg: read })),
                    _ => Box::new(Expr::Bin(BinExpr { span, op: BinaryOp::EqEq, left: read, right: Box::new(Expr::Lit(Lit::Null(Null { span }))) })),
                };
                out.push(Stmt::If(IfStmt { span, test, cons: Self::block(inner, span), alt: None }));
                Expr::Ident(t)
            }
            Expr::Bin(b) => {
                let left = self.lower(&b.left, out);
                let right = self.lower(&b.right, out);
                Expr::Bin(BinExpr { span, op: b.op, left: Box::new(left), right: Box::new(right) })
            }
            Expr::Unary(u) => {
                let arg = self.lower(&u.arg, out);
                Expr::Unary(UnaryExpr { span, op: u.op, arg: Box::new(arg) })
            }
            Expr::Cond(c) => {
                let test = self.lower(&c.test, out);
                let t = self.name(span);
                out.push(Self::declare(&t, None));
                let mut yes = Vec::new();
                let v = self.lower(&c.cons, &mut yes);
                yes.push(Self::assign(&t, v));
                let mut no = Vec::new();
                let v = self.lower(&c.alt, &mut no);
                no.push(Self::assign(&t, v));
                out.push(Stmt::If(IfStmt { span, test: Box::new(test), cons: Self::block(yes, span), alt: Some(Self::block(no, span)) }));
                Expr::Ident(t)
            }
            _ => e.clone(),
        }
    }
}

impl swc_core::ecma::visit::VisitMut for ShortCircuits {
    fn visit_mut_function(&mut self, f: &mut Function) {
        use swc_core::ecma::visit::VisitMutWith;
        f.visit_mut_children_with(self);
    }

    fn visit_mut_expr(&mut self, e: &mut Expr) {
        use swc_core::ecma::visit::VisitMutWith;
        e.visit_mut_children_with(self);
        // `(c ? f : g)(x)`: the call in each branch.
        if let Expr::Call(call) = e {
            if let Callee::Expr(f) = &call.callee {
                if let Expr::Cond(c) = f.unwrap_parens() {
                    if pure(&c.cons) && pure(&c.alt) && call.args.iter().all(|a| a.spread.is_none() && pure(&a.expr)) {
                        let with = |callee: &Expr| Box::new(Expr::Call(CallExpr { span: call.span, ctxt: call.ctxt, callee: Callee::Expr(Box::new(callee.clone())), args: call.args.clone(), type_args: None }));
                        *e = Expr::Cond(CondExpr { span: c.span, test: c.test.clone(), cons: with(&c.cons), alt: with(&c.alt) });
                    }
                }
            }
        }
    }

    fn visit_mut_stmt(&mut self, s: &mut Stmt) {
        use swc_core::ecma::visit::VisitMutWith;
        s.visit_mut_children_with(self);
        match s {
            Stmt::If(i) if Self::needs(&i.test) => {
                let mut pre = Vec::new();
                let test = self.lower(&i.test, &mut pre);
                i.test = Box::new(test);
                pre.push(Stmt::If(i.clone()));
                *s = Stmt::Block(BlockStmt { span: i.span, ctxt: Default::default(), stmts: pre });
            }
            Stmt::While(w) if Self::needs(&w.test) => {
                let span = w.span;
                let mut pre = Vec::new();
                let test = self.lower(&w.test, &mut pre);
                pre.push(Stmt::If(IfStmt {
                    span,
                    test: Box::new(Expr::Unary(UnaryExpr { span, op: UnaryOp::Bang, arg: Box::new(Expr::Paren(ParenExpr { span, expr: Box::new(test) })) })),
                    cons: Box::new(Stmt::Break(BreakStmt { span, label: None })),
                    alt: None,
                }));
                pre.push((*w.body).clone());
                w.test = Box::new(Expr::Lit(Lit::Bool(Bool { span, value: true })));
                w.body = Self::block(pre, span);
            }
            _ => {}
        }
    }

    fn visit_mut_stmts(&mut self, stmts: &mut Vec<Stmt>) {
        use swc_core::ecma::visit::VisitMutWith;
        let mut out = Vec::with_capacity(stmts.len());
        for mut s in std::mem::take(stmts) {
            s.visit_mut_with(self);
            // `const x = c ? (a ??= b) : d`: worked out before it.
            if let Stmt::Decl(Decl::Var(v)) = &mut s {
                // (One name only: a later one's value may read an earlier one.)
                let one = if v.decls.len() == 1 { 1 } else { 0 };
                for d in v.decls.iter_mut().take(one) {
                    if let Some(init) = d.init.as_deref() {
                        if Self::needs(init) {
                            let value = self.lower(init, &mut out);
                            d.init = Some(Box::new(value));
                        }
                    }
                }
            }
            out.push(s);
        }
        *stmts = out;
    }
}

/// A class's `#name` (a field or a method, and `this.#name`) as a property
/// of its own, `__private_name`, which nothing outside the class names.
struct PrivateNames;

impl PrivateNames {
    fn key(n: &PrivateName, span: swc_core::common::Span) -> IdentName {
        IdentName::new(format!("__private_{}", n.name).into(), span)
    }
}

impl swc_core::ecma::visit::VisitMut for PrivateNames {
    fn visit_mut_class_member(&mut self, m: &mut ClassMember) {
        use swc_core::ecma::visit::VisitMutWith;
        m.visit_mut_children_with(self);
        match m {
            ClassMember::PrivateProp(p) => {
                *m = ClassMember::ClassProp(ClassProp {
                    span: p.span,
                    key: PropName::Ident(Self::key(&p.key, p.span)),
                    value: p.value.take(),
                    type_ann: None,
                    is_static: p.is_static,
                    decorators: Vec::new(),
                    accessibility: None,
                    is_abstract: false,
                    is_optional: false,
                    is_override: false,
                    readonly: false,
                    declare: false,
                    definite: false,
                });
            }
            ClassMember::PrivateMethod(p) => {
                *m = ClassMember::Method(ClassMethod {
                    span: p.span,
                    key: PropName::Ident(Self::key(&p.key, p.span)),
                    function: p.function.clone(),
                    kind: p.kind,
                    is_static: p.is_static,
                    accessibility: None,
                    is_abstract: false,
                    is_optional: false,
                    is_override: false,
                });
            }
            _ => {}
        }
    }

    fn visit_mut_member_prop(&mut self, p: &mut MemberProp) {
        if let MemberProp::PrivateName(n) = p {
            *p = MemberProp::Ident(Self::key(n, n.span));
        }
    }
}

/// `x ??= v`, `x ||= v`, `x &&= v` as the `if` they mean: `if (x == null) x = v`
/// (v worked out only then). One whose value is used as a declaration's
/// (`const last = frame.last ??= f()`) is that `if`, then the declaration
/// reading `frame.last`. Elsewhere it stays, and isn't ported.
/// Statements that mean nothing in a port, anywhere: `F.prototype =
/// Object.create(null)` (instances that inherit nothing, which a ported record
/// already is) and `f.default = f` (the function as its own default export,
/// for ES module code; the port's module is that already).
struct EmptyPrototypes;

impl swc_core::ecma::visit::VisitMut for EmptyPrototypes {
    fn visit_mut_stmts(&mut self, stmts: &mut Vec<Stmt>) {
        use swc_core::ecma::visit::VisitMutWith;
        stmts.retain(|s| {
            let Stmt::Expr(ExprStmt { expr, .. }) = s else { return true };
            let Expr::Assign(a) = expr.unwrap_parens() else { return true };
            if a.op != AssignOp::Assign {
                return true;
            }
            let AssignTarget::Simple(SimpleAssignTarget::Member(m)) = &a.left else { return true };
            if let (Some(obj), MemberProp::Ident(p), Some(value)) = (m.obj.as_ident(), &m.prop, a.right.unwrap_parens().as_ident()) {
                if &*p.sym == "default" && obj.sym == value.sym {
                    return false;
                }
            }
            if !matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "prototype") || m.obj.as_ident().is_none() {
                return true;
            }
            let Expr::Call(c) = a.right.unwrap_parens() else { return true };
            let Callee::Expr(callee) = &c.callee else { return true };
            let creates = matches!(callee.unwrap_parens(), Expr::Member(cm) if cm.obj.as_ident().is_some_and(|o| &*o.sym == "Object") && matches!(&cm.prop, MemberProp::Ident(p) if &*p.sym == "create"));
            let of_null = c.args.len() == 1 && c.args[0].spread.is_none() && matches!(c.args[0].expr.unwrap_parens(), Expr::Lit(Lit::Null(_)));
            !(creates && of_null)
        });
        stmts.visit_mut_children_with(self);
    }
}

struct LogicalAssigns;

impl LogicalAssigns {
    /// `x ??= v` (x a name or a member of names): the `if` statement.
    fn as_if(a: &AssignExpr) -> Option<(Stmt, Expr)> {
        let test_op = match a.op {
            AssignOp::NullishAssign | AssignOp::OrAssign | AssignOp::AndAssign => a.op,
            _ => return None,
        };
        let target: Expr = match &a.left {
            AssignTarget::Simple(SimpleAssignTarget::Ident(i)) => Expr::Ident(i.id.clone()),
            AssignTarget::Simple(SimpleAssignTarget::Member(m)) if pure(&m.obj) && !matches!(&m.prop, MemberProp::Computed(c) if !pure(&c.expr)) => Expr::Member(m.clone()),
            _ => return None,
        };
        let span = a.span;
        let test = match test_op {
            AssignOp::NullishAssign => Expr::Bin(BinExpr { span, op: BinaryOp::EqEq, left: Box::new(target.clone()), right: Box::new(Expr::Lit(Lit::Null(Null { span }))) }),
            AssignOp::OrAssign => Expr::Unary(UnaryExpr { span, op: UnaryOp::Bang, arg: Box::new(target.clone()) }),
            _ => target.clone(),
        };
        let assign = Expr::Assign(AssignExpr { span, op: AssignOp::Assign, left: a.left.clone(), right: a.right.clone() });
        let then = Stmt::Expr(ExprStmt { span, expr: Box::new(assign) });
        Some((Stmt::If(IfStmt { span, test: Box::new(test), cons: Box::new(then), alt: None }), target))
    }
}

impl swc_core::ecma::visit::VisitMut for LogicalAssigns {
    fn visit_mut_stmts(&mut self, stmts: &mut Vec<Stmt>) {
        use swc_core::ecma::visit::VisitMutWith;
        let mut out = Vec::with_capacity(stmts.len());
        for mut s in std::mem::take(stmts) {
            s.visit_mut_with(self);
            match &mut s {
                Stmt::Expr(ExprStmt { expr, .. }) => {
                    if let Expr::Assign(a) = &**expr {
                        if let Some((stmt, _)) = Self::as_if(a) {
                            out.push(stmt);
                            continue;
                        }
                    }
                }
                Stmt::Decl(Decl::Var(v)) if v.decls.len() == 1 => {
                    if let Some(Expr::Assign(a)) = v.decls[0].init.as_deref().map(Expr::unwrap_parens) {
                        if let Some((stmt, target)) = Self::as_if(a) {
                            out.push(stmt);
                            v.decls[0].init = Some(Box::new(target));
                        }
                    }
                }
                _ => {}
            }
            out.push(s);
        }
        *stmts = out;
    }

    fn visit_mut_module_items(&mut self, items: &mut Vec<ModuleItem>) {
        use swc_core::ecma::visit::VisitMutWith;
        items.visit_mut_children_with(self);
    }
}

/// An ES module as CommonJS, keeping every line where it was (so problems
/// are reported at the module's own lines): `import x from './y.js'` is
/// `var x = require('./y.js')`, `import { a, b as c }` takes them out
/// (`var { a, b: c } = require(...)`), `export function f` is followed by
/// `module.exports.f = f`, and `export default` is `module.exports =`.
/// None when the file has no `import` or `export` (a CommonJS file).
fn esm_to_cjs(source: &str, label: &str) -> Result<Option<String>> {
    if !(source.contains("export") || source.contains("import")) {
        return Ok(None);
    }
    let cm: Arc<SourceMap> = Default::default();
    let fm = cm.new_source_file(FileName::Custom(label.to_string()).into(), source.to_string());
    let mut parser = Parser::new(Syntax::Es(EsSyntax::default()), StringInput::from(&*fm), None);
    let module = match parser.parse_module() {
        Ok(m) => m,
        // TypeScript is a module: say why it doesn't parse once its types are out.
        Err(e) if super::strip_types::is_typescript(label) => {
            let line = cm.lookup_char_pos(e.span().lo).line;
            return Err(CompileError::new(format!("{}:{}: this doesn't parse once its types are taken out: {}", label, line, e.kind().msg())));
        }
        Err(_) => return Ok(None),
    };
    let has_esm = module.body.iter().any(|i| matches!(i, ModuleItem::ModuleDecl(_)));
    if !has_esm {
        return Ok(None);
    }
    let base = fm.start_pos.0;
    let at = |p: swc_core::common::BytePos| (p.0 - base) as usize;
    let text = |s: Span| &source[at(s.lo)..at(s.hi)];
    let fail = |s: Span, what: &str| {
        let line = cm.lookup_char_pos(s.lo).line;
        CompileError::new(format!("{}:{}: {} isn't supported yet", label, line, what))
    };
    // Replacements: (from, to, new text), in order.
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    // Each name a declaration gives, for `module.exports.name = name`.
    fn declared(d: &Decl) -> Vec<String> {
        match d {
            Decl::Fn(f) => vec![f.ident.sym.to_string()],
            Decl::Class(c) => vec![c.ident.sym.to_string()],
            Decl::Var(v) => v.decls.iter().filter_map(|d| match &d.name {
                Pat::Ident(i) => Some(i.id.sym.to_string()),
                _ => None,
            }).collect(),
            _ => vec![],
        }
    }
    let quote = |s: &Str| format!("{:?}", s.value.to_string_lossy());
    let lines_of = |s: &str| "\n".repeat(s.matches('\n').count());
    for item in &module.body {
        let ModuleItem::ModuleDecl(decl) = item else { continue };
        match decl {
            ModuleDecl::Import(i) => {
                if i.type_only {
                    edits.push((at(i.span.lo), at(i.span.hi), lines_of(text(i.span))));
                    continue;
                }
                let mut parts = Vec::new();
                let mut named = Vec::new();
                for spec in &i.specifiers {
                    match spec {
                        ImportSpecifier::Default(d) => parts.push(format!("var {} = require({});", d.local.sym, quote(&i.src))),
                        ImportSpecifier::Namespace(n) => parts.push(format!("var {} = require({});", n.local.sym, quote(&i.src))),
                        ImportSpecifier::Named(n) => {
                            let local = n.local.sym.to_string();
                            match &n.imported {
                                Some(ModuleExportName::Ident(x)) if *x.sym != *local => named.push(format!("{}: {}", x.sym, local)),
                                Some(ModuleExportName::Str(x)) => named.push(format!("{:?}: {}", x.value.to_string_lossy(), local)),
                                _ => named.push(local),
                            }
                        }
                    }
                }
                if !named.is_empty() {
                    parts.push(format!("var {{ {} }} = require({});", named.join(", "), quote(&i.src)));
                }
                if parts.is_empty() {
                    // `import './side-effect.js'`
                    parts.push(format!("require({});", quote(&i.src)));
                }
                edits.push((at(i.span.lo), at(i.span.hi), parts.join(" ") + lines_of(text(i.span)).as_str()));
            }
            ModuleDecl::ExportDecl(e) => {
                let names = declared(&e.decl);
                if names.is_empty() {
                    return Err(fail(e.span, "exporting a pattern or a type"));
                }
                // `export ` goes; the names are exported after it.
                edits.push((at(e.span.lo), at(e.decl.span().lo), String::new()));
                let after: Vec<String> = names.iter().map(|n| format!("module.exports.{} = {};", n, n)).collect();
                // A `;` first: `export let a = 1` may have none of its own.
                edits.push((at(e.span.hi), at(e.span.hi), format!("; {}", after.join(" "))));
            }
            ModuleDecl::ExportDefaultDecl(e) => match &e.decl {
                DefaultDecl::Fn(f) => {
                    // `export default function f() {}` is the function, exported.
                    edits.push((at(e.span.lo), at(f.function.span.lo).min(at(e.span.hi)), "module.exports = ".into()));
                    let _ = f;
                }
                DefaultDecl::Class(_) => edits.push((at(e.span.lo), at(e.span.lo) + text(e.span).find("class").unwrap_or(0), "module.exports = ".into())),
                _ => return Err(fail(e.span, "a default export of a type")),
            },
            ModuleDecl::ExportDefaultExpr(e) => {
                edits.push((at(e.span.lo), at(e.expr.span().lo), "module.exports = ".into()));
                if !text(e.span).trim_end().ends_with(';') {
                    edits.push((at(e.span.hi), at(e.span.hi), ";".into()));
                }
            }
            ModuleDecl::ExportNamed(e) if e.src.is_none() && !e.type_only => {
                let mut out = Vec::new();
                for spec in &e.specifiers {
                    let ExportSpecifier::Named(n) = spec else { return Err(fail(e.span, "this kind of export")) };
                    let name = |x: &ModuleExportName| match x {
                        ModuleExportName::Ident(i) => i.sym.to_string(),
                        ModuleExportName::Str(s) => s.value.to_string_lossy().to_string(),
                    };
                    let local = name(&n.orig);
                    let exported = n.exported.as_ref().map(name).unwrap_or_else(|| local.clone());
                    out.push(if exported == "default" { format!("module.exports = {};", local) } else { format!("module.exports.{} = {};", exported, local) });
                }
                edits.push((at(e.span.lo), at(e.span.hi), out.join(" ") + lines_of(text(e.span)).as_str()));
            }
            ModuleDecl::ExportNamed(e) if e.type_only => edits.push((at(e.span.lo), at(e.span.hi), lines_of(text(e.span)))),
            // `export { a as b, c } from './x.js'`: another module's names, passed on.
            ModuleDecl::ExportNamed(e) => {
                let src = e.src.as_ref().expect("an export with a source");
                let mut out = vec![format!("var __reexport{} = require({});", edits.len(), quote(src))];
                let from = format!("__reexport{}", edits.len());
                for spec in &e.specifiers {
                    let name = |x: &ModuleExportName| match x {
                        ModuleExportName::Ident(i) => i.sym.to_string(),
                        ModuleExportName::Str(s) => s.value.to_string_lossy().to_string(),
                    };
                    match spec {
                        ExportSpecifier::Named(n) => {
                            let orig = name(&n.orig);
                            let exported = n.exported.as_ref().map(name).unwrap_or_else(|| orig.clone());
                            // (The default is what `import x from` gives: the module's own value.)
                            let value = if orig == "default" { from.clone() } else { format!("{}.{}", from, orig) };
                            out.push(if exported == "default" { format!("module.exports = {};", value) } else { format!("module.exports.{} = {};", exported, value) });
                        }
                        ExportSpecifier::Namespace(n) => out.push(format!("module.exports.{} = {};", name(&n.name), from)),
                        ExportSpecifier::Default(_) => return Err(fail(e.span, "this kind of export")),
                    }
                }
                edits.push((at(e.span.lo), at(e.span.hi), out.join(" ") + lines_of(text(e.span)).as_str()));
            }
            ModuleDecl::ExportAll(e) if e.type_only => edits.push((at(e.span.lo), at(e.span.hi), lines_of(text(e.span)))),
            // `export * from './x.js'`: every name of another module, passed
            // on, as TypeScript writes it in CommonJS (star_exports takes it).
            ModuleDecl::ExportAll(e) => {
                let m = format!("__star{}", edits.len());
                edits.push((
                    at(e.span.lo),
                    at(e.span.hi),
                    format!(
                        "var {m} = require({src}); Object.keys({m}).forEach(function (key) {{ if (key === \"default\") return; Object.defineProperty(exports, key, {{ enumerable: true, get: function () {{ return {m}[key]; }} }}); }});{lines}",
                        m = m,
                        src = quote(&e.src),
                        lines = lines_of(text(e.span))
                    ),
                ));
            }
            other => return Err(fail(other.span(), "this kind of import or export")),
        }
    }
    edits.sort_by_key(|e| (e.0, e.1));
    let mut out = String::with_capacity(source.len());
    let mut pos = 0;
    for (from, to, with) in edits {
        if from < pos {
            continue;
        }
        out.push_str(&source[pos..from]);
        out.push_str(&with);
        pos = to;
    }
    out.push_str(&source[pos..]);
    Ok(Some(out))
}

/// `const f = (a, b) => ...` at a module's top is `function f(a, b) {...}`:
/// there an arrow has no `this` or `arguments` of its own to differ by.
/// The shapes packages wrap themselves in, made plain CommonJS first, so the
/// port reads only that one:
/// - UMD: `(function (root, factory) { ...module.exports = factory()... })(this, function () { ...; return X })`
///   becomes the factory's body with `module.exports = X`;
/// - an IIFE, `(function () { ... }())`, becomes its body, and in it
///   `if (typeof module !== 'undefined' && module.exports) { A } else { B }`
///   becomes A (the browser's and AMD's ways are left out);
/// - `module.exports = e, module.exports.clsx = e` becomes two statements;
/// - `module.exports = { parse, stringify: encode }` becomes one named export each.
/// Whether a JavaScript file of the package (not its tests or dependencies)
/// says `class B extends A`.
fn package_inherits(dir: &Path) -> bool {
    fn walk(dir: &Path, depth: usize) -> bool {
        let Ok(entries) = std::fs::read_dir(dir) else { return false };
        for e in entries.flatten() {
            let path = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if path.is_dir() {
                if depth < 8 && !matches!(name.as_str(), "node_modules" | "test" | "tests" | "__tests__" | ".git") && walk(&path, depth + 1) {
                    return true;
                }
            } else if (name.ends_with(".js") || name.ends_with(".cjs") || name.ends_with(".mjs")) && std::fs::read_to_string(&path).is_ok_and(|t| says_extends(&t)) {
                return true;
            }
        }
        false
    }
    walk(dir, 0)
}

/// `class B extends`, or `B.prototype = Object.create(A.prototype)`, in a file's text.
fn says_extends(text: &str) -> bool {
    if text.contains(".prototype = Object.create(") {
        return true;
    }
    let mut rest = text;
    while let Some(at) = rest.find("class ") {
        let after = &rest[at + 6..];
        let name_end = after.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$')).unwrap_or(after.len());
        if name_end > 0 && after[name_end..].trim_start().starts_with("extends ") {
            return true;
        }
        rest = after;
    }
    false
}

/// `export * from './x'`, as TypeScript and Babel write it in CommonJS:
/// `var _i = require('./x'); Object.keys(_i).forEach(function (key) { ...
/// Object.defineProperty(exports, key, { get: function () { return _i[key] } }) })`.
/// The loops go; the names they export everything of come back.
fn star_exports(script: &mut Script) -> Vec<String> {
    fn of(s: &Stmt) -> Option<String> {
        let Stmt::Expr(ExprStmt { expr, .. }) = s else { return None };
        let Expr::Call(c) = &**expr else { return None };
        let Callee::Expr(f) = &c.callee else { return None };
        let Expr::Member(each) = &**f else { return None };
        if !matches!(&each.prop, MemberProp::Ident(p) if &*p.sym == "forEach") || c.args.len() != 1 {
            return None;
        }
        let Expr::Call(keys) = &*each.obj else { return None };
        let Callee::Expr(k) = &keys.callee else { return None };
        let is_keys = matches!(&**k, Expr::Member(m) if matches!(&*m.obj, Expr::Ident(o) if &*o.sym == "Object") && matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "keys"));
        let Some(Expr::Ident(module)) = keys.args.first().map(|a| &*a.expr) else { return None };
        // The loop defines each key on `exports`, read from the module.
        let Expr::Fn(f) = &*c.args[0].expr else { return None };
        let body = f.function.body.as_ref()?;
        let defines = body.stmts.iter().any(|s| {
            let Stmt::Expr(ExprStmt { expr, .. }) = s else { return false };
            let Expr::Call(d) = &**expr else { return false };
            matches!(&d.callee, Callee::Expr(e) if matches!(&**e, Expr::Member(m) if matches!(&*m.obj, Expr::Ident(o) if &*o.sym == "Object") && matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "defineProperty")))
                && matches!(d.args.first().map(|a| &*a.expr), Some(Expr::Ident(e)) if &*e.sym == "exports")
        });
        (is_keys && defines).then(|| module.sym.to_string())
    }
    let mut found = Vec::new();
    script.body.retain(|s| match of(s) {
        Some(m) => {
            found.push(m);
            false
        }
        None => true,
    });
    found
}

/// What TypeScript and Babel write when they compile a module to CommonJS,
/// as it was written: `exports.a = exports.b = void 0;` (names declared
/// before they're set) goes, and `(0, m.f)(a)` (calling f without `this`)
/// is `m.f(a)`.
fn compiled_commonjs(script: &mut Script) {
    use swc_core::ecma::visit::{VisitMut, VisitMutWith};
    compiled_defaults(script);
    exported_classes(script);
    let is_exports_member = |e: &Expr| matches!(e, Expr::Member(m) if matches!(&*m.obj, Expr::Ident(i) if &*i.sym == "exports") && matches!(m.prop, MemberProp::Ident(_)));
    // `exports.a = exports.b = void 0`: every target an export, the value `void 0`.
    fn declares_only(e: &Expr, is_export: &dyn Fn(&Expr) -> bool) -> bool {
        match e.unwrap_parens() {
            Expr::Assign(a) if a.op == AssignOp::Assign => {
                let AssignTarget::Simple(SimpleAssignTarget::Member(m)) = &a.left else { return false };
                is_export(&Expr::Member(m.clone())) && (matches!(&*a.right, Expr::Unary(u) if u.op == UnaryOp::Void) || declares_only(&a.right, is_export))
            }
            _ => false,
        }
    }
    // `Object.defineProperty(exports, "k", { enumerable: true, get: function () { return E } })`
    // (`export { k } from './x'`): `exports.k = E`, once the module's requires
    // have run (the getter is read later).
    fn getter_export(s: &Stmt) -> Option<Stmt> {
        let Stmt::Expr(ExprStmt { expr, span }) = s else { return None };
        let Expr::Call(c) = &**expr else { return None };
        let Callee::Expr(f) = &c.callee else { return None };
        let is_define = matches!(&**f, Expr::Member(m) if matches!(&*m.obj, Expr::Ident(o) if &*o.sym == "Object") && matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "defineProperty"));
        let [target, key, desc] = c.args.as_slice() else { return None };
        if !is_define || !matches!(&*target.expr, Expr::Ident(e) if &*e.sym == "exports") {
            return None;
        }
        let Expr::Lit(Lit::Str(key)) = &*key.expr else { return None };
        let Expr::Object(o) = &*desc.expr else { return None };
        let mut got = None;
        for p in &o.props {
            let PropOrSpread::Prop(p) = p else { return None };
            match &**p {
                Prop::KeyValue(kv) if matches!(&kv.key, PropName::Ident(k) if &*k.sym == "enumerable") => {}
                Prop::KeyValue(kv) if matches!(&kv.key, PropName::Ident(k) if &*k.sym == "get") => {
                    let Expr::Fn(g) = &*kv.value else { return None };
                    let [Stmt::Return(ReturnStmt { arg: Some(e), .. })] = g.function.body.as_ref()?.stmts.as_slice() else { return None };
                    got = Some(e.clone());
                }
                Prop::Method(m) if matches!(&m.key, PropName::Ident(k) if &*k.sym == "get") => {
                    let [Stmt::Return(ReturnStmt { arg: Some(e), .. })] = m.function.body.as_ref()?.stmts.as_slice() else { return None };
                    got = Some(e.clone());
                }
                _ => return None,
            }
        }
        let target = MemberExpr {
            span: *span,
            obj: Box::new(Expr::Ident(Ident::new_no_ctxt("exports".into(), *span))),
            prop: MemberProp::Ident(IdentName::new(key.value.to_string_lossy().into_owned().into(), *span)),
        };
        Some(Stmt::Expr(ExprStmt { span: *span, expr: Box::new(Expr::Assign(AssignExpr { span: *span, op: AssignOp::Assign, left: AssignTarget::Simple(SimpleAssignTarget::Member(target)), right: got? })) }))
    }
    let mut body = Vec::new();
    let mut later = Vec::new();
    for s in std::mem::take(&mut script.body) {
        if let Some(set) = getter_export(&s) {
            later.push(set);
            continue;
        }
        if let Stmt::Expr(ExprStmt { expr, .. }) = &s {
            if declares_only(expr, &is_exports_member) {
                continue;
            }
            // `exports.format = exports.formatDate = format`: each name its own export.
            let mut targets = Vec::new();
            let mut e = expr.unwrap_parens();
            while let Expr::Assign(a) = e {
                let AssignTarget::Simple(SimpleAssignTarget::Member(m)) = &a.left else { break };
                if a.op != AssignOp::Assign || !is_exports_member(&Expr::Member(m.clone())) {
                    break;
                }
                targets.push((a.span, a.left.clone()));
                e = a.right.unwrap_parens();
            }
            if targets.len() > 1 && matches!(e, Expr::Ident(_)) {
                for (span, left) in targets.into_iter().rev() {
                    body.push(Stmt::Expr(ExprStmt { span, expr: Box::new(Expr::Assign(AssignExpr { span, op: AssignOp::Assign, left, right: Box::new(e.clone()) })) }));
                }
                continue;
            }
        }
        body.push(s);
    }
    body.extend(later);
    script.body = body;
    // `Math.trunc` as a value: `(x) => Math.trunc(x)`; `Math[k]`: the one
    // named k (`k === "floor" ? (x) => Math.floor(x) : ...`), for the Math
    // functions of one number that port.
    const ONE_NUMBER: &[&str] = &[
        "abs", "acos", "asin", "atan", "ceil", "clz32", "cos", "exp", "floor", "log", "log10", "log2", "round", "sign", "sin", "sqrt", "tan", "trunc",
    ];
    fn math_function(name: &str, span: Span) -> Expr {
        let x = Ident::new_no_ctxt("x".into(), span);
        let f = MemberExpr { span, obj: Box::new(Expr::Ident(Ident::new_no_ctxt("Math".into(), span))), prop: MemberProp::Ident(IdentName::new(name.into(), span)) };
        let call = CallExpr { span, callee: Callee::Expr(Box::new(Expr::Member(f))), args: vec![ExprOrSpread { spread: None, expr: Box::new(Expr::Ident(x.clone())) }], ..Default::default() };
        Expr::Paren(ParenExpr {
            span,
            expr: Box::new(Expr::Arrow(ArrowExpr {
                span,
                params: vec![Pat::Ident(BindingIdent { id: x, type_ann: None })],
                body: Box::new(BlockStmtOrExpr::Expr(Box::new(Expr::Call(call)))),
                ..Default::default()
            })),
        })
    }
    struct MathValues;
    impl VisitMut for MathValues {
        fn visit_mut_expr(&mut self, e: &mut Expr) {
            // A call (`Math.floor(x)`) stays as it is.
            if let Expr::Call(c) = e {
                if let Callee::Expr(f) = &mut c.callee {
                    if let Expr::Member(m) = &mut **f {
                        m.obj.visit_mut_with(self);
                        if let MemberProp::Computed(k) = &mut m.prop {
                            k.expr.visit_mut_with(self);
                        }
                    } else {
                        f.visit_mut_with(self);
                    }
                }
                c.args.visit_mut_with(self);
                return;
            }
            e.visit_mut_children_with(self);
            let Expr::Member(m) = &*e else { return };
            if !matches!(&*m.obj, Expr::Ident(i) if &*i.sym == "Math") {
                return;
            }
            let span = m.span;
            match &m.prop {
                MemberProp::Ident(p) if ONE_NUMBER.contains(&&*p.sym) => *e = math_function(&p.sym, span),
                MemberProp::Computed(k) if matches!(&*k.expr, Expr::Ident(_)) => {
                    let undefined = Expr::Unary(UnaryExpr { span, op: UnaryOp::Void, arg: Box::new(Expr::Lit(Lit::Num(Number { span, value: 0.0, raw: None }))) });
                    *e = ONE_NUMBER.iter().rev().fold(undefined, |rest, name| {
                        let test = Expr::Bin(BinExpr { span, op: BinaryOp::EqEqEq, left: k.expr.clone(), right: Box::new(Expr::Lit(Lit::Str(Str { span, value: (*name).into(), raw: None }))) });
                        Expr::Cond(CondExpr { span, test: Box::new(test), cons: Box::new(math_function(name, span)), alt: Box::new(rest) })
                    });
                }
                _ => {}
            }
        }
    }
    script.visit_mut_with(&mut MathValues);
    struct Calls;
    impl VisitMut for Calls {
        // `f.bind(null, a)`: `((b0) => (r0, r1, r2, r3) => f(b0, r0, r1, r2, r3))(a)`,
        // a function that calls f with a first, a worked out once, as bind
        // does (and the arguments f doesn't take left out).
        fn visit_mut_expr(&mut self, e: &mut Expr) {
            e.visit_mut_children_with(self);
            // `(0, m.f)` anywhere (`(0, m.f).bind(...)` too): `m.f`.
            if let Expr::Paren(p) = &*e {
                if let Expr::Seq(q) = &*p.expr {
                    if q.exprs.len() == 2 && matches!(&*q.exprs[0], Expr::Lit(Lit::Num(_))) && matches!(&*q.exprs[1], Expr::Member(_) | Expr::Ident(_)) {
                        *e = (*q.exprs[1]).clone();
                        self.visit_mut_expr(e);
                        return;
                    }
                }
            }
            let Expr::Call(c) = &*e else { return };
            let Callee::Expr(callee) = &c.callee else { return };
            let Expr::Member(m) = &**callee else { return };
            if !matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "bind") || !matches!(c.args.first().map(|a| &*a.expr), Some(Expr::Lit(Lit::Null(_)))) || c.args.iter().any(|a| a.spread.is_some()) || !matches!(&*m.obj, Expr::Ident(_) | Expr::Member(_)) {
                return;
            }
            let span = c.span;
            let ident = |n: String| Ident::new_no_ctxt(n.into(), span);
            let bound: Vec<Ident> = (0..c.args.len() - 1).map(|k| ident(format!("bound{}", k))).collect();
            let given: Vec<Ident> = (0..4).map(|k| ident(format!("r{}", k))).collect();
            let call_args: Vec<ExprOrSpread> = bound.iter().chain(&given).map(|b| ExprOrSpread { spread: None, expr: Box::new(Expr::Ident(b.clone())) }).collect();
            let inner = Expr::Arrow(ArrowExpr {
                span,
                params: given.iter().map(|g| Pat::Ident(BindingIdent { id: g.clone(), type_ann: None })).collect(),
                body: Box::new(BlockStmtOrExpr::Expr(Box::new(Expr::Call(CallExpr { span, callee: Callee::Expr(m.obj.clone()), args: call_args, ..Default::default() })))),
                ..Default::default()
            });
            let outer = Expr::Arrow(ArrowExpr {
                span,
                params: bound.iter().map(|b| Pat::Ident(BindingIdent { id: b.clone(), type_ann: None })).collect(),
                body: Box::new(BlockStmtOrExpr::Expr(Box::new(inner))),
                ..Default::default()
            });
            let args = c.args[1..].to_vec();
            *e = Expr::Call(CallExpr { span, callee: Callee::Expr(Box::new(Expr::Paren(ParenExpr { span, expr: Box::new(outer) }))), args, ..Default::default() });
        }
        fn visit_mut_call_expr(&mut self, c: &mut CallExpr) {
            if let Callee::Expr(f) = &mut c.callee {
                if let Expr::Paren(p) = &**f {
                    if let Expr::Seq(q) = &*p.expr {
                        if q.exprs.len() == 2 && matches!(&*q.exprs[0], Expr::Lit(Lit::Num(_))) {
                            *f = q.exprs[1].clone();
                        }
                    }
                }
            }
            c.visit_mut_children_with(self);
        }
    }
    script.visit_mut_with(&mut Calls);
}

fn plain_commonjs(script: &mut Script) {
    fn mentions_module(s: &impl swc_core::ecma::visit::VisitWith<Finder>) -> bool {
        let mut f = Finder(false);
        s.visit_with(&mut f);
        f.0
    }
    // Whether code names `module` or `exports`.
    struct Finder(bool);
    impl swc_core::ecma::visit::Visit for Finder {
        fn visit_ident(&mut self, i: &Ident) {
            if &*i.sym == "module" || &*i.sym == "exports" {
                self.0 = true;
            }
        }
    }
    fn exports_of(e: Box<Expr>) -> Stmt {
        let target = MemberExpr {
            span: Default::default(),
            obj: Box::new(Expr::Ident(Ident::new_no_ctxt("module".into(), Default::default()))),
            prop: MemberProp::Ident(IdentName::new("exports".into(), Default::default())),
        };
        Stmt::Expr(ExprStmt {
            span: e.span(),
            expr: Box::new(Expr::Assign(AssignExpr { span: e.span(), op: AssignOp::Assign, left: AssignTarget::Simple(SimpleAssignTarget::Member(target)), right: e })),
        })
    }
    // A function called at once: its function and its arguments.
    fn iife(e: &Expr) -> Option<(&Function, &[ExprOrSpread])> {
        let e = match e {
            Expr::Unary(u) if u.op == UnaryOp::Bang => &*u.arg,
            e => e,
        };
        let Expr::Call(c) = e.unwrap_parens() else { return None };
        let Callee::Expr(callee) = &c.callee else { return None };
        // `(function () {...}).call(this)` too.
        let callee = match callee.unwrap_parens() {
            Expr::Member(m) if matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "call") => m.obj.unwrap_parens(),
            other => other,
        };
        match callee {
            Expr::Fn(f) => Some((&f.function, &c.args)),
            _ => None,
        }
    }
    // `if (... module ...) { A } else { B }` at the top: A.
    fn commonjs_branch(stmts: Vec<Stmt>) -> Vec<Stmt> {
        let mut out = Vec::new();
        for s in stmts {
            match s {
                Stmt::If(i) if mentions_module(&*i.test) && mentions_module(&*i.cons) => match *i.cons {
                    Stmt::Block(b) => out.extend(commonjs_branch(b.stmts)),
                    other => out.extend(commonjs_branch(vec![other])),
                },
                Stmt::If(i) if mentions_module(&*i.test) => {
                    if let Some(alt) = i.alt {
                        if mentions_module(&*alt) {
                            out.extend(commonjs_branch(vec![*alt]));
                        }
                    }
                }
                other => out.push(other),
            }
        }
        out
    }
    let mut body = std::mem::take(&mut script.body);
    // A whole file that's one wrapper.
    loop {
        let real: Vec<&Stmt> = body.iter().filter(|s| !matches!(s, Stmt::Empty(_)) && !matches!(s, Stmt::Expr(e) if is_directive(&e.expr))).collect();
        let [Stmt::Expr(only)] = real.as_slice() else { break };
        let Some((outer, args)) = iife(&only.expr) else { break };
        let factory = args.iter().rev().find_map(|a| match a.expr.unwrap_parens() {
            Expr::Fn(f) if a.spread.is_none() => Some(&f.function),
            _ => None,
        });
        let unwrapped: Vec<Stmt> = match factory {
            // UMD: the factory's body, its last `return X` the export.
            Some(f) if outer.body.as_ref().is_some_and(|b| mentions_module(b)) => {
                let mut stmts = f.body.as_ref().map(|b| b.stmts.clone()).unwrap_or_default();
                if let Some(Stmt::Return(ReturnStmt { arg: Some(x), .. })) = stmts.last().cloned() {
                    stmts.pop();
                    stmts.push(exports_of(x));
                }
                stmts
            }
            _ if args.is_empty() || outer.body.as_ref().is_some_and(|b| mentions_module(b)) => outer.body.as_ref().map(|b| b.stmts.clone()).unwrap_or_default(),
            _ => break,
        };
        body = commonjs_branch(unwrapped);
    }
    // `Object.defineProperty(exports, '__esModule', { value: true })` and
    // `exports.__esModule = true`, which compilers add: nothing to port.
    let es_marker = |s: &Stmt| -> bool {
        let Stmt::Expr(ExprStmt { expr, .. }) = s else { return false };
        match expr.unwrap_parens() {
            Expr::Call(c) => {
                let named = matches!(&c.callee, Callee::Expr(e) if matches!(&**e, Expr::Member(m) if matches!(&*m.obj, Expr::Ident(o) if &*o.sym == "Object") && matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "defineProperty")));
                named && c.args.get(1).is_some_and(|a| matches!(&*a.expr, Expr::Lit(Lit::Str(k)) if k.value.to_string_lossy() == "__esModule"))
            }
            Expr::Assign(a) => matches!(&a.left, AssignTarget::Simple(SimpleAssignTarget::Member(m)) if matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "__esModule")),
            _ => false,
        }
    };
    let body: Vec<Stmt> = commonjs_branch(body).into_iter().filter(|s| !es_marker(s)).flat_map(inline_enum).flat_map(class_as_functions).collect();
    let body: Vec<Stmt> = body.into_iter().flat_map(chained_fields).collect();
    // Comma expressions at the top, one statement each; an object export, one name each.
    let mut out = Vec::new();
    for s in body {
        let parts: Vec<Box<Expr>> = match &s {
            Stmt::Expr(ExprStmt { expr, .. }) => match expr.unwrap_parens() {
                Expr::Seq(q) if q.exprs.iter().all(|e| matches!(e.unwrap_parens(), Expr::Assign(_))) => q.exprs.clone(),
                _ => vec![],
            },
            _ => vec![],
        };
        let stmts = if parts.is_empty() { vec![s] } else { parts.into_iter().map(|e| Stmt::Expr(ExprStmt { span: e.span(), expr: e })).collect() };
        for s in stmts {
            // `exports = module.exports = {}`: a fresh, empty export, as it starts.
            if let Stmt::Expr(ExprStmt { expr, .. }) = &s {
                if let Expr::Assign(a) = expr.unwrap_parens() {
                    let first = matches!(&a.left, AssignTarget::Simple(SimpleAssignTarget::Ident(i)) if &*i.id.sym == "exports")
                        || matches!(&a.left, AssignTarget::Simple(SimpleAssignTarget::Member(m)) if is_exports(&Expr::Member(m.clone())));
                    let empty = |e: &Expr| matches!(e.unwrap_parens(), Expr::Object(o) if o.props.is_empty());
                    let rest_empty = match a.right.unwrap_parens() {
                        Expr::Assign(b) if is_exports_target(&b.left) => empty(&b.right),
                        other => is_exports(other) || (empty(other) && matches!(&a.left, AssignTarget::Simple(SimpleAssignTarget::Ident(_)))),
                    };
                    if first && a.op == AssignOp::Assign && rest_empty {
                        continue;
                    }
                }
            }
            // `const re = exports.re = []`: the variable, then its export.
            if let Stmt::Decl(Decl::Var(v)) = &s {
                if let [d] = v.decls.as_slice() {
                    if let (Pat::Ident(name), Some((key, value))) = (&d.name, d.init.as_deref().and_then(named_export)) {
                        // The export is the module's variable `key` (`exports.re = []`);
                        // another name for it (`const t = exports.tokens = {}`) holds the same.
                        let target = MemberExpr {
                            span: Default::default(),
                            obj: Box::new(Expr::Ident(Ident::new_no_ctxt("exports".into(), Default::default()))),
                            prop: MemberProp::Ident(IdentName::new(key.clone().into(), Default::default())),
                        };
                        out.push(Stmt::Expr(ExprStmt {
                            span: d.span,
                            expr: Box::new(Expr::Assign(AssignExpr {
                                span: d.span,
                                op: AssignOp::Assign,
                                left: AssignTarget::Simple(SimpleAssignTarget::Member(target)),
                                right: Box::new(value.clone()),
                            })),
                        }));
                        if *name.id.sym != *key {
                            let mut decl = (**v).clone();
                            decl.decls[0].init = Some(Box::new(Expr::Ident(Ident::new_no_ctxt(key.into(), d.span))));
                            out.push(Stmt::Decl(Decl::Var(Box::new(decl))));
                        }
                        continue;
                    }
                }
            }
            let object = match &s {
                Stmt::Expr(ExprStmt { expr, .. }) => module_export(expr).and_then(|e| match e.unwrap_parens() {
                    Expr::Object(o) => Some(o.clone()),
                    _ => None,
                }),
                _ => None,
            };
            // (A key that's no name, `'@@functional/placeholder'`: the record, whole.)
            let nameable = |o: &ObjectLit| {
                o.props.iter().all(|p| match p {
                    PropOrSpread::Prop(p) => match &**p {
                        Prop::KeyValue(KeyValueProp { key: PropName::Str(k), .. }) => {
                            let k = k.value.to_string_lossy();
                            !k.is_empty() && !k.starts_with(|c: char| c.is_ascii_digit()) && k.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '$')
                        }
                        _ => true,
                    },
                    _ => true,
                })
            };
            let Some(o) = object.filter(nameable).filter(|o| !methods_for_others(o)).filter(|o| o.props.iter().all(|p| matches!(p, PropOrSpread::Prop(p) if matches!(&**p, Prop::Shorthand(_) | Prop::KeyValue(_))))) else {
                out.push(s);
                continue;
            };
            for prop in &o.props {
                let PropOrSpread::Prop(prop) = prop else { continue };
                let (key, value) = match &**prop {
                    Prop::Shorthand(i) => (i.sym.to_string(), Box::new(Expr::Ident(i.clone()))),
                    Prop::KeyValue(kv) => match &kv.key {
                        PropName::Ident(k) => (k.sym.to_string(), kv.value.clone()),
                        PropName::Str(k) => (k.value.to_string_lossy().to_string(), kv.value.clone()),
                        _ => continue,
                    },
                    _ => continue,
                };
                let target = MemberExpr {
                    span: Default::default(),
                    obj: Box::new(Expr::Member(MemberExpr {
                        span: Default::default(),
                        obj: Box::new(Expr::Ident(Ident::new_no_ctxt("module".into(), Default::default()))),
                        prop: MemberProp::Ident(IdentName::new("exports".into(), Default::default())),
                    })),
                    prop: MemberProp::Ident(IdentName::new(key.into(), Default::default())),
                };
                out.push(Stmt::Expr(ExprStmt {
                    span: value.span(),
                    expr: Box::new(Expr::Assign(AssignExpr { span: value.span(), op: AssignOp::Assign, left: AssignTarget::Simple(SimpleAssignTarget::Member(target)), right: value })),
                }));
            }
        }
    }
    // `module.exports = pluralize`, a function given properties
    // (`pluralize.plural = ...`): each property is one of its exports.
    let exported = out.iter().find_map(|s| match s {
        Stmt::Expr(ExprStmt { expr, .. }) => match module_export(expr)?.unwrap_parens() {
            Expr::Ident(i) => Some(i.sym.to_string()),
            _ => None,
        },
        _ => None,
    });
    // A plain function: not a constructor (no `this`, nothing on its `prototype`).
    let is_function = |name: &str| {
        out.iter().any(|s| matches!(s, Stmt::Decl(Decl::Fn(f)) if &*f.ident.sym == name && !uses_this(&f.function)))
            && !out.iter().any(|s| {
                struct Proto<'a>(&'a str, bool);
                impl swc_core::ecma::visit::Visit for Proto<'_> {
                    fn visit_member_expr(&mut self, m: &MemberExpr) {
                        m.visit_children_with(self);
                        if matches!((&*m.obj, &m.prop), (Expr::Ident(o), MemberProp::Ident(p)) if *o.sym == *self.0 && &*p.sym == "prototype") {
                            self.1 = true;
                        }
                    }
                }
                use swc_core::ecma::visit::{Visit, VisitWith};
                let mut p = Proto(name, false);
                p.visit_stmt(s);
                p.1
            })
    };
    // A class's own properties (`static get ANY`, `C.ANY = ANY`) are exports too.
    let is_class = |name: &str| out.iter().any(|s| matches!(s, Stmt::Decl(Decl::Fn(f)) if &*f.ident.sym == name));
    if let Some(name) = exported.clone().filter(|n| is_function(n) || is_class(n)) {
        // `CSG.Vector = function (x, y, z) {...}` (a constructor kept on the
        // export, with `CSG.Vector.prototype = {...}`): the function
        // `Vector`, declared, and `CSG.Vector = Vector`, so it is a class of
        // the module like any other.
        let taken: HashSet<String> = bound_names(&out);
        let mut lifted = Vec::new();
        for s in out.drain(..) {
            let named = match &s {
                Stmt::Expr(ExprStmt { expr, .. }) => match &**expr {
                    Expr::Assign(a) if a.op == AssignOp::Assign => match (&a.left, &*a.right) {
                        (AssignTarget::Simple(SimpleAssignTarget::Member(m)), Expr::Fn(f)) => match (&*m.obj, &m.prop) {
                            (Expr::Ident(o), MemberProp::Ident(k)) if *o.sym == *name && &*k.sym != "prototype" && !taken.contains(&*k.sym) && !JS_GLOBALS.contains(&&*k.sym) => Some((k.sym.to_string(), f.function.clone(), m.clone())),
                            _ => None,
                        },
                        _ => None,
                    },
                    _ => None,
                },
                _ => None,
            };
            match named {
                Some((k, function, target)) => {
                    let span = s.span();
                    lifted.push(Stmt::Decl(Decl::Fn(FnDecl { ident: Ident::new_no_ctxt(k.clone().into(), span), declare: false, function })));
                    lifted.push(Stmt::Expr(ExprStmt {
                        span,
                        expr: Box::new(Expr::Assign(AssignExpr { span, op: AssignOp::Assign, left: AssignTarget::Simple(SimpleAssignTarget::Member(target)), right: Box::new(Expr::Ident(Ident::new_no_ctxt(k.into(), span))) })),
                    }));
                }
                None => lifted.push(s),
            }
        }
        out = lifted;
        struct Props(String);
        impl swc_core::ecma::visit::VisitMut for Props {
            // (`function r(e) { e.length }` beside an exported `e`: its own.)
            fn visit_mut_function(&mut self, f: &mut Function) {
                if !rebinds(f.params.iter().map(|p| &p.pat), f.body.as_ref().map(|b| b.stmts.as_slice()), &self.0) {
                    f.visit_mut_children_with(self);
                }
            }
            fn visit_mut_arrow_expr(&mut self, f: &mut ArrowExpr) {
                let body = match &*f.body {
                    BlockStmtOrExpr::BlockStmt(b) => Some(b.stmts.as_slice()),
                    _ => None,
                };
                if !rebinds(f.params.iter(), body, &self.0) {
                    f.visit_mut_children_with(self);
                }
            }
            // `pluralize.plural = ...`: the export.
            fn visit_mut_simple_assign_target(&mut self, t: &mut SimpleAssignTarget) {
                t.visit_mut_children_with(self);
                if let SimpleAssignTarget::Member(m) = t {
                    if matches!(&*m.obj, Expr::Ident(o) if *o.sym == *self.0) && matches!(&m.prop, MemberProp::Ident(p) if &*p.sym != "prototype") {
                        let at = m.obj.span();
                        m.obj = Box::new(Expr::Member(MemberExpr {
                            span: at,
                            obj: Box::new(Expr::Ident(Ident::new_no_ctxt("module".into(), at))),
                            prop: MemberProp::Ident(IdentName::new("exports".into(), at)),
                        }));
                    }
                }
            }
            // `pluralize.plural(word)`: the exported name itself.
            fn visit_mut_expr(&mut self, e: &mut Expr) {
                e.visit_mut_children_with(self);
                if let Expr::Member(m) = e {
                    if let (Expr::Ident(o), MemberProp::Ident(p)) = (&*m.obj, &m.prop) {
                        // Not a function's own methods: `cn.apply(null, list)` calls cn.
                        if *o.sym == *self.0 && !matches!(&*p.sym, "call" | "apply" | "bind" | "prototype") {
                            *e = Expr::Ident(Ident::new_no_ctxt(p.sym.clone(), p.span));
                        }
                    }
                }
            }
        }
        use swc_core::ecma::visit::{VisitMut, VisitMutWith};
        let mut props = Props(name);
        for s in &mut out {
            props.visit_mut_stmt(s);
        }
    }
    statics_as_names(&mut out, exported.as_deref());
    script.body = out;
}

/// `formats['default']` of a module (`var formats = require('./formats')`):
/// `formats.default`, as its other exports are read.
fn module_keys(script: &mut Script) {
    use swc_core::ecma::visit::{VisitMut, VisitMutWith};
    struct Keys(HashSet<String>);
    impl VisitMut for Keys {
        fn visit_mut_member_expr(&mut self, m: &mut MemberExpr) {
            m.visit_mut_children_with(self);
            let (Expr::Ident(o), MemberProp::Computed(c)) = (&*m.obj, &m.prop) else { return };
            let Expr::Lit(Lit::Str(k)) = &*c.expr else { return };
            let k = k.value.to_string_lossy().to_string();
            if self.0.contains(&*o.sym) && !k.is_empty() && k.chars().all(|c| c.is_ascii_alphabetic() || c == '_') {
                m.prop = MemberProp::Ident(IdentName::new(k.into(), c.span));
            }
        }
    }
    let modules: HashSet<String> = script
        .body
        .iter()
        .filter_map(|s| match s {
            Stmt::Decl(Decl::Var(v)) => Some(v),
            _ => None,
        })
        .flat_map(|v| &v.decls)
        .filter_map(|d| match (&d.name, d.init.as_deref()) {
            (Pat::Ident(i), Some(e)) if required(e).is_some() => Some(i.id.sym.to_string()),
            _ => None,
        })
        .collect();
    if !modules.is_empty() {
        script.visit_mut_with(&mut Keys(modules));
    }
}

/// `__proto__: null` in an object.
fn null_proto(p: &PropOrSpread) -> bool {
    matches!(p, PropOrSpread::Prop(p) if matches!(&**p, Prop::KeyValue(kv) if matches!(&*kv.value, Expr::Lit(Lit::Null(_)))
        && match &kv.key { PropName::Ident(k) => &*k.sym == "__proto__", PropName::Str(k) => &*k.value.to_string_lossy() == "__proto__", _ => false }))
}

/// JavaScript's own methods under a name (`var test = RegExp.prototype.test`,
/// `var join = Array.prototype.join`): `test.call(re, s)` is `re.test(s)`, and
/// `x.join === join` asks whether x is a list.
fn named_builtins(script: &mut Script) {
    use swc_core::ecma::visit::{Visit, VisitMut, VisitMutWith, VisitWith};
    // `stack['delete'](key)`, `Stack.prototype['delete'] = ...`: `stack.delete(key)`.
    struct Quoted;
    impl Quoted {
        fn plain(m: &mut MemberExpr) {
            let MemberProp::Computed(c) = &m.prop else { return };
            let Expr::Lit(Lit::Str(s)) = &*c.expr else { return };
            let name = s.value.to_string_lossy().to_string();
            if name.starts_with(|c: char| c.is_ascii_alphabetic()) && name.chars().all(|c| c.is_ascii_alphanumeric()) {
                m.prop = MemberProp::Ident(IdentName::new(name.as_str().into(), c.span));
            }
        }
    }
    impl VisitMut for Quoted {
        fn visit_mut_call_expr(&mut self, c: &mut CallExpr) {
            c.visit_mut_children_with(self);
            if let Callee::Expr(f) = &mut c.callee {
                if let Expr::Member(m) = &mut **f {
                    Self::plain(m);
                }
            }
        }
        fn visit_mut_member_expr(&mut self, m: &mut MemberExpr) {
            m.visit_mut_children_with(self);
            if matches!(&*m.obj, Expr::Member(o) if matches!(&o.prop, MemberProp::Ident(p) if &*p.sym == "prototype")) {
                Self::plain(m);
            }
        }
    }
    script.visit_mut_with(&mut Quoted);
    // `var objectProto = Object.prototype`, then `objectProto.hasOwnProperty`:
    // `Object.prototype.hasOwnProperty`.
    let mut protos: HashMap<String, Expr> = HashMap::new();
    for s in &script.body {
        let Stmt::Decl(Decl::Var(v)) = s else { continue };
        for d in &v.decls {
            if let (Pat::Ident(i), Some(Expr::Member(m))) = (&d.name, d.init.as_deref()) {
                let of = m.obj.as_ident().is_some_and(|o| matches!(&*o.sym, "Object" | "Array" | "Function" | "String" | "RegExp" | "Date"));
                if of && matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "prototype") {
                    protos.insert(i.id.sym.to_string(), Expr::Member(m.clone()));
                }
            }
        }
    }
    struct Protos(HashMap<String, Expr>);
    impl VisitMut for Protos {
        fn visit_mut_member_expr(&mut self, m: &mut MemberExpr) {
            m.visit_mut_children_with(self);
            if let Some(proto) = m.obj.as_ident().and_then(|i| self.0.get(&*i.sym)) {
                *m.obj = proto.clone();
            }
        }
    }
    if !protos.is_empty() {
        script.visit_mut_with(&mut Protos(protos));
    }
    let builtin = |e: &Expr| ["Array", "RegExp", "Date"].into_iter().find_map(|c| proto_method(e, c).map(|m| (c, m.to_string())));
    let mut names: HashMap<String, (&'static str, String)> = HashMap::new();
    for s in &script.body {
        let Stmt::Decl(Decl::Var(v)) = s else { continue };
        for d in &v.decls {
            if let (Pat::Ident(i), Some((c, m))) = (&d.name, d.init.as_deref().and_then(builtin)) {
                names.insert(i.id.sym.to_string(), (c, m));
            }
        }
    }
    // `var fromCharCode = String.fromCharCode`, `var max = Math.max`: what
    // it's called as.
    let mut statics: HashMap<String, Expr> = HashMap::new();
    for s in &script.body {
        let Stmt::Decl(Decl::Var(v)) = s else { continue };
        for d in &v.decls {
            let (Pat::Ident(i), Some(init)) = (&d.name, d.init.as_deref()) else { continue };
            // (`var freeParseInt = parseInt`.)
            let global = matches!(init, Expr::Ident(g) if matches!(&*g.sym, "parseInt" | "parseFloat" | "isNaN" | "isFinite" | "clearTimeout" | "setTimeout"));
            if global || matches!(static_member(init), Some(("String", "fromCharCode" | "fromCodePoint") | ("Math", "max" | "min" | "pow" | "random") | ("Object", "assign" | "create" | "getPrototypeOf"))) {
                statics.insert(i.id.sym.to_string(), init.clone());
            }
        }
    }
    struct Named<'a>(&'a HashMap<String, (&'static str, String)>, &'a HashMap<String, Expr>);
    impl Named<'_> {
        fn of(&self, e: &Expr) -> Option<(&'static str, String)> {
            match e.unwrap_parens() {
                Expr::Ident(i) => self.0.get(&*i.sym).cloned(),
                e => proto_method(e, "Array").map(|m| ("Array", m.to_string())),
            }
        }
    }
    impl VisitMut for Named<'_> {
        fn visit_mut_expr(&mut self, e: &mut Expr) {
            e.visit_mut_children_with(self);
            match e {
                // `{ __proto__: null }`: an object of its own keys only.
                Expr::Object(o) if o.props.iter().any(null_proto) => {
                    o.props.retain(|p| !null_proto(p));
                    if o.props.is_empty() {
                        let span = o.span;
                        let create = Expr::Member(MemberExpr { span, obj: Box::new(Expr::Ident(Ident::new_no_ctxt("Object".into(), span))), prop: MemberProp::Ident(IdentName::new("create".into(), span)) });
                        *e = Expr::Call(CallExpr { span, callee: Callee::Expr(Box::new(create)), args: vec![ExprOrSpread { spread: None, expr: Box::new(Expr::Lit(Lit::Null(Null { span }))) }], ..Default::default() });
                    }
                }
                Expr::Call(c) => {
                    let Callee::Expr(f) = &mut c.callee else { return };
                    if let Some(own) = f.as_ident().and_then(|i| self.1.get(&*i.sym)) {
                        **f = own.clone();
                        return;
                    }
                    let Expr::Member(m) = &**f else { return };
                    // `push.apply(list, more)`: `list.push(...more)`.
                    if let (Some(("Array", method)), true, [on, more]) = (self.of(&m.obj), matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "apply"), c.args.as_slice()) {
                        if on.spread.is_none() && more.spread.is_none() && !more.expr.is_ident_ref_to("arguments") {
                            let callee = Expr::Member(MemberExpr { span: c.span, obj: on.expr.clone(), prop: MemberProp::Ident(IdentName::new(method.as_str().into(), c.span)) });
                            c.args = vec![ExprOrSpread { spread: Some(c.span), expr: more.expr.clone() }];
                            c.callee = Callee::Expr(Box::new(callee));
                            return;
                        }
                    }
                    let (Some(("RegExp" | "Date", method)), true, false) = (m.obj.as_ident().and_then(|i| self.0.get(&*i.sym)), matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "call"), c.args.is_empty()) else { return };
                    let on = c.args.remove(0).expr;
                    c.callee = Callee::Expr(Box::new(Expr::Member(MemberExpr { span: c.span, obj: on, prop: MemberProp::Ident(IdentName::new(method.as_str().into(), c.span)) })));
                }
                Expr::Bin(b) if matches!(b.op, BinaryOp::EqEqEq | BinaryOp::EqEq | BinaryOp::NotEqEq | BinaryOp::NotEq) => {
                    let Some(("Array", method)) = self.of(&b.right) else { return };
                    let Expr::Member(m) = &*b.left else { return };
                    if !matches!(&m.prop, MemberProp::Ident(p) if *p.sym == *method) {
                        return;
                    }
                    let span = b.span;
                    let is = Expr::Member(MemberExpr { span, obj: Box::new(Expr::Ident(Ident::new_no_ctxt("Array".into(), span))), prop: MemberProp::Ident(IdentName::new("isArray".into(), span)) });
                    let call = Expr::Call(CallExpr { span, callee: Callee::Expr(Box::new(is)), args: vec![ExprOrSpread { spread: None, expr: m.obj.clone() }], ..Default::default() });
                    *e = match b.op {
                        BinaryOp::EqEqEq | BinaryOp::EqEq => call,
                        _ => Expr::Unary(UnaryExpr { span, op: UnaryOp::Bang, arg: Box::new(call) }),
                    };
                }
                _ => {}
            }
        }
    }
    script.visit_mut_with(&mut Named(&names, &statics));
    // The names nothing uses any more go.
    struct Used(HashSet<String>);
    impl Visit for Used {
        fn visit_expr(&mut self, e: &Expr) {
            e.visit_children_with(self);
            if let Expr::Ident(i) = e {
                self.0.insert(i.sym.to_string());
            }
        }
        fn visit_prop(&mut self, p: &Prop) {
            p.visit_children_with(self);
            if let Prop::Shorthand(i) = p {
                self.0.insert(i.sym.to_string());
            }
        }
    }
    let mut used = Used(HashSet::new());
    script.visit_with(&mut used);
    for s in &mut script.body {
        if let Stmt::Decl(Decl::Var(v)) = s {
            v.decls.retain(|d| !matches!(&d.name, Pat::Ident(i) if (names.contains_key(&*i.id.sym) || statics.contains_key(&*i.id.sym)) && !used.0.contains(&*i.id.sym)));
            if v.decls.is_empty() {
                *s = Stmt::Empty(EmptyStmt { span: v.span });
            }
        }
    }
}

/// `var shop = { name: 'x', get total() {...}, set rate(r) {...} }` at the
/// module's top: a class with the getter and setter, which the object is of.
fn object_accessors(script: &mut Script) {
    let mut out = Vec::with_capacity(script.body.len());
    for mut s in std::mem::take(&mut script.body) {
        if let Stmt::Decl(Decl::Var(v)) = &mut s {
            for d in &mut v.decls {
                let (Pat::Ident(name), Some(Expr::Object(o))) = (&d.name, d.init.as_deref_mut()) else { continue };
                let simple = |k: &PropName| matches!(k, PropName::Ident(_) | PropName::Str(_));
                let accessor = |p: &PropOrSpread| matches!(p, PropOrSpread::Prop(p) if match &**p { Prop::Getter(g) => simple(&g.key), Prop::Setter(s) => simple(&s.key), _ => false });
                if !o.props.iter().any(accessor) {
                    continue;
                }
                let class = format!("{}Own", name.id.sym);
                let (own, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut o.props).into_iter().partition(accessor);
                o.props = rest;
                let span = o.span;
                o.props.insert(
                    0,
                    PropOrSpread::Prop(Box::new(Prop::KeyValue(KeyValueProp {
                        key: PropName::Ident(IdentName::new("__class".into(), span)),
                        value: Box::new(Expr::Ident(Ident::new_no_ctxt(format!("{}_class", class).into(), span))),
                    }))),
                );
                let method = |span, key, kind, params: Vec<Param>, body| {
                    ClassMember::Method(ClassMethod {
                        span,
                        key,
                        kind,
                        function: Box::new(Function { span, params, body, ..Default::default() }),
                        is_static: false,
                        accessibility: None,
                        is_abstract: false,
                        is_optional: false,
                        is_override: false,
                    })
                };
                let body = own
                    .into_iter()
                    .filter_map(|p| match p {
                        PropOrSpread::Prop(p) => match *p {
                            Prop::Getter(g) => Some(method(g.span, g.key, MethodKind::Getter, vec![], g.body)),
                            Prop::Setter(s) => Some(method(s.span, s.key, MethodKind::Setter, vec![Param { span: s.span, decorators: vec![], pat: *s.param }], s.body)),
                            _ => None,
                        },
                        _ => None,
                    })
                    .collect();
                out.push(Stmt::Decl(Decl::Class(ClassDecl {
                    ident: Ident::new_no_ctxt(class.into(), span),
                    declare: false,
                    class: Box::new(Class { span, body, ..Default::default() }),
                })));
            }
        }
        out.push(s);
    }
    script.body = out;
}

/// Whether a function's parameters or its own variables take `name`.
fn rebinds<'a>(params: impl Iterator<Item = &'a Pat>, body: Option<&[Stmt]>, name: &str) -> bool {
    struct Names<'a>(&'a str, bool);
    impl swc_core::ecma::visit::Visit for Names<'_> {
        fn visit_binding_ident(&mut self, i: &BindingIdent) {
            self.1 |= *i.id.sym == *self.0;
        }
        fn visit_assign_pat_prop(&mut self, p: &AssignPatProp) {
            self.1 |= *p.key.id.sym == *self.0;
        }
        fn visit_fn_decl(&mut self, f: &FnDecl) {
            self.1 |= *f.ident.sym == *self.0;
        }
        fn visit_function(&mut self, _: &Function) {}
        fn visit_arrow_expr(&mut self, _: &ArrowExpr) {}
    }
    use swc_core::ecma::visit::VisitWith;
    let mut names = Names(name, false);
    params.for_each(|p| p.visit_with(&mut names));
    body.into_iter().flatten().for_each(|s| s.visit_with(&mut names));
    names.1
}

/// `marked.options = marked.setOptions = function ...` at the top: the last
/// first, then each of the others set from it.
fn chained_fields(s: Stmt) -> Vec<Stmt> {
    fn field(t: &AssignTarget) -> Option<&MemberExpr> {
        match t {
            AssignTarget::Simple(SimpleAssignTarget::Member(m)) if matches!((&*m.obj, &m.prop), (Expr::Ident(o), MemberProp::Ident(_)) if !matches!(&*o.sym, "module" | "exports")) => Some(m),
            _ => None,
        }
    }
    let Stmt::Expr(ExprStmt { expr, span }) = &s else { return vec![s] };
    let Expr::Assign(a) = expr.unwrap_parens() else { return vec![s] };
    let Expr::Assign(inner) = a.right.unwrap_parens() else { return vec![s] };
    let (Some(_), Some(from), AssignOp::Assign, AssignOp::Assign) = (field(&a.left), field(&inner.left), a.op, inner.op) else { return vec![s] };
    let mut last = a.clone();
    last.right = Box::new(Expr::Member(from.clone()));
    let mut out = chained_fields(Stmt::Expr(ExprStmt { span: *span, expr: Box::new(Expr::Assign(inner.clone())) }));
    out.push(Stmt::Expr(ExprStmt { span: *span, expr: Box::new(Expr::Assign(last)) }));
    out
}

/// The name a class's static `k` has in its module: `C__k`.
fn static_name(class: &str, k: &str) -> String {
    format!("{}__{}", class, k)
}

/// The name a class handed on with its statics goes by in the tree:
/// `register(Search)` is `register(withStatics$(Search, {condition: ...}))`.
const WITH_STATICS: &str = "withStatics$";

/// A class (or a function with properties) given to something, kept in a list
/// or returned: with its statics, which are names of their own in the module.
struct HandedOn {
    of: HashMap<String, Vec<(String, String)>>,
}

impl HandedOn {
    fn hidden<N: swc_core::ecma::visit::VisitWith<Bound> + swc_core::ecma::visit::VisitMutWith<Self>>(&mut self, node: &mut N) {
        let inside = bound_names(node);
        let hidden: Vec<_> = self.of.keys().filter(|k| inside.contains(*k)).cloned().collect();
        let kept: Vec<_> = hidden.into_iter().filter_map(|k| self.of.remove_entry(&k)).collect();
        node.visit_mut_children_with(self);
        self.of.extend(kept);
    }
    fn hand(&self, e: &mut Expr) {
        let Expr::Ident(c) = e else { return };
        let Some(own) = self.of.get(&*c.sym) else { return };
        let span = c.span;
        let fields = own
            .iter()
            .map(|(k, n)| {
                PropOrSpread::Prop(Box::new(Prop::KeyValue(KeyValueProp {
                    key: PropName::Ident(IdentName::new(k.clone().into(), span)),
                    value: Box::new(Expr::Ident(Ident::new_no_ctxt(n.clone().into(), span))),
                })))
            })
            .collect();
        *e = Expr::Call(CallExpr {
            span,
            callee: Callee::Expr(Box::new(Expr::Ident(Ident::new_no_ctxt(WITH_STATICS.into(), span)))),
            args: vec![ExprOrSpread { spread: None, expr: Box::new(e.clone()) }, ExprOrSpread { spread: None, expr: Box::new(Expr::Object(ObjectLit { span, props: fields })) }],
            ..Default::default()
        });
    }
}

impl swc_core::ecma::visit::VisitMut for HandedOn {
    fn visit_mut_function(&mut self, f: &mut Function) {
        self.hidden(f);
    }
    fn visit_mut_arrow_expr(&mut self, f: &mut ArrowExpr) {
        self.hidden(f);
    }
    fn visit_mut_expr(&mut self, e: &mut Expr) {
        swc_core::ecma::visit::VisitMutWith::visit_mut_children_with(e, self);
        match e {
            Expr::Call(c) => {
                // (What a class is told to inherit, or `Object.assign(C, ...)`, is C itself.)
                let own = match &c.callee {
                    Callee::Expr(f) => static_member(f).is_some_and(|(o, _)| matches!(o, "Object" | "Reflect")) || f.is_ident_ref_to(WITH_STATICS),
                    _ => true,
                };
                if !own {
                    c.args.iter_mut().filter(|a| a.spread.is_none()).for_each(|a| self.hand(&mut a.expr));
                }
            }
            Expr::New(n) => n.args.iter_mut().flatten().filter(|a| a.spread.is_none()).for_each(|a| self.hand(&mut a.expr)),
            Expr::Array(a) => a.elems.iter_mut().flatten().filter(|a| a.spread.is_none()).for_each(|a| self.hand(&mut a.expr)),
            _ => {}
        }
    }
    fn visit_mut_return_stmt(&mut self, r: &mut ReturnStmt) {
        swc_core::ecma::visit::VisitMutWith::visit_mut_children_with(r, self);
        if let Some(e) = &mut r.arg {
            self.hand(e);
        }
    }
}

/// What is a value and never a function: a list, a record, text, a number, a
/// `new Set(...)` (`const PATTERNS = [...]; export default PATTERNS`).
fn plain_value(e: &Expr) -> bool {
    match e.unwrap_parens() {
        Expr::Object(_) | Expr::Array(_) | Expr::Lit(_) | Expr::Tpl(_) => true,
        Expr::New(n) => matches!(&*n.callee, Expr::Ident(c) if matches!(&*c.sym, "Set" | "Map" | "WeakMap" | "WeakSet" | "Date" | "RegExp" | "Array" | "Uint8Array")),
        _ => false,
    }
}

/// The statics of each class of the module that isn't its export (`static
/// lex(src) {...}`, `static passThroughHooks = new Set(...)`, lowered to
/// `C.lex = function ...`): a function or a value of the module, `C__lex`,
/// that `C.lex` reads and calls, here and in the modules that import C.
fn statics_as_names(out: &mut Vec<Stmt>, exported: Option<&str>) {
    use swc_core::ecma::visit::{VisitMut, VisitMutWith};
    let classes: Vec<String> = out
        .iter()
        .filter_map(|s| match s {
            Stmt::Expr(ExprStmt { expr, .. }) => match &**expr {
                Expr::Lit(Lit::Str(k)) => k.value.to_string_lossy().strip_prefix(STRICT_CLASS).map(str::to_string),
                _ => None,
            },
            _ => None,
        })
        .filter(|c| Some(c.as_str()) != exported)
        // A plain function with properties set on it (`qrcode.stringToBytes
        // = function ...`): the same, `qrcode__stringToBytes`.
        .chain(out.iter().filter_map(|s| match s {
            Stmt::Decl(Decl::Fn(f)) => Some(f.ident.sym.to_string()),
            Stmt::Decl(Decl::Var(v)) if v.decls.len() == 1 => match (&v.decls[0].name, v.decls[0].init.as_deref()) {
                (Pat::Ident(i), Some(Expr::Fn(_) | Expr::Arrow(_))) => Some(i.id.sym.to_string()),
                _ => None,
            },
            _ => None,
        }))
        .collect();
    // `C.k = value` at the top: C's static k.
    let static_of = |s: &Stmt| -> Option<(String, String)> {
        let Stmt::Expr(ExprStmt { expr, .. }) = s else { return None };
        let Expr::Assign(a) = &**expr else { return None };
        let AssignTarget::Simple(SimpleAssignTarget::Member(m)) = &a.left else { return None };
        let (Expr::Ident(c), MemberProp::Ident(k)) = (&*m.obj, &m.prop) else { return None };
        (a.op == AssignOp::Assign && &*k.sym != "prototype" && classes.iter().any(|x| *x == *c.sym)).then(|| (c.sym.to_string(), k.sym.to_string()))
    };
    let mut statics: HashSet<(String, String)> = out.iter().filter_map(static_of).collect();
    if statics.is_empty() {
        return;
    }
    // `class B extends A`: B has A's statics it doesn't set itself, so
    // `B.k` reads A's `A__k` (or that of a class A extends).
    let parents: HashMap<String, String> = out
        .iter()
        .filter_map(|s| match s {
            Stmt::Expr(ExprStmt { expr, .. }) => match &**expr {
                Expr::Lit(Lit::Str(k)) => k.value.to_string_lossy().strip_prefix(EXTENDS).and_then(|rest| rest.split_once(' ').map(|(c, p)| (c.to_string(), p.to_string()))),
                _ => None,
            },
            _ => None,
        })
        .collect();
    let own = statics.clone();
    let mut passed: HashMap<(String, String), String> = HashMap::new();
    for (child, _) in &parents {
        let mut at = child.clone();
        for _ in 0..32 {
            let Some(parent) = parents.get(&at) else { break };
            for (c, k) in own.iter().filter(|(c, _)| c == parent) {
                let key = (child.clone(), k.clone());
                if !own.contains(&key) && !passed.contains_key(&key) {
                    passed.insert(key, static_name(c, k));
                }
            }
            at = parent.clone();
        }
    }
    statics.extend(passed.keys().cloned());
    for s in out.iter_mut() {
        let Some((c, k)) = static_of(s) else { continue };
        let Stmt::Expr(ExprStmt { expr, span }) = s else { unreachable!("checked") };
        let Expr::Assign(a) = &mut **expr else { unreachable!("checked") };
        let name = Ident::new_no_ctxt(static_name(&c, &k).into(), *span);
        let value = std::mem::replace(&mut a.right, Box::new(Expr::Invalid(Invalid { span: *span })));
        *s = match *value {
            // A static method that doesn't read `this` (the class): a function.
            Expr::Fn(f) if !uses_this(&f.function) => Stmt::Decl(Decl::Fn(FnDecl { ident: name, declare: false, function: f.function })),
            value => Stmt::Decl(Decl::Var(Box::new(VarDecl {
                span: *span,
                kind: VarDeclKind::Var,
                decls: vec![VarDeclarator { span: *span, name: Pat::Ident(BindingIdent { id: name, type_ann: None }), init: Some(Box::new(value)), definite: false }],
                ..Default::default()
            }))),
        };
    }
    struct Reads<'a>(&'a HashSet<(String, String)>, &'a HashMap<(String, String), String>);
    impl Reads<'_> {
        /// The name C's static k has: its own, or the parent's it has.
        fn name(&self, c: &str, k: &str) -> String {
            self.1.get(&(c.to_string(), k.to_string())).cloned().unwrap_or_else(|| static_name(c, k))
        }
    }
    impl VisitMut for Reads<'_> {
        fn visit_mut_expr(&mut self, e: &mut Expr) {
            e.visit_mut_children_with(self);
            if let Expr::Member(m) = e {
                if let (Expr::Ident(c), MemberProp::Ident(k)) = (&*m.obj, &m.prop) {
                    if self.0.contains(&(c.sym.to_string(), k.sym.to_string())) {
                        *e = Expr::Ident(Ident::new_no_ctxt(self.name(&c.sym, &k.sym).into(), m.span));
                    }
                }
            }
        }
        fn visit_mut_simple_assign_target(&mut self, t: &mut SimpleAssignTarget) {
            t.visit_mut_children_with(self);
            if let SimpleAssignTarget::Member(m) = t {
                if let (Expr::Ident(c), MemberProp::Ident(k)) = (&*m.obj, &m.prop) {
                    if self.0.contains(&(c.sym.to_string(), k.sym.to_string())) {
                        *t = SimpleAssignTarget::Ident(BindingIdent { id: Ident::new_no_ctxt(self.name(&c.sym, &k.sym).into(), m.span), type_ann: None });
                    }
                }
            }
        }
    }
    let mut reads = Reads(&statics, &passed);
    for s in out.iter_mut() {
        s.visit_mut_with(&mut reads);
    }
    let mut handed = HandedOn { of: HashMap::new() };
    for (c, k) in &statics {
        let n = passed.get(&(c.clone(), k.clone())).cloned().unwrap_or_else(|| static_name(c, k));
        handed.of.entry(c.clone()).or_default().push((k.clone(), n));
    }
    handed.of.values_mut().for_each(|k| k.sort());
    for s in out.iter_mut() {
        s.visit_mut_with(&mut handed);
    }
    // A class the module exports by name (`exports.C = C`): its statics too,
    // so a module that imports C reads `C.k` as this one's `C__k`.
    let named: HashSet<String> = out
        .iter()
        .filter_map(|s| match s {
            Stmt::Expr(ExprStmt { expr, .. }) => named_export(expr).and_then(|(k, v)| matches!(v.unwrap_parens(), Expr::Ident(i) if *i.sym == *k).then_some(k)),
            _ => None,
        })
        .collect();
    let mut sorted: Vec<&(String, String)> = statics.iter().filter(|(c, _)| named.contains(c)).collect();
    sorted.sort();
    for (c, k) in sorted {
        let n = static_name(c, k);
        let value = passed.get(&(c.clone(), k.clone())).cloned().unwrap_or_else(|| n.clone());
        let target = MemberExpr {
            span: Default::default(),
            obj: Box::new(Expr::Ident(Ident::new_no_ctxt("exports".into(), Default::default()))),
            prop: MemberProp::Ident(IdentName::new(n.clone().into(), Default::default())),
        };
        out.push(Stmt::Expr(ExprStmt {
            span: Default::default(),
            expr: Box::new(Expr::Assign(AssignExpr {
                span: Default::default(),
                op: AssignOp::Assign,
                left: AssignTarget::Simple(SimpleAssignTarget::Member(target)),
                right: Box::new(Expr::Ident(Ident::new_no_ctxt(value.into(), Default::default()))),
            })),
        }));
    }
}

/// A `switch` as `{ const v = subject; if (v === a || v === b) {...} else
/// if ... else {...} }`: cases that share a body are joined with `||`, one
/// that falls through takes the next ones' statements, and `default` is
/// the last `else` (only when it is the last case, as it nearly always is).
fn switch_as_ifs(sw: &SwitchStmt) -> Option<Stmt> {
    let span = sw.span;
    let name = format!("switchValue{}", sw.span.lo.0);
    let value = || Box::new(Expr::Ident(Ident::new_no_ctxt(name.clone().into(), span)));
    if sw.cases.iter().enumerate().any(|(n, c)| c.test.is_none() && n + 1 != sw.cases.len()) {
        return None;
    }
    let stops = |body: &[Stmt]| body.last().is_some_and(|s| ends(s) || matches!(s, Stmt::Break(b) if b.label.is_none()) || matches!(s, Stmt::Continue(_)));
    let flat = |c: &SwitchCase| -> Vec<Stmt> {
        match c.cons.as_slice() {
            [Stmt::Block(b)] => b.stmts.clone(),
            cons => cons.to_vec(),
        }
    };
    let mut arms: Vec<(Option<Expr>, Vec<Stmt>)> = Vec::new();
    let mut tests: Vec<Expr> = Vec::new();
    for (n, c) in sw.cases.iter().enumerate() {
        let Some(t) = c.test.as_deref() else {
            let mut body = flat(c);
            if matches!(body.last(), Some(Stmt::Break(b)) if b.label.is_none()) {
                body.pop();
            }
            arms.push((None, body));
            break;
        };
        tests.push(Expr::Bin(BinExpr { span, op: BinaryOp::EqEqEq, left: value(), right: Box::new(t.clone()) }));
        if c.cons.is_empty() && n + 1 < sw.cases.len() {
            continue;
        }
        let mut body = flat(c);
        let mut next = n;
        while !stops(&body) && next + 1 < sw.cases.len() {
            next += 1;
            body.extend(flat(&sw.cases[next]));
        }
        if matches!(body.last(), Some(Stmt::Break(b)) if b.label.is_none()) {
            body.pop();
        }
        // A `break` left inside (in an `if`) would leave the loop around it.
        if body.iter().any(|s| breaks_out(s)) {
            return None;
        }
        let test = tests.drain(..).reduce(|a, b| Expr::Bin(BinExpr { span, op: BinaryOp::LogicalOr, left: Box::new(a), right: Box::new(b) }))?;
        arms.push((Some(test), body));
    }
    let block = |stmts: Vec<Stmt>| Stmt::Block(BlockStmt { span, ctxt: Default::default(), stmts });
    let mut chain: Option<Stmt> = None;
    for (test, body) in arms.into_iter().rev() {
        chain = Some(match test {
            None => block(body),
            Some(t) => Stmt::If(IfStmt { span, test: Box::new(t), cons: Box::new(block(body)), alt: chain.map(Box::new) }),
        });
    }
    let decl = Stmt::Decl(Decl::Var(Box::new(VarDecl {
        span,
        ctxt: Default::default(),
        kind: VarDeclKind::Const,
        declare: false,
        decls: vec![VarDeclarator { span, name: Pat::Ident(BindingIdent { id: Ident::new_no_ctxt(name.clone().into(), span), type_ann: None }), init: Some(sw.discriminant.clone()), definite: false }],
    })));
    Some(block(vec![decl, chain?]))
}

/// A `break` (not inside a loop or switch of its own) somewhere in a statement.
fn breaks_out(s: &Stmt) -> bool {
    match s {
        Stmt::Break(b) => b.label.is_none(),
        Stmt::Block(b) => b.stmts.iter().any(breaks_out),
        Stmt::If(i) => breaks_out(&i.cons) || i.alt.as_deref().is_some_and(breaks_out),
        Stmt::Try(t) => t.block.stmts.iter().any(breaks_out) || t.handler.as_ref().is_some_and(|h| h.body.stmts.iter().any(breaks_out)) || t.finalizer.as_ref().is_some_and(|f| f.stmts.iter().any(breaks_out)),
        Stmt::Labeled(l) => breaks_out(&l.body),
        _ => false,
    }
}

/// `F.prototype = { m: function () {...}, k: 1 }` at the top: the
/// `F.prototype.m = function () {...}` the porter reads as F's methods, one
/// to a key. (A getter, a spread or a computed key leaves it as it is.)
fn prototype_literals(script: &mut Script) {
    let mut out = Vec::with_capacity(script.body.len());
    for s in script.body.drain(..) {
        let spread = (|| {
            let Stmt::Expr(ExprStmt { expr, span }) = &s else { return None };
            let Expr::Assign(a) = &**expr else { return None };
            if a.op != AssignOp::Assign {
                return None;
            }
            let AssignTarget::Simple(SimpleAssignTarget::Member(target)) = &a.left else { return None };
            prototype_of(&Expr::Member(target.clone()))?;
            let Expr::Object(o) = &*a.right else { return None };
            let mut parts = Vec::new();
            for prop in &o.props {
                let PropOrSpread::Prop(prop) = prop else { return None };
                let (key, value) = match &**prop {
                    Prop::KeyValue(kv) => (prop_name(&kv.key)?, kv.value.clone()),
                    Prop::Method(m) => (prop_name(&m.key)?, Box::new(Expr::Fn(FnExpr { ident: None, function: m.function.clone() }))),
                    _ => return None,
                };
                let left = MemberExpr { span: *span, obj: Box::new(Expr::Member(target.clone())), prop: MemberProp::Ident(IdentName::new(key.into(), *span)) };
                parts.push(Stmt::Expr(ExprStmt {
                    span: *span,
                    expr: Box::new(Expr::Assign(AssignExpr { span: *span, op: AssignOp::Assign, left: AssignTarget::Simple(SimpleAssignTarget::Member(left)), right: value })),
                }));
            }
            Some(parts)
        })();
        match spread {
            Some(parts) => out.extend(parts),
            None => out.push(s),
        }
    }
    script.body = out;
}

/// A plain property name (`clone`, `'clone'`) that is an identifier.
fn prop_name(k: &PropName) -> Option<String> {
    let name = match k {
        PropName::Ident(i) => i.sym.to_string(),
        PropName::Str(s) => s.value.to_string_lossy().to_string(),
        _ => return None,
    };
    (!name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '$') && !name.starts_with(|c: char| c.is_ascii_digit())).then_some(name)
}

/// `CSG = function() {...}` at the top of a script, with no `var`: sloppy
/// JavaScript makes it a global. It is the module's function `CSG`.
fn implicit_globals(script: &mut Script) {
    // What the script declares at its top: `var`, `function`, `class`.
    let bound: HashSet<String> = script
        .body
        .iter()
        .flat_map(|s| match s {
            Stmt::Decl(Decl::Var(v)) => v.decls.iter().filter_map(|d| match &d.name {
                Pat::Ident(i) => Some(i.id.sym.to_string()),
                _ => None,
            }).collect::<Vec<_>>(),
            Stmt::Decl(Decl::Fn(f)) => vec![f.ident.sym.to_string()],
            Stmt::Decl(Decl::Class(c)) => vec![c.ident.sym.to_string()],
            _ => vec![],
        })
        .collect();
    let mut seen: HashSet<String> = HashSet::new();
    for stmt in &mut script.body {
        let Stmt::Expr(ExprStmt { expr, .. }) = stmt else { continue };
        let Expr::Assign(a) = &**expr else { continue };
        let AssignTarget::Simple(SimpleAssignTarget::Ident(target)) = &a.left else { continue };
        // (Only its first assignment: a later one changes it.)
        if a.op != AssignOp::Assign || bound.contains(&*target.id.sym) || !seen.insert(target.id.sym.to_string()) || matches!(&*target.id.sym, "module" | "exports") {
            continue;
        }
        let Expr::Fn(f) = &*a.right else { continue };
        let ident = Ident::new_no_ctxt(target.id.sym.clone(), target.id.span);
        *stmt = Stmt::Decl(Decl::Fn(FnDecl { ident, declare: false, function: f.function.clone() }));
    }
}

fn top_arrows_to_functions(script: &mut Script) {
    for stmt in &mut script.body {
        // `module.exports = (versions, range) => {...}`: a function, exported.
        if let Stmt::Expr(ExprStmt { expr, .. }) = stmt {
            if let Expr::Assign(assign) = &mut **expr {
                if is_exports_target(&assign.left) && assign.op == AssignOp::Assign {
                    if let Expr::Arrow(a) = &*assign.right {
                        assign.right = Box::new(Expr::Fn(FnExpr { ident: None, function: Box::new(arrow_function(a)) }));
                    }
                }
            }
            continue;
        }
        let Stmt::Decl(Decl::Var(v)) = stmt else { continue };
        if v.decls.len() != 1 || !matches!(v.decls[0].name, Pat::Ident(_)) {
            continue;
        }
        let Some(Expr::Arrow(a)) = v.decls[0].init.as_deref() else { continue };
        let body = match &*a.body {
            BlockStmtOrExpr::BlockStmt(b) => b.clone(),
            BlockStmtOrExpr::Expr(e) => BlockStmt {
                span: e.span(),
                ctxt: Default::default(),
                stmts: vec![Stmt::Return(ReturnStmt { span: e.span(), arg: Some(e.clone()) })],
            },
        };
        let function = Function {
            params: a.params.iter().map(|p| Param { span: p.span(), decorators: vec![], pat: p.clone() }).collect(),
            decorators: vec![],
            span: a.span,
            ctxt: a.ctxt,
            body: Some(body),
            is_generator: a.is_generator,
            is_async: a.is_async,
            type_params: None,
            return_type: None,
        };
        v.decls[0].init = Some(Box::new(Expr::Fn(FnExpr { ident: None, function: Box::new(function) })));
    }
}

/// An arrow function written as a `function` (at the top, where `this` is nothing).
fn arrow_function(a: &ArrowExpr) -> Function {
    let body = match &*a.body {
        BlockStmtOrExpr::BlockStmt(b) => b.clone(),
        BlockStmtOrExpr::Expr(e) => BlockStmt { span: e.span(), ctxt: Default::default(), stmts: vec![Stmt::Return(ReturnStmt { span: e.span(), arg: Some(e.clone()) })] },
    };
    Function {
        params: a.params.iter().map(|p| Param { span: p.span(), decorators: vec![], pat: p.clone() }).collect(),
        decorators: vec![],
        span: a.span,
        ctxt: a.ctxt,
        body: Some(body),
        is_generator: a.is_generator,
        is_async: a.is_async,
        type_params: None,
        return_type: None,
    }
}

/// What the library port tells the test port: its functions and how many
/// parameters each takes, and which can throw.
#[derive(Clone)]
pub struct Library {
    /// The module the library's file became (`negotiator`, `negotiator_libCharset`).
    module: String,
    /// The module's export: a function called `name` (or, for a JSON file,
    /// the variable `value`).
    name: String,
    /// `exports.key = value`: variables of the module, read as `m.key`.
    values: HashSet<String>,
    /// Functions that read `arguments`: they take every argument, as a list, last.
    variadic: HashSet<String>,
    arity: HashMap<String, usize>,
    throwing: HashSet<String>,
    /// Constructors with prototype methods: class → method → function.
    classes: HashMap<String, HashMap<String, String>>,
    /// Those written as `class C {...}`: called without `new`, they throw.
    strict_classes: HashSet<String>,
    /// Its functions that aren't exported (helpers).
    private: HashSet<String>,
    /// Its async functions: called with `await`.
    asyncs: HashSet<String>,
}

/// The library's files, ported each into its own module.
struct Modules {
    dir: PathBuf,
    package: String,
    done: HashMap<PathBuf, Rc<Library>>,
    stack: Vec<PathBuf>,
    /// Each module, its source file, its code and its package, in the order ported.
    code: Vec<(String, String, String, String)>,
    /// Modules in a circle, required while they're being ported: what they
    /// have (functions, classes, values), from a first pass over them.
    outlines: HashMap<PathBuf, Rc<Library>>,
    /// Inside such a first pass: its problems and code don't count.
    outlining: usize,
    /// Modules an `export *` left out, each with why: they use what isn't
    /// ported yet (`Intl`), and the rest of the package stands without them.
    left_out: Vec<String>,
    /// Whether a class of the package extends another (see `Porter::inherits`).
    inherits: bool,
    /// Functions left out, each with why: they use a browser's or Node's own
    /// API (`XMLHttpRequest`), and throw when they're called.
    left_out_funcs: Vec<String>,
}

impl Modules {
    fn port(&mut self, file: &Path, module: &str) -> Result<Rc<Library>> {
        if let Some(lib) = self.done.get(file) {
            return Ok(lib.clone());
        }
        let (root, package) = self.owner(file);
        let label = if root == canonical(&self.dir) { file_label(file, &self.dir) } else { format!("{}/{}", package, file_label(file, &root)) };
        let source = std::fs::read_to_string(file).map_err(|e| CompileError::new(format!("couldn't read {}: {}", file.display(), e)))?;
        // Files that require each other: the one still being ported is
        // outlined (what it has, its code thrown away), and its modules
        // import each other. What it calls may throw, as far as we know.
        if self.stack.iter().any(|f| f == file) {
            if let Some(lib) = self.outlines.get(file) {
                return Ok(lib.clone());
            }
            if self.outlining > 0 {
                return Ok(Rc::new(Library { module: module.to_string(), name: String::new(), values: HashSet::new(), variadic: HashSet::new(), arity: HashMap::new(), throwing: HashSet::new(), classes: HashMap::new(), strict_classes: HashSet::new(), private: HashSet::new(), asyncs: HashSet::new() }));
            }
            let (done, code) = (self.done.clone(), self.code.len());
            self.outlining += 1;
            let result = port_library(self, file, &source, &label, module);
            self.outlining -= 1;
            self.done = done;
            self.code.truncate(code);
            let (mut lib, _) = result?;
            let mut throwing: HashSet<String> = lib.arity.keys().cloned().collect();
            throwing.extend(lib.classes.values().flat_map(|m| m.values().cloned()));
            throwing.extend(lib.classes.keys().map(|c| format!("{}_new", c)));
            lib.throwing = throwing;
            let lib = Rc::new(lib);
            self.outlines.insert(file.to_path_buf(), lib.clone());
            return Ok(lib);
        }
        // `require('./db.json')`: its value, parsed when the module loads.
        if file.extension().is_some_and(|x| x == "json") {
            if serde_json::from_str::<serde_json::Value>(&source).is_err() {
                return Err(CompileError::new(format!("{}: this isn't JSON", label)));
            }
            let lib = Rc::new(Library {
                module: module.to_string(),
                name: "value".into(),
                values: HashSet::from(["value".to_string()]),
                variadic: HashSet::new(),
                arity: HashMap::new(),
                throwing: HashSet::new(),
                classes: HashMap::new(),
                strict_classes: HashSet::new(),
                private: HashSet::new(),
                asyncs: HashSet::new(),
            });
            self.done.insert(file.to_path_buf(), lib.clone());
            self.code.push((module.to_string(), label, format!("var value: Any = json.parse({})\n", quote(source.trim_end())), package));
            return Ok(lib);
        }
        self.stack.push(file.to_path_buf());
        // (What the whole package is for, written for here.)
        let stand_in = STAND_INS.iter().find(|(name, _)| *name == package).filter(|_| self.stack.len() > 1).map(|(_, s)| s.to_string()).or_else(|| lodash_file(&package, &file_label(file, &root)));
        let mut source = stand_in.unwrap_or(source);
        for (_, from, to) in PATCHES.iter().filter(|(of, ..)| *of == package) {
            source = source.replace(from, to);
        }
        let result = port_library(self, file, &source, &label, module);
        self.stack.pop();
        let (lib, code) = result?;
        let lib = Rc::new(lib);
        self.done.insert(file.to_path_buf(), lib.clone());
        // `module.exports = require('./x')`: importers use x itself.
        if lib.module == module {
            self.code.push((module.to_string(), label, code, package));
        }
        Ok(lib)
    }

    /// `require('./lib/charset')` from `from`: the file. A bare name
    /// (`require('content-type')`) is a package in a `node_modules` folder
    /// here or further up, as Node finds it.
    fn resolve(&self, from: &Path, spec: &str) -> Option<PathBuf> {
        if spec.starts_with('.') || spec.starts_with('/') {
            return file_at(&from.parent()?.join(spec));
        }
        let mut dir = from.parent();
        while let Some(d) = dir {
            let base = d.join("node_modules").join(spec);
            if base.join("package.json").is_file() {
                if let Some(main) = dependency_main(&base) {
                    return Some(main);
                }
            }
            if let Some(f) = file_at(&base) {
                return Some(f);
            }
            dir = d.parent();
        }
        None
    }

    /// The package a file belongs to: the nearest folder above it with a
    /// `package.json`, and the package's name.
    fn owner(&self, file: &Path) -> (PathBuf, String) {
        let top = canonical(&self.dir);
        let mut dir = file.parent();
        while let Some(d) = dir {
            if d == top {
                break;
            }
            if let Some(name) = package_name(d) {
                return (d.to_path_buf(), name);
            }
            dir = d.parent();
        }
        (top.clone(), package_name(&top).unwrap_or_else(|| self.package.clone()))
    }

    /// The module a library file becomes: `<package>_<path>`, or for a
    /// package it depends on, `<dependency>` (its main file) or
    /// `<dependency>_<path>`.
    fn module_for(&self, file: &Path) -> String {
        let (root, package) = self.owner(file);
        let prefix = if root == canonical(&self.dir) { self.package.clone() } else { identifier_for(&package) };
        if root != canonical(&self.dir) && dependency_main(&root).as_deref() == Some(file) {
            return prefix;
        }
        let rel = file.strip_prefix(&root).unwrap_or(file).with_extension("");
        let rel = rel.display().to_string().replace(['/', '\\'], "_");
        format!("{}_{}", prefix, identifier_for(&rel))
    }
}

fn canonical(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// `./x` as Node finds it: the file, `.js` added, or the folder's `index.js`.
/// The file of the package a test imports, when it isn't the main one:
/// `import classNames from '../dedupe.js'` or `require('classnames/bind')`.
/// What a file requires or imports, as written (`../fixtures/x.js`).
fn required_specs(text: &str) -> Vec<String> {
    let mut specs = Vec::new();
    for (i, _) in text.match_indices(|c| c == '\'' || c == '"') {
        let q = &text[i..i + 1];
        let rest = &text[i + 1..];
        let Some(end) = rest.find(q) else { continue };
        let spec = &rest[..end];
        let before = text[..i].trim_end();
        if (before.ends_with("from") || before.ends_with("require(") || before.ends_with("import")) && !specs.iter().any(|s| s == spec) {
            specs.push(spec.to_string());
        }
    }
    specs
}

fn other_entry(text: &str, test: &Path, dir: &Path, package: &str, main: &Path) -> Option<PathBuf> {
    let main = canonical(main);
    let top = canonical(dir);
    let specs = required_specs(text);
    specs.into_iter().find_map(|spec| {
        let file = if spec.starts_with('.') {
            file_at(&test.parent()?.join(&spec))?
        } else if let Some(sub) = spec.strip_prefix(&format!("{}/", package)) {
            file_at(&dir.join(sub))?
        } else {
            return None;
        };
        let file = canonical(&file);
        let inside = file.strip_prefix(&top).ok()?.to_path_buf();
        let js = file.extension().is_some_and(|e| e == "js" || e == "cjs" || e == "mjs");
        let tests = inside.components().any(|c| ["node_modules", "test", "tests"].contains(&&*c.as_os_str().to_string_lossy()));
        (file != main && js && !tests).then_some(file)
    })
}

/// Whether all a test requires of its package are files that aren't there,
/// by names that aren't the main file's (`../src/lib/util/assertString`).
fn absent_entry(text: &str, test: &Path, package: &str, main: &Path) -> bool {
    let specs: Vec<String> = required_specs(text).into_iter().filter(|s| s.starts_with('.') || s == package || s.starts_with(&format!("{}/", package))).collect();
    let stem = |p: &Path| p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let names = ["index", "src", "lib", "dist", "main", "", ".", "..", package];
    !specs.is_empty()
        && specs.iter().all(|s| {
            let name = stem(Path::new(s));
            s.starts_with('.') && !names.contains(&&*name) && name != stem(main) && test.parent().and_then(|p| file_at(&p.join(s))).is_none()
        })
}

fn file_at(base: &Path) -> Option<PathBuf> {
    // TypeScript's own `import './rules'` is `rules.ts` (or `rules/index.ts`).
    [
        base.to_path_buf(),
        base.with_extension("js"),
        PathBuf::from(format!("{}.js", base.display())),
        PathBuf::from(format!("{}.ts", base.display())),
        base.join("index.js"),
        base.join("index.ts"),
        // An ES module's `import './rules.js'`, written before it's compiled.
        match base.extension().and_then(|e| e.to_str()) {
            Some("js") => base.with_extension("ts"),
            Some("mjs") => base.with_extension("mts"),
            _ => base.to_path_buf(),
        },
    ]
        .into_iter()
        .find(|p| p.is_file())
        .map(|p| canonical(&p))
}

/// A main file built from other sources (minified, its lines thousands of
/// characters long, or compiled from TypeScript) whose source map
/// (`main.js.map`, or its `sourceMappingURL`) holds every source it was
/// built from, each the package's own: those sources written out as a
/// package of their own, in a folder of the system's temporary files, and
/// the one the bundle was built from (named as the bundle is:
/// `marked.esm.js` is `marked.ts`, or else its last source).
fn original_sources(dir: &Path, main: &Path, source: &str) -> Option<(PathBuf, PathBuf)> {
    let longest = source.lines().map(str::len).max().unwrap_or(0);
    let minified = longest > 5000 || (source.len() > 20000 && source.lines().count() * 300 < source.len());
    let tail = source.trim_end().lines().last().unwrap_or("");
    let named = tail.strip_prefix("//# sourceMappingURL=").or_else(|| tail.strip_prefix("//@ sourceMappingURL=")).map(str::trim).filter(|u| !u.starts_with("data:"));
    let map_path = match named {
        Some(u) => main.parent()?.join(u),
        None => PathBuf::from(format!("{}.map", main.display())),
    };
    let map: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&map_path).ok()?).ok()?;
    let sources = map["sources"].as_array()?;
    let contents = map["sourcesContent"].as_array()?;
    if sources.is_empty() || sources.len() != contents.len() || contents.iter().any(|c| !c.is_string()) {
        return None;
    }
    // Other packages bundled in: not the package's own sources to port.
    let names: Vec<&str> = sources.iter().filter_map(|s| s.as_str()).collect();
    if names.iter().any(|n| n.contains("node_modules")) {
        return None;
    }
    let typescript = names.iter().any(|n| super::strip_types::is_typescript(n));
    if !minified && !typescript {
        return None;
    }
    let root = std::env::temp_dir().join(format!("ely-sources-{}-{}", std::process::id(), main.file_stem()?.to_string_lossy()));
    let _ = std::fs::remove_dir_all(&root);
    let main_dir = main.parent()?.strip_prefix(dir).ok()?.to_path_buf();
    let source_root = map["sourceRoot"].as_str().unwrap_or("");
    let mut written = Vec::new();
    for (s, c) in sources.iter().zip(contents) {
        let s = format!("{}{}", source_root, s.as_str()?);
        let s = s.trim_start_matches("webpack://").trim_start_matches("file://");
        // Its path from the package's folder, kept inside the new one.
        let mut parts: Vec<String> = main_dir.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
        for part in s.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop();
                }
                p => parts.push(p.to_string()),
            }
        }
        if parts.is_empty() {
            return None;
        }
        let path = root.join(parts.join("/"));
        std::fs::create_dir_all(path.parent()?).ok()?;
        std::fs::write(&path, c.as_str()?).ok()?;
        written.push(path);
    }
    // The package's manifest and license go with them (`main`: the source).
    let stem = main.file_name()?.to_string_lossy().split('.').next()?.to_string();
    let entry = written.iter().find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().split('.').next() == Some(stem.as_str()))).or(written.last())?.clone();
    let mut manifest: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("package.json")).ok()?).ok()?;
    let rel = entry.strip_prefix(&root).ok()?.display().to_string().replace('\\', "/");
    manifest["main"] = serde_json::Value::String(format!("./{}", rel));
    if let Some(m) = manifest.as_object_mut() {
        m.remove("exports");
        m.remove("module");
    }
    std::fs::write(root.join("package.json"), serde_json::to_string_pretty(&manifest).ok()?).ok()?;
    for f in std::fs::read_dir(dir).ok()?.flatten() {
        let n = f.file_name().to_string_lossy().to_uppercase();
        if n.starts_with("LICENSE") || n.starts_with("LICENCE") || n.starts_with("COPYING") {
            let _ = std::fs::copy(f.path(), root.join(f.file_name()));
        }
    }
    Some((canonical(&root), canonical(&entry)))
}

/// The `name` in a folder's `package.json`.
fn package_name(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("package.json")).ok()?;
    let manifest: serde_json::Value = serde_json::from_str(&text).ok()?;
    manifest["name"].as_str().map(String::from)
}

/// The main file package.json names: `main`, or for an ES module package
/// `exports` (a file, or the "." entry's `import` / `require` / `default`).
fn named_main(manifest: &serde_json::Value) -> Option<&str> {
    let entry = &manifest["exports"];
    let dot = if entry.get(".").is_some() { &entry["."] } else { entry };
    let from_exports = dot.as_str().or_else(|| ["require", "import", "node", "default"].iter().find_map(|k| match &dot[*k] {
        serde_json::Value::String(s) => Some(s.as_str()),
        v => v["default"].as_str(),
    }));
    manifest["main"].as_str().or(from_exports)
}

/// The package's other builds of the same code, as package.json names them:
/// its ES modules, then the one for anything but Node.
fn other_builds(manifest: &serde_json::Value, dir: &Path) -> Vec<(&'static str, String)> {
    fn file(v: &serde_json::Value) -> Option<&str> {
        v.as_str().or_else(|| v["default"].as_str())
    }
    let entry = &manifest["exports"];
    let dot = if entry.get(".").is_some() { &entry["."] } else { entry };
    let other = dot.get("node").and(file(dot));
    let main = named_main(manifest).and_then(|m| main_at(dir, m));
    let mut seen: Vec<PathBuf> = main.into_iter().map(|m| canonical(&m)).collect();
    let found = [("ES modules", manifest["module"].as_str()), ("ES modules", file(&dot["import"])), ("ES modules", manifest["jsnext:main"].as_str()), ("ES modules", Some("esm/index.js")), ("browsers", other), ("browsers", manifest["browser"].as_str())];
    found
        .into_iter()
        .filter_map(|(build, f)| Some((build, f?)))
        .filter(|(_, f)| {
            let at = canonical(&dir.join(f));
            let new = at.is_file() && !seen.contains(&at);
            seen.push(at);
            new
        })
        .map(|(build, f)| (build, f.to_string()))
        .collect()
}

/// The main file `named` in the package at `dir`, as Node finds it: as
/// written, with `.js`, or a folder's `index.js`.
fn main_at(dir: &Path, named: &str) -> Option<PathBuf> {
    [dir.join(named), dir.join(format!("{}.js", named)), dir.join(named).join("index.js")].into_iter().find(|p| p.is_file())
}

/// The source of a main file that a build step makes (`dist/index.cjs`, left
/// out of the repository): package.json's `source`, what tsup is told to
/// build, the file of the same name in `src`, or `src/index`.
fn source_entry(dir: &Path, manifest: &serde_json::Value, named: &str) -> Option<PathBuf> {
    const CODE: [&str; 5] = ["ts", "mts", "js", "mjs", "cjs"];
    let stem = Path::new(named).file_name()?.to_string_lossy().split('.').next()?.to_string();
    let code = |p: &PathBuf| p.is_file() && p.extension().is_some_and(|e| CODE.iter().any(|c| e == *c)) && canonical(p).starts_with(canonical(dir));
    if let Some(f) = manifest["source"].as_str().map(|s| dir.join(s)).filter(|p| code(p)) {
        return Some(f);
    }
    // `entry: ['src/index.ts']` or `entry: { index: 'src/index.ts' }`.
    for config in ["tsup.config.ts", "tsup.config.js", "tsup.config.mjs", "tsup.config.cjs"] {
        let Ok(text) = std::fs::read_to_string(dir.join(config)) else { continue };
        let Some(at) = text.find("entry:") else { continue };
        let rest = &text[at..];
        let list = &rest[..rest.find([']', '}']).unwrap_or(rest.len())];
        let files: Vec<PathBuf> = list.split(['\'', '"', '`']).skip(1).step_by(2).map(|s| dir.join(s)).filter(|p| code(p)).collect();
        if let Some(f) = files.iter().find(|p| p.file_stem().is_some_and(|s| *s == *stem)).or(files.first()) {
            return Some(f.clone());
        }
    }
    let places = [dir.join("src").join(&stem), dir.join("src/index"), dir.join("index")];
    places.iter().flat_map(|p| CODE.map(|e| PathBuf::from(format!("{}.{}", p.display(), e)))).find(|p| code(p))
}

/// A package's main file: its `main`, or `index.js`, or the source of one
/// that isn't built.
fn package_main(dir: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(dir.join("package.json")).ok()?;
    let manifest: serde_json::Value = serde_json::from_str(&text).ok()?;
    let named = manifest["main"].as_str().unwrap_or("index.js");
    file_at(&dir.join(named)).or_else(|| source_entry(dir, &manifest, named).map(|f| canonical(&f)))
}

/// A dependency's main file: for a package of ES modules whose `main` is a
/// CommonJS build of them (`lib/index.cjs`), the modules themselves.
fn dependency_main(dir: &Path) -> Option<PathBuf> {
    let main = package_main(dir)?;
    let manifest: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("package.json")).ok()?).ok()?;
    let built = manifest["type"].as_str() == Some("module") && main.extension().is_some_and(|e| e == "cjs") || main.to_string_lossy().ends_with(".min.js");
    let modules = || other_builds(&manifest, dir).into_iter().find(|(build, _)| *build == "ES modules").and_then(|(_, f)| file_at(&dir.join(f)));
    built.then(modules).flatten().or(Some(main))
}

/// `B.prototype = Object.create(A.prototype)`: B and A.
fn prototype_chain(e: &Expr) -> Option<(String, String)> {
    let Expr::Assign(a) = e else { return None };
    let AssignTarget::Simple(SimpleAssignTarget::Member(m)) = &a.left else { return None };
    let class = prototype_of(&Expr::Member(m.clone()))?;
    let Expr::Call(c) = &*a.right else { return None };
    let Callee::Expr(callee) = &c.callee else { return None };
    let Expr::Member(f) = &**callee else { return None };
    if !matches!((&*f.obj, &f.prop), (Expr::Ident(o), MemberProp::Ident(p)) if &*o.sym == "Object" && &*p.sym == "create") || c.args.len() != 1 {
        return None;
    }
    let parent = prototype_of(&c.args[0].expr)?;
    Some((class, parent))
}

/// The browser's or Node's own API a function uses (`new XMLHttpRequest()`,
/// `require('stream')`, `stream.on('data', ...)`), which a port doesn't have.
/// Summary: Every name the package binds itself (a variable, a destructured
/// `require`, a function, a class), so its own `Blob` isn't the browser's.
fn bound_names<N: swc_core::ecma::visit::VisitWith<Bound>>(node: &N) -> HashSet<String> {
    let mut b = Bound(HashSet::new());
    node.visit_with(&mut b);
    b.0
}

struct Bound(HashSet<String>);
impl swc_core::ecma::visit::Visit for Bound {
    fn visit_binding_ident(&mut self, i: &BindingIdent) {
        self.0.insert(i.id.sym.to_string());
    }
    fn visit_fn_decl(&mut self, d: &FnDecl) {
        self.0.insert(d.ident.sym.to_string());
        swc_core::ecma::visit::VisitWith::visit_children_with(d, self);
    }
    fn visit_class_decl(&mut self, d: &ClassDecl) {
        self.0.insert(d.ident.sym.to_string());
        swc_core::ecma::visit::VisitWith::visit_children_with(d, self);
    }
}

fn host_api(f: &Function, own: &HashSet<String>) -> Option<String> {
    struct Finder<'a>(Option<String>, &'a HashSet<String>);
    impl swc_core::ecma::visit::Visit for Finder<'_> {
        fn visit_new_expr(&mut self, n: &NewExpr) {
            let name = match &*n.callee {
                Expr::Ident(i) => Some(i.sym.to_string()),
                Expr::Member(m) => match &m.prop {
                    MemberProp::Ident(p) => Some(p.sym.to_string()),
                    _ => None,
                },
                _ => None,
            };
            if let Some(name) = name.filter(|n| HOST_APIS.contains(&n.as_str()) && !self.1.contains(n)) {
                self.0.get_or_insert(name);
            }
            n.visit_children_with(self);
        }
        fn visit_call_expr(&mut self, c: &CallExpr) {
            if let Callee::Expr(callee) = &c.callee {
                let first = c.args.first().and_then(|a| match &*a.expr {
                    Expr::Lit(Lit::Str(s)) => Some(s.value.to_string_lossy().to_string()),
                    _ => None,
                });
                match &**callee {
                    Expr::Ident(i) if &*i.sym == "require" && first.as_deref().is_some_and(|m| NODE_STREAMS.contains(&m.trim_start_matches("node:"))) => {
                        self.0.get_or_insert(format!("require('{}')", first.unwrap_or_default()));
                    }
                    Expr::Member(m) if matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "on") && first.as_deref() == Some("data") => {
                        self.0.get_or_insert("Node's streams".to_string());
                    }
                    _ => {}
                }
            }
            c.visit_children_with(self);
        }
    }
    use swc_core::ecma::visit::VisitWith;
    let mut finder = Finder(None, own);
    f.body.visit_with(&mut finder);
    finder.0
}

/// JavaScript's own functions that Damn has none of its own for, written in
/// JavaScript: a module that uses one (`decodeURIComponent(s)`, or as a
/// value, `xs.map(decodeURIComponent)`) gets it, ported with the rest.
const BORROWED: &[(&str, &str)] = &[
    (
        "decodeURIComponent",
        r#"function damnDecodeUri(text, kept) {
  const s = String(text);
  const odd = () => new URIError('URI malformed');
  const byte = (at) => {
    const hex = s.slice(at + 1, at + 3);
    if (s[at] !== '%' || !/^[0-9a-fA-F][0-9a-fA-F]$/.test(hex)) throw odd();
    return parseInt(hex, 16);
  };
  let out = '';
  let i = 0;
  while (i < s.length) {
    if (s[i] !== '%') { out += s[i]; i++; continue; }
    const start = i;
    const first = byte(i);
    i += 3;
    const more = first < 128 ? 0 : first >= 194 && first < 224 ? 1 : first >= 224 && first < 240 ? 2 : first >= 240 && first < 245 ? 3 : -1;
    if (more < 0) throw odd();
    let code = more === 0 ? first : first % (more === 1 ? 32 : more === 2 ? 16 : 8);
    for (let k = 0; k < more; k++) {
      const next = byte(i);
      if (next < 128 || next > 191) throw odd();
      code = code * 64 + (next - 128);
      i += 3;
    }
    if ((more === 2 && (code < 2048 || (code >= 55296 && code < 57344))) || (more === 3 && (code < 65536 || code > 1114111))) throw odd();
    const c = String.fromCodePoint(code);
    out += kept.includes(c) ? s.slice(start, i) : c;
  }
  return out;
}
function damnDecodeURIComponent(text) { return damnDecodeUri(text, ''); }
function damnDecodeURI(text) { return damnDecodeUri(text, ';/?:@&=+$,#'); }"#,
    ),
    (
        "JSON.stringify",
        r#"function damnJson(value, replacer, space) {
  const indent = typeof space === 'number' ? ' '.repeat(Math.min(10, Math.max(0, Math.floor(space)))) : typeof space === 'string' ? space.slice(0, 10) : '';
  const keys = Array.isArray(replacer) ? replacer.map((k) => String(k)) : null;
  return damnJsonPart({ '': value }, '', value, typeof replacer === 'function' ? replacer : null, keys, indent, '');
}
function damnJsonPart(holder, key, value, replace, keys, indent, pad) {
  let v = value;
  if (v !== null && v !== undefined && typeof v === 'object' && !Array.isArray(v) && typeof v.toJSON === 'function') v = v.toJSON(key);
  if (replace) v = replace.call(holder, key, v);
  if (v === null) return 'null';
  if (v === undefined || typeof v === 'function') return undefined;
  if (typeof v !== 'object') return JSON.stringify(v);
  const inner = pad + indent;
  const parts = [];
  const list = Array.isArray(v);
  if (list) {
    for (let i = 0; i < v.length; i++) {
      const t = damnJsonPart(v, String(i), v[i], replace, keys, indent, inner);
      parts.push(t === undefined ? 'null' : t);
    }
  } else {
    for (const k of keys === null ? Object.keys(v) : keys) {
      const t = damnJsonPart(v, k, v[k], replace, keys, indent, inner);
      if (t !== undefined) parts.push(JSON.stringify(k) + (indent === '' ? ':' : ': ') + t);
    }
  }
  const open = list ? '[' : '{';
  const close = list ? ']' : '}';
  if (parts.length === 0) return open + close;
  return indent === '' ? open + parts.join(',') + close : open + '\n' + inner + parts.join(',\n' + inner) + '\n' + pad + close;
}"#,
    ),
    (
        "atob",
        r#"function damnAtob(text) {
  const abc = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  let s = String(text).replace(/[ \t\n\f\r]/g, '');
  if (s.length % 4 === 0) s = s.replace(/==?$/, '');
  if (s.length % 4 === 1 || /[^A-Za-z0-9+/]/.test(s)) throw new Error('The string to be decoded is not correctly encoded.');
  let out = '';
  for (let i = 0; i < s.length; i += 4) {
    const part = s.slice(i, i + 4);
    let n = 0;
    for (let k = 0; k < 4; k++) n = n * 64 + (k < part.length ? abc.indexOf(part[k]) : 0);
    out += String.fromCharCode(Math.floor(n / 65536));
    if (part.length > 2) out += String.fromCharCode(Math.floor(n / 256) % 256);
    if (part.length > 3) out += String.fromCharCode(n % 256);
  }
  return out;
}"#,
    ),
    (
        "btoa",
        r#"function damnBtoa(text) {
  const abc = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  const s = String(text);
  let out = '';
  for (let i = 0; i < s.length; i += 3) {
    let n = 0;
    for (let k = 0; k < 3; k++) {
      const c = i + k < s.length ? s.charCodeAt(i + k) : 0;
      if (c > 255) throw new Error('Invalid character');
      n = n * 256 + c;
    }
    const left = s.length - i;
    out += abc[Math.floor(n / 262144)] + abc[Math.floor(n / 4096) % 64] + (left > 1 ? abc[Math.floor(n / 64) % 64] : '=') + (left > 2 ? abc[n % 64] : '=');
  }
  return out;
}"#,
    ),
    (
        "util.stripVTControlCharacters",
        r#"function damnStripControl(text) {
  return String(text).replace(/[\u001B\u009B][[\]()#;?]*(?:(?:(?:(?:;[-a-zA-Z\d\/\#&.:=?%@~_]+)*|[a-zA-Z\d]+(?:;[-a-zA-Z\d\/\#&.:=?%@~_]*)*)?(?:\u0007|\u001B\u005C|\u009C))|(?:(?:\d{1,4}(?:;\d{0,4})*)?[\dA-PR-TZcf-nq-uy=><~]))/g, '');
}"#,
    ),
    (
        "escape",
        r#"function damnUnescape(text) {
  return String(text).replace(/%u([0-9a-fA-F]{4})|%([0-9a-fA-F]{2})/g, (all, wide, narrow) => String.fromCharCode(parseInt(wide || narrow, 16)));
}
function damnEscape(text) {
  const s = String(text);
  let out = '';
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    if (/[A-Za-z0-9@*_+\-./]/.test(s[i])) out += s[i];
    else if (c < 256) out += '%' + c.toString(16).toUpperCase().padStart(2, '0');
    else out += '%u' + c.toString(16).toUpperCase().padStart(4, '0');
  }
  return out;
}"#,
    ),
    (
        "Object.prototype.hasOwnProperty",
        r#"function damnOnObject(key) {
  return ['constructor', '__defineGetter__', '__defineSetter__', 'hasOwnProperty', '__lookupGetter__', '__lookupSetter__', 'isPrototypeOf', 'propertyIsEnumerable', 'toString', 'valueOf', '__proto__', 'toLocaleString'].includes(String(key));
}"#,
    ),
    (
        "process",
        r#"function damnProcess(names) {
  const variables = {};
  for (const name of names) {
    const value = process.env[name];
    if (value !== undefined) variables[name] = value;
  }
  return { env: variables, argv: process.argv, platform: '', stdout: process.stdout, stderr: process.stderr, versions: {} };
}"#,
    ),
    (
        "Object",
        r#"function damnObject(value) {
  if (value === null || value === undefined) return {};
  if (typeof value === 'object' || typeof value === 'function') return value;
  const made = {};
  if (typeof value === 'string') for (let i = 0; i < value.length; i++) made[i] = value[i];
  return made;
}"#,
    ),
    (
        "performance.now",
        r#"const damnStarted = Date.now();
function damnNow() {
  return Date.now() - damnStarted;
}"#,
    ),
    (
        "crypto.randomUUID",
        r#"function damnRandomUUID() {
  const b = crypto.getRandomValues(new Uint8Array(16));
  b[6] = b[6] % 16 + 64;
  b[8] = b[8] % 64 + 128;
  const hex = Array.from(b).map((x) => x.toString(16).padStart(2, '0')).join('');
  return [hex.slice(0, 8), hex.slice(8, 12), hex.slice(12, 16), hex.slice(16, 20), hex.slice(20)].join('-');
}"#,
    ),
    (
        "constructor.name",
        r#"function damnClassName(x) {
  if (x === undefined || x === null) throw new TypeError("Cannot read properties of " + x + " (reading 'constructor')");
  const tag = Object.prototype.toString.call(x).slice(8, -1);
  const own = tag === 'Object' || tag === 'Error' ? x.__class : undefined;
  if (!own) return tag;
  return own.startsWith('Js') && own.endsWith('__') ? own.slice(2, -2) : own;
}"#,
    ),
    (
        "Object.getPrototypeOf",
        r#"function damnProto(x) {
  if (x === undefined || x === null) throw new TypeError('Cannot convert undefined or null to object');
  if (typeof x === 'string' && x.charCodeAt(0) === 0 && x.endsWith('.prototype')) return x === '\0Object.prototype' ? null : '\0Object.prototype';
  const tag = Object.prototype.toString.call(x).slice(8, -1);
  const own = tag === 'Object' || tag === 'Error' ? x.__class : undefined;
  return '\0' + (own || tag) + '.prototype';
}"#,
    ),
    ("Object.is", "function damnIs(a, b) { return a === b ? a !== 0 || 1 / a === 1 / b : a !== a && b !== b; }"),
    ("Number.isSafeInteger", "function damnIsSafeInteger(n) { return Number.isInteger(n) && Math.abs(n) <= 9007199254740991; }"),
];

/// Puts the `BORROWED` functions a module uses at its end, and their names
/// where it uses them.
fn borrowed(script: &mut Script) {
    use swc_core::ecma::visit::{VisitMut, VisitMutWith};
    struct Uses<'a>(Vec<&'static str>, &'a HashSet<String>, bool, Vec<String>);
    impl Uses<'_> {
        fn take(&mut self, e: &mut Expr, source: &'static str, name: &str) {
            if !self.0.contains(&source) {
                self.0.push(source);
            }
            *e = Expr::Ident(Ident::new_no_ctxt(name.into(), e.span()));
        }
    }
    impl VisitMut for Uses<'_> {
        fn visit_mut_call_expr(&mut self, c: &mut CallExpr) {
            // (`JSON.stringify(x)` alone is Damn's own.)
            if c.args.len() > 1 {
                if let Callee::Expr(f) = &mut c.callee {
                    if static_member(f) == Some(("JSON", "stringify")) && !self.1.contains("JSON") {
                        self.take(f, "JSON.stringify", "damnJson");
                    }
                }
            }
            // (What's called isn't a value: `Array.isArray(x)`.)
            match &mut c.callee {
                Callee::Expr(f) if static_member(f).is_some_and(|m| of_one(m)) => {}
                f => f.visit_mut_with(self),
            }
            c.args.visit_mut_with(self);
        }
        // `Object.getPrototypeOf(x) === Doc.prototype` is ported as it is: see
        // `binary`.
        fn visit_mut_bin_expr(&mut self, b: &mut BinExpr) {
            let keep = own_prototype(&b.left) || own_prototype(&b.right);
            for e in [&mut b.left, &mut b.right] {
                match e.as_mut() {
                    Expr::Call(c) if keep && matches!(&c.callee, Callee::Expr(f) if static_member(f) == Some(("Object", "getPrototypeOf"))) => c.args.visit_mut_with(self),
                    e => e.visit_mut_with(self),
                }
            }
        }
        // (`typeof decodeURIComponent` needs no function.)
        fn visit_mut_unary_expr(&mut self, u: &mut UnaryExpr) {
            if u.op != UnaryOp::TypeOf {
                u.visit_mut_children_with(self);
            }
        }
        fn visit_mut_expr(&mut self, e: &mut Expr) {
            match &*e {
                Expr::Ident(i) if matches!(&*i.sym, "decodeURIComponent" | "decodeURI") && !self.1.contains(&*i.sym) => {
                    let name = if &*i.sym == "decodeURI" { "damnDecodeURI" } else { "damnDecodeURIComponent" };
                    self.take(e, "decodeURIComponent", name);
                }
                // `typeof Symbol`, `typeof Symbol.toPrimitive`: there are symbols.
                Expr::Unary(u) if u.op == UnaryOp::TypeOf && matches!(&*u.arg, Expr::Ident(i) if &*i.sym == "Symbol") && !self.1.contains("Symbol") => *e = text(u.span, "function"),
                Expr::Unary(u) if u.op == UnaryOp::TypeOf && static_member(&u.arg).is_some_and(|(o, _)| o == "Symbol") && !self.1.contains("Symbol") => *e = text(u.span, "symbol"),
                // `void undefined`, `void 0`: nothing.
                Expr::Unary(u) if u.op == UnaryOp::Void && u.arg.is_ident() => *e = *Expr::undefined(u.span),
                Expr::Member(m) if !self.1.contains("Symbol") && matches!(static_member(e), Some(("Symbol", "toPrimitive" | "toStringTag"))) => {
                    let name = m.prop.as_ident().map(|p| p.sym.to_string()).unwrap_or_default();
                    *e = text(m.span, &format!("@@symbol:{}", name));
                }
                Expr::Member(_) if static_member(e) == Some(("performance", "now")) && !self.1.contains("performance") => self.take(e, "performance.now", "damnNow"),
                Expr::Member(_) if static_member(e) == Some(("crypto", "randomUUID")) && !self.1.contains("crypto") => self.take(e, "crypto.randomUUID", "damnRandomUUID"),
                // `Reflect.get(o, k)`, `Reflect.has(o, k)`, `Reflect.apply(f, self, args)`.
                Expr::Call(c) if !self.1.contains("Reflect") && reflected(c).is_some() => {
                    *e = reflected(c).expect("checked");
                    e.visit_mut_with(self);
                }
                // `hasOwnProperty.call(Object.prototype, key)`: a name every object has.
                Expr::Call(c) if matches!(c.args.as_slice(), [on, _] if static_member(&on.expr) == Some(("Object", "prototype"))) && matches!(&c.callee, Callee::Expr(f) if matches!(&**f, Expr::Member(m) if matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "call"))) => {
                    let mut c = c.clone();
                    let mut f = Expr::Ident(Ident::new_no_ctxt("damnOnObject".into(), c.span));
                    self.take(&mut f, "Object.prototype.hasOwnProperty", "damnOnObject");
                    c.callee = Callee::Expr(Box::new(f));
                    c.args.remove(0);
                    c.args.visit_mut_with(self);
                    *e = Expr::Call(c);
                }
                // `Symbol.prototype.toString.call(s)`.
                Expr::Call(c) if matches!(&c.callee, Callee::Expr(f) if matches!(&**f, Expr::Member(m) if matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "call") && proto_method(&m.obj, "Symbol") == Some("toString"))) => {
                    let mut c = c.clone();
                    c.callee = Callee::Expr(Box::new(Expr::Ident(Ident::new_no_ctxt("String".into(), c.span))));
                    c.args.visit_mut_with(self);
                    *e = Expr::Call(c);
                }
                // `toString` alone: `Object.prototype.toString`.
                Expr::Ident(i) if &*i.sym == "toString" && !self.1.contains("toString") => {
                    let span = i.span;
                    let member = |obj: Expr, name: &str| Expr::Member(MemberExpr { span, obj: Box::new(obj), prop: MemberProp::Ident(IdentName::new(name.into(), span)) });
                    *e = member(member(Expr::Ident(Ident::new_no_ctxt("Object".into(), span)), "prototype"), "toString");
                }
                // `x.constructor.name`: the name of what made x.
                Expr::Member(MemberExpr { span, obj, prop: MemberProp::Ident(name) })
                    if &*name.sym == "name" && matches!(&**obj, Expr::Member(MemberExpr { obj: of, prop: MemberProp::Ident(c), .. }) if &*c.sym == "constructor" && !of.is_this()) =>
                {
                    let (span, Expr::Member(of)) = (*span, &**obj) else { unreachable!("checked") };
                    let mut of = of.obj.clone();
                    of.visit_mut_with(self);
                    let mut call = Expr::Ident(Ident::new_no_ctxt("damnClassName".into(), span));
                    self.take(&mut call, "constructor.name", "damnClassName");
                    *e = Expr::Call(CallExpr { span, callee: Callee::Expr(Box::new(call)), args: vec![ExprOrSpread { spread: None, expr: of }], ..Default::default() });
                }
                // `process` on its own (`const p = process || {}`): what a
                // program has of it, with the variables the module names.
                Expr::Member(m) if matches!(&*m.obj, Expr::Ident(i) if &*i.sym == "process") && !self.1.contains("process") => {
                    if let Expr::Member(MemberExpr { prop: MemberProp::Computed(c), .. }) = e {
                        c.visit_mut_with(self);
                    }
                }
                Expr::Ident(i) if &*i.sym == "process" && !self.1.contains("process") => {
                    let span = i.span;
                    let mut call = Expr::Ident(Ident::new_no_ctxt("damnProcess".into(), span));
                    self.take(&mut call, "process", "damnProcess");
                    let names = self.3.iter().map(|n| Some(ExprOrSpread { spread: None, expr: Box::new(text(span, n)) })).collect();
                    *e = Expr::Call(CallExpr { span, callee: Callee::Expr(Box::new(call)), args: vec![ExprOrSpread { spread: None, expr: Box::new(Expr::Array(ArrayLit { span, elems: names })) }], ..Default::default() });
                }
                // `Object(x)`: x, or an object where it's a plain value.
                Expr::Call(CallExpr { callee: Callee::Expr(f), args, .. }) if args.len() == 1 && matches!(&**f, Expr::Ident(i) if &*i.sym == "Object") && !self.1.contains("Object") => {
                    let mut c = e.as_call().expect("checked").clone();
                    let mut f = Expr::Ident(Ident::new_no_ctxt("damnObject".into(), c.span));
                    self.take(&mut f, "Object", "damnObject");
                    c.callee = Callee::Expr(Box::new(f));
                    c.args.visit_mut_with(self);
                    *e = Expr::Call(c);
                }
                // `RegExp(a, 'g')` is `new RegExp(a, 'g')`.
                Expr::Call(CallExpr { span, callee: Callee::Expr(f), args, .. }) if matches!(&**f, Expr::Ident(i) if &*i.sym == "RegExp") && !self.1.contains("RegExp") => {
                    let mut args = args.clone();
                    args.visit_mut_with(self);
                    *e = Expr::New(NewExpr { span: *span, callee: f.clone(), args: Some(args), ..Default::default() });
                }
                // `Date()`: now, as text.
                Expr::Call(CallExpr { span, callee: Callee::Expr(f), args, .. }) if args.is_empty() && matches!(&**f, Expr::Ident(i) if &*i.sym == "Date") && !self.1.contains("Date") => {
                    let now = Expr::New(NewExpr { span: *span, callee: f.clone(), args: Some(vec![]), ..Default::default() });
                    let text = Expr::Member(MemberExpr { span: *span, obj: Box::new(now), prop: MemberProp::Ident(IdentName::new("toString".into(), *span)) });
                    *e = Expr::Call(CallExpr { span: *span, callee: Callee::Expr(Box::new(text)), args: vec![], ..Default::default() });
                }
                Expr::Ident(i) if &*i.sym == "atob" && !self.1.contains("atob") => self.take(e, "atob", "damnAtob"),
                Expr::Ident(i) if matches!(&*i.sym, "escape" | "unescape") && !self.1.contains(&*i.sym) => {
                    let name = if &*i.sym == "escape" { "damnEscape" } else { "damnUnescape" };
                    self.take(e, "escape", name);
                }
                Expr::Ident(i) if &*i.sym == "btoa" && !self.1.contains("btoa") => self.take(e, "btoa", "damnBtoa"),
                Expr::Member(_) => match static_member(e) {
                    // `xs.filter(Array.isArray)`: a function that calls it.
                    Some(m) if of_one(m) && !self.1.contains(m.0) => {
                        let span = e.span();
                        let x = Ident::new_no_ctxt("damnX".into(), span);
                        let call = Expr::Call(CallExpr { span, callee: Callee::Expr(Box::new(e.clone())), args: vec![ExprOrSpread { spread: None, expr: Box::new(Expr::Ident(x.clone())) }], ..Default::default() });
                        *e = Expr::Arrow(ArrowExpr { span, params: vec![Pat::Ident(BindingIdent { id: x, type_ann: None })], body: Box::new(BlockStmtOrExpr::Expr(Box::new(call))), ..Default::default() });
                    }
                    Some(("Object", "getPrototypeOf")) if self.2 && !self.1.contains("Object") => self.take(e, "Object.getPrototypeOf", "damnProto"),
                    Some(("Object", "is")) if !self.1.contains("Object") => self.take(e, "Object.is", "damnIs"),
                    Some(("Number", "isSafeInteger")) if !self.1.contains("Number") => self.take(e, "Number.isSafeInteger", "damnIsSafeInteger"),
                    _ => e.visit_mut_children_with(self),
                },
                _ => e.visit_mut_children_with(self),
            }
        }
    }
    fn text(span: Span, t: &str) -> Expr {
        Expr::Lit(Lit::Str(Str { span, value: t.into(), raw: None }))
    }
    /// What a call of `Reflect` is without it.
    fn reflected(c: &CallExpr) -> Option<Expr> {
        let Callee::Expr(f) = &c.callee else { return None };
        let Some(("Reflect", name)) = static_member(f) else { return None };
        if c.args.iter().any(|a| a.spread.is_some()) {
            return None;
        }
        let (span, a) = (c.span, |i: usize| c.args[i].expr.clone());
        let called = |obj: Box<Expr>, method: &str, args: Vec<ExprOrSpread>| {
            let callee = Expr::Member(MemberExpr { span, obj, prop: MemberProp::Ident(IdentName::new(method.into(), span)) });
            Expr::Call(CallExpr { span, callee: Callee::Expr(Box::new(callee)), args, ..Default::default() })
        };
        Some(match (name, c.args.len()) {
            ("get", 2) => Expr::Member(MemberExpr { span, obj: a(0), prop: MemberProp::Computed(ComputedPropName { span, expr: a(1) }) }),
            ("has", 2) => Expr::Bin(BinExpr { span, op: BinaryOp::In, left: a(1), right: a(0) }),
            ("ownKeys", 1) => called(Box::new(Expr::Ident(Ident::new_no_ctxt("Object".into(), span))), "keys", c.args.clone()),
            ("apply", 3) => called(a(0), "apply", c.args[1..].to_vec()),
            _ => return None,
        })
    }
    /// JavaScript's functions of one value.
    fn of_one((object, name): (&str, &str)) -> bool {
        match object {
            "Array" => name == "isArray",
            "Number" => matches!(name, "isInteger" | "isFinite" | "isNaN"),
            "Math" => matches!(name, "abs" | "floor" | "ceil" | "round" | "sqrt" | "trunc" | "sign"),
            "Object" => matches!(name, "keys" | "values" | "entries"),
            "JSON" => name == "parse",
            _ => false,
        }
    }
    // `const { stripVTControlCharacters } = require('node:util')`: of Node's
    // modules, what's written here.
    let mut taken = false;
    for s in &mut script.body {
        let Stmt::Decl(Decl::Var(v)) = s else { continue };
        for d in &mut v.decls {
            let (Pat::Object(o), Some(init)) = (&mut d.name, &d.init) else { continue };
            if !required(init).is_some_and(|m| matches!(&*m, "util" | "node:util")) {
                continue;
            }
            let before = o.props.len();
            o.props.retain(|p| !matches!(p, ObjectPatProp::Assign(a) if &*a.key.id.sym == "stripVTControlCharacters"));
            taken |= o.props.len() != before;
        }
        v.decls.retain(|d| !matches!(&d.name, Pat::Object(o) if o.props.is_empty()));
    }
    script.body.retain(|s| !matches!(s, Stmt::Decl(Decl::Var(v)) if v.decls.is_empty()));
    let bound = bound_names(&*script);
    // The variables it may read through a name (`env.NO_COLOR`).
    struct Variables(Vec<String>);
    impl swc_core::ecma::visit::Visit for Variables {
        fn visit_str(&mut self, s: &Str) {
            self.add(&s.value.to_string_lossy());
        }
        fn visit_member_expr(&mut self, m: &MemberExpr) {
            swc_core::ecma::visit::VisitWith::visit_children_with(m, self);
            if let MemberProp::Ident(p) = &m.prop {
                self.add(&p.sym);
            }
        }
    }
    impl Variables {
        fn add(&mut self, n: &str) {
            let like = n.len() > 1 && n.starts_with(|c: char| c.is_ascii_uppercase()) && n.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
            if like && !self.0.iter().any(|v| v == n) {
                self.0.push(n.to_string());
            }
        }
    }
    let mut variables = Variables(Vec::new());
    swc_core::ecma::visit::VisitWith::visit_with(&*script, &mut variables);
    let mut uses = Uses(Vec::new(), &bound, prototypes_compared(script), variables.0);
    if taken {
        struct Named;
        impl VisitMut for Named {
            fn visit_mut_ident(&mut self, i: &mut Ident) {
                if &*i.sym == "stripVTControlCharacters" {
                    i.sym = "damnStripControl".into();
                }
            }
        }
        script.visit_mut_with(&mut Named);
        uses.0.push("util.stripVTControlCharacters");
    }
    script.visit_mut_with(&mut uses);
    for name in uses.0 {
        let Some((_, source)) = BORROWED.iter().find(|(n, _)| *n == name) else { continue };
        let fm = Arc::<SourceMap>::default().new_source_file(FileName::Anon.into(), source.to_string());
        let mut parser = Parser::new(Syntax::Es(Default::default()), StringInput::from(&*fm), None);
        if let Ok(helper) = parser.parse_script() {
            script.body.extend(helper.body);
        }
    }
}

/// `Object.is`: "Object" and "is".
fn static_member(e: &Expr) -> Option<(&str, &str)> {
    let Expr::Member(m) = e else { return None };
    let (Expr::Ident(o), MemberProp::Ident(p)) = (&*m.obj, &m.prop) else { return None };
    Some((&*o.sym, &*p.sym))
}

/// Small packages that only reach for an engine's own objects, in case one is
/// missing or was changed: what each is for, where a package needs it.
const STAND_INS: &[(&str, &str)] = &[
    (
        "side-channel",
        r#"module.exports = function getSideChannel() {
  const kept = new Map();
  return {
    assert: function (key) { if (!kept.has(key)) throw new TypeError('Side channel does not contain the given key'); },
    'delete': function (key) { return kept.delete(key); },
    get: function (key) { return kept.get(key); },
    has: function (key) { return kept.has(key); },
    set: function (key, value) { kept.set(key, value); }
  };
};"#,
    ),
    // (`o[key] = value` makes an own field here, `__proto__` too.)
    ("es-define-property", "module.exports = false;"),
    // (A field copied by its descriptor is that field: a port has no getters
    // or hidden fields in a plain object.)
    (
        "filter-obj",
        r#"function isSet(input) { return Object.prototype.toString.call(input) === '[object Set]'; }
function has(object, key) { return Object.prototype.hasOwnProperty.call(object, key); }
function includeKeys(object, predicate) {
  const result = {};
  if (Array.isArray(predicate) || isSet(predicate)) {
    for (const key of predicate) { if (has(object, key)) result[key] = object[key]; }
  } else {
    for (const key of Object.keys(object)) { if (predicate(key, object[key], object)) result[key] = object[key]; }
  }
  return result;
}
function excludeKeys(object, predicate) {
  if (Array.isArray(predicate) || isSet(predicate)) {
    const set = new Set(predicate);
    return includeKeys(object, function (key) { return !set.has(key); });
  }
  return includeKeys(object, function (key, value, all) { return !predicate(key, value, all); });
}
exports.includeKeys = includeKeys;
exports.excludeKeys = excludeKeys;"#,
    ),
];

/// Lines of a package that need an engine's own object for one small thing:
/// the package, what's written, and what it is in a port.
const PATCHES: &[(&str, &str, &str)] = &[
    // (Constructors as values in a table: functions that make the same.)
    ("ramda", "'@@transducer/init': String,", "'@@transducer/init': function () { return ''; },"),
    ("ramda", "'@@transducer/init': Array,", "'@@transducer/init': function () { return []; },"),
    ("ramda", "'@@transducer/init': Object,", "'@@transducer/init': function () { return {}; },"),
    // (`is(Number, x)`: a program here has no constructors to give, so it
    // gives the name, `is("Number", x)`.)
    (
        "ramda",
        "return val instanceof Ctor || val != null && (val.constructor === Ctor || Ctor.name === 'Object' && typeof val === 'object');",
        "var tag = Object.prototype.toString.call(val).slice(8, -1);\n  return val != null && (tag === Ctor || Ctor === 'Object' && typeof val === 'object');",
    ),
    // (A `URL` only to write a fragment as the web does.)
    ("query-string", "new URL('https://query-string.invalid')", "{hash: ''}"),
    (
        "query-string",
        "hash = throwawayUrl.hash;",
        "hash = throwawayUrl.hash === '#' || throwawayUrl.hash === '' ? '' : '#' + throwawayUrl.hash.slice(1).replace(/[\\u0000- \"<>`\\u007F-\\uFFFF]+/g, part => encodeURIComponent(part));",
    ),
];

/// What a file of lodash is here, where it isn't ported as it's written
/// (`stand_ins/lodash.js`). Its main file, all of lodash in one function,
/// is the list of its functions, each ported from its own file.
fn lodash_file(package: &str, file: &str) -> Option<String> {
    if !matches!(package, "lodash" | "lodash-es") {
        return None;
    }
    let part = |name: &str| {
        include_str!("stand_ins/lodash.js").split("\n//@ ").skip(1).find_map(|p| {
            let (n, text) = p.split_once('\n')?;
            (n == name).then(|| text.to_string())
        })
    };
    if file != "lodash.js" {
        return part(file);
    }
    let names = part("main")?;
    Some(names.split_whitespace().filter(|n| *n != "//").map(|n| format!("var _{n} = require('./{n}');\nmodule.exports.{n} = _{n};\n")).collect())
}

/// `Doc.prototype`, of a class that isn't JavaScript's own.
fn own_prototype(e: &Expr) -> bool {
    static_member(e.unwrap_parens()).is_some_and(|(class, p)| p == "prototype" && !JS_GLOBALS.contains(&class))
}

/// Whether the module only compares the prototypes it asks for (`proto ===
/// null || proto === Object.prototype`, up the chain with a loop or not):
/// then a prototype can be its name. One that reads a prototype's fields or
/// makes objects of it needs the real thing.
fn prototypes_compared(script: &Script) -> bool {
    use swc_core::ecma::visit::{Visit, VisitWith};
    fn asked(e: &Expr) -> Option<&Expr> {
        let Expr::Call(c) = e.unwrap_parens() else { return None };
        let Callee::Expr(f) = &c.callee else { return None };
        (static_member(f) == Some(("Object", "getPrototypeOf")) && c.args.len() == 1).then(|| &*c.args[0].expr)
    }
    /// The names that hold a prototype, and whether each use is a comparison.
    struct Held {
        names: HashSet<String>,
        fine: bool,
    }
    impl Held {
        /// What a name is given: a prototype, or anything but a name that
        /// holds one.
        fn given(&mut self, e: &Expr) {
            match asked(e) {
                Some(of) => self.operand(of),
                None => e.visit_with(self),
            }
        }
        fn operand(&mut self, e: &Expr) {
            match e.unwrap_parens() {
                Expr::Ident(_) => {}
                e => match asked(e) {
                    Some(of) => self.operand(of),
                    None => e.visit_with(self),
                },
            }
        }
    }
    impl Visit for Held {
        fn visit_var_declarator(&mut self, d: &VarDeclarator) {
            match &d.init {
                Some(init) if matches!(&d.name, Pat::Ident(_)) => self.given(init),
                _ => d.visit_children_with(self),
            }
        }
        fn visit_assign_expr(&mut self, a: &AssignExpr) {
            match a.left.as_ident() {
                Some(_) if a.op == AssignOp::Assign => self.given(&a.right),
                _ => a.visit_children_with(self),
            }
        }
        fn visit_bin_expr(&mut self, b: &BinExpr) {
            if matches!(b.op, BinaryOp::EqEqEq | BinaryOp::NotEqEq | BinaryOp::EqEq | BinaryOp::NotEq) {
                // (`held === Doc.prototype`, of a class of the module, isn't a name.)
                for (e, other) in [(&b.left, &b.right), (&b.right, &b.left)] {
                    self.fine &= !(own_prototype(e) && matches!(other.unwrap_parens(), Expr::Ident(i) if self.names.contains(&*i.sym)));
                }
                self.operand(&b.left);
                self.operand(&b.right);
            } else {
                b.visit_children_with(self);
            }
        }
        // (`while (proto)`, `!proto`.)
        fn visit_unary_expr(&mut self, u: &UnaryExpr) {
            if u.op == UnaryOp::Bang { self.operand(&u.arg) } else { u.visit_children_with(self) }
        }
        fn visit_call_expr(&mut self, c: &CallExpr) {
            if asked(&Expr::Call(c.clone())).is_some() {
                self.fine = false;
            }
            c.visit_children_with(self);
        }
        fn visit_ident(&mut self, i: &Ident) {
            self.fine &= !self.names.contains(&*i.sym);
        }
    }
    /// Names given a prototype.
    #[derive(Default)]
    struct Names(HashSet<String>);
    impl Visit for Names {
        fn visit_var_declarator(&mut self, d: &VarDeclarator) {
            if let (Pat::Ident(i), Some(init)) = (&d.name, &d.init) {
                if asked(init).is_some() {
                    self.0.insert(i.id.sym.to_string());
                }
            }
            d.visit_children_with(self);
        }
        fn visit_assign_expr(&mut self, a: &AssignExpr) {
            if let (Some(i), true) = (a.left.as_ident(), asked(&a.right).is_some()) {
                self.0.insert(i.id.sym.to_string());
            }
            a.visit_children_with(self);
        }
    }
    let mut names = Names::default();
    script.visit_with(&mut names);
    let mut held = Held { names: names.0, fine: true };
    script.visit_with(&mut held);
    held.fine
}

/// `({ a, b: o.c } = x)` and `[a, b] = [b, a]` as statements: what's on the
/// right held, then each assigned.
struct PatternAssigns(usize);

impl PatternAssigns {
    fn parts(pattern: &AssignTargetPat, held: &Ident) -> Option<Vec<Stmt>> {
        let span = held.span;
        let set = |target: SimpleAssignTarget, prop: MemberProp, default: Option<Box<Expr>>| {
            let read = Box::new(Expr::Member(MemberExpr { span, obj: Box::new(Expr::Ident(held.clone())), prop }));
            let value = match default {
                None => read,
                Some(d) => Box::new(Expr::Cond(CondExpr {
                    span,
                    test: Box::new(Expr::Bin(BinExpr { span, op: BinaryOp::EqEqEq, left: read.clone(), right: Box::new(Expr::Ident(Ident::new_no_ctxt("undefined".into(), span))) })),
                    cons: d,
                    alt: read,
                })),
            };
            Stmt::Expr(ExprStmt { span, expr: Box::new(Expr::Assign(AssignExpr { span, op: AssignOp::Assign, left: AssignTarget::Simple(target), right: value })) })
        };
        let target = |p: &Pat| -> Option<(SimpleAssignTarget, Option<Box<Expr>>)> {
            let (p, default) = match p {
                Pat::Assign(a) => (&*a.left, Some(a.right.clone())),
                p => (p, None),
            };
            match p {
                Pat::Ident(i) => Some((SimpleAssignTarget::Ident(i.clone()), default)),
                Pat::Expr(e) => match &**e {
                    Expr::Member(m) => Some((SimpleAssignTarget::Member(m.clone()), default)),
                    _ => None,
                },
                _ => None,
            }
        };
        let mut out = Vec::new();
        match pattern {
            AssignTargetPat::Object(o) => {
                for p in &o.props {
                    match p {
                        ObjectPatProp::Assign(a) => out.push(set(SimpleAssignTarget::Ident(a.key.clone()), MemberProp::Ident(IdentName::new(a.key.id.sym.clone(), span)), a.value.clone())),
                        ObjectPatProp::KeyValue(kv) => {
                            let PropName::Ident(key) = &kv.key else { return None };
                            let (to, default) = target(&kv.value)?;
                            out.push(set(to, MemberProp::Ident(key.clone()), default));
                        }
                        ObjectPatProp::Rest(_) => return None,
                    }
                }
            }
            AssignTargetPat::Array(a) => {
                for (i, p) in a.elems.iter().enumerate() {
                    let Some(p) = p else { continue };
                    let (to, default) = target(p)?;
                    let at = Box::new(Expr::Lit(Lit::Num(Number { span, value: i as f64, raw: None })));
                    out.push(set(to, MemberProp::Computed(ComputedPropName { span, expr: at }), default));
                }
            }
            AssignTargetPat::Invalid(_) => return None,
        }
        Some(out)
    }
}

impl swc_core::ecma::visit::VisitMut for PatternAssigns {
    /// `for (const { a, b: [c] } of xs)`: the item held, then taken apart.
    /// (`for (const [a, b] of xs)` is ported as it is.)
    fn visit_mut_for_of_stmt(&mut self, f: &mut ForOfStmt) {
        use swc_core::ecma::visit::VisitMutWith;
        f.visit_mut_children_with(self);
        let ForHead::VarDecl(v) = &mut f.left else { return };
        let [d] = v.decls.as_mut_slice() else { return };
        let plain = match &d.name {
            Pat::Ident(_) => true,
            Pat::Array(a) => a.elems.iter().flatten().all(|e| e.is_ident() || matches!(e, Pat::Assign(x) if x.left.is_ident())),
            _ => false,
        };
        if plain {
            return;
        }
        let span = f.span;
        let held = Ident::new_no_ctxt(format!("damnItem{}", self.0).into(), span);
        self.0 += 1;
        let pattern = std::mem::replace(&mut d.name, Pat::Ident(BindingIdent { id: held.clone(), type_ann: None }));
        let apart = Stmt::Decl(Decl::Var(Box::new(VarDecl {
            span,
            kind: v.kind,
            decls: vec![VarDeclarator { span, name: pattern, init: Some(Box::new(Expr::Ident(held))), definite: false }],
            ..Default::default()
        })));
        let body = std::mem::replace(&mut *f.body, Stmt::Empty(EmptyStmt { span }));
        let mut stmts = vec![apart];
        match body {
            Stmt::Block(b) => stmts.extend(b.stmts),
            s => stmts.push(s),
        }
        *f.body = Stmt::Block(BlockStmt { span, stmts, ..Default::default() });
    }
    fn visit_mut_stmts(&mut self, stmts: &mut Vec<Stmt>) {
        use swc_core::ecma::visit::VisitMutWith;
        let mut out = Vec::with_capacity(stmts.len());
        for mut s in std::mem::take(stmts) {
            s.visit_mut_children_with(self);
            if let Stmt::Expr(ExprStmt { expr, span }) = &s {
                if let Expr::Assign(AssignExpr { op: AssignOp::Assign, left: AssignTarget::Pat(pattern), right, .. }) = expr.unwrap_parens() {
                    let held = Ident::new_no_ctxt(format!("damnParts{}", self.0).into(), *span);
                    if let Some(parts) = Self::parts(pattern, &held) {
                        self.0 += 1;
                        out.push(Stmt::Decl(Decl::Var(Box::new(VarDecl {
                            span: *span,
                            kind: VarDeclKind::Const,
                            decls: vec![VarDeclarator { span: *span, name: Pat::Ident(BindingIdent { id: held, type_ann: None }), init: Some(right.clone()), definite: false }],
                            ..Default::default()
                        }))));
                        out.extend(parts);
                        continue;
                    }
                }
            }
            out.push(s);
        }
        *stmts = out;
    }
}

/// What a statement changes on the way to its value (`xs[i++]`, `(m = f())`)
/// is ported as a statement before it or after it, which is right as long as
/// nothing else in it reads what changes in between. Where something does
/// (`[i++, i++]`, `z + (z = 1)`), each change is put in parentheses of its
/// own, a sequence of one, which is done in its place.
struct InOrder;

#[derive(PartialEq, Clone, Copy)]
enum Touch {
    Read,
    /// A change done before the statement (`x = 1`, `++x`).
    Before,
    /// A change done after it (`x++`).
    After,
    /// The statement itself: `x = ...`.
    Last,
}

/// What an expression reads and changes, in the order JavaScript does.
#[derive(Default)]
struct Touches(Vec<(String, Touch)>);

impl Touches {
    /// `x`, `this.pos`, `a[`: what stands for the place.
    fn place(e: &Expr) -> String {
        match e.unwrap_parens() {
            Expr::Ident(i) => i.sym.to_string(),
            Expr::This(_) => "this".into(),
            Expr::Member(m) => match &m.prop {
                MemberProp::Ident(p) => format!("{}.{}", Self::place(&m.obj), p.sym),
                MemberProp::PrivateName(p) => format!("{}.#{}", Self::place(&m.obj), p.name),
                MemberProp::Computed(_) => format!("{}[", Self::place(&m.obj)),
            },
            _ => "?".into(),
        }
    }

    /// The parts of a place worked out before it's read or set.
    fn inside(&mut self, e: &Expr) {
        use swc_core::ecma::visit::VisitWith;
        if let Expr::Member(m) = e.unwrap_parens() {
            m.obj.visit_with(self);
            if let MemberProp::Computed(c) = &m.prop {
                c.expr.visit_with(self);
            }
        }
    }

    fn assign(&mut self, a: &AssignExpr, how: Touch) {
        use swc_core::ecma::visit::VisitWith;
        let target = match &a.left {
            AssignTarget::Simple(SimpleAssignTarget::Ident(i)) => Some(Expr::Ident(i.id.clone())),
            AssignTarget::Simple(SimpleAssignTarget::Member(m)) => Some(Expr::Member(m.clone())),
            _ => None,
        };
        let Some(target) = target else {
            a.visit_children_with(self);
            return;
        };
        self.inside(&target);
        let place = Self::place(&target);
        let from = self.0.len();
        a.right.visit_with(self);
        // (`x = x + 1` reads x for itself.)
        let right = self.0.split_off(from);
        self.0.extend(right.into_iter().filter(|(p, t)| *t != Touch::Read || *p != place));
        self.0.push((place, how));
    }

    /// Whether the changes, done before or after the whole, are seen as they
    /// would be in their places.
    fn in_order(&self) -> bool {
        for (at, (place, how)) in self.0.iter().enumerate() {
            let others = || self.0.iter().enumerate().filter(move |(i, (p, _))| *i != at && p == place);
            let fine = match how {
                Touch::Read | Touch::Last => true,
                _ if others().any(|(_, (_, t))| matches!(t, Touch::Before | Touch::After)) => false,
                Touch::Before => !others().any(|(i, _)| i < at),
                Touch::After => !others().any(|(i, _)| i > at),
            };
            if !fine {
                return false;
            }
        }
        true
    }
}

impl swc_core::ecma::visit::Visit for Touches {
    fn visit_function(&mut self, _: &Function) {}
    fn visit_arrow_expr(&mut self, _: &ArrowExpr) {}
    fn visit_class(&mut self, _: &Class) {}
    fn visit_ident(&mut self, i: &Ident) {
        self.0.push((i.sym.to_string(), Touch::Read));
    }
    fn visit_member_expr(&mut self, m: &MemberExpr) {
        let e = Expr::Member(m.clone());
        self.inside(&e);
        self.0.push((Self::place(&e), Touch::Read));
    }
    fn visit_assign_expr(&mut self, a: &AssignExpr) {
        self.assign(a, Touch::Before);
    }
    fn visit_update_expr(&mut self, u: &UpdateExpr) {
        self.inside(&u.arg);
        self.0.push((Self::place(&u.arg), if u.prefix { Touch::Before } else { Touch::After }));
    }
}

impl InOrder {
    /// One statement's expression.
    fn whole(e: &mut Expr) {
        use swc_core::ecma::visit::{VisitMutWith, VisitWith};
        match e {
            Expr::Paren(p) => return Self::whole(&mut p.expr),
            Expr::Seq(s) => return s.exprs.iter_mut().for_each(|e| Self::whole(e)),
            _ => {}
        }
        let mut touches = Touches::default();
        match &*e {
            Expr::Assign(a) => touches.assign(a, Touch::Last),
            Expr::Update(_) => return,
            e => e.visit_with(&mut touches),
        }
        if !touches.0.iter().any(|(_, t)| matches!(t, Touch::Before | Touch::After)) || touches.in_order() {
            return;
        }
        struct Put;
        impl swc_core::ecma::visit::VisitMut for Put {
            fn visit_mut_function(&mut self, _: &mut Function) {}
            fn visit_mut_arrow_expr(&mut self, _: &mut ArrowExpr) {}
            fn visit_mut_class(&mut self, _: &mut Class) {}
            fn visit_mut_expr(&mut self, e: &mut Expr) {
                if matches!(e, Expr::Assign(_) | Expr::Update(_)) {
                    InOrder::whole(e);
                    let span = e.span();
                    let change = std::mem::replace(e, Expr::Invalid(Invalid { span }));
                    *e = Expr::Seq(SeqExpr { span, exprs: vec![Box::new(change)] });
                    return;
                }
                e.visit_mut_children_with(self);
            }
        }
        e.visit_mut_children_with(&mut Put);
    }
}

impl swc_core::ecma::visit::VisitMut for InOrder {
    /// `let a = i++, b = i`: a statement each, as b reads the changed i.
    fn visit_mut_stmts(&mut self, stmts: &mut Vec<Stmt>) {
        use swc_core::ecma::visit::{VisitMutWith, VisitWith};
        stmts.visit_mut_children_with(self);
        let changes = |d: &VarDeclarator| {
            let mut t = Touches::default();
            d.init.visit_with(&mut t);
            t.0.iter().any(|(_, t)| *t == Touch::After)
        };
        let mut out = Vec::with_capacity(stmts.len());
        for s in std::mem::take(stmts) {
            match s {
                Stmt::Decl(Decl::Var(v)) if v.decls.len() > 1 && v.decls.iter().any(changes) => {
                    out.extend(v.decls.iter().map(|d| Stmt::Decl(Decl::Var(Box::new(VarDecl { decls: vec![d.clone()], ..(*v).clone() })))));
                }
                s => out.push(s),
            }
        }
        *stmts = out;
    }
    fn visit_mut_stmt(&mut self, s: &mut Stmt) {
        use swc_core::ecma::visit::VisitMutWith;
        s.visit_mut_children_with(self);
        match s {
            Stmt::Expr(e) => Self::whole(&mut e.expr),
            Stmt::Return(ReturnStmt { arg: Some(e), .. }) => Self::whole(e),
            Stmt::Throw(t) => Self::whole(&mut t.arg),
            Stmt::If(i) => Self::whole(&mut i.test),
            Stmt::While(w) => Self::whole(&mut w.test),
            Stmt::DoWhile(w) => Self::whole(&mut w.test),
            Stmt::Switch(w) => Self::whole(&mut w.discriminant),
            Stmt::Decl(Decl::Var(v)) => v.decls.iter_mut().filter_map(|d| d.init.as_mut()).for_each(|e| Self::whole(e)),
            Stmt::For(f) => {
                f.test.iter_mut().for_each(|e| Self::whole(e));
                f.update.iter_mut().for_each(|e| Self::whole(e));
                match &mut f.init {
                    Some(VarDeclOrExpr::Expr(e)) => Self::whole(e),
                    Some(VarDeclOrExpr::VarDecl(v)) => v.decls.iter_mut().filter_map(|d| d.init.as_mut()).for_each(|e| Self::whole(e)),
                    None => {}
                }
            }
            _ => {}
        }
    }
    fn visit_mut_arrow_expr(&mut self, a: &mut ArrowExpr) {
        use swc_core::ecma::visit::VisitMutWith;
        a.visit_mut_children_with(self);
        if let BlockStmtOrExpr::Expr(e) = &mut *a.body {
            Self::whole(e);
        }
    }
}

/// `var options = arguments.length > 1 && arguments[1] !== undefined ?
/// arguments[1] : {};`, which Babel writes for `function f(a, options = {})`:
/// the parameter it was.
struct WrittenDefaults;

impl WrittenDefaults {
    /// The position and the default, when this is one.
    fn default_of(init: &Expr) -> Option<(usize, Box<Expr>)> {
        let Expr::Cond(c) = init.unwrap_parens() else { return None };
        fn argument(e: &Expr) -> Option<usize> {
            let Expr::Member(m) = e else { return None };
            let (Expr::Ident(o), MemberProp::Computed(k)) = (&*m.obj, &m.prop) else { return None };
            match &*k.expr {
                Expr::Lit(Lit::Num(n)) if &*o.sym == "arguments" => Some(n.value as usize),
                _ => None,
            }
        }
        let at = argument(&c.cons)?;
        let Expr::Bin(b) = c.test.unwrap_parens() else { return None };
        let (BinaryOp::LogicalAnd, Expr::Bin(more), Expr::Bin(given)) = (b.op, &*b.left, &*b.right) else { return None };
        let long = more.op == BinaryOp::Gt && static_member(&more.left) == Some(("arguments", "length")) && matches!(&*more.right, Expr::Lit(Lit::Num(n)) if n.value as usize == at);
        (long && given.op == BinaryOp::NotEqEq && argument(&given.left) == Some(at)).then(|| (at, c.alt.clone()))
    }
}

impl swc_core::ecma::visit::VisitMut for WrittenDefaults {
    fn visit_mut_function(&mut self, f: &mut Function) {
        use swc_core::ecma::visit::{Visit, VisitMutWith, VisitWith};
        f.visit_mut_children_with(self);
        let Some(body) = &mut f.body else { return };
        if f.params.iter().any(|p| !p.pat.is_ident()) {
            return;
        }
        // (Each at the start of the body, before anything its default or the
        // parameter's own name could mean something else after.)
        let first = body.stmts.iter().position(|s| !matches!(s, Stmt::Decl(Decl::Var(v)) if v.decls.iter().all(|d| d.init.as_deref().is_some_and(|i| Self::default_of(i).is_some())))).unwrap_or(body.stmts.len());
        let mut found: Vec<(usize, Pat, Box<Expr>, Span)> = Vec::new();
        for s in &body.stmts[..first] {
            let Stmt::Decl(Decl::Var(v)) = s else { continue };
            for d in &v.decls {
                let Some((at, default)) = d.init.as_deref().and_then(Self::default_of) else { return };
                found.push((at, d.name.clone(), default, d.span));
            }
        }
        // (In order, right after the parameters it has.)
        if found.is_empty() || found.iter().enumerate().any(|(i, (at, name, ..))| *at != f.params.len() + i || !name.is_ident()) {
            return;
        }
        for (_, name, default, span) in found {
            f.params.push(Param { span, decorators: vec![], pat: Pat::Assign(AssignPat { span, left: Box::new(name), right: default }) });
        }
        body.stmts.drain(..first);
        // `arguments[1]` too, where nothing else reads `arguments`.
        struct Reads(bool);
        impl Visit for Reads {
            fn visit_function(&mut self, _: &Function) {}
            fn visit_member_expr(&mut self, m: &MemberExpr) {
                match (&*m.obj, &m.prop) {
                    (Expr::Ident(o), MemberProp::Computed(k)) if &*o.sym == "arguments" && matches!(&*k.expr, Expr::Lit(Lit::Num(_))) => {}
                    _ => m.visit_children_with(self),
                }
            }
            fn visit_ident(&mut self, i: &Ident) {
                self.0 |= &*i.sym == "arguments";
            }
        }
        let mut reads = Reads(false);
        body.visit_with(&mut reads);
        if !reads.0 {
            struct Named(Vec<Ident>);
            impl swc_core::ecma::visit::VisitMut for Named {
                fn visit_mut_function(&mut self, _: &mut Function) {}
                fn visit_mut_expr(&mut self, e: &mut Expr) {
                    e.visit_mut_children_with(self);
                    let Expr::Member(m) = &*e else { return };
                    let (Expr::Ident(o), MemberProp::Computed(k)) = (&*m.obj, &m.prop) else { return };
                    let Expr::Lit(Lit::Num(n)) = &*k.expr else { return };
                    if &*o.sym == "arguments" {
                        *e = match self.0.get(n.value as usize) {
                            Some(p) => Expr::Ident(p.clone()),
                            None => *Expr::undefined(m.span),
                        };
                    }
                }
            }
            let names = f.params.iter().filter_map(|p| match &p.pat {
                Pat::Ident(i) => Some(i.id.clone()),
                Pat::Assign(a) => a.left.as_ident().map(|i| i.id.clone()),
                _ => None,
            });
            body.visit_mut_with(&mut Named(names.collect()));
        }
    }
}

/// Babel's helpers for engines older than what they stand in for: plain
/// functions that give the same of lists, text, maps and sets.
const BABEL: &[(&str, &str)] = &[
    ("_typeof", "function _typeof(o) { return typeof o; }"),
    ("_slicedToArray", "function _slicedToArray(r, n) { return Array.isArray(r) ? r : Array.from(r); }"),
    ("_toArray", "function _toArray(r) { return Array.isArray(r) ? r : Array.from(r); }"),
    ("_toConsumableArray", "function _toConsumableArray(r) { return Array.from(r); }"),
    (
        "_createForOfIteratorHelper",
        "function _createForOfIteratorHelper(r) { const xs = Array.from(r); let i = 0; return { s: () => {}, n: () => i < xs.length ? { done: false, value: xs[i++] } : { done: true, value: undefined }, e: (x) => { throw x; }, f: () => {} }; }",
    ),
    // (What only those call.)
    ("_arrayWithHoles", ""),
    ("_arrayWithoutHoles", ""),
    ("_arrayLikeToArray", ""),
    ("_iterableToArray", ""),
    ("_iterableToArrayLimit", ""),
    ("_unsupportedIterableToArray", ""),
    ("_nonIterableRest", ""),
    ("_nonIterableSpread", ""),
];

fn babel_helpers(script: &mut Script) {
    let declared = |s: &Stmt| match s {
        Stmt::Decl(Decl::Fn(f)) => BABEL.iter().find(|(n, _)| **n == *f.ident.sym),
        _ => None,
    };
    let found: Vec<&(&str, &str)> = script.body.iter().filter_map(declared).collect();
    if !found.iter().any(|(_, source)| !source.is_empty()) {
        return;
    }
    script.body.retain(|s| declared(s).is_none());
    for (_, source) in found {
        let fm = Arc::<SourceMap>::default().new_source_file(FileName::Anon.into(), source.to_string());
        let mut parser = Parser::new(Syntax::Es(Default::default()), StringInput::from(&*fm), None);
        if let Ok(helper) = parser.parse_script() {
            script.body.extend(helper.body);
        }
    }
}

/// `Object.defineProperty(o, key, { value: v, enumerable: true,
/// configurable: true, writable: true })` as a statement: `o[key] = v`.
struct DefinedValues;
impl swc_core::ecma::visit::VisitMut for DefinedValues {
    fn visit_mut_expr_stmt(&mut self, s: &mut ExprStmt) {
        use swc_core::ecma::visit::VisitMutWith;
        s.visit_mut_children_with(self);
        let Expr::Call(c) = s.expr.unwrap_parens() else { return };
        let Callee::Expr(f) = &c.callee else { return };
        let [of, key, how] = c.args.as_slice() else { return };
        let Expr::Object(how) = &*how.expr else { return };
        if static_member(f) != Some(("Object", "defineProperty")) {
            return;
        }
        let (mut value, mut plain) = (None, HashSet::new());
        for p in &how.props {
            let PropOrSpread::Prop(p) = p else { return };
            match &**p {
                Prop::Shorthand(i) if &*i.sym == "value" => value = Some(Box::new(Expr::Ident(i.clone()))),
                Prop::KeyValue(KeyValueProp { key: PropName::Ident(k), value: v }) => match (&*k.sym, &**v) {
                    ("value", _) => value = Some(v.clone()),
                    ("enumerable" | "configurable" | "writable", Expr::Lit(Lit::Bool(b))) if b.value => {
                        plain.insert(k.sym.to_string());
                    }
                    _ => return,
                },
                _ => return,
            }
        }
        let (Some(value), 3) = (value, plain.len()) else { return };
        let span = s.span;
        let target = MemberExpr { span, obj: of.expr.clone(), prop: MemberProp::Computed(ComputedPropName { span, expr: key.expr.clone() }) };
        s.expr = Box::new(Expr::Assign(AssignExpr { span, op: AssignOp::Assign, left: AssignTarget::Simple(SimpleAssignTarget::Member(target)), right: value }));
    }
}

/// `module.exports.add = require('./add')` (`exports.add = ...`), one line for
/// each of a package's files: the module in a variable, then the export of it.
/// A `module.exports = {}` before them says nothing more.
fn passed_on_exports(script: &mut Script) {
    fn exported(s: &Stmt) -> Option<(&MemberExpr, &AssignExpr)> {
        let Stmt::Expr(ExprStmt { expr, .. }) = s else { return None };
        let Expr::Assign(a) = &**expr else { return None };
        let AssignTarget::Simple(SimpleAssignTarget::Member(m)) = &a.left else { return None };
        let on = m.obj.is_ident_ref_to("exports") || static_member(&m.obj) == Some(("module", "exports"));
        (on && a.op == AssignOp::Assign && matches!(m.prop, MemberProp::Ident(_)) && required(&a.right).is_some()).then_some((m, a))
    }
    if !script.body.iter().any(|s| exported(s).is_some()) {
        return;
    }
    let bound = bound_names(&*script);
    let mut body = Vec::with_capacity(script.body.len() * 2);
    for s in std::mem::take(&mut script.body) {
        if let Some((m, a)) = exported(&s) {
            let MemberProp::Ident(key) = &m.prop else { unreachable!("checked") };
            let mut name = format!("{}_module", key.sym);
            while bound.contains(&name) {
                name.push('_');
            }
            let name = Ident::new_no_ctxt(name.as_str().into(), a.span);
            let held = VarDeclarator { span: a.span, name: Pat::Ident(BindingIdent { id: name.clone(), type_ann: None }), init: Some(a.right.clone()), definite: false };
            body.push(Stmt::Decl(Decl::Var(Box::new(VarDecl { span: a.span, kind: VarDeclKind::Var, declare: false, decls: vec![held], ..Default::default() }))));
            let target = MemberExpr { span: m.span, obj: Box::new(Expr::Ident(Ident::new_no_ctxt("exports".into(), m.span))), prop: m.prop.clone() };
            let export = Expr::Assign(AssignExpr { span: a.span, op: AssignOp::Assign, left: AssignTarget::Simple(SimpleAssignTarget::Member(target)), right: Box::new(Expr::Ident(name)) });
            body.push(Stmt::Expr(ExprStmt { span: a.span, expr: Box::new(export) }));
            continue;
        }
        let empty = matches!(&s, Stmt::Expr(ExprStmt { expr, .. }) if matches!(module_export(expr), Some(Expr::Object(o)) if o.props.is_empty()));
        if !empty {
            body.push(s);
        }
    }
    script.body = body;
}

/// `var KeyStore = class { ... }`, as a bundler writes `class KeyStore`.
fn class_variables(script: &mut Script) {
    for s in &mut script.body {
        let Stmt::Decl(Decl::Var(v)) = s else { continue };
        let [d] = v.decls.as_slice() else { continue };
        let (Pat::Ident(name), Some(Expr::Class(c))) = (&d.name, d.init.as_deref()) else { continue };
        if c.ident.as_ref().is_none_or(|i| i.sym == name.id.sym) {
            *s = Stmt::Decl(Decl::Class(ClassDecl { ident: name.id.clone(), declare: false, class: c.class.clone() }));
        }
    }
}

/// What a package asks of the engine it runs on, answered for a port: there
/// are no symbols (so an object has none as keys), and an object's own fields
/// are all ones a loop sees. What only the other answer runs is left out.
fn engine_features(script: &mut Script) {
    use swc_core::ecma::visit::{Visit, VisitMut, VisitMutWith, VisitWith};
    struct Iterates(bool);
    impl Visit for Iterates {
        fn visit_member_expr(&mut self, m: &MemberExpr) {
            m.visit_children_with(self);
            self.0 |= m.obj.is_ident_ref_to("Symbol") && !matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "for");
        }
    }
    // `typeof Symbol !== 'undefined' ? Symbol.iterator : '@@iterator'`: the
    // name an engine without symbols goes by.
    struct Named;
    impl VisitMut for Named {
        fn visit_mut_expr(&mut self, e: &mut Expr) {
            e.visit_mut_children_with(self);
            let Expr::Cond(c) = e else { return };
            let asks = |t: &Expr| matches!(t, Expr::Bin(b) if matches!(b.op, BinaryOp::NotEqEq | BinaryOp::NotEq) && [&b.left, &b.right].iter().any(|s| matches!(s.unwrap_parens(), Expr::Unary(u) if u.op == UnaryOp::TypeOf && u.arg.is_ident_ref_to("Symbol"))));
            if asks(c.test.unwrap_parens()) && static_member(&c.cons) == Some(("Symbol", "iterator")) && matches!(&*c.alt, Expr::Lit(Lit::Str(_))) {
                *e = (*c.alt).clone();
            }
        }
    }
    script.visit_mut_with(&mut Named);
    let mut iterates = Iterates(false);
    script.visit_with(&mut iterates);
    fn truth(e: &Expr) -> Option<bool> {
        match e.unwrap_parens() {
            Expr::Lit(Lit::Bool(b)) => Some(b.value),
            _ => None,
        }
    }
    fn text(e: &Expr) -> Option<&str> {
        match e.unwrap_parens() {
            Expr::Lit(Lit::Str(s)) => s.value.as_str(),
            _ => None,
        }
    }
    struct Features {
        symbols: bool,
        // Classes whose objects inherit nothing (`Events.prototype = Object.create(null)`).
        bare: HashSet<String>,
        known: HashMap<String, bool>,
        // The names the file declares.
        bound: HashSet<String>,
        decodes: bool,
        names: bool,
        copies: bool,
        clones: bool,
        folded: bool,
    }
    impl Features {
        /// An expression as a test only: is `Object.getOwnPropertySymbols` there?
        fn test(&mut self, e: &mut Expr) {
            let known = match e.unwrap_parens() {
                Expr::Ident(i) if matches!(&*i.sym, "parseInt" | "parseFloat") && !self.bound.contains(&*i.sym) => Some(true),
                Expr::Ident(i) => self.known.get(&*i.sym).copied(),
                // `!new Events().__proto__`, made with `Object.create(null)`.
                Expr::Member(m) if matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "__proto__") && matches!(m.obj.unwrap_parens(), Expr::New(n) if n.callee.as_ident().is_some_and(|i| self.bare.contains(&*i.sym))) => Some(false),
                e => matches!(static_member(e), Some(("Object", "getOwnPropertySymbols" | "create" | "assign" | "keys"))).then_some(true),
            };
            if let Some(value) = known {
                self.folded = true;
                *e = Expr::Lit(Lit::Bool(Bool { span: e.span(), value }));
            }
        }
    }
    impl VisitMut for Features {
        fn visit_mut_expr(&mut self, e: &mut Expr) {
            match e {
                Expr::Cond(c) => self.test(&mut c.test),
                Expr::Bin(b) if matches!(b.op, BinaryOp::LogicalAnd | BinaryOp::LogicalOr) => self.test(&mut b.left),
                Expr::Unary(u) if u.op == UnaryOp::Bang => self.test(&mut u.arg),
                _ => {}
            }
            e.visit_mut_children_with(self);
            let span = e.span();
            let new = match e {
                Expr::Unary(u) if self.symbols && u.op == UnaryOp::TypeOf && u.arg.is_ident_ref_to("Symbol") => {
                    self.folded = true;
                    Some(Expr::Lit(Lit::Str(Str { span, value: "undefined".into(), raw: None })))
                }
                Expr::Unary(u) if u.op == UnaryOp::TypeOf && u.arg.as_ident().is_some_and(|i| matches!(&*i.sym, "Set" | "Map" | "WeakMap" | "WeakSet" | "Date" | "RegExp") && !self.bound.contains(&*i.sym)) => {
                    self.folded = true;
                    Some(Expr::Lit(Lit::Str(Str { span, value: "function".into(), raw: None })))
                }
                // (`x == Set`: no value of a port is the constructor itself.)
                Expr::Bin(b) if matches!(b.op, BinaryOp::EqEq | BinaryOp::EqEqEq) && b.right.as_ident().is_some_and(|i| matches!(&*i.sym, "Set" | "Map") && !self.bound.contains(&*i.sym)) => {
                    self.folded = true;
                    Some(Expr::Lit(Lit::Bool(Bool { span, value: false })))
                }
                // (Bytes are a list of numbers in a port: there's no Buffer.)
                Expr::Unary(u) if u.op == UnaryOp::TypeOf && u.arg.is_ident_ref_to("Buffer") => {
                    self.folded = true;
                    Some(Expr::Lit(Lit::Str(Str { span, value: "undefined".into(), raw: None })))
                }
                Expr::Bin(b) if b.op == BinaryOp::InstanceOf && b.right.is_ident_ref_to("Uint8Array") => {
                    let is = Expr::Member(MemberExpr { span, obj: Box::new(Expr::Ident(Ident::new_no_ctxt("Array".into(), span))), prop: MemberProp::Ident(IdentName::new("isArray".into(), span)) });
                    Some(Expr::Call(CallExpr { span, callee: Callee::Expr(Box::new(is)), args: vec![ExprOrSpread { spread: None, expr: b.left.clone() }], ..Default::default() }))
                }
                // `typeof Object.keys === 'function'`.
                Expr::Unary(u) if u.op == UnaryOp::TypeOf && matches!(static_member(&u.arg), Some(("Object", "keys" | "assign" | "create" | "entries" | "values" | "freeze" | "is" | "getOwnPropertySymbols") | ("Array", "isArray" | "from") | ("Number", "isInteger" | "isNaN" | "isFinite"))) => {
                    self.folded = true;
                    Some(Expr::Lit(Lit::Str(Str { span, value: "function".into(), raw: None })))
                }
                // `typeof String.prototype.normalize`: text and lists have their methods.
                Expr::Unary(u) if u.op == UnaryOp::TypeOf && matches!(u.arg.unwrap_parens(), Expr::Member(m) if matches!(static_member(&m.obj), Some(("String" | "Array", "prototype"))) && matches!(&m.prop, MemberProp::Ident(p) if matches!(&*p.sym, "normalize" | "trim" | "padStart" | "padEnd" | "includes" | "startsWith" | "endsWith" | "repeat" | "forEach" | "map" | "filter" | "find" | "findIndex" | "flat" | "flatMap" | "indexOf"))) => {
                    self.folded = true;
                    Some(Expr::Lit(Lit::Str(Str { span, value: "function".into(), raw: None })))
                }
                Expr::Unary(u) if self.folded && u.op == UnaryOp::Bang => truth(&u.arg).map(|b| Expr::Lit(Lit::Bool(Bool { span, value: !b }))),
                Expr::Bin(b) if self.folded => match b.op {
                    BinaryOp::EqEqEq | BinaryOp::EqEq => text(&b.left).zip(text(&b.right)).map(|(l, r)| Expr::Lit(Lit::Bool(Bool { span, value: l == r }))),
                    BinaryOp::NotEqEq | BinaryOp::NotEq => text(&b.left).zip(text(&b.right)).map(|(l, r)| Expr::Lit(Lit::Bool(Bool { span, value: l != r }))),
                    BinaryOp::LogicalAnd => truth(&b.left).map(|l| if l { (*b.right).clone() } else { (*b.left).clone() }),
                    BinaryOp::LogicalOr => truth(&b.left).map(|l| if l { (*b.left).clone() } else { (*b.right).clone() }),
                    _ => None,
                },
                // (`typeof Object.assign === 'function' ? Object.assign : ownAssign`:
                // as a value, the package's own, which does the same.)
                Expr::Cond(c) if self.folded && truth(&c.test) == Some(true) && static_member(&c.cons) == Some(("Object", "assign")) && c.alt.is_ident() => Some((*c.alt).clone()),
                Expr::Cond(c) if self.folded => truth(&c.test).map(|t| if t { (*c.cons).clone() } else { (*c.alt).clone() }),
                Expr::Call(c) => {
                    let Callee::Expr(f) = &mut c.callee else { return };
                    // `structuredClone(value)`: a copy of all that's in it.
                    if f.is_ident_ref_to("structuredClone") && c.args.len() == 1 && !self.bound.contains("structuredClone") {
                        self.clones = true;
                        c.callee = Callee::Expr(Box::new(Expr::Ident(Ident::new_no_ctxt("clonedValue".into(), span))));
                        return;
                    }
                    // `Object.create(Object.getPrototypeOf(value))`: an object to
                    // copy value's fields to.
                    if static_member(f) == Some(("Object", "create")) {
                        let of = c.args.as_slice();
                        if matches!(of, [p] if matches!(p.expr.unwrap_parens(), Expr::Call(CallExpr { callee: Callee::Expr(g), .. }) if static_member(g) == Some(("Object", "getPrototypeOf")))) {
                            let Expr::Call(g) = of[0].expr.unwrap_parens().clone() else { unreachable!("checked") };
                            self.copies = true;
                            c.callee = Callee::Expr(Box::new(Expr::Ident(Ident::new_no_ctxt("objectLike".into(), span))));
                            c.args = g.args;
                            return;
                        }
                    }
                    // `new TextDecoder('utf-8').decode(bytes)`: their text.
                    if let (Expr::Member(m), [bytes]) = (&**f, c.args.as_slice()) {
                        if let (Expr::New(n), MemberProp::Ident(p)) = (m.obj.unwrap_parens(), &m.prop) {
                            let args = n.args.as_deref().unwrap_or_default();
                            let utf8 = args.first().is_none_or(|a| text(&a.expr).is_some_and(|t| matches!(t.to_ascii_lowercase().as_str(), "utf-8" | "utf8")));
                            if &*p.sym == "decode" && n.callee.is_ident_ref_to("TextDecoder") && utf8 {
                                self.decodes = true;
                                let keeps_bom = args.get(1).is_some_and(|a| matches!(&*a.expr, Expr::Object(o) if o.props.iter().any(|p| matches!(p, PropOrSpread::Prop(p) if matches!(&**p, Prop::KeyValue(kv) if prop_name(&kv.key).as_deref() == Some("ignoreBOM") && truth(&kv.value) == Some(true))))));
                                let args = [(*bytes.expr).clone(), Expr::Lit(Lit::Bool(Bool { span, value: keeps_bom }))].map(|e| ExprOrSpread { spread: None, expr: Box::new(e) }).to_vec();
                                *e = Expr::Call(CallExpr { span, callee: Callee::Expr(Box::new(Expr::Ident(Ident::new_no_ctxt("textOfBytes".into(), span)))), args, ..Default::default() });
                                return;
                            }
                        }
                    }
                    // `seen.has.bind(seen)`: a function that calls it there.
                    if let (Expr::Member(m), [on]) = (&**f, c.args.as_slice()) {
                        if let (Expr::Member(method), MemberProp::Ident(by)) = (&*m.obj, &m.prop) {
                            let same = match (&*method.obj, &*on.expr) {
                                (Expr::Ident(a), Expr::Ident(b)) => a.sym == b.sym,
                                (Expr::This(_), Expr::This(_)) => true,
                                _ => false,
                            };
                            if &*by.sym == "bind" && same && matches!(method.prop, MemberProp::Ident(_)) {
                                let given = Ident::new_no_ctxt("given".into(), span);
                                let call = Expr::Call(CallExpr { span, callee: Callee::Expr(m.obj.clone()), args: vec![ExprOrSpread { spread: Some(span), expr: Box::new(Expr::Ident(given.clone())) }], ..Default::default() });
                                let rest = Pat::Rest(RestPat { span, dot3_token: span, arg: Box::new(Pat::Ident(BindingIdent { id: given, type_ann: None })), type_ann: None });
                                *e = Expr::Arrow(ArrowExpr { span, params: vec![rest], body: Box::new(BlockStmtOrExpr::Expr(Box::new(call))), ..Default::default() });
                                return;
                            }
                        }
                    }
                    // `Object.getOwnPropertyNames(o)`, of a value (a prototype's are its methods).
                    if static_member(f) == Some(("Object", "getOwnPropertyNames")) && c.args.len() == 1 && !matches!(static_member(&c.args[0].expr), Some((_, "prototype"))) {
                        self.names = true;
                        c.callee = Callee::Expr(Box::new(Expr::Ident(Ident::new_no_ctxt("ownNames".into(), span))));
                        return;
                    }
                    // `list.toSorted(by)`: a copy, sorted (`[...list].sort(by)`).
                    if let Expr::Member(m) = &mut **f {
                        if let MemberProp::Ident(p) = &mut m.prop {
                            let plain = match &*p.sym {
                                "toSorted" => "sort",
                                "toReversed" => "reverse",
                                _ => "",
                            };
                            if !plain.is_empty() {
                                p.sym = plain.into();
                                let list = ExprOrSpread { spread: Some(span), expr: m.obj.clone() };
                                *m.obj = Expr::Array(ArrayLit { span, elems: vec![Some(list)] });
                                return;
                            }
                        }
                    }
                    // `{ toString: null }.propertyIsEnumerable('toString')`: an own field.
                    if let (Expr::Member(m), [key]) = (&**f, c.args.as_slice()) {
                        if matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "propertyIsEnumerable") {
                            if let Some(key) = text(&key.expr) {
                                let own = match m.obj.unwrap_parens() {
                                    // (A call's `arguments` has its items only.)
                                    Expr::Ident(i) if &*i.sym == "arguments" => Some(false),
                                    Expr::Object(o) => Some(o.props.iter().any(|p| matches!(p, PropOrSpread::Prop(p) if matches!(&**p, Prop::KeyValue(kv) if prop_name(&kv.key).as_deref() == Some(key))))),
                                    _ => None,
                                };
                                if let Some(value) = own {
                                    self.folded = true;
                                    *e = Expr::Lit(Lit::Bool(Bool { span, value }));
                                    return;
                                }
                            }
                        }
                        // `day.toDate()[method].apply(day.toDate('s'), list)`: that
                        // method of the second (both are what one method gives).
                    }
                    if let (Expr::Member(m), [on, list]) = (&**f, c.args.as_slice()) {
                        let call_of = |e: &Expr| match e.unwrap_parens() {
                            Expr::Call(CallExpr { callee: Callee::Expr(f), .. }) => match &**f {
                                Expr::Member(m) => match (&*m.obj, &m.prop) {
                                    (Expr::Ident(o), MemberProp::Ident(p)) => Some((o.sym.to_string(), p.sym.to_string())),
                                    _ => None,
                                },
                                _ => None,
                            },
                            _ => None,
                        };
                        if let (Expr::Member(named), MemberProp::Ident(by)) = (&*m.obj, &m.prop) {
                            let same = call_of(&named.obj).is_some_and(|c| call_of(&on.expr) == Some(c));
                            if &*by.sym == "apply" && same && matches!(named.prop, MemberProp::Computed(_)) {
                                let callee = Expr::Member(MemberExpr { span, obj: on.expr.clone(), prop: named.prop.clone() });
                                let args = vec![ExprOrSpread { spread: Some(span), expr: list.expr.clone() }];
                                c.callee = Callee::Expr(Box::new(callee));
                                c.args = args;
                                return;
                            }
                        }
                    }
                    // `(function () { return false })()`: what it gives.
                    if let (Expr::Fn(own), true) = (f.unwrap_parens(), c.args.is_empty()) {
                        let value = own.function.body.as_ref().and_then(|b| match b.stmts.iter().filter(|s| !matches!(s, Stmt::Expr(ExprStmt { expr, .. }) if is_directive(expr))).collect::<Vec<_>>().as_slice() {
                            [Stmt::Return(r)] => r.arg.as_deref().and_then(truth),
                            _ => None,
                        });
                        if let Some(value) = value {
                            self.folded = true;
                            *e = Expr::Lit(Lit::Bool(Bool { span, value }));
                            return;
                        }
                    }
                    if static_member(f) == Some(("Object", "getOwnPropertySymbols")) {
                        Some(Expr::Array(ArrayLit { span, elems: vec![] }))
                    } else {
                        // `Object.propertyIsEnumerable.call(o, k)`: whether `k` is o's own.
                        if let Expr::Member(call) = &mut **f {
                            if let (Expr::Member(m), MemberProp::Ident(by)) = (&mut *call.obj, &call.prop) {
                                let of = m.obj.is_ident_ref_to("Object") || static_member(&m.obj) == Some(("Object", "prototype"));
                                let (MemberProp::Ident(p), "call", true) = (&mut m.prop, &*by.sym, of) else { return };
                                let plain = m.obj.is_ident_ref_to("Object");
                                if &*p.sym == "propertyIsEnumerable" || plain && &*p.sym == "hasOwnProperty" {
                                    p.sym = "hasOwnProperty".into();
                                    *m.obj = Expr::Member(MemberExpr { span, obj: Box::new(Expr::Ident(Ident::new_no_ctxt("Object".into(), span))), prop: MemberProp::Ident(IdentName::new("prototype".into(), span)) });
                                }
                            }
                        }
                        None
                    }
                }
                _ => None,
            };
            if let Some(new) = new {
                *e = new;
            }
        }
        fn visit_mut_stmt(&mut self, s: &mut Stmt) {
            if let Stmt::If(i) = s {
                self.test(&mut i.test);
            }
            s.visit_mut_children_with(self);
            if let (Stmt::If(i), true) = (&*s, self.folded) {
                if let Some(t) = truth(&i.test) {
                    *s = if t { (*i.cons).clone() } else { i.alt.as_deref().cloned().unwrap_or(Stmt::Empty(EmptyStmt { span: i.span })) };
                }
            }
        }
    }
    struct Bare(HashSet<String>);
    impl Visit for Bare {
        fn visit_assign_expr(&mut self, a: &AssignExpr) {
            a.visit_children_with(self);
            let AssignTarget::Simple(SimpleAssignTarget::Member(m)) = &a.left else { return };
            let Some((class, "prototype")) = static_member(&Expr::Member(m.clone())).map(|(c, p)| (c.to_string(), if p == "prototype" { "prototype" } else { "" })) else { return };
            let Expr::Call(c) = a.right.unwrap_parens() else { return };
            let of_null = matches!(c.args.as_slice(), [n] if matches!(&*n.expr, Expr::Lit(Lit::Null(_))));
            if of_null && matches!(&c.callee, Callee::Expr(f) if static_member(f) == Some(("Object", "create"))) {
                self.0.insert(class);
            }
        }
    }
    let mut bare = Bare(HashSet::new());
    script.visit_with(&mut bare);
    let mut f = Features { symbols: !iterates.0, bare: bare.0, known: HashMap::new(), bound: bound_names(&*script), decodes: false, names: false, copies: false, clones: false, folded: false };
    script.visit_mut_with(&mut f);
    if f.names {
        script.body.extend(helper_source("function ownNames(of) {\n  var names = Object.keys(of);\n  return Array.isArray(of) || typeof of === 'string' ? names.concat(['length']) : names;\n}"));
    }
    if f.copies {
        // (`__class` is how a port marks what made an object.)
        script.body.extend(helper_source("function objectLike(of) {\n  var made = {};\n  if (of && of.__class) made.__class = of.__class;\n  return made;\n}"));
    }
    if f.clones {
        script.body.extend(helper_source(
            "function clonedValue(of) {\n  if (typeof of === 'function') throw new TypeError('a function could not be cloned.');\n  if (!of || typeof of !== 'object') return of;\n  if (Array.isArray(of)) return of.map(function (item) { return clonedValue(item); });\n  if (of instanceof Date) return new Date(of.getTime());\n  if (of instanceof Map) return new Map(Array.from(of.entries()).map(function (pair) { return [clonedValue(pair[0]), clonedValue(pair[1])]; }));\n  if (of instanceof Set) return new Set(Array.from(of.values()).map(function (item) { return clonedValue(item); }));\n  var made = {};\n  Object.keys(of).forEach(function (key) { made[key] = clonedValue(of[key]); });\n  return made;\n}",
        ));
    }
    if f.decodes {
        script.body.extend(helper_source(
            "function textOfBytes(bytes, keepsMark) {\n  var codes = Array.from(bytes).map(function (b) { return '%' + (b < 16 ? '0' : '') + b.toString(16); });\n  var text = decodeURIComponent(codes.join(''));\n  return !keepsMark && text.charCodeAt(0) === 65279 ? text.slice(1) : text;\n}",
        ));
    }
    if !f.folded {
        return;
    }
    // A block that always runs: what's in it.
    let mut body = Vec::with_capacity(script.body.len());
    for s in std::mem::take(&mut script.body) {
        match s {
            Stmt::Block(b) if !b.stmts.iter().any(|s| matches!(s, Stmt::Decl(Decl::Var(v)) if v.kind != VarDeclKind::Var)) => body.extend(b.stmts),
            s => body.push(s),
        }
    }
    script.body = body;
    // `var canUseSymbol = false`, now: what it's asked for.
    for s in &script.body {
        let Stmt::Decl(Decl::Var(v)) = s else { continue };
        for d in &v.decls {
            if let (Pat::Ident(i), Some(value)) = (&d.name, d.init.as_deref().and_then(truth)) {
                if !assigned_to(&*script, &i.id.sym) {
                    f.known.insert(i.id.sym.to_string(), value);
                }
            }
        }
    }
    if !f.known.is_empty() {
        script.visit_mut_with(&mut f);
    }
}

/// Whether `name` is given a value after its declaration (anywhere, under
/// that name).
fn assigned_to(script: &Script, name: &str) -> bool {
    use swc_core::ecma::visit::{Visit, VisitWith};
    struct Assigned<'a>(&'a str, usize);
    impl Visit for Assigned<'_> {
        fn visit_assign_expr(&mut self, a: &AssignExpr) {
            a.visit_children_with(self);
            let mut names = Vec::new();
            match &a.left {
                AssignTarget::Simple(SimpleAssignTarget::Ident(i)) => names.push(i.id.sym.to_string()),
                AssignTarget::Pat(p) => p.visit_with(&mut Within(&mut names)),
                _ => {}
            }
            self.1 += names.iter().filter(|n| *n == self.0).count() * 2;
        }
        fn visit_update_expr(&mut self, u: &UpdateExpr) {
            u.visit_children_with(self);
            self.1 += usize::from(u.arg.is_ident_ref_to(self.0)) * 2;
        }
        // (Declared twice: one of them isn't the top's.)
        fn visit_binding_ident(&mut self, i: &BindingIdent) {
            self.1 += usize::from(*i.id.sym == *self.0);
        }
    }
    struct Within<'a>(&'a mut Vec<String>);
    impl Visit for Within<'_> {
        fn visit_ident(&mut self, i: &Ident) {
            self.0.push(i.sym.to_string());
        }
    }
    let mut a = Assigned(name, 0);
    script.visit_with(&mut a);
    a.1 > 1
}

/// `import * as all from './base.js'; export default all`, and nothing else:
/// `module.exports = require('./base.js')`.
fn whole_module_passed_on(script: &mut Script) {
    let real: Vec<&Stmt> = script.body.iter().filter(|s| !matches!(s, Stmt::Empty(_)) && !matches!(s, Stmt::Expr(ExprStmt { expr, .. }) if is_directive(expr))).collect();
    // (`export * from './base.js'` after it, of the same one.)
    let held = |s: &Stmt| match s {
        Stmt::Decl(Decl::Var(v)) => match v.decls.as_slice() {
            [VarDeclarator { name: Pat::Ident(n), init: Some(init), .. }] => Some((n.id.sym.to_string(), required(init)?)),
            _ => None,
        },
        _ => None,
    };
    let real = match real.as_slice() {
        [first, export, star, _] if matches!((held(first), held(star)), (Some((_, a)), Some((s, b))) if a == b && s.starts_with("__star")) => vec![*first, *export],
        _ => real,
    };
    let [Stmt::Decl(Decl::Var(v)), Stmt::Expr(ExprStmt { expr, span })] = real.as_slice() else { return };
    let [VarDeclarator { name: Pat::Ident(n), init: Some(init), .. }] = v.decls.as_slice() else { return };
    if required(init).is_none() || !module_export(expr).is_some_and(|e| e.is_ident_ref_to(&*n.id.sym)) {
        return;
    }
    let Expr::Assign(a) = &**expr else { return };
    let passed = Expr::Assign(AssignExpr { right: init.clone(), ..a.clone() });
    script.body = vec![Stmt::Expr(ExprStmt { span: *span, expr: Box::new(passed) })];
}

/// `Fuse.parseQuery = parse`, where the module has another function named
/// `parseQuery`: that one by a name of its own, as the port names the static.
fn statics_first(script: &mut Script) {
    use swc_core::ecma::visit::{VisitMut, VisitMutWith};
    let functions: HashSet<String> = script.body.iter().filter_map(top_function).map(|(n, _)| n.to_string()).collect();
    let classes: HashSet<String> = script.body.iter().filter_map(|s| match s { Stmt::Decl(Decl::Class(c)) => Some(c.ident.sym.to_string()), _ => None }).collect();
    let mut taken: HashSet<String> = HashSet::new();
    for s in &script.body {
        let Stmt::Expr(ExprStmt { expr, .. }) = s else { continue };
        let Expr::Assign(a) = &**expr else { continue };
        let AssignTarget::Simple(SimpleAssignTarget::Member(m)) = &a.left else { continue };
        let (Expr::Ident(of), MemberProp::Ident(key)) = (&*m.obj, &m.prop) else { continue };
        if (functions.contains(&*of.sym) || classes.contains(&*of.sym)) && functions.contains(&*key.sym) && !a.right.is_ident_ref_to(&*key.sym) {
            taken.insert(key.sym.to_string());
        }
    }
    if taken.is_empty() {
        return;
    }
    struct Renamed(HashSet<String>);
    impl VisitMut for Renamed {
        fn visit_mut_prop(&mut self, p: &mut Prop) {
            if let Prop::Shorthand(i) = p {
                *p = Prop::KeyValue(KeyValueProp { key: PropName::Ident(IdentName::new(i.sym.clone(), i.span)), value: Box::new(Expr::Ident(i.clone())) });
            }
            p.visit_mut_children_with(self);
        }
        fn visit_mut_ident(&mut self, i: &mut Ident) {
            if self.0.contains(&*i.sym) {
                i.sym = format!("{}_own", i.sym).as_str().into();
            }
        }
    }
    script.visit_mut_with(&mut Renamed(taken));
}

/// `return function flatt(list) { ... flatt(list[0]) ... }`: a function value
/// that calls itself by its own name, declared first (`function flatt`), then
/// given by that name.
fn functions_calling_themselves(script: &mut Script) {
    use swc_core::ecma::visit::{Visit, VisitMut, VisitMutWith, VisitWith};
    struct Calls<'a>(&'a str, bool);
    impl Visit for Calls<'_> {
        // (Called, or given: `return f2`.)
        fn visit_expr(&mut self, e: &Expr) {
            e.visit_children_with(self);
            self.1 |= e.is_ident_ref_to(self.0);
        }
    }
    struct Renamed<'a>(&'a str, String);
    impl VisitMut for Renamed<'_> {
        fn visit_mut_ident(&mut self, i: &mut Ident) {
            if *i.sym == *self.0 {
                i.sym = self.1.as_str().into();
            }
        }
    }
    // `factory.toString()` in a wrapped module's factory: its JavaScript, which
    // a port doesn't have.
    struct OwnSource<'a>(&'a str);
    impl VisitMut for OwnSource<'_> {
        fn visit_mut_expr(&mut self, e: &mut Expr) {
            e.visit_mut_children_with(self);
            let Expr::Call(c) = e else { return };
            if matches!(&c.callee, Callee::Expr(f) if static_member(f).is_some_and(|(o, k)| o == self.0 && k == "toString")) {
                *e = Expr::Lit(Lit::Str(Str { span: c.span, value: format!("function {}() {{ [ported code] }}", self.0).into(), raw: None }));
            }
        }
    }
    // The ones a statement holds itself: not those in a function inside it,
    // whose own statements they belong to.
    struct Held {
        names: HashMap<String, usize>,
        found: Vec<FnDecl>,
        top: bool,
        args: usize,
    }
    impl Held {
        fn take(&mut self, e: &mut Expr) {
            let Expr::Fn(f) = e else { return };
            let Some(name) = f.ident.clone() else { return };
            if self.top && self.args == 0 || f.function.is_async || f.function.is_generator {
                return;
            }
            let mut calls = Calls(&name.sym, false);
            f.function.visit_with(&mut calls);
            if !calls.1 || bound_names(&f.function).contains(&*name.sym) {
                return;
            }
            let mut function = f.function.clone();
            let mut ident = name.clone();
            if self.names.get(&*name.sym).copied().unwrap_or(0) > 0 || self.found.iter().any(|f| f.ident.sym == name.sym) {
                let new = format!("{}_own{}", name.sym, if self.found.is_empty() { String::new() } else { self.found.len().to_string() });
                function.visit_mut_with(&mut Renamed(&name.sym, new.clone()));
                ident.sym = new.as_str().into();
            }
            self.found.push(FnDecl { ident: ident.clone(), declare: false, function });
            *e = Expr::Ident(ident);
        }
    }
    impl VisitMut for Held {
        fn visit_mut_expr(&mut self, e: &mut Expr) {
            e.visit_mut_children_with(self);
            self.take(e);
        }
        fn visit_mut_call_expr(&mut self, c: &mut CallExpr) {
            c.callee.visit_mut_with(self);
            // (A wrapped module's factory, `}(this, function factory() { ... }))`, is the file itself.)
            if self.top && matches!(&c.callee, Callee::Expr(f) if f.unwrap_parens().is_fn_expr()) {
                for a in &mut c.args {
                    let Expr::Fn(f) = a.expr.as_mut() else { continue };
                    if let Some(name) = f.ident.clone() {
                        f.function.visit_mut_with(&mut OwnSource(&name.sym));
                    }
                }
                return;
            }
            self.args += 1;
            c.args.visit_mut_with(self);
            self.args -= 1;
        }
        fn visit_mut_function(&mut self, _: &mut Function) {}
        fn visit_mut_arrow_expr(&mut self, _: &mut ArrowExpr) {}
        fn visit_mut_class(&mut self, _: &mut Class) {}
        fn visit_mut_stmts(&mut self, _: &mut Vec<Stmt>) {}
    }
    struct Every(HashMap<String, usize>, usize);
    impl VisitMut for Every {
        fn visit_mut_stmts(&mut self, stmts: &mut Vec<Stmt>) {
            self.1 += 1;
            stmts.visit_mut_children_with(self);
            self.1 -= 1;
            let mut out = Vec::with_capacity(stmts.len());
            for mut s in std::mem::take(stmts) {
                let mut held = Held { names: self.0.clone(), found: Vec::new(), top: self.1 == 0, args: 0 };
                s.visit_mut_with(&mut held);
                for f in held.found {
                    if !uses_this(&f.function) {
                        out.push(Stmt::Decl(Decl::Fn(f)));
                        continue;
                    }
                    // (One that uses `this` stays a function value, which is given it.)
                    let span = f.function.span;
                    let name = BindingIdent { id: f.ident.clone(), type_ann: None };
                    let decl = VarDeclarator { span, name: Pat::Ident(name.clone()), init: None, definite: false };
                    out.push(Stmt::Decl(Decl::Var(Box::new(VarDecl { span, kind: VarDeclKind::Let, decls: vec![decl], ..Default::default() }))));
                    let value = Expr::Fn(FnExpr { ident: None, function: f.function });
                    let set = AssignExpr { span, op: AssignOp::Assign, left: AssignTarget::Simple(SimpleAssignTarget::Ident(name)), right: Box::new(value) };
                    out.push(Stmt::Expr(ExprStmt { span, expr: Box::new(Expr::Assign(set)) }));
                }
                out.push(s);
            }
            *stmts = out;
        }
    }
    // (How often each name is declared, a function value's own name aside.)
    struct Declared(HashMap<String, usize>);
    impl Visit for Declared {
        fn visit_binding_ident(&mut self, i: &BindingIdent) {
            *self.0.entry(i.id.sym.to_string()).or_default() += 1;
        }
        fn visit_fn_decl(&mut self, f: &FnDecl) {
            f.visit_children_with(self);
            *self.0.entry(f.ident.sym.to_string()).or_default() += 1;
        }
    }
    let mut declared = Declared(HashMap::new());
    script.visit_with(&mut declared);
    script.visit_mut_with(&mut Every(declared.0, 0));
}

/// A helper function's source, read.
fn helper_source(source: &str) -> Vec<Stmt> {
    let fm = Arc::<SourceMap>::default().new_source_file(FileName::Anon.into(), source.to_string());
    let mut parser = Parser::new(Syntax::Es(Default::default()), StringInput::from(&*fm), None);
    parser.parse_script().map(|s| s.body).unwrap_or_default()
}

/// `var Day = (function () { function Day(c) {...} var _proto = Day.prototype;
/// _proto.add = ...; return Day; })()`, how Babel writes a class for old
/// engines: what's inside, at the top of the module.
fn compiled_classes(script: &mut Script) {
    use swc_core::ecma::visit::{VisitMut, VisitMutWith};
    fn inner(s: &Stmt) -> Option<(&Ident, &[Stmt])> {
        let Stmt::Decl(Decl::Var(v)) = s else { return None };
        let [d] = v.decls.as_slice() else { return None };
        let (Pat::Ident(name), Some(init)) = (&d.name, d.init.as_deref()) else { return None };
        let Expr::Call(c) = init.unwrap_parens() else { return None };
        let (Callee::Expr(f), true) = (&c.callee, c.args.is_empty()) else { return None };
        let Expr::Fn(f) = f.unwrap_parens() else { return None };
        let (body, true) = (f.function.body.as_ref()?, f.function.params.is_empty()) else { return None };
        let (last, rest) = body.stmts.split_last()?;
        let returns = matches!(last, Stmt::Return(r) if r.arg.as_deref().is_some_and(|a| a.is_ident_ref_to(&*name.id.sym)));
        let declares = rest.iter().any(|s| matches!(s, Stmt::Decl(Decl::Fn(f)) if f.ident.sym == name.id.sym));
        (returns && declares).then_some((&name.id, rest))
    }
    let bound: Vec<String> = {
        let mut all: Vec<String> = Vec::new();
        for s in &script.body {
            if inner(s).is_none() {
                all.extend(bound_names(s));
            }
        }
        all
    };
    struct Alias(String, Expr);
    impl VisitMut for Alias {
        fn visit_mut_expr(&mut self, e: &mut Expr) {
            if e.is_ident_ref_to(self.0.as_str()) {
                *e = self.1.clone();
                return;
            }
            e.visit_mut_children_with(self);
        }
    }
    let mut out = Vec::with_capacity(script.body.len());
    for s in std::mem::take(&mut script.body) {
        let Some((name, rest)) = inner(&s) else {
            out.push(s);
            continue;
        };
        // (Another name made in there that the module has too would meet it here.)
        let declared = rest.iter().flat_map(|s| match s {
            Stmt::Decl(Decl::Fn(f)) => vec![f.ident.sym.to_string()],
            Stmt::Decl(Decl::Var(v)) => v.decls.iter().filter_map(|d| d.name.as_ident().map(|i| i.id.sym.to_string())).collect(),
            _ => vec![],
        });
        let is_proto = |d: &VarDeclarator| d.init.as_deref().and_then(static_member) == Some((&*name.sym, "prototype"));
        let protos: Vec<String> = rest.iter().filter_map(|s| match s { Stmt::Decl(Decl::Var(v)) => Some(v), _ => None }).flat_map(|v| &v.decls).filter(|d| is_proto(d)).filter_map(|d| d.name.as_ident().map(|i| i.id.sym.to_string())).collect();
        if declared.into_iter().any(|n| !protos.contains(&n) && n != *name.sym && bound.contains(&n)) {
            out.push(s);
            continue;
        }
        let mut stmts = rest.to_vec();
        for s in &mut stmts {
            if let Stmt::Decl(Decl::Var(v)) = s {
                v.decls.retain(|d| !is_proto(d));
                if v.decls.is_empty() {
                    *s = Stmt::Empty(EmptyStmt { span: v.span });
                }
            }
        }
        let proto = Expr::Member(MemberExpr { span: name.span, obj: Box::new(Expr::Ident(name.clone())), prop: MemberProp::Ident(IdentName::new("prototype".into(), name.span)) });
        for p in protos {
            stmts.iter_mut().for_each(|s| s.visit_mut_with(&mut Alias(p.clone(), proto.clone())));
        }
        out.extend(stmts);
    }
    script.body = out;
}

/// `this.addChild = addChild` in a class's constructor, of a function of the
/// module that uses `this` and is nothing else's: a method of the class.
fn methods_given(script: &mut Script) {
    use swc_core::ecma::visit::{Visit, VisitMut, VisitMutWith, VisitWith};
    struct Uses(HashMap<String, usize>);
    impl Visit for Uses {
        fn visit_expr(&mut self, e: &Expr) {
            e.visit_children_with(self);
            if let Expr::Ident(i) = e {
                *self.0.entry(i.sym.to_string()).or_default() += 1;
            }
        }
        fn visit_prop(&mut self, p: &Prop) {
            p.visit_children_with(self);
            if let Prop::Shorthand(i) = p {
                *self.0.entry(i.sym.to_string()).or_default() += 1;
            }
        }
    }
    struct OwnThis(bool);
    impl Visit for OwnThis {
        fn visit_this_expr(&mut self, _: &ThisExpr) {
            self.0 = true;
        }
        fn visit_function(&mut self, _: &Function) {}
        fn visit_class(&mut self, _: &Class) {}
    }
    let mut uses = Uses(HashMap::new());
    script.visit_with(&mut uses);
    // (One nothing calls is left out: outside an object there's no `this`.)
    script.body.retain(|s| {
        let Some((name, function)) = top_function(s) else { return true };
        let mut this = OwnThis(false);
        function.visit_children_with(&mut this);
        !this.0 || uses.0.contains_key(name)
    });
    let mut functions: HashMap<String, Box<Function>> = HashMap::new();
    for s in &script.body {
        let Some((name, function)) = top_function(s) else { continue };
        let mut this = OwnThis(false);
        function.visit_children_with(&mut this);
        if this.0 && uses.0.get(name) == Some(&1) {
            functions.insert(name.to_string(), Box::new(function.clone()));
        }
    }
    if functions.is_empty() {
        return;
    }
    struct Given {
        functions: HashMap<String, Box<Function>>,
        taken: HashSet<String>,
    }
    impl VisitMut for Given {
        fn visit_mut_class(&mut self, c: &mut Class) {
            let mut methods = Vec::new();
            for m in &mut c.body {
                let ClassMember::Constructor(k) = m else { continue };
                let Some(body) = &mut k.body else { continue };
                body.stmts.retain(|s| {
                    let Stmt::Expr(ExprStmt { expr, span }) = s else { return true };
                    let Expr::Assign(a) = &**expr else { return true };
                    let AssignTarget::Simple(SimpleAssignTarget::Member(t)) = &a.left else { return true };
                    let (Expr::This(_), MemberProp::Ident(key), Expr::Ident(f), AssignOp::Assign) = (&*t.obj, &t.prop, &*a.right, a.op) else { return true };
                    let Some(function) = self.functions.get(&*f.sym) else { return true };
                    self.taken.insert(f.sym.to_string());
                    methods.push(ClassMember::Method(ClassMethod { span: *span, key: PropName::Ident(key.clone()), function: function.clone(), kind: MethodKind::Method, ..Default::default() }));
                    false
                });
            }
            c.body.extend(methods);
        }
    }
    let mut given = Given { functions, taken: HashSet::new() };
    script.visit_mut_with(&mut given);
    script.body.retain(|s| !top_function(s).is_some_and(|(n, _)| given.taken.contains(n)));
}

/// `module.exports = {init: function () { return this.xf.init() }}`: functions
/// meant as other objects' methods, whose `this` has what the record hasn't.
fn methods_for_others(o: &ObjectLit) -> bool {
    use swc_core::ecma::visit::{Visit, VisitWith};
    struct Reads(Vec<String>);
    impl Visit for Reads {
        fn visit_member_expr(&mut self, m: &MemberExpr) {
            m.visit_children_with(self);
            if let (Expr::This(_), MemberProp::Ident(p)) = (&*m.obj, &m.prop) {
                self.0.push(p.sym.to_string());
            }
        }
        fn visit_function(&mut self, _: &Function) {}
        fn visit_class(&mut self, _: &Class) {}
    }
    let mut reads = Reads(Vec::new());
    let mut keys = HashSet::new();
    for p in &o.props {
        let PropOrSpread::Prop(p) = p else { continue };
        if let Prop::KeyValue(kv) = &**p {
            keys.extend(prop_name(&kv.key));
            if let Expr::Fn(f) = &*kv.value {
                f.function.visit_children_with(&mut reads);
            }
        }
    }
    reads.0.iter().any(|r| !keys.contains(r))
}

/// `var type = typeof x` inside a function, in a file whose
/// `var type = require('./type')` names a module: the inner one renamed, so
/// each name means one thing.
fn names_of_modules(script: &mut Script) {
    use swc_core::common::{Globals, Mark, SyntaxContext, GLOBALS};
    use swc_core::ecma::transforms::base::resolver;
    use swc_core::ecma::visit::{Visit, VisitMut, VisitMutWith, VisitWith};
    let modules: HashSet<String> = script
        .body
        .iter()
        .filter_map(|s| if let Stmt::Decl(Decl::Var(v)) = s { Some(&v.decls) } else { None })
        .flatten()
        // (`t => t.equal(...)` under `const t = require('tap')` is the same `t`.)
        .filter(|d| d.init.as_deref().and_then(required).is_some_and(|m| !FRAMEWORKS.contains(&m.as_str())))
        .filter_map(|d| if let Pat::Ident(i) = &d.name { Some(i.id.sym.to_string()) } else { None })
        .collect();
    struct Bound<'a>(&'a HashSet<String>, HashMap<String, usize>);
    impl Visit for Bound<'_> {
        fn visit_binding_ident(&mut self, i: &BindingIdent) {
            if self.0.contains(&*i.id.sym) {
                *self.1.entry(i.id.sym.to_string()).or_default() += 1;
            }
        }
        fn visit_assign_pat_prop(&mut self, p: &AssignPatProp) {
            p.visit_children_with(self);
            self.visit_binding_ident(&p.key);
        }
        fn visit_fn_decl(&mut self, f: &FnDecl) {
            f.visit_children_with(self);
            self.visit_binding_ident(&BindingIdent { id: f.ident.clone(), type_ann: None });
        }
        fn visit_fn_expr(&mut self, f: &FnExpr) {
            f.visit_children_with(self);
            if let Some(i) = &f.ident {
                self.visit_binding_ident(&BindingIdent { id: i.clone(), type_ann: None });
            }
        }
    }
    let mut bound = Bound(&modules, HashMap::new());
    script.visit_with(&mut bound);
    let twice: HashSet<String> = bound.1.into_iter().filter(|(_, n)| *n > 1).map(|(n, _)| n).collect();
    if twice.is_empty() {
        return;
    }
    struct Renamed {
        twice: HashSet<String>,
        top: SyntaxContext,
    }
    impl Renamed {
        fn inner(&self, i: &Ident) -> bool {
            self.twice.contains(&*i.sym) && i.ctxt != self.top
        }
    }
    impl VisitMut for Renamed {
        fn visit_mut_ident(&mut self, i: &mut Ident) {
            if self.inner(i) {
                i.sym = format!("{}Here", i.sym).as_str().into();
            }
        }
        fn visit_mut_prop(&mut self, p: &mut Prop) {
            if let Prop::Shorthand(i) = p {
                if self.inner(i) {
                    let key = PropName::Ident(IdentName::new(i.sym.clone(), i.span));
                    *p = Prop::KeyValue(KeyValueProp { key, value: Box::new(Expr::Ident(i.clone())) });
                }
            }
            p.visit_mut_children_with(self);
        }
        fn visit_mut_object_pat_prop(&mut self, p: &mut ObjectPatProp) {
            if let ObjectPatProp::Assign(a) = p {
                if self.inner(&a.key.id) {
                    let key = PropName::Ident(IdentName::new(a.key.id.sym.clone(), a.span));
                    let name = Pat::Ident(a.key.clone());
                    let value = match a.value.take() {
                        Some(right) => Pat::Assign(AssignPat { span: a.span, left: Box::new(name), right }),
                        None => name,
                    };
                    *p = ObjectPatProp::KeyValue(KeyValuePatProp { key, value: Box::new(value) });
                }
            }
            p.visit_mut_children_with(self);
        }
    }
    struct Plain;
    impl VisitMut for Plain {
        fn visit_mut_syntax_context(&mut self, c: &mut SyntaxContext) {
            *c = SyntaxContext::empty();
        }
    }
    GLOBALS.set(&Globals::new(), || {
        let (unresolved, top) = (Mark::new(), Mark::new());
        script.visit_mut_with(&mut resolver(unresolved, top, false));
        script.visit_mut_with(&mut Renamed { twice, top: SyntaxContext::empty().apply_mark(top) });
        script.visit_mut_with(&mut Plain);
    });
}

/// `dayjs.prototype = proto`, given to a function that isn't a constructor so
/// `x instanceof dayjs` works: left out, as a port's functions have none.
fn borrowed_prototypes(script: &mut Script) {
    let protos: HashSet<String> = script
        .body
        .iter()
        .filter_map(|s| if let Stmt::Decl(Decl::Var(v)) = s { Some(&v.decls) } else { None })
        .flatten()
        .filter(|d| d.init.as_deref().and_then(static_member).is_some_and(|(_, p)| p == "prototype"))
        .filter_map(|d| if let Pat::Ident(i) = &d.name { Some(i.id.sym.to_string()) } else { None })
        .collect();
    let plain: HashSet<String> = script.body.iter().filter_map(top_function).filter(|(_, f)| !uses_this(f)).map(|(n, _)| n.to_string()).collect();
    script.body.retain(|s| {
        let Stmt::Expr(ExprStmt { expr, .. }) = s else { return true };
        let Expr::Assign(a) = &**expr else { return true };
        let AssignTarget::Simple(SimpleAssignTarget::Member(m)) = &a.left else { return true };
        let (Expr::Ident(of), MemberProp::Ident(p)) = (&*m.obj, &m.prop) else { return true };
        if &*p.sym != "prototype" || !plain.contains(&*of.sym) {
            return true;
        }
        match &*a.right {
            Expr::Ident(p) => !protos.contains(&*p.sym),
            other => !static_member(other).is_some_and(|(from, p)| p == "prototype" && *from != *of.sym),
        }
    });
}

/// `XMap.prototype['@@transducer/step'] = function () {...}`, a method whose
/// name can't name a function: given to each object its constructor makes.
fn oddly_named_methods(script: &mut Script) {
    let nameable = |k: &str| !k.is_empty() && !k.starts_with(|c: char| c.is_ascii_digit()) && k.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '$');
    let of = |s: &Stmt| -> Option<(String, Stmt)> {
        let Stmt::Expr(ExprStmt { expr, span }) = s else { return None };
        let Expr::Assign(a) = &**expr else { return None };
        let (AssignTarget::Simple(SimpleAssignTarget::Member(m)), AssignOp::Assign) = (&a.left, a.op) else { return None };
        let MemberProp::Computed(key) = &m.prop else { return None };
        let (Some((class, "prototype")), Expr::Lit(Lit::Str(k))) = (static_member(&m.obj), &*key.expr) else { return None };
        if nameable(&k.value.to_string_lossy()) {
            return None;
        }
        let mut given = a.clone();
        let on_this = MemberExpr { span: m.span, obj: Box::new(Expr::This(ThisExpr { span: m.span })), prop: m.prop.clone() };
        given.left = AssignTarget::Simple(SimpleAssignTarget::Member(on_this));
        Some((class.to_string(), Stmt::Expr(ExprStmt { span: *span, expr: Box::new(Expr::Assign(given)) })))
    };
    let functions: HashSet<String> = script.body.iter().filter_map(|s| if let Stmt::Decl(Decl::Fn(f)) = s { Some(f.ident.sym.to_string()) } else { None }).collect();
    let mut methods: HashMap<String, Vec<Stmt>> = HashMap::new();
    script.body.retain(|s| match of(s).filter(|(class, _)| functions.contains(class)) {
        Some((class, given)) => {
            methods.entry(class).or_default().push(given);
            false
        }
        None => true,
    });
    for s in &mut script.body {
        let Stmt::Decl(Decl::Fn(f)) = s else { continue };
        if let (Some(given), Some(body)) = (methods.remove(&*f.ident.sym), &mut f.function.body) {
            body.stmts.splice(0..0, given);
        }
    }
}

/// `module.exports = function Builder() {...}`, whose prototype the module
/// gives methods to by that name: the function declared, then exported.
fn exported_constructors(script: &mut Script) {
    let bound = bound_names(&*script);
    let of = |s: &Stmt| -> Option<(Ident, FnExpr)> {
        let Stmt::Expr(ExprStmt { expr, .. }) = s else { return None };
        let Expr::Fn(f) = module_export(expr)? else { return None };
        Some((f.ident.clone()?, f.clone()))
    };
    let Some((at, (name, f))) = script.body.iter().enumerate().find_map(|(k, s)| Some((k, of(s)?))) else { return };
    let named = |e: &Expr| matches!(e, Expr::Assign(a) if matches!(&a.left, AssignTarget::Simple(SimpleAssignTarget::Member(m)) if matches!(&*m.obj, Expr::Member(p) if static_member(&Expr::Member(p.clone())) == Some((&*name.sym, "prototype")))));
    let given = script.body.iter().any(|s| matches!(s, Stmt::Expr(ExprStmt { expr, .. }) if named(expr)));
    if !given || bound.contains(&*name.sym) {
        return;
    }
    if let Stmt::Expr(ExprStmt { expr, .. }) = &mut script.body[at] {
        if let Expr::Assign(a) = &mut **expr {
            a.right = Box::new(Expr::Ident(name.clone()));
        }
    }
    script.body.insert(at, Stmt::Decl(Decl::Fn(FnDecl { ident: name, declare: false, function: f.function })));
}

/// `this.isAttribute = isAttribute`, of a function of the module that uses
/// `this`, where it can't be a method (given only sometimes): a function that
/// calls it with this `this`.
fn functions_given_this(script: &mut Script) {
    use swc_core::ecma::visit::{Visit, VisitMut, VisitMutWith, VisitWith};
    struct OwnThis(bool);
    impl Visit for OwnThis {
        fn visit_this_expr(&mut self, _: &ThisExpr) {
            self.0 = true;
        }
        fn visit_function(&mut self, _: &Function) {}
        fn visit_class(&mut self, _: &Class) {}
    }
    let mut functions: HashMap<String, usize> = HashMap::new();
    for s in &script.body {
        let Some((name, f)) = top_function(s) else { continue };
        let mut this = OwnThis(false);
        f.visit_children_with(&mut this);
        if this.0 && f.params.iter().all(|p| matches!(p.pat, Pat::Ident(_))) && !uses_arguments(f) {
            functions.insert(name.to_string(), f.params.len());
        }
    }
    if functions.is_empty() {
        return;
    }
    struct Bind(HashMap<String, usize>);
    impl VisitMut for Bind {
        fn visit_mut_assign_expr(&mut self, a: &mut AssignExpr) {
            a.visit_mut_children_with(self);
            let on_this = matches!(&a.left, AssignTarget::Simple(SimpleAssignTarget::Member(m)) if matches!(&*m.obj, Expr::This(_)));
            let (true, AssignOp::Assign, Expr::Ident(f)) = (on_this, a.op, &*a.right) else { return };
            let Some(n) = self.0.get(&*f.sym) else { return };
            let span = a.span;
            let names: Vec<Ident> = (1..=*n).map(|k| Ident::new_no_ctxt(format!("arg{}", k).as_str().into(), span)).collect();
            let args = std::iter::once(Expr::This(ThisExpr { span })).chain(names.iter().cloned().map(Expr::Ident)).map(|e| ExprOrSpread { spread: None, expr: Box::new(e) }).collect();
            let call = Expr::Member(MemberExpr { span, obj: a.right.clone(), prop: MemberProp::Ident(IdentName::new("call".into(), span)) });
            let call = Expr::Call(CallExpr { span, callee: Callee::Expr(Box::new(call)), args, ..Default::default() });
            let params = names.into_iter().map(|id| Pat::Ident(BindingIdent { id, type_ann: None })).collect();
            *a.right = Expr::Arrow(ArrowExpr { span, params, body: Box::new(BlockStmtOrExpr::Expr(Box::new(call))), ..Default::default() });
        }
    }
    script.visit_mut_with(&mut Bind(functions));
}

/// `function f() {...}` or `const f = function () {...}`.
fn top_function(s: &Stmt) -> Option<(&str, &Function)> {
    match s {
        Stmt::Decl(Decl::Fn(f)) => Some((&f.ident.sym, &f.function)),
        Stmt::Decl(Decl::Var(v)) => match v.decls.as_slice() {
            [VarDeclarator { name: Pat::Ident(i), init: Some(e), .. }] => match &**e {
                Expr::Fn(f) => Some((&i.id.sym, &f.function)),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

/// `var merge_1 = merge; module.exports = merge_1`, as a bundler writes
/// `module.exports = merge`.
fn exported_alias(script: &mut Script) {
    let functions: HashSet<String> = script.body.iter().filter_map(|s| match s { Stmt::Decl(Decl::Fn(f)) => Some(f.ident.sym.to_string()), Stmt::Decl(Decl::Class(c)) => Some(c.ident.sym.to_string()), _ => None }).collect();
    let mut alias: Option<(String, Ident)> = None;
    for s in &script.body {
        let Stmt::Expr(ExprStmt { expr, .. }) = s else { continue };
        let Some(Expr::Ident(e)) = module_export(expr) else { continue };
        for s in &script.body {
            let Stmt::Decl(Decl::Var(v)) = s else { continue };
            for d in &v.decls {
                if let (Pat::Ident(n), Some(Expr::Ident(of))) = (&d.name, d.init.as_deref()) {
                    if n.id.sym == e.sym && functions.contains(&*of.sym) && !assigned_to(script, &e.sym) {
                        alias = Some((e.sym.to_string(), of.clone()));
                    }
                }
            }
        }
    }
    let Some((name, of)) = alias else { return };
    use swc_core::ecma::visit::{VisitMut, VisitMutWith};
    struct Named(String, Ident);
    impl VisitMut for Named {
        fn visit_mut_expr(&mut self, e: &mut Expr) {
            if e.is_ident_ref_to(self.0.as_str()) {
                *e = Expr::Ident(self.1.clone());
                return;
            }
            e.visit_mut_children_with(self);
        }
    }
    for s in &mut script.body {
        if let Stmt::Decl(Decl::Var(v)) = s {
            v.decls.retain(|d| !matches!(&d.name, Pat::Ident(n) if *n.id.sym == *name));
            if v.decls.is_empty() {
                *s = Stmt::Empty(EmptyStmt { span: v.span });
            }
        }
    }
    script.visit_mut_with(&mut Named(name, of));
}

/// `XMap.prototype.init = _base.init`, of a module of the package that is a
/// record of methods (`module.exports = { init: function () { return
/// this.xf.init() } }`): the method, written here. Only one that reads
/// nothing of its own module's.
fn methods_of_modules(script: &mut Script, file: &Path, modules: &Modules) {
    use swc_core::ecma::visit::{Visit, VisitMut, VisitMutWith, VisitWith};
    let mut records: HashMap<String, HashMap<String, FnExpr>> = HashMap::new();
    for s in &script.body {
        let Stmt::Decl(Decl::Var(v)) = s else { continue };
        for d in &v.decls {
            let (Pat::Ident(i), Some(spec)) = (&d.name, d.init.as_deref().and_then(required)) else { continue };
            if !spec.starts_with('.') {
                continue;
            }
            let Some(target) = modules.resolve(file, &spec) else { continue };
            let Ok(text) = std::fs::read_to_string(&target) else { continue };
            if !text.contains("this") {
                continue;
            }
            let Ok((of, _)) = parse(&text, "") else { continue };
            let [Stmt::Expr(ExprStmt { expr, .. })] = of.body.as_slice() else { continue };
            let Some(Expr::Object(o)) = module_export(expr) else { continue };
            struct Free(HashSet<String>);
            impl Visit for Free {
                fn visit_expr(&mut self, e: &Expr) {
                    e.visit_children_with(self);
                    if let Expr::Ident(i) = e {
                        self.0.insert(i.sym.to_string());
                    }
                }
            }
            let mut methods = HashMap::new();
            for p in &o.props {
                let PropOrSpread::Prop(p) = p else { continue };
                let (key, f) = match &**p {
                    Prop::KeyValue(KeyValueProp { key, value }) => match &**value {
                        Expr::Fn(f) => (prop_name(key), f.clone()),
                        _ => continue,
                    },
                    Prop::Method(m) => (prop_name(&m.key), FnExpr { ident: None, function: m.function.clone() }),
                    _ => continue,
                };
                let mut free = Free(HashSet::new());
                f.visit_with(&mut free);
                let own = bound_names(&f);
                if let (Some(key), true) = (key, free.0.iter().all(|n| own.contains(n))) {
                    methods.insert(key, f);
                }
            }
            if !methods.is_empty() && methods.len() == o.props.len() {
                records.insert(i.id.sym.to_string(), methods);
            }
        }
    }
    if records.is_empty() {
        return;
    }
    struct Written<'a>(&'a HashMap<String, HashMap<String, FnExpr>>);
    impl VisitMut for Written<'_> {
        fn visit_mut_assign_expr(&mut self, a: &mut AssignExpr) {
            a.visit_mut_children_with(self);
            let on_prototype = matches!(&a.left, AssignTarget::Simple(SimpleAssignTarget::Member(m)) if matches!(&*m.obj, Expr::Member(o) if matches!(&o.prop, MemberProp::Ident(p) if &*p.sym == "prototype")));
            if let (true, Some(f)) = (on_prototype, static_member(&a.right).and_then(|(m, f)| self.0.get(m)?.get(f))) {
                *a.right = Expr::Fn(f.clone());
            }
        }
    }
    script.visit_mut_with(&mut Written(&records));
    // The record, where nothing else uses it.
    struct Uses<'a>(&'a str, bool);
    impl Visit for Uses<'_> {
        fn visit_expr(&mut self, e: &Expr) {
            self.1 |= e.is_ident_ref_to(self.0);
            e.visit_children_with(self);
        }
    }
    let unused: HashSet<String> = records
        .keys()
        .filter(|n| {
            let mut uses = Uses(n, false);
            script.visit_with(&mut uses);
            !uses.1
        })
        .cloned()
        .collect();
    for s in &mut script.body {
        if let Stmt::Decl(Decl::Var(v)) = s {
            v.decls.retain(|d| !matches!(&d.name, Pat::Ident(n) if unused.contains(&*n.id.sym)));
            if v.decls.is_empty() {
                *s = Stmt::Empty(EmptyStmt { span: v.span });
            }
        }
    }
}

/// What a module's record `var` is given: the fields it's written with, and
/// those set after (`Papa.parse = CsvToJson`).
fn held_members<'a>(rest: &[&'a Stmt], var: &str) -> Vec<(String, &'a Expr)> {
    let mut out = Vec::new();
    for stmt in rest {
        match stmt {
            Stmt::Decl(Decl::Var(v)) => {
                for d in &v.decls {
                    let (Pat::Ident(i), Some(Expr::Object(o))) = (&d.name, d.init.as_deref()) else { continue };
                    if escape_name(&i.id.sym) != var {
                        continue;
                    }
                    out.extend(o.props.iter().filter_map(|p| match p {
                        PropOrSpread::Prop(p) => match &**p {
                            Prop::KeyValue(KeyValueProp { key: PropName::Ident(k), value }) => Some((escape_name(&k.sym), &**value)),
                            _ => None,
                        },
                        _ => None,
                    }));
                }
            }
            Stmt::Expr(ExprStmt { expr, .. }) => {
                let Expr::Assign(a) = &**expr else { continue };
                let AssignTarget::Simple(SimpleAssignTarget::Member(m)) = &a.left else { continue };
                let (Expr::Ident(o), MemberProp::Ident(member)) = (&*m.obj, &m.prop) else { continue };
                if escape_name(&o.sym) == var {
                    out.push((escape_name(&member.sym), &*a.right));
                }
            }
            _ => {}
        }
    }
    out
}

/// `var m = { ... }; m.render = function (...) {...}; module.exports = m`: its
/// functions declared (`function render_own`), which `held_members` offers as
/// the module's.
fn record_functions(script: &mut Script) {
    let exported = script.body.iter().find_map(|s| match s {
        Stmt::Expr(ExprStmt { expr, .. }) => match module_export(expr)?.unwrap_parens() {
            Expr::Ident(i) => Some(i.sym.to_string()),
            _ => None,
        },
        _ => None,
    });
    let Some(record) = exported else { return };
    let declared = |s: &Stmt| matches!(s, Stmt::Decl(Decl::Var(v)) if v.decls.iter().any(|d| matches!(&d.name, Pat::Ident(i) if *i.id.sym == *record) && matches!(d.init.as_deref(), Some(Expr::Object(_)))));
    if !script.body.iter().any(declared) {
        return;
    }
    let taken = bound_names(&script.body);
    let mut out = Vec::with_capacity(script.body.len());
    for mut s in std::mem::take(&mut script.body) {
        if let Stmt::Expr(ExprStmt { expr, span }) = &mut s {
            if let Expr::Assign(a) = &mut **expr {
                let member = match &a.left {
                    AssignTarget::Simple(SimpleAssignTarget::Member(m)) => match (&*m.obj, &m.prop) {
                        (Expr::Ident(o), MemberProp::Ident(k)) if *o.sym == *record && a.op == AssignOp::Assign => Some(k.sym.to_string()),
                        _ => None,
                    },
                    _ => None,
                };
                let plain = matches!(&*a.right, Expr::Fn(f) if !uses_this(&f.function) && !f.function.is_generator && !uses_arguments(&f.function) && f.ident.as_ref().is_none_or(|i| member.as_deref() == Some(&*i.sym)));
                if let (Some(k), true) = (member, plain) {
                    let name = format!("{}_own", k);
                    if !taken.contains(&name) {
                        let ident = Ident::new_no_ctxt(name.into(), *span);
                        let was = std::mem::replace(&mut a.right, Box::new(Expr::Ident(ident.clone())));
                        if let Expr::Fn(f) = *was {
                            out.push(Stmt::Decl(Decl::Fn(FnDecl { ident, declare: false, function: f.function })));
                        }
                    }
                }
            }
        }
        out.push(s);
    }
    script.body = out;
}

/// `var mustache = { ... }; module.exports = mustache;` in the package
/// `mustache`: the record under a name of its own, as the module has that one.
fn exported_record(script: &mut Script, name: &str) {
    use swc_core::ecma::visit::{VisitMut, VisitMutWith};
    // (`{ parse }` as `{ parse: parse }`, for `held_members`.)
    struct Written;
    impl VisitMut for Written {
        fn visit_mut_prop(&mut self, p: &mut Prop) {
            if let Prop::Shorthand(i) = p {
                *p = Prop::KeyValue(KeyValueProp { key: PropName::Ident(IdentName::new(i.sym.clone(), i.span)), value: Box::new(Expr::Ident(i.clone())) });
            }
            p.visit_mut_children_with(self);
        }
    }
    for s in &mut script.body {
        if let Stmt::Decl(Decl::Var(v)) = s {
            v.visit_mut_with(&mut Written);
        }
    }
    let declared = script.body.iter().any(|s| matches!(s, Stmt::Decl(Decl::Var(v)) if v.decls.iter().any(|d| matches!(&d.name, Pat::Ident(i) if *i.id.sym == *name) && matches!(d.init.as_deref(), Some(Expr::Object(_))))));
    if !declared {
        return;
    }
    struct Renamed<'a>(&'a str, String);
    impl VisitMut for Renamed<'_> {
        fn visit_mut_ident(&mut self, i: &mut Ident) {
            if *i.sym == *self.0 {
                i.sym = self.1.as_str().into();
            }
        }
        fn visit_mut_prop(&mut self, p: &mut Prop) {
            if let Prop::Shorthand(i) = p {
                *p = Prop::KeyValue(KeyValueProp { key: PropName::Ident(IdentName::new(i.sym.clone(), i.span)), value: Box::new(Expr::Ident(i.clone())) });
            }
            p.visit_mut_children_with(self);
        }
    }
    script.visit_mut_with(&mut Renamed(name, format!("{}_record", name)));
}

/// `module.exports = class Decoder { ... }` (`export default class`): the
/// class declared, then exported by its name.
fn exported_classes(script: &mut Script) {
    let bound = bound_names(&*script);
    let mut body = Vec::with_capacity(script.body.len());
    for mut s in std::mem::take(&mut script.body) {
        if let Stmt::Expr(ExprStmt { expr, span }) = &mut s {
            if let Expr::Assign(a) = &mut **expr {
                let whole = matches!(&a.left, AssignTarget::Simple(SimpleAssignTarget::Member(m)) if static_member(&Expr::Member(m.clone())) == Some(("module", "exports")));
                // `module.exports = TypeError`: a function that makes one.
                if let (true, AssignOp::Assign, Expr::Ident(of)) = (whole, a.op, &*a.right) {
                    if ERRORS.contains(&&*of.sym) && !bound.contains(&*of.sym) {
                        let message = Ident::new_no_ctxt("message".into(), *span);
                        let made = Expr::New(NewExpr { span: *span, callee: a.right.clone(), args: Some(vec![ExprOrSpread { spread: None, expr: Box::new(Expr::Ident(message.clone())) }]), ..Default::default() });
                        a.right = Box::new(Expr::Fn(FnExpr {
                            ident: None,
                            function: Box::new(Function {
                                span: *span,
                                params: vec![Param { span: *span, decorators: vec![], pat: Pat::Ident(BindingIdent { id: message, type_ann: None }) }],
                                body: Some(BlockStmt { span: *span, stmts: vec![Stmt::Return(ReturnStmt { span: *span, arg: Some(Box::new(made)) })], ..Default::default() }),
                                ..Default::default()
                            }),
                        }));
                    }
                }
                if let (true, AssignOp::Assign, Expr::Class(c)) = (whole, a.op, &*a.right) {
                    if let Some(name) = c.ident.clone().filter(|n| !bound.contains(&*n.sym)) {
                        body.push(Stmt::Decl(Decl::Class(ClassDecl { ident: name.clone(), declare: false, class: c.class.clone() })));
                        a.right = Box::new(Expr::Ident(Ident::new_no_ctxt(name.sym.clone(), *span)));
                    }
                }
            }
        }
        body.push(s);
    }
    script.body = body;
}

/// A module Babel or TypeScript compiled, with its default export: as an ES
/// module's is ported (see `esm_to_cjs`), the default is what the module is.
/// `exports.default = f` is `module.exports = f`, and what comes from another
/// (`var _a = _interopRequireDefault(require('./a'))`, then `_a.default(x)`)
/// is `var _a = require('./a')` and `_a(x)`.
fn compiled_defaults(script: &mut Script) {
    use swc_core::ecma::visit::{VisitMut, VisitMutWith};
    let is_default = |e: &Expr| matches!(e.unwrap_parens(), Expr::Member(m) if matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "default") && (matches!(&*m.obj, Expr::Ident(i) if &*i.sym == "exports") || is_module_exports(&m.obj)));
    fn is_module_exports(e: &Expr) -> bool {
        static_member(e) == Some(("module", "exports"))
    }
    fn interop(e: &Expr) -> Option<&Expr> {
        let Expr::Call(c) = e.unwrap_parens() else { return None };
        let (Callee::Expr(f), [arg, ..]) = (&c.callee, c.args.as_slice()) else { return None };
        let name = match f.unwrap_parens() {
            Expr::Ident(i) => &*i.sym,
            Expr::Seq(s) => s.exprs.last().and_then(|e| e.as_ident()).map(|i| &*i.sym)?,
            _ => return None,
        };
        let known = ["interopRequireDefault", "interopRequireWildcard", "importDefault", "importStar"].contains(&name.trim_start_matches('_'));
        (known && required(&arg.expr).is_some()).then_some(&*arg.expr)
    }
    let compiled = script.body.iter().any(|s| matches!(s, Stmt::Expr(e) if matches!(&*e.expr, Expr::Call(c) if c.args.get(1).is_some_and(|a| matches!(&*a.expr, Expr::Lit(Lit::Str(k)) if k.value.to_string_lossy() == "__esModule"))) || named_export(&e.expr).is_some_and(|(k, _)| k == "__esModule")));
    // The names that hold another module.
    let mut modules: HashSet<String> = HashSet::new();
    for s in &mut script.body {
        let Stmt::Decl(Decl::Var(v)) = s else { continue };
        for d in &mut v.decls {
            let (Pat::Ident(name), Some(init)) = (&d.name, &mut d.init) else { continue };
            if let Some(module) = interop(init).cloned() {
                **init = module;
                modules.insert(name.id.sym.to_string());
            } else if compiled && required(init).is_some() {
                modules.insert(name.id.sym.to_string());
            }
        }
    }
    struct Defaults(HashSet<String>);
    impl VisitMut for Defaults {
        fn visit_mut_expr(&mut self, e: &mut Expr) {
            e.visit_mut_children_with(self);
            if let Expr::Member(m) = &*e {
                if matches!((&*m.obj, &m.prop), (Expr::Ident(o), MemberProp::Ident(p)) if &*p.sym == "default" && self.0.contains(&*o.sym)) {
                    *e = (*m.obj).clone();
                }
            }
        }
    }
    script.visit_mut_with(&mut Defaults(modules));
    if !compiled {
        return;
    }
    let whole = |span: Span, value: Box<Expr>| {
        let target = MemberExpr { span, obj: Box::new(Expr::Ident(Ident::new_no_ctxt("module".into(), span))), prop: MemberProp::Ident(IdentName::new("exports".into(), span)) };
        Stmt::Expr(ExprStmt { span, expr: Box::new(Expr::Assign(AssignExpr { span, op: AssignOp::Assign, left: AssignTarget::Simple(SimpleAssignTarget::Member(target)), right: value })) })
    };
    let functions: HashSet<String> = script.body.iter().filter_map(|s| match s {
        Stmt::Decl(Decl::Fn(f)) => Some(f.ident.sym.to_string()),
        _ => None,
    }).collect();
    let mut same: HashMap<String, Ident> = HashMap::new();
    let mut body = Vec::with_capacity(script.body.len());
    for mut s in std::mem::take(&mut script.body) {
        match &mut s {
            Stmt::Expr(e) => {
                let span = e.span;
                if let Expr::Assign(a) = e.expr.unwrap_parens() {
                    // `module.exports = exports.default`: it is already.
                    if a.op == AssignOp::Assign && is_default(&a.right) {
                        continue;
                    }
                    let target = match &a.left {
                        AssignTarget::Simple(SimpleAssignTarget::Member(m)) => is_default(&Expr::Member(m.clone())),
                        _ => false,
                    };
                    if target && a.op == AssignOp::Assign && !matches!(&*a.right, Expr::Unary(u) if u.op == UnaryOp::Void) && !matches!(&*a.right, Expr::Assign(_)) {
                        body.push(whole(span, a.right.clone()));
                        continue;
                    }
                }
                body.push(s);
            }
            // `var _default = exports.default = v;`
            Stmt::Decl(Decl::Var(v)) => {
                let mut after = Vec::new();
                for d in &mut v.decls {
                    let (Pat::Ident(name), Some(init)) = (&d.name, &mut d.init) else { continue };
                    let Expr::Assign(a) = init.unwrap_parens() else { continue };
                    let AssignTarget::Simple(SimpleAssignTarget::Member(m)) = &a.left else { continue };
                    if a.op != AssignOp::Assign {
                        continue;
                    }
                    // (`var _default = exports.default = validator`: that one.)
                    let given = if a.right.is_ident() { a.right.clone() } else { Box::new(Expr::Ident(name.id.clone())) };
                    if is_default(&Expr::Member(m.clone())) {
                        after.push(whole(a.span, given));
                    } else if matches!(&*m.obj, Expr::Ident(i) if &*i.sym == "exports") && matches!(&*a.right, Expr::Ident(_)) {
                        // `var b = exports.b = a;`: two names of one function.
                        let set = AssignExpr { span: a.span, op: AssignOp::Assign, left: a.left.clone(), right: a.right.clone() };
                        after.push(Stmt::Expr(ExprStmt { span: a.span, expr: Box::new(Expr::Assign(set)) }));
                        if let Expr::Ident(of) = &*a.right {
                            if functions.contains(&*of.sym) {
                                same.insert(name.id.sym.to_string(), of.clone());
                            }
                        }
                    } else {
                        continue;
                    }
                    let value = a.right.clone();
                    **init = *value;
                }
                // (Of a function of the module, the second name is only the export's.)
                v.decls.retain(|d| !matches!(&d.name, Pat::Ident(i) if same.contains_key(&*i.id.sym)));
                if !v.decls.is_empty() {
                    body.push(s);
                }
                body.extend(after);
            }
            _ => body.push(s),
        }
    }
    script.body = body;
    // (Nothing calls these now.)
    script.body.retain(|s| !matches!(s, Stmt::Decl(Decl::Fn(f)) if matches!(&*f.ident.sym, "_interopRequireDefault" | "_interopRequireWildcard" | "_getRequireWildcardCache")));
    struct Same(HashMap<String, Ident>);
    impl VisitMut for Same {
        fn visit_mut_expr(&mut self, e: &mut Expr) {
            e.visit_mut_children_with(self);
            if let Expr::Ident(i) = e {
                if let Some(of) = self.0.get(&*i.sym) {
                    *i = of.clone();
                }
            }
        }
        fn visit_mut_prop(&mut self, p: &mut Prop) {
            p.visit_mut_children_with(self);
            if let Prop::Shorthand(i) = p {
                if let Some(of) = self.0.get(&*i.sym) {
                    *p = Prop::KeyValue(KeyValueProp { key: PropName::Ident(IdentName::new(i.sym.clone(), i.span)), value: Box::new(Expr::Ident(of.clone())) });
                }
            }
        }
    }
    script.visit_mut_with(&mut Same(same));
}

/// `class NotFound extends Error`: JavaScript's Error as a class here, for the
/// module's own errors to extend. (`js.builtInstanceOf(x, "Error")` knows
/// its name.) `Error.captureStackTrace`, which only Node has, is nothing.
fn own_errors(script: &mut Script) {
    use swc_core::ecma::visit::{VisitMut, VisitMutWith};
    const BASE: &str = "class JsError__ { constructor(message, options) { this.name = 'Error'; this.message = message === undefined ? '' : String(message); this.stack = ''; if (options && options.cause !== undefined) this.cause = options.cause; } toString() { return this.message === '' ? String(this.name) : this.name + ': ' + this.message; } }";
    struct Parents<'a>(Vec<&'static str>, &'a HashSet<String>);
    impl Parents<'_> {
        fn is_error(&self, e: &Expr) -> bool {
            matches!(e.unwrap_parens(), Expr::Member(m) if matches!(&*m.obj, Expr::Ident(o) if &*o.sym == "Error") && matches!(&m.prop, MemberProp::Ident(p) if matches!(&*p.sym, "captureStackTrace" | "stackTraceLimit"))) && !self.1.contains("Error")
        }
    }
    impl VisitMut for Parents<'_> {
        fn visit_mut_class(&mut self, c: &mut Class) {
            c.visit_mut_children_with(self);
            if let Some(Expr::Ident(i)) = c.super_class.as_deref_mut() {
                if let Some(name) = ERRORS.iter().find(|e| ***e == *i.sym).filter(|e| !self.1.contains(**e)) {
                    if !self.0.contains(name) {
                        self.0.push(name);
                    }
                    i.sym = format!("Js{}__", name).into();
                }
            }
        }
        fn visit_mut_expr(&mut self, e: &mut Expr) {
            e.visit_mut_children_with(self);
            let called = matches!(&*e, Expr::Call(CallExpr { callee: Callee::Expr(f), .. }) if matches!(&**f, Expr::Unary(u) if u.op == UnaryOp::Void));
            let optional = matches!(&*e, Expr::OptChain(o) if match &*o.base {
                OptChainBase::Call(c) => matches!(&*c.callee, Expr::Unary(u) if u.op == UnaryOp::Void),
                _ => false,
            });
            if self.is_error(e) || called || optional {
                let span = e.span();
                *e = Expr::Unary(UnaryExpr { span, op: UnaryOp::Void, arg: Box::new(Expr::Lit(Lit::Num(Number { span, value: 0.0, raw: None }))) });
            }
        }
    }
    let bound = bound_names(&*script);
    let mut parents = Parents(Vec::new(), &bound);
    script.visit_mut_with(&mut parents);
    if parents.0.is_empty() {
        return;
    }
    let mut source = BASE.to_string();
    for name in parents.0.iter().filter(|n| **n != "Error") {
        source.push_str(&format!("\nclass Js{name}__ extends JsError__ {{ constructor(message, options) {{ super(message, options); this.name = '{name}'; }} }}"));
    }
    let fm = Arc::<SourceMap>::default().new_source_file(FileName::Anon.into(), source);
    let mut parser = Parser::new(Syntax::Es(Default::default()), StringInput::from(&*fm), None);
    if let Ok(base) = parser.parse_script() {
        script.body.splice(0..0, base.body);
    }
}

/// `(e).message`, what's left of TypeScript's `(e as Error).message`, is `e.message`.
struct NameParens;
impl swc_core::ecma::visit::VisitMut for NameParens {
    fn visit_mut_expr(&mut self, e: &mut Expr) {
        swc_core::ecma::visit::VisitMutWith::visit_mut_children_with(e, self);
        if let Expr::Paren(p) = e {
            if let Expr::Ident(i) = &*p.expr {
                *e = Expr::Ident(i.clone());
            }
        }
    }
}

/// `m.post` or `post`, an async function of another module of the package:
/// that module's alias here, what it has, and the function's name there.
fn async_member(p: &Porter, e: &Expr) -> Option<(String, Rc<Library>, String)> {
    let (alias, lib, f) = match e.unwrap_parens() {
        Expr::Member(m) => match (&*m.obj, &m.prop) {
            (Expr::Ident(o), MemberProp::Ident(k)) => p.imports.get(&*o.sym).map(|i| (i.alias.clone(), i.lib.clone(), escape_name(&k.sym)))?,
            _ => return None,
        },
        Expr::Ident(i) => p.picked.get(&*i.sym).cloned()?,
        _ => return None,
    };
    lib.asyncs.contains(&f).then_some((alias, lib, f))
}

/// A function that isn't async and calls one of `names` (async functions,
/// as this module's code calls them): which one.
fn calls_async(f: &Function, names: &HashSet<String>, p: &Porter) -> Option<String> {
    struct Finder<'a>(Option<String>, &'a HashSet<String>, &'a Porter);
    impl swc_core::ecma::visit::Visit for Finder<'_> {
        fn visit_call_expr(&mut self, c: &CallExpr) {
            if let Callee::Expr(callee) = &c.callee {
                let name = match callee.unwrap_parens() {
                    Expr::Ident(i) => match (self.2.picked.get(&*i.sym), self.2.imports.get(&*i.sym)) {
                        (Some((alias, _, f)), _) => Some(format!("{}.{}", alias, f)),
                        (_, Some(imp)) => Some(format!("{}.{}", imp.alias, imp.lib.name)),
                        _ => Some(escape_name(&i.sym)),
                    },
                    Expr::Member(m) => match (&*m.obj, &m.prop) {
                        (o, MemberProp::Ident(k)) if is_exports(o) => Some(escape_name(&k.sym)),
                        (Expr::Ident(o), MemberProp::Ident(k)) => self.2.imports.get(&*o.sym).map(|i| format!("{}.{}", i.alias, escape_name(&k.sym))),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(n) = name.filter(|n| self.1.contains(n)) {
                    self.0.get_or_insert(n);
                }
            }
            c.visit_children_with(self);
        }
    }
    use swc_core::ecma::visit::VisitWith;
    if names.is_empty() {
        return None;
    }
    let mut finder = Finder(None, names, p);
    f.body.visit_with(&mut finder);
    finder.0
}

/// The function `name` as one that throws, saying it isn't ported. It keeps
/// its parameters, and is async if it's called with `await`.
fn throwing_stub(name: &str, f: &Function, label: &str, is_async: bool) -> Option<&'static Function> {
    let params: Vec<String> = f.params.iter().enumerate().map(|(i, p)| param_name(&p.pat).unwrap_or_else(|| format!("a{}", i))).collect();
    let message = format!("{} isn't ported yet: it uses async code that a ported package can't run", name);
    let source = format!("{}function {}({}) {{ throw new Error({}); }}", if is_async { "async " } else { "" }, name, params.join(", "), serde_json::to_string(&message).ok()?);
    let (stub, _) = parse_as(&source, label, true).ok()?;
    match stub.body.into_iter().next()? {
        Stmt::Decl(Decl::Fn(d)) => Some(Box::leak(d.function)),
        _ => None,
    }
}

/// A browser's own classes, which a port doesn't have.
const HOST_APIS: &[&str] = &["XMLHttpRequest", "FileReader", "FileReaderSync", "Blob", "Worker", "SharedWorker", "WebSocket", "EventSource", "MessageChannel", "BroadcastChannel"];
/// Node's modules of streams, sockets and processes.
const NODE_STREAMS: &[&str] = &["stream", "http", "https", "net", "tls", "child_process", "worker_threads", "cluster", "dgram"];

/// What `new F(...)` makes anywhere, in functions inside functions too.
fn constructed_anywhere<'a>(stmts: impl Iterator<Item = &'a Stmt>) -> HashSet<String> {
    struct Finder(HashSet<String>);
    impl swc_core::ecma::visit::Visit for Finder {
        fn visit_new_expr(&mut self, n: &NewExpr) {
            if let Expr::Ident(i) = &*n.callee {
                self.0.insert(i.sym.to_string());
            }
            n.visit_children_with(self);
        }
    }
    use swc_core::ecma::visit::VisitWith;
    let mut finder = Finder(HashSet::new());
    stmts.for_each(|s| s.visit_with(&mut finder));
    finder.0
}

/// Functions called as `f.call(this, ...)` or `f.apply(this, ...)`.
fn called_with_this<'a>(stmts: impl Iterator<Item = &'a Stmt>) -> HashSet<String> {
    struct Finder(HashSet<String>);
    impl swc_core::ecma::visit::Visit for Finder {
        fn visit_call_expr(&mut self, c: &CallExpr) {
            if let Callee::Expr(callee) = &c.callee {
                if let Expr::Member(m) = &**callee {
                    if let (Expr::Ident(f), MemberProp::Ident(p)) = (&*m.obj, &m.prop) {
                        if matches!(&*p.sym, "call" | "apply") && c.args.first().is_some_and(|a| matches!(&*a.expr, Expr::This(_))) {
                            self.0.insert(f.sym.to_string());
                        }
                    }
                }
            }
            c.visit_children_with(self);
        }
    }
    use swc_core::ecma::visit::VisitWith;
    let mut finder = Finder(HashSet::new());
    stmts.for_each(|s| s.visit_with(&mut finder));
    finder.0
}

/// `F.prototype.m = X`: F, m and X.
fn prototype_assign(e: &Expr) -> Option<(String, String, &Expr)> {
    let Expr::Assign(a) = e else { return None };
    let AssignTarget::Simple(SimpleAssignTarget::Member(m)) = &a.left else { return None };
    let MemberProp::Ident(method) = &m.prop else { return None };
    let class = prototype_of(&m.obj)?;
    (a.op == AssignOp::Assign).then(|| (class, method.sym.to_string(), &*a.right))
}

/// `F.prototype`: F.
fn prototype_of(e: &Expr) -> Option<String> {
    let Expr::Member(m) = e else { return None };
    let (Expr::Ident(c), MemberProp::Ident(p)) = (&*m.obj, &m.prop) else { return None };
    (&*p.sym == "prototype").then(|| c.sym.to_string())
}

/// Port one CommonJS file of the library: its functions (one of them the
/// export), constructors with prototype methods, and the files it requires.
fn port_library(modules: &mut Modules, file: &Path, source: &str, label: &str, name: &str) -> Result<(Library, String)> {
    let (mut script, cm) = parse_as(source, label, KEEP_ASYNC.with(|k| k.get()))?;
    implicit_globals(&mut script);
    methods_of_modules(&mut script, file, modules);
    let everything_of = star_exports(&mut script);
    let mut left_out_stars: HashSet<String> = HashSet::new();
    compiled_commonjs(&mut script);
    record_functions(&mut script);
    exported_record(&mut script, name);
    destructured_declarations(&mut script);
    exports_as_value(&mut script);
    plain_commonjs(&mut script);
    prototype_literals(&mut script);
    top_arrows_to_functions(&mut script);
    let mut p = Porter::new(cm, label);
    p.file_bound = bound_names(&script);
    p.inherits = modules.inherits;
    // `this.items = new Map()`: the field `items` holds a collection.
    {
        struct Fields(HashSet<String>);
        impl swc_core::ecma::visit::Visit for Fields {
            fn visit_assign_expr(&mut self, a: &AssignExpr) {
                if let (AssignTarget::Simple(SimpleAssignTarget::Member(m)), Expr::New(n)) = (&a.left, &*a.right) {
                    if let (MemberProp::Ident(k), Expr::Ident(c)) = (&m.prop, &*n.callee) {
                        if matches!(&*c.sym, "Set" | "Map") {
                            self.0.insert(format!(".{}", k.sym));
                        }
                    }
                }
                use swc_core::ecma::visit::VisitWith;
                a.visit_children_with(self);
            }
        }
        use swc_core::ecma::visit::VisitWith;
        let mut f = Fields(HashSet::new());
        script.visit_with(&mut f);
        p.collections.extend(f.0);
        // Names that hold what `s.match(re)` or `re.exec(s)` gives: nil there
        // is JavaScript's null (no match), so `m === null` is nil too.
        struct Matches(HashSet<String>);
        fn is_match_call(e: &Expr) -> bool {
            match e.unwrap_parens() {
                Expr::Call(CallExpr { callee: Callee::Expr(f), .. }) => matches!(&**f, Expr::Member(m) if matches!(&m.prop, MemberProp::Ident(p) if matches!(&*p.sym, "match" | "exec"))),
                Expr::Cond(c) => is_match_call(&c.cons) || is_match_call(&c.alt),
                Expr::Assign(a) => is_match_call(&a.right),
                _ => false,
            }
        }
        impl swc_core::ecma::visit::Visit for Matches {
            fn visit_assign_expr(&mut self, a: &AssignExpr) {
                if let (AssignTarget::Simple(SimpleAssignTarget::Ident(i)), true) = (&a.left, is_match_call(&a.right)) {
                    self.0.insert(i.id.sym.to_string());
                }
                a.visit_children_with(self);
            }
            fn visit_var_declarator(&mut self, d: &VarDeclarator) {
                if let (Pat::Ident(i), Some(init)) = (&d.name, &d.init) {
                    if is_match_call(init) {
                        self.0.insert(i.id.sym.to_string());
                    }
                }
                d.visit_children_with(self);
            }
        }
        let mut m = Matches(HashSet::new());
        script.visit_with(&mut m);
        p.match_results = m.0;
    }
    let mut imports_code = String::new();
    // Each import's name here and the module it names.
    let mut import_names: HashMap<String, String> = HashMap::new();
    let mut package_classes: Vec<(String, Rc<Library>)> = modules.done.values().chain(modules.outlines.values()).filter(|l| !l.classes.is_empty()).map(|l| (format!("c_{}", identifier_for(&l.module)), l.clone())).collect();
    package_classes.sort_by(|a, b| a.0.cmp(&b.0));
    package_classes.dedup_by(|a, b| a.0 == b.0);
    p.package_classes = package_classes;
    // `var hasOwn = {}.hasOwnProperty` inside a function (a module wrapped in
    // one, or two): the same name for a built-in method as at the top. A name
    // also declared some other way is left alone.
    {
        use swc_core::ecma::visit::{Visit, VisitWith};
        struct Named(HashMap<String, Option<String>>);
        impl Visit for Named {
            fn visit_var_declarator(&mut self, d: &VarDeclarator) {
                if let Pat::Ident(i) = &d.name {
                    let method = d.init.as_deref().and_then(|init| {
                        ["Object", "String", "Array"]
                            .iter()
                            .find_map(|c| proto_method(init, c).map(|f| format!("{}.{}", c, f)))
                            .or_else(|| is_proto_method(init, "Object", "hasOwnProperty").then(|| "Object.hasOwnProperty".to_string()))
                    });
                    let entry = self.0.entry(i.id.sym.to_string()).or_insert(method.clone());
                    if *entry != method {
                        *entry = None;
                    }
                }
                d.visit_children_with(self);
            }
        }
        let mut named = Named(HashMap::new());
        script.visit_with(&mut named);
        for (name, method) in named.0 {
            if let Some(method) = method {
                p.proto_names.entry(name).or_insert(method);
            }
        }
    }
    let module = name.to_string();

    // The module's own variables that aren't functions (`const a = 60`):
    // `exports.b = a` exports a value, not a function.
    let variables: HashSet<String> = script
        .body
        .iter()
        .filter_map(|s| match s {
            Stmt::Decl(Decl::Var(v)) => Some(v),
            _ => None,
        })
        .flat_map(|v| &v.decls)
        .filter(|d| !matches!(d.init.as_deref(), Some(Expr::Fn(_) | Expr::Arrow(_))) && !d.init.as_deref().is_some_and(mentions_require_call))
        .filter_map(|d| match &d.name {
            Pat::Ident(i) => Some(i.id.sym.to_string()),
            _ => None,
        })
        .collect();
    // The functions, and which one is the export.
    let mut value_exports: Vec<Stmt> = Vec::new();
    let mut funcs: Vec<(String, &Function)> = Vec::new();
    let mut rest: Vec<&Stmt> = Vec::new();
    let mut export = name.to_string();
    // `exports.parse = parse`: a module of functions (with or without a main one).
    // (`export * from './x'` names what it exports, too.)
    let mut named = !everything_of.is_empty();
    let mut classes: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut aliases: Vec<(String, String, String)> = Vec::new();
    let mut forward: Option<Rc<Library>> = None;
    let mut async_forwards: Vec<(String, (String, Rc<Library>, String))> = Vec::new();
    let mut renamed: Vec<(String, String)> = Vec::new();
    // The functions the module exports by name (`module.exports.f = f`).
    let mut public: HashSet<String> = HashSet::new();
    for stmt in &script.body {
        // `var extname = require('path').extname`: one of Node's own.
        if let Stmt::Decl(Decl::Var(v)) = stmt {
            if v.decls.iter().all(|d| d.init.as_deref().and_then(node_builtin).is_some()) {
                for d in &v.decls {
                    if let (Pat::Ident(i), Some(f)) = (&d.name, d.init.as_deref().and_then(node_builtin)) {
                        p.builtins.insert(i.id.sym.to_string(), f.to_string());
                    }
                }
                continue;
            }
        }
        // `var hasOwn = Object.prototype.hasOwnProperty`: a name for a built-in method.
        if let Stmt::Decl(Decl::Var(v)) = stmt {
            let named: Vec<(String, String)> = v
                .decls
                .iter()
                .filter_map(|d| {
                    let (Pat::Ident(i), Some(init)) = (&d.name, d.init.as_deref()) else { return None };
                    let p = ["Object", "String", "Array"].iter().find_map(|c| proto_method(init, c).map(|f| format!("{}.{}", c, f)));
                    let p = p.or_else(|| is_proto_method(init, "Object", "hasOwnProperty").then(|| "Object.hasOwnProperty".to_string()));
                    p.map(|p| (i.id.sym.to_string(), p))
                })
                .collect();
            if !named.is_empty() && named.len() == v.decls.len() {
                p.proto_names.extend(named);
                continue;
            }
        }
        // `var x = require('./y')`: the module y, ported first.
        if let Stmt::Decl(Decl::Var(v)) = stmt {
            if v.decls.iter().all(|d| d.init.as_deref().and_then(required).is_some_and(|r| r.starts_with('.') || modules.resolve(file, &r).is_some())) {
                for d in &v.decls {
                    let Some(spec) = d.init.as_deref().and_then(required) else { continue };
                    if !matches!(&d.name, Pat::Ident(_) | Pat::Object(_)) {
                        continue;
                    }
                    let Some(target) = modules.resolve(file, &spec) else {
                        p.unsupported(d.span, &format!("requiring `{}`, which isn't there", spec));
                        continue;
                    };
                    let module = modules.module_for(&target);
                    let star = matches!(&d.name, Pat::Ident(i) if everything_of.iter().any(|b| *b == *i.id.sym));
                    let lib = match modules.port(&target, &module) {
                        Ok(lib) => lib,
                        // `export * from './intlFormat'`, which can't be ported: left out.
                        Err(e) if star => {
                            let why = e.message.lines().skip(1).map(str::trim).find(|l| !l.is_empty()).unwrap_or(e.message.lines().next().unwrap_or("")).to_string();
                            modules.left_out.push(format!("{} ({})", spec.trim_start_matches("./"), why));
                            if let Pat::Ident(i) = &d.name {
                                left_out_stars.insert(i.id.sym.to_string());
                            }
                            continue;
                        }
                        Err(e) => return Err(e),
                    };
                    let mut alias = escape_name(&format!("m_{}", identifier_for(&spec.replace(['.', '/'], "_"))));
                    // (`../constants` and `../../constants`: two files, two names.)
                    let mut n = 1;
                    while import_names.get(&alias).is_some_and(|m| *m != lib.module) {
                        n += 1;
                        alias = escape_name(&format!("m_{}{}", identifier_for(&spec.replace(['.', '/'], "_")), n));
                    }
                    if import_names.insert(alias.clone(), lib.module.clone()).is_none() {
                        let _ = writeln!(imports_code, "import \"./{}.dn\" as {}", lib.module, alias);
                    }
                    match &d.name {
                        Pat::Ident(i) => {
                            p.imports.insert(i.id.sym.to_string(), Import { alias, lib });
                        }
                        // `const { a, b: c } = require('./y')`: y's functions, by name here.
                        Pat::Object(o) => {
                            for prop in &o.props {
                                let (local, member) = match prop {
                                    ObjectPatProp::Assign(a) if a.value.is_none() => (a.key.sym.to_string(), a.key.sym.to_string()),
                                    ObjectPatProp::KeyValue(kv) => match (&kv.key, &*kv.value) {
                                        (PropName::Ident(k), Pat::Ident(v)) => (v.id.sym.to_string(), k.sym.to_string()),
                                        (PropName::Str(k), Pat::Ident(v)) => (v.id.sym.to_string(), k.value.to_string_lossy().to_string()),
                                        _ => {
                                            p.unsupported(d.span, "a nested pattern in what's taken from a module");
                                            continue;
                                        }
                                    },
                                    _ => {
                                        p.unsupported(d.span, "a default or `...rest` in what's taken from a module");
                                        continue;
                                    }
                                };
                                let f = escape_name(&member);
                                let class = lib.classes.contains_key(&f) && lib.arity.contains_key(&format!("{}_new", f));
                                if !lib.arity.contains_key(&f) && !class && lib.values.contains(&f) {
                                    p.picked_values.insert(local, format!("{}.{}", alias, f));
                                    continue;
                                }
                                if !lib.arity.contains_key(&f) && !class {
                                    p.unsupported(d.span, &format!("`{}`, which `{}` doesn't have as a function", member, spec));
                                    continue;
                                }
                                p.picked.insert(local, (alias.clone(), lib.clone(), f));
                            }
                        }
                        _ => {}
                    }
                }
                continue;
            }
        }
        match stmt {
            Stmt::Decl(Decl::Fn(f)) => funcs.push((escape_name(&f.ident.sym), &f.function)),
            // `var shout = function (s) {...}`: a function of the module too.
            Stmt::Decl(Decl::Var(v))
                if v.decls.len() == 1 && matches!((&v.decls[0].name, v.decls[0].init.as_deref()), (Pat::Ident(_), Some(Expr::Fn(_)))) =>
            {
                let (Pat::Ident(i), Some(Expr::Fn(f))) = (&v.decls[0].name, v.decls[0].init.as_deref()) else { unreachable!() };
                funcs.push((escape_name(&i.id.sym), &f.function))
            }
            Stmt::Expr(ExprStmt { expr, .. }) if is_directive(expr) => {
                if let Expr::Lit(Lit::Str(k)) = &**expr {
                    if let Some(c) = k.value.to_string_lossy().strip_prefix(STRICT_CLASS) {
                        p.strict_classes.insert(c.to_string());
                    }
                    if let Some((c, parent)) = k.value.to_string_lossy().strip_prefix(EXTENDS).and_then(|d| d.split_once(' ')) {
                        p.extends.insert(escape_name(c), parent.to_string());
                        classes.entry(escape_name(c)).or_default();
                    }
                }
            }
            // `B.prototype = Object.create(A.prototype)`: B extends A.
            Stmt::Expr(ExprStmt { expr, .. }) if prototype_chain(expr).is_some() => {
                let (class, parent) = prototype_chain(expr).expect("checked");
                // (`B.prototype = Object.create(B.prototype)` changes nothing.)
                if class != parent {
                    p.extends.insert(escape_name(&class), parent.clone());
                    classes.entry(escape_name(&class)).or_default();
                    classes.entry(escape_name(&parent)).or_default();
                }
            }
            // `B.prototype.constructor = B`: what it was.
            Stmt::Expr(ExprStmt { expr, .. }) if prototype_assign(expr).is_some_and(|(c, m, v)| m == "constructor" && matches!(v, Expr::Ident(i) if *i.sym == *c)) => {}
            // `if (typeof PAPA_BROWSER_CONTEXT === 'undefined') { B.prototype =
            // Object.create(A.prototype); ... }`: B extends A all the same.
            Stmt::If(i) if i.alt.is_none() && matches!(&*i.cons, Stmt::Block(b) if !b.stmts.is_empty() && b.stmts.iter().all(|s| matches!(s, Stmt::Expr(ExprStmt { expr, .. }) if prototype_chain(expr).is_some() || prototype_assign(expr).is_some_and(|(c, m, v)| m == "constructor" && matches!(v, Expr::Ident(i) if *i.sym == *c))))) => {
                let Stmt::Block(b) = &*i.cons else { unreachable!("checked") };
                for s in &b.stmts {
                    let Stmt::Expr(ExprStmt { expr, .. }) = s else { continue };
                    if let Some((class, parent)) = prototype_chain(expr).filter(|(c, p)| c != p) {
                        p.extends.insert(escape_name(&class), parent.clone());
                        classes.entry(escape_name(&class)).or_default();
                        classes.entry(escape_name(&parent)).or_default();
                    }
                }
            }
            // `F.prototype.m = function () {...}`, or another method's name.
            Stmt::Expr(ExprStmt { expr, .. }) if prototype_assign(expr).is_some() => {
                let (class, method, value) = prototype_assign(expr).expect("checked");
                match value {
                    Expr::Fn(f) => {
                        let func = escape_name(&format!("{}_{}", class, method));
                        classes.entry(class.clone()).or_default().insert(method, func.clone());
                        funcs.push((func, &f.function));
                    }
                    Expr::Member(m) if prototype_of(&m.obj).as_deref() == Some(class.as_str()) => match &m.prop {
                        MemberProp::Ident(other) => aliases.push((class, method, other.sym.to_string())),
                        _ => p.unsupported(m.span, "a computed method name"),
                    },
                    other => p.unsupported(other.span(), "a method that isn't a function"),
                }
            }
            Stmt::Expr(ExprStmt { expr, .. }) => match (module_export(expr), named_export(expr)) {
                // `module.exports = require('./db.json')`: that module, as it is.
                (Some(e), _) if required(e).is_some() => {
                    let spec = required(e).expect("checked");
                    let Some(target) = modules.resolve(file, &spec) else {
                        p.unsupported(e.span(), &format!("requiring `{}`, which isn't there", spec));
                        continue;
                    };
                    let module = modules.module_for(&target);
                    forward = Some(modules.port(&target, &module)?);
                }
                (Some(Expr::Fn(f)), _) => {
                    funcs.push((name.to_string(), &f.function));
                    // `module.exports = function equal(a, b) {... equal(x, y) ...}`
                    if let Some(own) = &f.ident {
                        if escape_name(&own.sym) != name && !funcs.iter().any(|(n, _)| *n == escape_name(&own.sym)) {
                            renamed.push((escape_name(&own.sym), name.to_string()));
                        }
                    }
                }
                // (`exported_` is a value: see `exports_as_value`.)
                (Some(Expr::Ident(i)), _) if &*i.sym != "exported_" => export = escape_name(&i.sym),
                // `module.exports = [['1.0.0', '0.9.9'], ...]`: a value (a
                // variable of the module, named after it).
                (Some(other), _) if !matches!(other, Expr::Arrow(_) | Expr::Class(_)) => {
                    named = true;
                    p.values.insert(name.to_string());
                    let span = other.span();
                    value_exports.push(Stmt::Decl(Decl::Var(Box::new(VarDecl {
                        span,
                        kind: VarDeclKind::Var,
                        decls: vec![VarDeclarator {
                            span,
                            name: Pat::Ident(BindingIdent { id: Ident::new_no_ctxt(name.into(), span), type_ann: None }),
                            init: Some(Box::new(other.clone())),
                            definite: false,
                        }],
                        ..Default::default()
                    }))));
                }
                (Some(other), _) => p.unsupported(other.span(), "an export that isn't a function"),
                // `export { post } from './api'` of an async function: one
                // here that waits for that one.
                (None, Some((key, value))) if async_member(&p, value).is_some() => {
                    named = true;
                    async_forwards.push((escape_name(&key), async_member(&p, value).expect("checked")));
                }
                // `module.exports.parse = parse`: every function is the module's.
                // `module.exports.is = typeis`: `is` too.
                // `exports.minutesInHour = secondsInMinute`: a variable's value, under a name of its own.
                (None, Some((key, Expr::Ident(f)))) if key != &*f.sym && (variables.contains(&*f.sym) || p.values.contains(&escape_name(&f.sym))) => {
                    named = true;
                    p.values.insert(escape_name(&key));
                    rest.push(stmt)
                }
                (None, Some((key, Expr::Ident(f)))) => {
                    named = true;
                    if key != &*f.sym {
                        renamed.push((escape_name(&key), escape_name(&f.sym)));
                    } else {
                        public.insert(escape_name(&f.sym));
                    }
                }
                (None, Some((key, Expr::Fn(f)))) => {
                    named = true;
                    public.insert(escape_name(&key));
                    funcs.push((escape_name(&key), &f.function))
                }
                // `exports.types = {}`: a variable of the module.
                (None, Some((key, _))) => {
                    named = true;
                    p.values.insert(escape_name(&key));
                    rest.push(stmt)
                }
                (None, None) => rest.push(stmt),
            },
            _ => rest.push(stmt),
        }
    }
    rest.extend(value_exports.iter());
    if let Some(lib) = forward {
        if funcs.is_empty() && rest.is_empty() && !named {
            if modules.outlining == 0 {
                p.finish()?;
            }
            return Ok(((*lib).clone(), String::new()));
        }
        p.unsupported(script.span, "`module.exports = require(...)` beside other code");
    }
    for (class, method, other) in aliases {
        let methods = classes.entry(class).or_default();
        match methods.get(&other).cloned() {
            Some(func) => {
                methods.insert(method, func);
            }
            None => p.unsupported(script.span, &format!("the method `{}` named after `{}`, which comes later", method, other)),
        }
    }
    if !funcs.iter().any(|(n, _)| *n == export) && named {
        export = String::new();
    }
    // `export let urlAlphabet = '...'` (`module.exports.urlAlphabet = urlAlphabet`): a value of the module.
    for n in &public {
        if !funcs.iter().any(|(f, _)| f == n) {
            p.values.insert(n.clone());
        }
    }
    // `new F(...)` of a package function with no prototype methods: a class too.
    let mut scan = Scan::default();
    for (_, f) in &funcs {
        f.body.iter().flat_map(|b| &b.stmts).for_each(|s| scan.stmt(s));
    }
    rest.iter().for_each(|s| scan.stmt(s));
    let deep = constructed_anywhere(rest.iter().copied().chain(funcs.iter().flat_map(|(_, f)| f.body.iter().flat_map(|b| b.stmts.iter()))));
    for (n, _) in &funcs {
        // (Or one a class of the module extends: `class Unit { static parse ... }`.)
        let extended = p.extends.values().any(|e| !e.contains('.') && escape_name(e) == *n);
        if scan.constructed.contains(n) || deep.iter().any(|c| escape_name(c) == *n) || extended {
            classes.entry(n.clone()).or_default();
        }
    }
    // `const debug = cond ? (...args) => ... : () => {}; module.exports = debug`:
    // a variable that holds the function. The export calls it as JavaScript would.
    let mut held: Option<String> = None;
    let mut held_record = false;
    if !export.is_empty() && !funcs.iter().any(|(n, _)| *n == export) {
        let declared = rest.iter().any(|s| matches!(s, Stmt::Decl(Decl::Var(v)) if v.decls.iter().any(|d| matches!(&d.name, Pat::Ident(i) if escape_name(&i.id.sym) == export))));
        if !declared || export == name {
            return Err(CompileError::new(format!("{}: the module doesn't export a function (`module.exports = function ...`)", label)));
        }
        held = Some(std::mem::replace(&mut export, name.to_string()));
        // `var Papa = {}; Papa.parse = CsvToJson; ... return Papa`: a record
        // of the module's functions and values, the module's value.
        let record = rest.iter().any(|s| matches!(s, Stmt::Decl(Decl::Var(v)) if v.decls.iter().any(|d| matches!(&d.name, Pat::Ident(i) if Some(escape_name(&i.id.sym)) == held) && d.init.as_deref().is_some_and(plain_value))));
        if record {
            held_record = true;
            p.values.insert(name.to_string());
        } else {
            p.variadic.insert(name.to_string());
            p.arity.insert(name.to_string(), 0);
        }
    }
    // A module that is a value (`module.exports = [...]`) is read by its name.
    let value_name = (!value_exports.is_empty()).then(|| name.to_string());
    let name = value_name.as_deref().unwrap_or(export.as_str());
    // `const parse = require('./functions/parse'); module.exports = { parse, SemVer }`:
    // what another module offers, offered here too (a function that calls its
    // function; for a class, its constructor and each method).
    let mut forwarded: Vec<(String, String)> = Vec::new();
    renamed.retain(|(key, f)| {
        let other = !funcs.iter().any(|(n, _)| n == f) && p.imports.contains_key(f.as_str());
        if other {
            forwarded.push((key.clone(), f.clone()));
        }
        !other
    });
    for n in public.clone() {
        if !funcs.iter().any(|(f, _)| *f == n) && p.imports.contains_key(n.as_str()) {
            public.remove(&n);
            forwarded.push((n.clone(), n));
        }
    }
    forwarded.sort();
    // Each: the function's name here, the one it calls, its parameters,
    // whether it takes the rest as a list, and the name it may throw as there.
    let mut forwards: Vec<(String, String, usize, bool, bool)> = Vec::new();
    // `const validator = { isEmail, isURL: isURL.default, ... }; module.exports
    // = validator`: the other modules' functions it holds are this one's too.
    if held_record {
        for (member, value) in held_members(&rest, held.as_deref().unwrap_or_default()) {
            let (binding, f) = match value {
                Expr::Ident(i) => (&i.sym, None),
                Expr::Member(m) => match (&*m.obj, &m.prop) {
                    (Expr::Ident(o), MemberProp::Ident(f)) => (&o.sym, Some(escape_name(&f.sym))),
                    _ => continue,
                },
                _ => continue,
            };
            let Some(imp) = p.imports.get(&**binding) else { continue };
            let (alias, lib) = (imp.alias.clone(), imp.lib.clone());
            let f = f.unwrap_or_else(|| lib.name.clone());
            let taken = member == name || variables.contains(&member) || funcs.iter().any(|(n, _)| *n == member) || forwards.iter().any(|(n, ..)| *n == member);
            if taken || lib.private.contains(&f) || lib.classes.contains_key(&f) {
                continue;
            }
            if let Some(n) = lib.arity.get(&f) {
                if lib.asyncs.contains(&f) {
                    p.asyncs.insert(member.clone());
                }
                forwards.push((member, format!("{}.{}", alias, f), *n, lib.variadic.contains(&f), lib.throwing.contains(&f)));
            }
        }
    }
    for (key, (alias, lib, f)) in async_forwards {
        p.asyncs.insert(key.clone());
        forwards.push((key, format!("{}.{}", alias, f), lib.arity.get(&f).copied().unwrap_or(0), lib.variadic.contains(&f), true));
    }
    // `export * from './addDays'`: each function and value that module exports.
    let mut forwarded_values: Vec<(String, String)> = Vec::new();
    for binding in everything_of.iter().filter(|b| !left_out_stars.contains(*b)) {
        let Some(imp) = p.imports.get(binding.as_str()) else {
            p.unsupported(script.span, &format!("exporting everything of `{}`, which isn't a module of the package", binding));
            continue;
        };
        let (alias, lib) = (imp.alias.clone(), imp.lib.clone());
        if !lib.classes.is_empty() {
            p.unsupported(script.span, &format!("exporting everything of `{}`, which has a class", binding));
        }
        let mut names: Vec<&String> = lib.arity.keys().filter(|f| !lib.private.contains(*f)).collect();
        names.sort();
        for f in names {
            forwards.push((f.clone(), format!("{}.{}", alias, f), lib.arity[f], lib.variadic.contains(f), lib.throwing.contains(f)));
            if lib.asyncs.contains(f) {
                p.asyncs.insert(f.clone());
            }
        }
        let mut values: Vec<&String> = lib.values.iter().collect();
        values.sort();
        for v in values {
            forwarded_values.push((v.clone(), format!("{}.{}", alias, v)));
            p.values.insert(v.clone());
        }
    }
    for (key, binding) in &forwarded {
        let imp = &p.imports[binding.as_str()];
        let (alias, lib) = (imp.alias.clone(), imp.lib.clone());
        if let Some(class_methods) = lib.classes.get(&lib.name) {
            let new = format!("{}_new", lib.name);
            forwards.push((format!("{}_new", key), format!("{}.{}", alias, new), lib.arity.get(&new).copied().unwrap_or(0), false, lib.throwing.contains(&new)));
            let mut here = HashMap::new();
            let mut sorted: Vec<(&String, &String)> = class_methods.iter().collect();
            sorted.sort();
            for (m, f) in sorted {
                let local = format!("{}_{}", key, m);
                forwards.push((local.clone(), format!("{}.{}", alias, f), lib.arity.get(f).copied().unwrap_or(1), lib.variadic.contains(f), lib.throwing.contains(f)));
                here.insert(m.clone(), local);
            }
            classes.insert(key.clone(), here);
        } else if let Some(n) = lib.arity.get(&lib.name).copied() {
            forwards.push((key.clone(), format!("{}.{}", alias, lib.name), n, lib.variadic.contains(&lib.name), lib.throwing.contains(&lib.name)));
            if lib.asyncs.contains(&lib.name) {
                p.asyncs.insert(key.clone());
            }
        } else if lib.values.contains(&lib.name) {
            forwarded_values.push((key.clone(), format!("{}.{}", alias, lib.name)));
            p.values.insert(key.clone());
        } else {
            // `formats: formats`, a module of several things: a record of them.
            forwarded_values.push((key.clone(), module_record(&alias, &lib)));
            p.values.insert(key.clone());
        }
    }
    for (name, _, n, variadic, _) in &forwards {
        p.arity.insert(name.clone(), *n);
        if *variadic {
            p.variadic.insert(name.clone());
        }
    }
    // A function that uses a browser's or Node's own API: one that throws,
    // saying so, and the rest of the package stands without it.
    let own = bound_names(&script);
    for (n, f) in funcs.iter_mut() {
        let Some(api) = host_api(f, &own) else { continue };
        let params: Vec<String> = f.params.iter().enumerate().map(|(i, p)| param_name(&p.pat).unwrap_or_else(|| format!("a{}", i))).collect();
        let message = format!("{} uses {}, which a ported package doesn't have", n, api);
        let source = format!("function {}({}) {{ throw new Error({}); }}", n, params.join(", "), serde_json::to_string(&message).unwrap_or_default());
        let Ok((stub, _)) = parse(&source, label) else { continue };
        let Some(Stmt::Decl(Decl::Fn(d))) = stub.body.into_iter().next() else { continue };
        let line = p.cm.lookup_char_pos(f.span.lo).line;
        modules.left_out_funcs.push(format!("{} ({}:{}: {})", n, label, line, api));
        *f = Box::leak(d.function);
    }
    p.asyncs.extend(funcs.iter().filter(|(_, f)| f.is_async).map(|(n, _)| n.clone()));
    // One that isn't async and calls one that is gets a Promise, which the
    // port hasn't: one that throws, as an async part that isn't ported does.
    let waits = p.async_names();
    for (n, f) in funcs.iter_mut().filter(|(_, f)| !f.is_async) {
        let Some(called) = calls_async(f, &waits, &p) else { continue };
        let line = p.cm.lookup_char_pos(f.span.lo).line;
        let Some(stub) = throwing_stub(n, f, label, false) else { continue };
        LEFT_OUT_ASYNC.with(|l| l.borrow_mut().push(format!("{}:{}: {} (it calls `{}` without waiting for it)", label, line, n, called)));
        *f = stub;
    }
    // Constructors and methods take `this` first.
    let mut methods: HashSet<String> = classes.values().flat_map(|m| m.values().cloned()).collect();
    methods.extend(classes.keys().cloned());
    // `function replaceConfig(c) { this._config = c }`, called as
    // `replaceConfig.call(this, c)`: `this` first too.
    let with_this = called_with_this(rest.iter().copied().chain(funcs.iter().flat_map(|(_, f)| f.body.iter().flat_map(|b| b.stmts.iter()))));
    p.with_this = with_this.clone();
    for (n, f) in &funcs {
        if !methods.contains(n) && uses_this(f) && with_this.iter().any(|w| escape_name(w) == *n) {
            methods.insert(n.clone());
            p.this_funcs.insert(n.clone());
        }
    }
    for (n, f) in &funcs {
        p.arity.insert(n.clone(), fixed_params(f) + methods.contains(n) as usize);
        // (A method that does, or a constructor: its callers pass the list too.)
        if uses_arguments(f) {
            p.variadic.insert(n.clone());
        }
    }
    for (key, f) in &renamed {
        match p.arity.get(f).copied() {
            Some(n) => {
                p.arity.insert(key.clone(), n);
                if p.variadic.contains(f) {
                    p.variadic.insert(key.clone());
                }
            }
            None => p.unsupported(script.span, &format!("exporting `{}`, which isn't a function of the module", f)),
        }
    }
    for class in classes.keys() {
        if let Some((_, f)) = funcs.iter().find(|(n, _)| n == class) {
            p.arity.insert(format!("{}_new", class), fixed_params(f));
            if p.variadic.contains(class) {
                p.variadic.insert(format!("{}_new", class));
            }
        }
    }
    let mut imported: HashSet<String> = p.imports.iter().filter(|(_, i)| i.lib.throwing.contains(&i.lib.name)).map(|(b, _)| escape_name(b)).collect();
    for (binding, i) in &p.imports {
        imported.extend(i.lib.throwing.iter().map(|f| format!("{}.{}", binding, f)));
        // Its classes' methods that can throw: `x.m()` here can.
        for methods in i.lib.classes.values() {
            imported.extend(methods.iter().filter(|(_, f)| i.lib.throwing.contains(*f)).map(|(m, _)| format!("#{}", m)));
        }
    }
    // `const { YAMLException } = require(...)`, then `YAMLException.throwAt(...)`.
    for (name, (_, lib, f)) in &p.picked {
        let own = static_name(f, "");
        imported.extend(lib.throwing.iter().filter_map(|t| t.strip_prefix(own.as_str())).map(|k| format!("{}.{}", name, k)));
        if lib.throwing.contains(f) || lib.throwing.contains(&format!("{}_new", f)) {
            imported.insert(escape_name(name));
        }
    }
    for (_, lib) in &p.package_classes {
        for methods in lib.classes.values() {
            imported.extend(methods.iter().filter(|(_, f)| lib.throwing.contains(*f)).map(|(m, _)| format!("#{}", m)));
        }
    }
    let mut local_methods: HashMap<String, Vec<String>> = HashMap::new();
    for m in classes.values() {
        for (method, func) in m {
            local_methods.entry(method.clone()).or_default().push(func.clone());
        }
    }
    p.imported_throwing = imported.clone();
    p.throwing = throwing(&funcs, &imported, &local_methods);
    for (name, _, _, _, throws) in &forwards {
        if *throws {
            p.throwing.insert(name.clone());
        }
    }
    for (key, f) in &renamed {
        if p.throwing.contains(f) {
            p.throwing.insert(key.clone());
        }
        if p.asyncs.contains(f) {
            p.asyncs.insert(key.clone());
        }
    }
    for class in classes.keys() {
        if p.throwing.contains(class) {
            p.throwing.insert(format!("{}_new", class));
        }
    }
    for (class, m) in &classes {
        for (method, func) in m {
            p.methods.entry(method.clone()).or_default().push(func.clone());
            p.method_classes.entry(method.clone()).or_default().push((class.clone(), func.clone()));
        }
        p.classes.insert(class.clone(), class.clone());
    }
    // (Each of them, so a program can call an object's methods: `e.on(...)`.)
    p.tabled = classes.keys().cloned().collect();
    p.tabled.extend(p.strict_classes.iter().cloned());
    for (class, parent) in p.extends.clone() {
        p.tabled.insert(class);
        if !parent.contains('.') {
            p.tabled.insert(escape_name(&parent));
        }
    }

    let values_at = p.out.len();
    for stmt in rest.iter().copied() {
        p.top_stmt(stmt);
    }
    let values_end = p.out.len();
    if !p.out.is_empty() {
        p.out.push('\n');
    }
    // What the module doesn't export is its own: private, so what it offers
    // (in the registry, and to an editor) is what the npm package offers.
    if !export.is_empty() {
        public.insert(export.clone());
    }
    for (n, _) in &funcs {
        if !public.contains(n) && !methods.contains(n) && !classes.contains_key(n) && (named || !export.is_empty()) {
            p.private_funcs.insert(n.clone());
        }
    }
    // `var Papa = {}; Papa.parse = CsvToJson; Papa.Parser = Parser; return Papa`:
    // what the record offers is what the module offers (`papaparse.parse`,
    // `papaparse.Parser_new`); the rest is the module's own.
    let mut record_members: Vec<(String, String)> = Vec::new();
    if let Some(var) = held.as_ref().filter(|_| held_record) {
        let mut offered: HashSet<String> = HashSet::new();
        for (member, f) in held_members(&rest, var) {
            let Expr::Ident(f) = f else { continue };
            let f = escape_name(&f.sym);
            if classes.contains_key(&f) {
                offered.insert(format!("{}_new", f));
            } else if funcs.iter().any(|(n, _)| *n == f) && !methods.contains(&f) && !p.variadic.contains(&f) && !funcs.iter().any(|(n, _)| *n == member) && !record_members.iter().any(|(m, _)| *m == member) && member != name {
                record_members.push((member, f));
            }
        }
        for (n, _) in &funcs {
            if !methods.iter().any(|m| m == n && !classes.contains_key(n)) {
                p.private_funcs.insert(n.clone());
            }
        }
        for class in classes.keys() {
            if !offered.contains(&format!("{}_new", class)) {
                p.private_funcs.insert(format!("{}_new", class));
            }
        }
        for (member, f) in &record_members {
            let n = p.arity.get(f).copied().unwrap_or(0);
            p.arity.insert(member.clone(), n);
            if p.throwing.contains(f) {
                p.throwing.insert(member.clone());
            }
            if p.asyncs.contains(f) {
                p.asyncs.insert(member.clone());
            }
        }
    }
    let waits = p.async_names();
    if let Some(called) = unawaited(&p.out, &waits) {
        p.unsupported(script.span, &format!("calling the async function `{}` as the module loads", called));
    }
    for (n, f) in &funcs {
        p.this_scope = methods.contains(n);
        p.constructing = p.extends.contains_key(n).then(|| n.clone());
        let (written, problems) = (p.out.len(), p.problems.len());
        p.function(n, f);
        let called = unawaited(&p.out[written..], &waits);
        if f.is_async && (called.is_some() || p.problems.len() > problems) {
            // An async function with something the porter can't read: one
            // that throws, and the rest of the package stands without it.
            let why = match &called {
                Some(c) => format!("it calls `{}` without waiting for it", c),
                None => p.problems[problems].trim().to_string(),
            };
            if let Some(stub) = throwing_stub(n, f, label, true) {
                p.out.truncate(written);
                p.problems.truncate(problems);
                let line = p.cm.lookup_char_pos(f.span.lo).line;
                LEFT_OUT_ASYNC.with(|l| l.borrow_mut().push(format!("{}:{}: {} ({})", label, line, n, why)));
                p.function(n, stub);
            }
        } else if let Some(c) = called {
            p.unsupported(f.span, &format!("calling the async function `{}` without waiting for it", c));
        }
        p.constructing = None;
        p.this_scope = false;
        if classes.contains_key(n) {
            p.constructor(n, fixed_params(f));
        }
    }
    // Each `class C {...}`: its methods and its parent, in the table that a
    // method an object doesn't have itself is looked up in (`x.m` where m
    // is C's or a class C extends).
    let mut strict: Vec<&String> = classes.keys().filter(|c| p.tabled.contains(*c)).collect();
    strict.sort();
    // A class after the one it extends here, whose name it needs.
    let mut ordered: Vec<&String> = Vec::new();
    while ordered.len() < strict.len() {
        let before = ordered.len();
        for c in &strict {
            let parent_here = p.extends.get(*c).filter(|e| !e.contains('.')).map(|e| escape_name(e)).filter(|e| strict.iter().any(|s| **s == *e));
            if !ordered.contains(c) && parent_here.is_none_or(|e| ordered.iter().any(|o| **o == e)) {
                ordered.push(c);
            }
        }
        if ordered.len() == before {
            // (Classes that extend each other in a circle: as they are.)
            ordered.extend(strict.iter().filter(|c| !ordered.contains(c)).cloned().collect::<Vec<_>>());
        }
    }
    // Values the module makes from its classes as it loads (`const CORE = new
    // Schema(...)`) come after the classes, as JavaScript has them.
    let used_early = ordered.iter().any(|c| p.out[values_at..values_end].contains(c.as_str()));
    let classes_at = p.out.len();
    for class in ordered {
        let parent = match p.extends.get(class).cloned() {
            None => "nil".to_string(),
            Some(parent) => match parent.split_once('.') {
                Some((binding, name)) => match p.imports.get(binding) {
                    Some(i) => format!("{}.{}_class", i.alias, escape_name(name)),
                    None => {
                        p.unsupported(script.span, &format!("a class that extends `{}`, which isn't a class of the package", parent));
                        "nil".into()
                    }
                },
                None if classes.contains_key(&escape_name(&parent)) => format!("{}_class", escape_name(&parent)),
                None => {
                    p.unsupported(script.span, &format!("a class that extends `{}`, which isn't a class of the package", parent));
                    "nil".into()
                }
            },
        };
        let mut methods: Vec<(&String, &String)> = classes[class].iter().collect();
        methods.sort();
        let mut fields = Vec::new();
        for (m, f) in methods {
            let n = p.arity.get(f).copied().unwrap_or(1).max(1);
            if p.variadic.contains(f) {
                // `m(...args)`: all it's given, as a list.
                let mut call: Vec<String> = (0..n).map(|i| format!("js.get(all, {})", i)).collect();
                call.truncate(n);
                call.push("js.slice(all, 1, nil)".into());
                fields.push(format!("{}: js.variadic((all: Any) -> {}({}), {})", quote(m), f, call.join(", "), n));
                continue;
            }
            let names: Vec<String> = (0..n).map(|i| if i == 0 { "this_".to_string() } else { format!("a{}", i) }).collect();
            let typed: Vec<String> = names.iter().map(|a| format!("{}: Any", a)).collect();
            let call = format!("{}({})", f, names.join(", "));
            fields.push(format!("{}: ({}) -> {}", quote(m), typed.join(", "), call));
        }
        p.line(&format!("var {}_class: String = js.defineClass({}, {}, {{{}}})", class, quote(class), parent, fields.join(", ")));
        p.out.push('\n');
    }
    if used_early {
        let table = p.out.split_off(classes_at);
        p.out.insert_str(values_at, &table);
    }
    // `module.exports.is = typeis`: `is` calls `typeis`.
    for (key, f) in &renamed {
        let n = p.arity.get(f).copied().unwrap_or(0);
        let mut params: Vec<String> = (0..n).map(|i| format!("a{}", i)).collect();
        if p.variadic.contains(f) {
            params.push("arguments_".into());
        }
        let throws = if p.throwing.contains(f) { " throws" } else { "" };
        let typed: Vec<String> = params.iter().map(|a| format!("{}: Any", a)).collect();
        let (is, wait) = if p.asyncs.contains(key) { ("async ", "await ") } else { ("", "") };
        p.line(&format!("{}func {}({}){} -> Any {{", is, key, typed.join(", "), throws));
        p.line(&format!("    return {}{}({})", wait, f, params.join(", ")));
        p.line("}");
        p.out.push('\n');
    }
    for (name, target, n, variadic, _) in &forwards {
        let mut params: Vec<String> = (0..*n).map(|i| format!("a{}", i)).collect();
        if *variadic {
            params.push("arguments_".into());
        }
        let throws = if p.throwing.contains(name) { " throws" } else { "" };
        let typed: Vec<String> = params.iter().map(|a| format!("{}: Any", a)).collect();
        let (is, wait) = if p.asyncs.contains(name) { ("async ", "await ") } else { ("", "") };
        p.line(&format!("{}func {}({}){} -> Any {{", is, name, typed.join(", "), throws));
        p.line(&format!("    return {}{}({})", wait, target, params.join(", ")));
        p.line("}");
        p.out.push('\n');
    }
    for (name, value) in &forwarded_values {
        p.line(&format!("let {}: Any = {}", name, value));
    }
    // `export { urlAlphabet }` of a name it took from another of its
    // modules: a value of this one too.
    let mut passed: Vec<String> = public.iter().filter(|n| !funcs.iter().any(|(f, _)| f == *n) && p.picked_values.contains_key(n.as_str())).cloned().collect();
    passed.sort();
    for n in passed {
        let from = p.picked_values[n.as_str()].clone();
        p.line(&format!("let {}: Any = {}", n, from));
    }
    if let Some(var) = held.as_ref().filter(|_| held_record) {
        p.line(&format!("var {}: Any = {}", name, var));
        p.out.push('\n');
        for (member, f) in &record_members {
            let n = p.arity[member];
            let names: Vec<String> = (0..n).map(|k| format!("a{}", k)).collect();
            let typed: Vec<String> = names.iter().map(|a| format!("{}: Any", a)).collect();
            let throws = if p.throwing.contains(member) { " throws" } else { "" };
            p.line(&format!("/// Summary: `{}.{}` of the JavaScript package.", var, member));
            let (is, wait) = if p.asyncs.contains(member) { ("async ", "await ") } else { ("", "") };
            p.line(&format!("{}func {}({}){} -> Any {{", is, member, typed.join(", "), throws));
            p.line(&format!("    return {}{}({})", wait, f, names.join(", ")));
            p.line("}");
            p.out.push('\n');
        }
    } else if let Some(var) = &held {
        p.line(&format!("func {}(arguments_: Any) -> Any {{", name));
        p.line(&format!("    return js.invoke({}, arguments_)", var));
        p.line("}");
        p.out.push('\n');
    }
    if modules.outlining == 0 {
        p.finish()?;
    }
    for (alias, module) in &p.class_imports {
        if !imports_code.contains(&format!(" as {}\n", alias)) && module != name {
            let _ = writeln!(imports_code, "import \"./{}.dn\" as {}", module, alias);
        }
    }
    let code = if imports_code.is_empty() { p.out } else { format!("{}\n{}", imports_code, p.out) };
    Ok((Library { module, name: name.to_string(), values: p.values, variadic: p.variadic, arity: p.arity, throwing: p.throwing, classes, strict_classes: p.strict_classes, private: p.private_funcs, asyncs: p.asyncs }, code))
}


/// Whether brackets in `s` (outside text) pair up, never closing more than are open.
fn balanced(s: &str) -> bool {
    let (mut depth, mut text, mut escaped) = (0i32, false, false);
    for c in s.chars() {
        if text {
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => text = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => text = true,
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            _ => {}
        }
    }
    depth == 0
}

/// `const { a, b = 0, c: d } = e` and `const [x, , y = 1] = e`: a variable
/// for the value, then one for each name, read from it (a default where the
/// value has nothing there, as JavaScript's `undefined`). A pattern with a
/// rest (`...others`) stays as it is, and is refused.
fn destructured_declarations(script: &mut Script) {
    use swc_core::ecma::visit::{VisitMut, VisitMutWith};
    // (How many it made up, and whether it's inside a function or a call.)
    // (And whether it takes the rest of an object's fields.)
    struct Expand(usize, bool, bool);
    fn plain(p: &Pat) -> bool {
        match p {
            Pat::Ident(_) => true,
            Pat::Assign(a) => plain(&a.left),
            Pat::Object(o) => o.props.iter().all(|p| match p {
                ObjectPatProp::KeyValue(kv) => matches!(kv.key, PropName::Ident(_) | PropName::Str(_) | PropName::Num(_)) && plain(&kv.value),
                ObjectPatProp::Assign(_) => true,
                // (`{ a, ...others }`: the rest a name too.)
                ObjectPatProp::Rest(r) => matches!(&*r.arg, Pat::Ident(_)),
            }),
            // (`[first, ...others]`: the rest last, a name.)
            Pat::Array(a) => a.elems.iter().enumerate().all(|(k, e)| match e {
                Some(Pat::Rest(r)) => k + 1 == a.elems.len() && matches!(&*r.arg, Pat::Ident(_)),
                e => e.as_ref().is_none_or(plain),
            }),
            _ => false,
        }
    }
    impl Expand {
        fn bind(&mut self, pat: &Pat, value: Expr, out: &mut Vec<VarDeclarator>) {
            let span = value.span();
            let decl = |name: Pat, init: Expr| VarDeclarator { span, name, init: Some(Box::new(init)), definite: false };
            let with_default = |value: Expr, default: &Expr| {
                let undefined = Expr::Unary(UnaryExpr { span, op: UnaryOp::Void, arg: Box::new(Expr::Lit(Lit::Num(Number { span, value: 0.0, raw: None }))) });
                Expr::Cond(CondExpr {
                    span,
                    test: Box::new(Expr::Bin(BinExpr { span, op: BinaryOp::EqEqEq, left: Box::new(value.clone()), right: Box::new(undefined) })),
                    cons: Box::new(default.clone()),
                    alt: Box::new(value),
                })
            };
            match pat {
                Pat::Ident(_) => out.push(decl(pat.clone(), value)),
                Pat::Assign(a) => {
                    let v = with_default(value, &a.right);
                    self.bind(&a.left, v, out)
                }
                Pat::Object(_) | Pat::Array(_) => {
                    // The value, once.
                    let held = match &value {
                        Expr::Ident(_) => value,
                        _ => {
                            self.0 += 1;
                            let name = Ident::new_no_ctxt(format!("destructured{}", self.0).into(), span);
                            out.push(decl(Pat::Ident(BindingIdent { id: name.clone(), type_ann: None }), value));
                            Expr::Ident(name)
                        }
                    };
                    let read = |prop: MemberProp| Expr::Member(MemberExpr { span, obj: Box::new(held.clone()), prop });
                    if let Pat::Object(o) = pat {
                        for p in &o.props {
                            match p {
                                ObjectPatProp::KeyValue(kv) => {
                                    let prop = match &kv.key {
                                        PropName::Ident(i) => MemberProp::Ident(i.clone()),
                                        key => MemberProp::Computed(ComputedPropName { span, expr: Box::new(match key {
                                            PropName::Str(s) => Expr::Lit(Lit::Str(s.clone())),
                                            PropName::Num(n) => Expr::Lit(Lit::Num(n.clone())),
                                            _ => unreachable!("checked"),
                                        }) }),
                                    };
                                    self.bind(&kv.value, read(prop), out);
                                }
                                ObjectPatProp::Assign(a) => {
                                    let v = read(MemberProp::Ident(IdentName::new(a.key.id.sym.clone(), span)));
                                    let v = match &a.value {
                                        Some(d) => with_default(v, d),
                                        None => v,
                                    };
                                    out.push(decl(Pat::Ident(a.key.clone()), v));
                                }
                                // `...others`: the fields not taken before it.
                                ObjectPatProp::Rest(r) => {
                                    self.2 = true;
                                    let text = |s: String| Some(ExprOrSpread { spread: None, expr: Box::new(Expr::Lit(Lit::Str(Str { span, value: s.as_str().into(), raw: None }))) });
                                    let taken = o.props.iter().filter_map(|p| match p {
                                        ObjectPatProp::KeyValue(kv) => match &kv.key {
                                            PropName::Ident(k) => Some(k.sym.to_string()),
                                            PropName::Str(s) => Some(s.value.to_string_lossy().to_string()),
                                            PropName::Num(n) => Some(n.value.to_string()),
                                            _ => None,
                                        },
                                        ObjectPatProp::Assign(a) => Some(a.key.id.sym.to_string()),
                                        ObjectPatProp::Rest(_) => None,
                                    });
                                    let list = Expr::Array(ArrayLit { span, elems: taken.map(text).collect() });
                                    let args = [held.clone(), list].map(|e| ExprOrSpread { spread: None, expr: Box::new(e) }).to_vec();
                                    let call = Expr::Call(CallExpr { span, callee: Callee::Expr(Box::new(Expr::Ident(Ident::new_no_ctxt("fieldsBut".into(), span)))), args, ..Default::default() });
                                    out.push(decl((*r.arg).clone(), call));
                                }
                            }
                        }
                    } else if let Pat::Array(a) = pat {
                        for (k, e) in a.elems.iter().enumerate() {
                            // `...others`: the items from here on (`list.slice(k)`).
                            if let Some(Pat::Rest(r)) = e {
                                let slice = MemberExpr { span, obj: Box::new(held.clone()), prop: MemberProp::Ident(IdentName::new("slice".into(), span)) };
                                let at = Expr::Lit(Lit::Num(Number { span, value: k as f64, raw: None }));
                                let call = Expr::Call(CallExpr { span, callee: Callee::Expr(Box::new(Expr::Member(slice))), args: vec![ExprOrSpread { spread: None, expr: Box::new(at) }], ..Default::default() });
                                out.push(decl((*r.arg).clone(), call));
                                continue;
                            }
                            let Some(e) = e else { continue };
                            let index = Expr::Lit(Lit::Num(Number { span, value: k as f64, raw: None }));
                            self.bind(e, read(MemberProp::Computed(ComputedPropName { span, expr: Box::new(index) })), out);
                        }
                    }
                }
                _ => unreachable!("checked"),
            }
        }
    }
    impl Expand {
        /// `([k, v]) => ...` handed on: one parameter, and `const [k, v]` of it.
        /// (A function of the module's own keeps its pattern: `Porter::function`.)
        fn params<'a>(&mut self, params: impl Iterator<Item = &'a mut Pat>) -> Vec<Stmt> {
            let mut reads = Vec::new();
            for p in params {
                let p = match p {
                    Pat::Assign(a) => &mut *a.left,
                    p => p,
                };
                if matches!(p, Pat::Object(_) | Pat::Array(_)) && plain(p) {
                    self.0 += 1;
                    let span = p.span();
                    let name = Ident::new_no_ctxt(format!("given{}", self.0).into(), span);
                    let pattern = std::mem::replace(p, Pat::Ident(BindingIdent { id: name.clone(), type_ann: None }));
                    let mut decls = Vec::new();
                    self.bind(&pattern, Expr::Ident(name), &mut decls);
                    if !decls.is_empty() {
                        reads.push(Stmt::Decl(Decl::Var(Box::new(VarDecl { span, kind: VarDeclKind::Let, decls, ..Default::default() }))));
                    }
                }
            }
            reads
        }
    }
    impl VisitMut for Expand {
        fn visit_mut_call_expr(&mut self, c: &mut CallExpr) {
            c.callee.visit_mut_with(self);
            let was = std::mem::replace(&mut self.1, true);
            c.args.visit_mut_with(self);
            self.1 = was;
        }
        fn visit_mut_function(&mut self, f: &mut Function) {
            let was = std::mem::replace(&mut self.1, true);
            f.visit_mut_children_with(self);
            self.1 = was;
            let takes_rest = |p: &Pat| matches!(match p { Pat::Assign(a) => &*a.left, p => p }, Pat::Object(o) if o.props.iter().any(|p| matches!(p, ObjectPatProp::Rest(_))));
            if f.params.iter().any(|p| takes_rest(&p.pat)) && !uses_arguments(f) {
                let reads = self.params(f.params.iter_mut().map(|p| &mut p.pat));
                if let Some(b) = &mut f.body {
                    b.stmts.splice(0..0, reads);
                }
            }
        }
        fn visit_mut_fn_expr(&mut self, f: &mut FnExpr) {
            let inside = self.1;
            f.visit_mut_children_with(self);
            if inside && !uses_arguments(&f.function) {
                let reads = self.params(f.function.params.iter_mut().map(|p| &mut p.pat));
                if let Some(b) = &mut f.function.body {
                    b.stmts.splice(0..0, reads);
                }
            }
        }
        fn visit_mut_arrow_expr(&mut self, a: &mut ArrowExpr) {
            let inside = std::mem::replace(&mut self.1, true);
            a.visit_mut_children_with(self);
            self.1 = inside;
            if !inside {
                return;
            }
            let reads = self.params(a.params.iter_mut());
            if reads.is_empty() {
                return;
            }
            match &mut *a.body {
                BlockStmtOrExpr::BlockStmt(b) => {
                    b.stmts.splice(0..0, reads);
                }
                BlockStmtOrExpr::Expr(e) => {
                    let mut stmts = reads;
                    stmts.push(Stmt::Return(ReturnStmt { span: e.span(), arg: Some(e.clone()) }));
                    *a.body = BlockStmtOrExpr::BlockStmt(BlockStmt { span: a.span, stmts, ..Default::default() });
                }
            }
        }
        fn visit_mut_var_decl(&mut self, v: &mut VarDecl) {
            v.visit_mut_children_with(self);
            // (`const { a } = require('./x')` is an import, read as one.)
            let expands = |d: &VarDeclarator| matches!(d.name, Pat::Object(_) | Pat::Array(_)) && d.init.as_deref().is_some_and(|i| !mentions_require_call(i)) && plain(&d.name);
            if !v.decls.iter().any(expands) {
                return;
            }
            let mut out = Vec::new();
            for d in std::mem::take(&mut v.decls) {
                match &d.init {
                    Some(init) if expands(&d) => self.bind(&d.name, (**init).clone(), &mut out),
                    _ => out.push(d),
                }
            }
            v.decls = out;
        }
        // A loop's own variables are its business (`for (const [k, v] of xs)`).
        fn visit_mut_for_of_stmt(&mut self, f: &mut ForOfStmt) {
            f.right.visit_mut_with(self);
            f.body.visit_mut_with(self);
        }
        fn visit_mut_for_in_stmt(&mut self, f: &mut ForInStmt) {
            f.right.visit_mut_with(self);
            f.body.visit_mut_with(self);
        }
    }
    let mut expand = Expand(0, false, false);
    script.visit_mut_with(&mut expand);
    if expand.2 {
        script.body.extend(helper_source(
            "function fieldsBut(of, names) {\n  var out = {};\n  Object.keys(of).forEach(function (k) { if (names.indexOf(k) < 0) out[k] = of[k]; });\n  return out;\n}",
        ));
    }
}

/// `module.exports = []` and then `module.exports.push(x)` (the export used as
/// a value): `const exported_ = []`, its uses `exported_`, and at the end
/// `module.exports = exported_`.
fn exports_as_value(script: &mut Script) {
    use swc_core::ecma::visit::{VisitMut, VisitMutWith};
    let is_module_exports = |e: &Expr| matches!(e, Expr::Member(m) if matches!(&*m.obj, Expr::Ident(i) if &*i.sym == "module") && matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "exports"));
    let assigned: Vec<usize> = script.body.iter().enumerate().filter(|(_, s)| matches!(s, Stmt::Expr(ExprStmt { expr, .. }) if module_export(expr).is_some_and(|v| !matches!(v, Expr::Fn(_) | Expr::Arrow(_) | Expr::Class(_) | Expr::Ident(_))))).map(|(k, _)| k).collect();
    let [at] = assigned.as_slice() else { return };
    struct Uses<'a>(bool, &'a dyn Fn(&Expr) -> bool);
    impl swc_core::ecma::visit::Visit for Uses<'_> {
        fn visit_expr(&mut self, e: &Expr) {
            if (self.1)(e) {
                self.0 = true;
            }
            use swc_core::ecma::visit::VisitWith;
            e.visit_children_with(self);
        }
    }
    let later = &script.body[at + 1..];
    let mut uses = Uses(false, &is_module_exports);
    {
        use swc_core::ecma::visit::VisitWith;
        later.iter().for_each(|s| s.visit_with(&mut uses));
    }
    if !uses.0 {
        return;
    }
    struct Rename<'a>(&'a dyn Fn(&Expr) -> bool);
    impl VisitMut for Rename<'_> {
        fn visit_mut_expr(&mut self, e: &mut Expr) {
            if (self.0)(e) {
                *e = Expr::Ident(Ident::new_no_ctxt("exported_".into(), e.span()));
                return;
            }
            e.visit_mut_children_with(self);
        }
    }
    let Stmt::Expr(ExprStmt { span, expr }) = script.body[*at].clone() else { return };
    let value = module_export(&expr).expect("checked").clone();
    script.body[*at] = Stmt::Decl(Decl::Var(Box::new(VarDecl {
        span,
        kind: VarDeclKind::Const,
        decls: vec![VarDeclarator { span, name: Pat::Ident(BindingIdent { id: Ident::new_no_ctxt("exported_".into(), span), type_ann: None }), init: Some(Box::new(value)), definite: false }],
        ..Default::default()
    })));
    let mut rename = Rename(&is_module_exports);
    for s in &mut script.body[at + 1..] {
        s.visit_mut_with(&mut rename);
    }
    let left = MemberExpr {
        span,
        obj: Box::new(Expr::Ident(Ident::new_no_ctxt("module".into(), span))),
        prop: MemberProp::Ident(IdentName::new("exports".into(), span)),
    };
    script.body.push(Stmt::Expr(ExprStmt {
        span,
        expr: Box::new(Expr::Assign(AssignExpr {
            span,
            op: AssignOp::Assign,
            left: AssignTarget::Simple(SimpleAssignTarget::Member(left)),
            right: Box::new(Expr::Ident(Ident::new_no_ctxt("exported_".into(), span))),
        })),
    }));
}

/// `module.exports = X` or `exports = module.exports = X`: X.
fn module_export(e: &Expr) -> Option<&Expr> {
    let Expr::Assign(a) = e else { return None };
    let AssignTarget::Simple(SimpleAssignTarget::Member(m)) = &a.left else { return None };
    let is_exports = matches!(&*m.obj, Expr::Ident(i) if &*i.sym == "module") && matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "exports");
    if !is_exports || a.op != AssignOp::Assign {
        return None;
    }
    Some(&a.right)
}

/// `module.exports.key = X` or `exports.key = X`: key and X.
fn named_export(e: &Expr) -> Option<(String, &Expr)> {
    // (`const x = (exports.x = 7)`, as TypeScript writes it, too.)
    let Expr::Assign(a) = e.unwrap_parens() else { return None };
    let AssignTarget::Simple(SimpleAssignTarget::Member(m)) = &a.left else { return None };
    let MemberProp::Ident(key) = &m.prop else { return None };
    let on_exports = match &*m.obj {
        Expr::Ident(i) => &*i.sym == "exports",
        Expr::Member(inner) => {
            matches!(&*inner.obj, Expr::Ident(i) if &*i.sym == "module") && matches!(&inner.prop, MemberProp::Ident(p) if &*p.sym == "exports")
        }
        _ => false,
    };
    (on_exports && a.op == AssignOp::Assign).then(|| (key.sym.to_string(), &*a.right))
}

/// A parameter's name: `x`, or `x = default`.
fn param_name(p: &Pat) -> Option<String> {
    match p {
        Pat::Ident(i) => Some(i.id.sym.to_string()),
        Pat::Assign(a) => a.left.as_ident().map(|i| i.id.sym.to_string()),
        _ => None,
    }
}

/// Does a function read `this` (not inside a function of its own)?
fn uses_this(f: &Function) -> bool {
    struct Finder(bool);
    impl swc_core::ecma::visit::Visit for Finder {
        fn visit_this_expr(&mut self, _: &ThisExpr) {
            self.0 = true;
        }
        fn visit_function(&mut self, _: &Function) {}
    }
    let mut finder = Finder(false);
    use swc_core::ecma::visit::VisitWith;
    f.body.visit_with(&mut finder);
    finder.0
}

/// `Class.prototype.method`, `method` of it.
fn proto_method<'a>(e: &'a Expr, class: &str) -> Option<&'a str> {
    let Expr::Member(m) = e.unwrap_parens() else { return None };
    let MemberProp::Ident(f) = &m.prop else { return None };
    let Expr::Member(p) = &*m.obj else { return None };
    let is = matches!(&*p.obj, Expr::Ident(c) if &*c.sym == class) && matches!(&p.prop, MemberProp::Ident(x) if &*x.sym == "prototype");
    is.then(|| &*f.sym)
}

/// `{}.toString`: the method every object has.
fn empty_object_method(e: &Expr) -> Option<&str> {
    match e.unwrap_parens() {
        Expr::Member(m) if matches!(m.obj.unwrap_parens(), Expr::Object(o) if o.props.is_empty()) => match &m.prop {
            MemberProp::Ident(x) => Some(&x.sym),
            _ => None,
        },
        _ => None,
    }
}

fn is_proto_method(e: &Expr, class: &str, method: &str) -> bool {
    proto_method(e, class) == Some(method)
        || (class == "Object" && matches!(e.unwrap_parens(), Expr::Member(m) if matches!(m.obj.unwrap_parens(), Expr::Object(o) if o.props.is_empty()) && matches!(&m.prop, MemberProp::Ident(x) if &*x.sym == method)))
}

/// A TypeScript enum, `(function (Kind) { Kind["A"] = "a"; })(Kind || (Kind = {}))`:
/// `Kind = Kind || {}`, then the function's statements, which set its keys.
/// `class C { constructor (a) {...} m (x) {...} }` as JavaScript wrote
/// classes before it had them: `function C (a) {...}` and
/// `C.prototype.m = function (x) {...}`, which the port knows. A field
/// (`n = 0`) is set first in the constructor. What's `static` is a property of
/// the class set after it (`C.ANY = ANY` for `static get ANY () { return ANY }`).
/// A getter (`get range () {...}`) is the method `__get_range`, which a read
/// of `r.range` calls when r is of a class that has it; a setter (`set f (v)`)
/// is `__set_f`, which `r.f = v` calls. A class with what that can't say (a
/// static setter, a computed key) stays, and is refused.
/// `super.m(a)` in a class's method: `Parent.prototype.m.call(this, a)`,
/// the parent's method on this object (as JavaScript wrote it before
/// classes); in a static one, `Parent.m(a)`.
struct SuperCalls {
    parent: Box<Expr>,
    is_static: bool,
}

impl swc_core::ecma::visit::VisitMut for SuperCalls {
    fn visit_mut_expr(&mut self, e: &mut Expr) {
        use swc_core::ecma::visit::VisitMutWith;
        e.visit_mut_children_with(self);
        let Expr::Call(c) = e else { return };
        let Callee::Expr(callee) = &c.callee else { return };
        let Expr::SuperProp(sp) = &**callee else { return };
        let SuperProp::Ident(m) = &sp.prop else { return };
        let span = c.span;
        let member = |obj: Box<Expr>, key: &str| Box::new(Expr::Member(MemberExpr { span, obj, prop: MemberProp::Ident(IdentName::new(key.into(), span)) }));
        if self.is_static {
            c.callee = Callee::Expr(member(self.parent.clone(), &m.sym));
        } else {
            let method = member(member(self.parent.clone(), "prototype"), &m.sym);
            c.callee = Callee::Expr(member(method, "call"));
            c.args.insert(0, ExprOrSpread { spread: None, expr: Box::new(Expr::This(ThisExpr { span })) });
        }
    }
    // A function of its own has no `super` of this class's.
    fn visit_mut_function(&mut self, _: &mut Function) {}
}

fn class_as_functions(s: Stmt) -> Vec<Stmt> {
    let Stmt::Decl(Decl::Class(c)) = &s else { return vec![s] };
    let class = &c.class;
    let plain_key = |k: &PropName| matches!(k, PropName::Ident(_) | PropName::Str(_));
    // `extends A` or `extends m.A`: a class of the package (see `EXTENDS`).
    let parent: Option<String> = match class.super_class.as_deref() {
        None => None,
        Some(Expr::Ident(i)) => Some(i.sym.to_string()),
        Some(Expr::Member(m)) => match (&*m.obj, &m.prop) {
            (Expr::Ident(o), MemberProp::Ident(p)) => Some(format!("{}.{}", o.sym, p.sym)),
            _ => return vec![s],
        },
        Some(_) => return vec![s],
    };
    let can = class.body.iter().all(|m| match m {
            ClassMember::Constructor(k) => k.params.iter().all(|p| matches!(p, ParamOrTsParamProp::Param(_))),
            ClassMember::Method(m) if m.is_static && m.kind == MethodKind::Getter => plain_key(&m.key) && static_value(&m.function).is_some(),
            ClassMember::Method(m) => !m.is_static && plain_key(&m.key) || matches!(m.kind, MethodKind::Method) && plain_key(&m.key),
            ClassMember::ClassProp(p) => plain_key(&p.key),
            ClassMember::Empty(_) => true,
            _ => false,
        });
    if !can {
        return vec![s];
    }
    // `super(a)` in the constructor: a statement of its own, said once.
    let is_super_call = |s: &Stmt| matches!(s, Stmt::Expr(ExprStmt { expr, .. }) if matches!(&**expr, Expr::Call(CallExpr { callee: Callee::Super(_), .. })));
    let name = c.ident.clone();
    let span = class.span;
    let key_name = |k: &PropName| match k {
        PropName::Ident(i) => i.sym.to_string(),
        PropName::Str(s) => s.value.to_string_lossy().to_string(),
        _ => unreachable!("checked"),
    };
    let this_member = |key: &str| MemberExpr {
        span,
        obj: Box::new(Expr::This(ThisExpr { span })),
        prop: MemberProp::Ident(IdentName::new(key.into(), span)),
    };
    let assign = |target: MemberExpr, value: Box<Expr>| {
        Stmt::Expr(ExprStmt {
            span,
            expr: Box::new(Expr::Assign(AssignExpr { span, op: AssignOp::Assign, left: AssignTarget::Simple(SimpleAssignTarget::Member(target)), right: value })),
        })
    };
    let mut fields = Vec::new();
    let mut params = Vec::new();
    let mut body = Vec::new();
    let mut out = Vec::new();
    for m in &class.body {
        match m {
            ClassMember::ClassProp(p) if !p.is_static => {
                let value = p.value.clone().unwrap_or_else(|| Box::new(Expr::Ident(Ident::new_no_ctxt("undefined".into(), span))));
                fields.push(assign(this_member(&key_name(&p.key)), value));
            }
            ClassMember::Constructor(k) => {
                params = k.params.iter().filter_map(|p| match p {
                    ParamOrTsParamProp::Param(p) => Some(p.clone()),
                    _ => None,
                }).collect();
                body = k.body.as_ref().map(|b| b.stmts.clone()).unwrap_or_default();
            }
            _ => {}
        }
    }
    if parent.is_some() {
        // No constructor: `constructor (...args) { super(...args) }`, with
        // the arguments the parent takes (eight at most) passed on.
        if !class.body.iter().any(|m| matches!(m, ClassMember::Constructor(_))) {
            let given: Vec<Ident> = (0..8).map(|k| Ident::new_no_ctxt(format!("r{}", k).into(), span)).collect();
            params = given.iter().map(|g| Param { span, decorators: vec![], pat: Pat::Ident(BindingIdent { id: g.clone(), type_ann: None }) }).collect();
            let args = given.iter().map(|g| ExprOrSpread { spread: None, expr: Box::new(Expr::Ident(g.clone())) }).collect();
            body = vec![Stmt::Expr(ExprStmt { span, expr: Box::new(Expr::Call(CallExpr { span, callee: Callee::Super(Super { span }), args, ..Default::default() })) })];
        }
        if body.iter().filter(|s| is_super_call(s)).count() != 1 {
            return vec![s];
        }
        // The parent's constructor first (`__super__(a)`, which the porter
        // calls with `this`), then this class's fields, then the rest.
        let at = body.iter().position(is_super_call).expect("checked");
        let Stmt::Expr(ExprStmt { expr, .. }) = &body[at] else { unreachable!("checked") };
        let Expr::Call(call) = &**expr else { unreachable!("checked") };
        let marker = Expr::Call(CallExpr { span, callee: Callee::Expr(Box::new(Expr::Ident(Ident::new_no_ctxt(SUPER_CALL.into(), span)))), args: call.args.clone(), ..Default::default() });
        let mut stmts: Vec<Stmt> = body[..at].to_vec();
        stmts.push(Stmt::Expr(ExprStmt { span, expr: Box::new(marker) }));
        stmts.append(&mut fields);
        stmts.extend(body[at + 1..].iter().cloned());
        fields = stmts;
    } else {
        fields.extend(body);
    }
    // (A directive saying it was a `class`: see `Library::strict_classes`.)
    out.push(Stmt::Expr(ExprStmt { span, expr: Box::new(Expr::Lit(Lit::Str(Str::from(swc_core::atoms::Atom::from(format!("{}{}", STRICT_CLASS, name.sym).as_str()))))) }));
    if let Some(parent) = &parent {
        out.push(Stmt::Expr(ExprStmt { span, expr: Box::new(Expr::Lit(Lit::Str(Str::from(swc_core::atoms::Atom::from(format!("{}{} {}", EXTENDS, name.sym, parent).as_str()))))) }));
    }
    out.push(Stmt::Decl(Decl::Fn(FnDecl {
        ident: name.clone(),
        declare: false,
        function: Box::new(Function { params, span, body: Some(BlockStmt { span, stmts: fields, ..Default::default() }), ..Default::default() }),
    })));
    let on_class = |key: &str| MemberExpr { span, obj: Box::new(Expr::Ident(name.clone())), prop: MemberProp::Ident(IdentName::new(key.into(), span)) };
    // `super.m(a)` in a method: the parent's method (see SuperCalls).
    let supered = |f: &Function, is_static: bool| -> Box<Function> {
        use swc_core::ecma::visit::VisitMutWith;
        let mut f = Box::new(f.clone());
        if let Some(sc) = class.super_class.as_ref() {
            if let Some(body) = f.body.as_mut() {
                body.visit_mut_children_with(&mut SuperCalls { parent: sc.clone(), is_static });
            }
        }
        f
    };
    for m in &class.body {
        match m {
            ClassMember::Method(m) if m.is_static && m.kind == MethodKind::Getter => {
                out.push(assign(on_class(&key_name(&m.key)), Box::new(static_value(&m.function).expect("checked").clone())));
            }
            ClassMember::Method(m) if m.is_static => {
                out.push(assign(on_class(&key_name(&m.key)), Box::new(Expr::Fn(FnExpr { ident: None, function: supered(&m.function, true) }))));
            }
            ClassMember::Method(m) => {
                let key = match m.kind {
                    MethodKind::Getter => format!("__get_{}", key_name(&m.key)),
                    MethodKind::Setter => format!("__set_{}", key_name(&m.key)),
                    MethodKind::Method => key_name(&m.key),
                };
                let target = MemberExpr {
                    span,
                    obj: Box::new(Expr::Member(MemberExpr { span, obj: Box::new(Expr::Ident(name.clone())), prop: MemberProp::Ident(IdentName::new("prototype".into(), span)) })),
                    prop: MemberProp::Ident(IdentName::new(key.into(), span)),
                };
                out.push(assign(target, Box::new(Expr::Fn(FnExpr { ident: None, function: supered(&m.function, false) }))));
            }
            ClassMember::ClassProp(p) if p.is_static => {
                let value = p.value.clone().unwrap_or_else(|| Box::new(Expr::Ident(Ident::new_no_ctxt("undefined".into(), span))));
                out.push(assign(on_class(&key_name(&p.key)), value));
            }
            _ => {}
        }
    }
    out
}

/// `static get ANY () { return ANY }`: a getter that gives a value that
/// doesn't change (a name or a literal), as the class's property.
fn static_value(f: &Function) -> Option<&Expr> {
    let [Stmt::Return(ReturnStmt { arg: Some(v), .. })] = f.body.as_ref()?.stmts.as_slice() else { return None };
    // `static get rules() { return { block, inline } }`: a record of names
    // and values set once (the names the package's own, never set again).
    let simple = |e: &Expr| matches!(e, Expr::Ident(_) | Expr::Lit(_));
    let record = matches!(&**v, Expr::Object(o) if o.props.iter().all(|p| match p {
        PropOrSpread::Prop(p) => match &**p {
            Prop::Shorthand(_) => true,
            Prop::KeyValue(kv) => matches!(kv.key, PropName::Ident(_) | PropName::Str(_)) && simple(&kv.value),
            _ => false,
        },
        _ => false,
    }));
    (simple(v) || record).then_some(&**v)
}

fn inline_enum(s: Stmt) -> Vec<Stmt> {
    let Stmt::Expr(ExprStmt { expr, .. }) = &s else { return vec![s] };
    let Expr::Call(c) = expr.unwrap_parens() else { return vec![s] };
    let Callee::Expr(callee) = &c.callee else { return vec![s] };
    let Expr::Fn(f) = callee.unwrap_parens() else { return vec![s] };
    let [param] = f.function.params.as_slice() else { return vec![s] };
    let Pat::Ident(name) = &param.pat else { return vec![s] };
    let [arg] = c.args.as_slice() else { return vec![s] };
    let Expr::Bin(BinExpr { op: BinaryOp::LogicalOr, left, right, .. }) = arg.expr.unwrap_parens() else { return vec![s] };
    let same = |e: &Expr| matches!(e.unwrap_parens(), Expr::Ident(i) if i.sym == name.id.sym);
    let Expr::Assign(a) = right.unwrap_parens() else { return vec![s] };
    let assigns_it = matches!(&a.left, AssignTarget::Simple(SimpleAssignTarget::Ident(i)) if i.id.sym == name.id.sym);
    let Some(body) = &f.function.body else { return vec![s] };
    if !same(left) || !assigns_it || !matches!(&*a.right, Expr::Object(o) if o.props.is_empty()) || !body.stmts.iter().all(|s| matches!(s, Stmt::Expr(_))) {
        return vec![s];
    }
    let span = c.span;
    let it = || Box::new(Expr::Ident(name.id.clone()));
    let empty = Box::new(Expr::Object(ObjectLit { span, props: vec![] }));
    let start = Expr::Assign(AssignExpr {
        span,
        op: AssignOp::Assign,
        left: AssignTarget::Simple(SimpleAssignTarget::Ident(name.clone())),
        right: Box::new(Expr::Bin(BinExpr { span, op: BinaryOp::LogicalOr, left: it(), right: empty })),
    });
    let mut out = vec![Stmt::Expr(ExprStmt { span, expr: Box::new(start) })];
    out.extend(body.stmts.iter().cloned());
    out
}

/// `Array.prototype.slice`.
fn is_array_slice(e: &Expr) -> bool {
    let Expr::Member(m) = e else { return false };
    let Expr::Member(proto) = &*m.obj else { return false };
    matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "slice")
        && matches!(&proto.prop, MemberProp::Ident(p) if &*p.sym == "prototype")
        && matches!(&*proto.obj, Expr::Ident(i) if &*i.sym == "Array")
}

/// `function f (a, ...rest)`: where the rest starts, and its name.
fn rest_param(f: &Function) -> Option<(usize, String)> {
    match &f.params.last()?.pat {
        Pat::Rest(r) => r.arg.as_ident().map(|i| (f.params.len() - 1, i.id.sym.to_string())),
        _ => None,
    }
}

/// The parameters a function names before any `...rest`.
fn fixed_params(f: &Function) -> usize {
    rest_param(f).map_or(f.params.len(), |(k, _)| k)
}

/// `x.keys().next().value` (or `values`, `entries`): x, and which.
fn first_of_iterator(m: &MemberExpr) -> Option<(&Expr, &'static str)> {
    let call_of = |e: &Expr, name: &str| -> Option<Box<Expr>> {
        let Expr::Call(c) = e.unwrap_parens() else { return None };
        if !c.args.is_empty() {
            return None;
        }
        let Callee::Expr(callee) = &c.callee else { return None };
        let Expr::Member(inner) = &**callee else { return None };
        matches!(&inner.prop, MemberProp::Ident(p) if &*p.sym == name).then(|| inner.obj.clone())
    };
    if !matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "value") {
        return None;
    }
    call_of(&m.obj, "next")?;
    let Expr::Call(next) = m.obj.unwrap_parens() else { return None };
    let Callee::Expr(callee) = &next.callee else { return None };
    let Expr::Member(next_m) = &**callee else { return None };
    for which in ["keys", "values", "entries"] {
        if call_of(&next_m.obj, which).is_some() {
            let Expr::Call(c) = next_m.obj.unwrap_parens() else { return None };
            let Callee::Expr(callee) = &c.callee else { return None };
            let Expr::Member(inner) = &**callee else { return None };
            return Some((&inner.obj, which));
        }
    }
    None
}

/// `o.n++` or `o.n--` as `o.n -= -1` or `o.n -= 1`: JavaScript's `-` makes a
/// number, as `++` does, where `+` would join text.
fn member_change(u: &UpdateExpr) -> Expr {
    let Expr::Member(m) = &*u.arg else { unreachable!("a member") };
    let one = Box::new(Expr::Lit(Lit::Num(Number { span: u.span, value: 1.0, raw: None })));
    let by = if u.op == UpdateOp::PlusPlus { Box::new(Expr::Unary(UnaryExpr { span: u.span, op: UnaryOp::Minus, arg: one })) } else { one };
    Expr::Assign(AssignExpr { span: u.span, op: AssignOp::SubAssign, left: AssignTarget::Simple(SimpleAssignTarget::Member(m.clone())), right: by })
}

/// Does the function read `arguments` (its own, not an inner function's),
/// or take a `...rest`? Either way it takes every argument, as a list, last.
fn uses_arguments(f: &Function) -> bool {
    if rest_param(f).is_some() {
        return true;
    }
    use swc_core::ecma::visit::{Visit, VisitWith};
    struct Find(bool);
    impl Visit for Find {
        fn visit_ident(&mut self, i: &Ident) {
            self.0 |= &*i.sym == "arguments";
        }
        fn visit_function(&mut self, _: &Function) {}
    }
    let mut find = Find(false);
    if let Some(b) = &f.body {
        b.visit_with(&mut find);
    }
    find.0
}

/// An assignment to `exports` or `module.exports`.
fn is_exports_target(t: &AssignTarget) -> bool {
    match t {
        AssignTarget::Simple(SimpleAssignTarget::Ident(i)) => &*i.id.sym == "exports",
        AssignTarget::Simple(SimpleAssignTarget::Member(m)) => is_exports(&Expr::Member(m.clone())),
        _ => false,
    }
}

/// `exports` or `module.exports`.
fn is_exports(e: &Expr) -> bool {
    match e {
        Expr::Ident(i) => &*i.sym == "exports",
        Expr::Member(m) => matches!(&*m.obj, Expr::Ident(i) if &*i.sym == "module") && matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "exports"),
        _ => false,
    }
}

/// `require('path').extname`: the runtime's function for it.
fn node_builtin(e: &Expr) -> Option<&'static str> {
    let Expr::Member(m) = e else { return None };
    let MemberProp::Ident(p) = &m.prop else { return None };
    match (required(&m.obj)?.as_str(), &*p.sym) {
        ("path", "extname") => Some("js.extname"),
        _ => None,
    }
}

/// The directive `class_as_functions` leaves before a class's constructor.
const STRICT_CLASS: &str = "elysium: class ";
/// `class B extends A`: the directive `"elysium: extends B A"` (or
/// `B m.A`, for a class another module exports).
const EXTENDS: &str = "elysium: extends ";
/// What `super(a)` becomes in a constructor: the parent's constructor, called
/// with `this` (see `Porter::super_call`).
const SUPER_CALL: &str = "__super__";

/// `'use strict';`
fn is_directive(e: &Expr) -> bool {
    matches!(e, Expr::Lit(Lit::Str(_)))
}

/// The functions that can throw: those with a `throw`, and those that call one.
/// A call of a method, `#m`, can throw when one of the classes' `m` can: `methods`
/// gives this module's (method → functions); `imported` has the others' as `#m`.
fn throwing(funcs: &[(String, &Function)], imported: &HashSet<String>, methods: &HashMap<String, Vec<String>>) -> HashSet<String> {
    let mut throws: HashSet<String> = imported.clone();
    let mut calls: HashMap<String, HashSet<String>> = HashMap::new();
    for (n, f) in funcs {
        let mut scan = Scan::default();
        if let Some(body) = &f.body {
            for s in &body.stmts {
                scan.stmt(s);
            }
        }
        // (An async one may be left out yet, and throw: `port_library`.)
        if scan.throws || f.is_async {
            throws.insert(n.clone());
        }
        calls.insert(n.clone(), scan.calls);
    }
    loop {
        for (m, fs) in methods {
            if fs.iter().any(|f| throws.contains(f)) {
                throws.insert(format!("#{}", m));
            }
        }
        let more: Vec<String> = calls
            .iter()
            .filter(|(n, c)| !throws.contains(*n) && c.iter().any(|x| throws.contains(x)))
            .map(|(n, _)| n.clone())
            .collect();
        if more.is_empty() {
            return throws.difference(imported).filter(|n| !n.starts_with('#')).cloned().collect();
        }
        throws.extend(more);
    }
}

/// What a function body does: whether it throws, and the names it calls.
#[derive(Default)]
struct Scan {
    throws: bool,
    calls: HashSet<String>,
    assigned: HashSet<String>,
    /// `var`s declared anywhere in the body (not in functions inside it).
    declared: Vec<String>,
    /// Functions used with `new F(...)`.
    constructed: HashSet<String>,
}

impl Scan {
    fn stmt(&mut self, s: &Stmt) {
        match s {
            Stmt::Throw(t) => {
                self.throws = true;
                self.expr(&t.arg);
            }
            Stmt::Expr(e) => self.expr(&e.expr),
            Stmt::Return(r) => r.arg.iter().for_each(|e| self.expr(e)),
            Stmt::If(i) => {
                self.expr(&i.test);
                self.stmt(&i.cons);
                i.alt.iter().for_each(|a| self.stmt(a));
            }
            Stmt::Block(b) => b.stmts.iter().for_each(|s| self.stmt(s)),
            Stmt::Decl(Decl::Var(v)) => self.var(v),
            // `function helper() {...}` inside a function: a variable of it.
            Stmt::Decl(Decl::Fn(f)) => {
                if !self.declared.contains(&f.ident.sym.to_string()) {
                    self.declared.push(f.ident.sym.to_string());
                }
            }
            Stmt::Switch(sw) => {
                self.expr(&sw.discriminant);
                for c in &sw.cases {
                    c.cons.iter().for_each(|s| self.stmt(s));
                }
            }
            Stmt::While(w) => {
                self.expr(&w.test);
                self.stmt(&w.body);
            }
            Stmt::DoWhile(w) => {
                self.stmt(&w.body);
                self.expr(&w.test);
            }
            Stmt::Labeled(l) => self.stmt(&l.body),
            Stmt::ForOf(ForOfStmt { left, right, body, .. }) | Stmt::ForIn(ForInStmt { left, right, body, .. }) => {
                match left {
                    ForHead::VarDecl(v) => self.var(v),
                    ForHead::Pat(p) => {
                        if let Pat::Ident(i) = &**p {
                            self.assigned.insert(i.id.sym.to_string());
                        }
                    }
                    _ => {}
                }
                self.expr(right);
                self.stmt(body);
            }
            Stmt::For(f) => {
                if let Some(VarDeclOrExpr::Expr(e)) = &f.init {
                    self.expr(e);
                }
                if let Some(VarDeclOrExpr::VarDecl(v)) = &f.init {
                    self.var(v);
                }
                f.test.iter().for_each(|e| self.expr(e));
                f.update.iter().for_each(|e| self.expr(e));
                self.stmt(&f.body);
            }
            // What a `try` with a `catch` throws (or calls that throw) is caught.
            Stmt::Try(t) => {
                let mut inner = Scan::default();
                t.block.stmts.iter().for_each(|s| inner.stmt(s));
                if t.handler.is_none() {
                    // (Its port passes what was thrown on, in a `catch` that
                    // throws it again: the function throws, whatever the
                    // `try` calls.)
                    self.throws = true;
                    self.calls.extend(inner.calls);
                }
                self.assigned.extend(inner.assigned);
                self.constructed.extend(inner.constructed);
                for d in inner.declared {
                    if !self.declared.contains(&d) {
                        self.declared.push(d);
                    }
                }
                if let Some(h) = &t.handler {
                    h.body.stmts.iter().for_each(|s| self.stmt(s));
                }
                if let Some(f) = &t.finalizer {
                    f.stmts.iter().for_each(|s| self.stmt(s));
                }
            }
            _ => {}
        }
    }

    fn var(&mut self, v: &VarDecl) {
        for d in &v.decls {
            let names: Vec<String> = match &d.name {
                Pat::Ident(i) => vec![i.id.sym.to_string()],
                Pat::Array(a) => a.elems.iter().flatten().filter_map(|p| p.as_ident()).map(|i| i.id.sym.to_string()).collect(),
                _ => Vec::new(),
            };
            for n in names {
                if !self.declared.contains(&n) {
                    self.declared.push(n);
                }
            }
            d.init.iter().for_each(|e| self.expr(e));
        }
    }

    fn expr(&mut self, e: &Expr) {
        match e {
            Expr::Call(c) => {
                if let Callee::Expr(callee) = &c.callee {
                    if let Expr::Ident(i) = &**callee {
                        self.calls.insert(escape_name(&i.sym));
                        // `String(x)`: a class's own `toString`, if x is one.
                        if &*i.sym == "String" {
                            self.calls.insert("#toString".into());
                        }
                    } else {
                        // `exports.lookup(x)` is the module's `lookup`;
                        // `contentType.parse(x)` is `contentType.parse`.
                        if let Expr::Member(m) = &**callee {
                            if let (Expr::Ident(o), MemberProp::Ident(p)) = (&*m.obj, &m.prop) {
                                match &*o.sym {
                                    "exports" => self.calls.insert(escape_name(&p.sym)),
                                    o => self.calls.insert(format!("{}.{}", o, escape_name(&p.sym))),
                                };
                            }
                            // `x.compare(y)`: any class's `compare`, as `#compare`.
                            if let MemberProp::Ident(p) = &m.prop {
                                self.calls.insert(format!("#{}", p.sym));
                            }
                        }
                        self.expr(callee);
                    }
                }
                c.args.iter().for_each(|a| self.expr(&a.expr));
            }
            Expr::Assign(a) => {
                match &a.left {
                    AssignTarget::Simple(SimpleAssignTarget::Ident(i)) => {
                        self.assigned.insert(i.id.sym.to_string());
                    }
                    AssignTarget::Simple(SimpleAssignTarget::Member(m)) => {
                        self.expr(&Expr::Member(m.clone()));
                        // `r.f = v` may be a class's setter, which may throw.
                        if let MemberProp::Ident(p) = &m.prop {
                            self.calls.insert(format!("#__set_{}", p.sym));
                        }
                    }
                    _ => {}
                }
                self.expr(&a.right);
            }
            Expr::Update(u) => {
                if let Expr::Ident(i) = &*u.arg {
                    self.assigned.insert(i.sym.to_string());
                }
            }
            Expr::Seq(q) => q.exprs.iter().for_each(|e| self.expr(e)),
            Expr::Tpl(t) => {
                if !t.exprs.is_empty() {
                    self.calls.insert("#toString".into());
                }
                t.exprs.iter().for_each(|e| self.expr(e))
            }
            Expr::TaggedTpl(t) => t.tpl.exprs.iter().for_each(|e| self.expr(e)),
            Expr::Bin(b) => {
                self.expr(&b.left);
                self.expr(&b.right);
            }
            Expr::Unary(u) => self.expr(&u.arg),
            Expr::Await(a) => self.expr(&a.arg),
            Expr::Paren(p) => self.expr(&p.expr),
            Expr::Cond(c) => {
                self.expr(&c.test);
                self.expr(&c.cons);
                self.expr(&c.alt);
            }
            Expr::Member(m) => {
                self.expr(&m.obj);
                if let MemberProp::Computed(c) = &m.prop {
                    self.expr(&c.expr);
                }
                // `r.range` may be a class's getter, which may throw.
                if let MemberProp::Ident(p) = &m.prop {
                    self.calls.insert(format!("#__get_{}", p.sym));
                }
            }
            Expr::New(n) => {
                if let Expr::Ident(i) = &*n.callee {
                    self.calls.insert(escape_name(&i.sym));
                    self.constructed.insert(escape_name(&i.sym));
                }
                n.args.iter().flatten().for_each(|a| self.expr(&a.expr));
            }
            Expr::Array(a) => a.elems.iter().flatten().for_each(|x| self.expr(&x.expr)),
            Expr::Object(o) => {
                for p in &o.props {
                    if let PropOrSpread::Prop(p) = p {
                        if let Prop::KeyValue(kv) = &**p {
                            self.expr(&kv.value);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- the porter

/// What an expression is known to be: decides whether JavaScript's own
/// meaning needs `js.*` (`+` on two numbers is Damn's `+`).
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Bool,
    Num,
    Str,
    Any,
}

/// A scope in the tests: an index into `Porter::frames` (None: the file's).
type Scope = Option<usize>;

/// A module bound with `require`: its alias here and what it has.
struct Import {
    alias: String,
    lib: Rc<Library>,
}

struct Porter {
    cm: Arc<SourceMap>,
    label: String,
    out: String,
    /// The module's functions it doesn't export.
    private_funcs: HashSet<String>,
    /// Names that hold a `new Set()` or `new Map()`.
    collections: HashSet<String>,
    /// Names that hold `Object.create(null)`: an object with no prototype,
    /// so `o['__proto__']` and `o['toString']` are what it holds, or undefined.
    bare: HashSet<String>,
    /// Every name the file binds somewhere: `typeof` of one isn't "undefined".
    file_bound: HashSet<String>,
    /// Variables that hold a regular expression's match (see `port_library`).
    match_results: HashSet<String>,
    /// This module's classes written as `class C {...}`.
    strict_classes: HashSet<String>,
    /// `class B extends A`: B → A (`A`, or `m.A` for another module's).
    extends: HashMap<String, String>,
    /// Whether a class of the package extends another: then `this.m()` is
    /// the object's own class's `m` (one that extends it may have its own).
    inherits: bool,
    /// The class whose constructor is being ported (for `super(a)`).
    constructing: Option<String>,
    /// Functions that aren't constructors but use `this`, called as
    /// `replaceConfig.call(this, config)`: they take `this` first.
    this_funcs: HashSet<String>,
    /// The function being ported is set on `this` in a constructor
    /// (`this.parse = function () {...}`): its `this` is that object.
    own_method: bool,
    /// Classes in the table of classes (`js.defineClass`): those written as
    /// `class`, and constructors that extend another or are extended.
    tabled: HashSet<String>,
    /// Names called as `f.call(this, ...)`: inside a constructor, such a
    /// function's `this` is the constructor's.
    with_this: HashSet<String>,
    /// Names for a typed array's constructor (`var Arr = Uint8Array`).
    typed: HashSet<String>,
    depth: usize,
    problems: Vec<String>,
    /// Tests left out, each with why (what it uses isn't ported yet).
    left_out: Vec<String>,
    /// The tests themselves are being written (not a package's code, or a test file's helpers).
    testing: bool,
    /// Names the tests take from something that isn't ported (`node:process`,
    /// a helper that couldn't be): a test that uses one is left out.
    unavailable: HashSet<String>,
    /// This module's async functions.
    asyncs: HashSet<String>,
    /// Ported functions and their number of parameters.
    arity: HashMap<String, usize>,
    throwing: HashSet<String>,
    /// Names bound to another module with `require`.
    imports: HashMap<String, Import>,
    /// Names taken out of another module: `const { a, b: c } = require('./y')`
    /// (or `import { a, b as c } from './y.js'`): the module's alias, what it
    /// has, and the function's name there.
    picked: HashMap<String, (String, Rc<Library>, String)>,
    /// Values taken out of another module the same way (`import { urlAlphabet }`): read as `alias.name`.
    picked_values: HashMap<String, String>,
    /// This module's methods (method → functions) and constructors.
    methods: HashMap<String, Vec<String>>,
    /// This module's methods by class: method → (class, function).
    method_classes: HashMap<String, Vec<(String, String)>>,
    classes: HashMap<String, String>,
    /// Porting a constructor or method (or a test), where `this` is `this_`.
    this_scope: bool,
    /// The function's `var`s, declared at its top (JavaScript's scope).
    scopes: Vec<HashSet<String>>,
    /// A test table's row a test names (`test`), given a name of its own in
    /// the test instead of written out wherever it's used.
    rows: HashSet<String>,
    /// The parameters of the functions we're in.
    params: Vec<HashSet<String>>,
    /// What a test keeps of a call (`const add = curry(f)`): it may call it.
    test_functions: HashSet<String>,
    /// `var hasOwn = Object.prototype.hasOwnProperty`: name → `Object.hasOwnProperty`.
    proto_names: HashMap<String, String>,
    /// What `x++` inside the statement being ported does after it.
    post: Vec<String>,
    /// Inside a branch of `?:`, `||` or `&&`, where a change can't move out.
    branch: usize,
    /// In the tests: the scopes of helpers being expanded (names their
    /// parameters stand for, and the scope each expression belongs to; and
    /// the scope around), and the scope of what's being ported.
    frames: Vec<(HashMap<String, (Expr, Scope)>, Scope)>,
    visible: Scope,
    /// In the tests: the library, and the test file's helper functions.
    lib: Option<Rc<Library>>,
    /// In the tests: the package's files they require, by what they write.
    test_requires: HashMap<String, Rc<Library>>,
    helpers: HashMap<String, Function>,
    /// Names bound to a regular expression: its pattern and flags.
    regexes: HashMap<String, (String, String)>,
    /// In the tests: values a `describe` shares, moved to the top.
    hoisted: HashSet<String>,
    /// In the tests: names bound to an array written out (`var types = [...]`).
    arrays: HashMap<String, Vec<Expr>>,
    /// `var XHR_ENABLED = false` at the top of a test file, never changed:
    /// a value known while porting.
    top_known: HashMap<String, Expr>,
    /// Counter for names the port makes up (`threw1`, ...).
    fresh: usize,
    /// The loops we're in: what a `continue` runs first (a `for`'s update).
    loops: Vec<Vec<String>>,
    /// Labeled loops we're in (`OUTER: for ...`): the label, the flag an inner
    /// loop sets to leave it (1: `continue OUTER`, 2: `break OUTER`), and
    /// which of `loops` it is.
    labels: Vec<(String, String, usize)>,
    /// `var m = re.exec(text)`: m's pattern, flags and text, for `m.index`.
    matches: HashMap<String, (String, String, String)>,
    /// `exports.key = value` in this module: its variables.
    values: HashSet<String>,
    /// The module's own variables (`const debug = ...`), which may hold a function.
    module_vars: HashSet<String>,
    /// What can throw in the modules this one requires (`m.f`, `#method`).
    imported_throwing: HashSet<String>,
    /// The package's classes ported before this module, which its values
    /// may be of (`v1.compare(v2)`, v1 a SemVer from `parse`): each module, by
    /// the alias it's imported as when one of its methods is called here.
    package_classes: Vec<(String, Rc<Library>)>,
    /// Those modules, imported because their methods are called here.
    class_imports: std::collections::BTreeSet<(String, String)>,
    /// Names bound to Node's own functions: name → the runtime's.
    builtins: HashMap<String, String>,
    /// Functions that read `arguments`.
    variadic: HashSet<String>,
    /// Top-level calls so far, each kept in a variable.
    inits: usize,
    /// The `catch`es we're in: the names their errors are bound to.
    caught: Vec<String>,
    /// Inside what a `throw` throws.
    thrown: bool,
    /// In the tests: names bound to `require('deep-equal')`.
    deep_equal: HashSet<String>,
    /// Assertions imported by name (`import { equal } from 'node:assert'`):
    /// the name here → assert's own name for it.
    assert_names: HashMap<String, String>,
    /// `m = re.exec(text)` where re has `g` or `y`: re's state, for `m.index`.
    exec_states: HashMap<String, String>,
}

impl Porter {
    fn new(cm: Arc<SourceMap>, label: &str) -> Self {
        Porter {
            cm,
            label: label.to_string(),
            out: String::new(),
            private_funcs: HashSet::new(),
            collections: HashSet::new(),
            bare: HashSet::new(),
            file_bound: HashSet::new(),
            match_results: HashSet::new(),
            strict_classes: HashSet::new(),
            extends: HashMap::new(),
            inherits: false,
            constructing: None,
            this_funcs: HashSet::new(),
            own_method: false,
            tabled: HashSet::new(),
            with_this: HashSet::new(),
            typed: HashSet::new(),
            depth: 0,
            problems: Vec::new(),
            left_out: Vec::new(),
            testing: false,
            unavailable: HashSet::new(),
            asyncs: HashSet::new(),
            arity: HashMap::new(),
            throwing: HashSet::new(),
            imports: HashMap::new(),
            picked: HashMap::new(),
            picked_values: HashMap::new(),
            methods: HashMap::new(),
            method_classes: HashMap::new(),
            classes: HashMap::new(),
            this_scope: false,
            scopes: Vec::new(),
            rows: HashSet::new(),
            params: Vec::new(),
            post: Vec::new(),
            branch: 0,
            frames: Vec::new(),
            visible: None,
            lib: None,
            test_requires: HashMap::new(),
            helpers: HashMap::new(),
            regexes: HashMap::new(),
            hoisted: HashSet::new(),
            arrays: HashMap::new(),
            top_known: HashMap::new(),
            exec_states: HashMap::new(),
            deep_equal: HashSet::new(),
            assert_names: HashMap::new(),
            caught: Vec::new(),
            thrown: false,
            values: HashSet::new(),
            module_vars: HashSet::new(),
            imported_throwing: HashSet::new(),
            package_classes: Vec::new(),
            class_imports: std::collections::BTreeSet::new(),
            builtins: HashMap::new(),
            inits: 0,
            variadic: HashSet::new(),
            fresh: 0,
            test_functions: HashSet::new(),
            proto_names: HashMap::new(),
            loops: Vec::new(),
            labels: Vec::new(),
            matches: HashMap::new(),
        }
    }

    fn finish(&self) -> Result<()> {
        if self.problems.is_empty() {
            return Ok(());
        }
        Err(CompileError::new(format!(
            "this package can't be ported exactly yet ({} {}):\n{}",
            self.problems.len(),
            if self.problems.len() == 1 { "thing" } else { "things" },
            self.problems.join("\n")
        )))
    }

    /// What an async function is called by in this module's code: its own,
    /// and those of the modules it imports.
    fn async_names(&self) -> HashSet<String> {
        let mut names = self.asyncs.clone();
        for i in self.imports.values() {
            names.extend(i.lib.asyncs.iter().map(|f| format!("{}.{}", i.alias, f)));
        }
        for (alias, lib, _) in self.picked.values() {
            names.extend(lib.asyncs.iter().map(|f| format!("{}.{}", alias, f)));
        }
        // (In the tests: the library's, and the package's other files'.)
        for lib in self.lib.iter().chain(self.test_requires.values()) {
            names.extend(lib.asyncs.iter().map(|f| format!("{}.{}", lib.module, f)));
        }
        names
    }

    fn unsupported(&mut self, span: Span, what: &str) {
        let line = self.cm.lookup_char_pos(span.lo).line;
        self.problems.push(format!("  {}:{}: {} isn't supported yet", self.label, line, what));
    }

    fn line(&mut self, text: &str) {
        for _ in 0..self.depth {
            self.out.push_str("    ");
        }
        self.out.push_str(text);
        self.out.push('\n');
    }

    // ---------- functions and statements

    fn top_stmt(&mut self, s: &Stmt) {
        match s {
            // `var re = /.../g`: used where it's used, not stored.
            Stmt::Decl(Decl::Var(v)) if v.decls.iter().all(|d| matches!(d.init.as_deref(), Some(Expr::Lit(Lit::Regex(_))))) => {
                for d in &v.decls {
                    if let (Pat::Ident(i), Some(Expr::Lit(Lit::Regex(r)))) = (&d.name, d.init.as_deref()) {
                        self.regexes.insert(i.id.sym.to_string(), (r.exp.to_string(), r.flags.to_string()));
                        // One other modules read is a value too.
                        if self.values.contains(&escape_name(&i.id.sym)) {
                            self.line(&format!("let {}: Any = js.regex({}, {})", escape_name(&i.id.sym), quote(&r.exp), quote(&r.flags)));
                        }
                        // With `g` or `y`, `exec` starts at `lastIndex`: kept here.
                        if r.flags.contains('g') || r.flags.contains('y') {
                            self.line(&format!("var {}_state: Any = js.regexState()", escape_name(&i.id.sym)));
                        }
                    }
                }
            }
            // `const min = [new Comparator('>=0.0.0')]`, which could throw when
            // the module loads: set in a `try`, its error written out as an
            // error nobody caught is.
            Stmt::Decl(Decl::Var(v)) if v.decls.iter().any(|d| matches!(d.name, Pat::Ident(_)) && d.init.as_deref().is_some_and(|e| self.may_throw(e))) => {
                for d in &v.decls {
                    let Pat::Ident(i) = &d.name else {
                        self.unsupported(d.span, "a pattern beside a value that may throw");
                        continue;
                    };
                    let n = escape_name(&i.id.sym);
                    self.module_vars.insert(n.clone());
                    self.line(&format!("var {}: Any = nil", n));
                    if let Some(init) = d.init.as_deref() {
                        self.line("try {");
                        self.depth += 1;
                        let value = self.expr(init).0;
                        self.line(&format!("{} = {}", n, value));
                        self.depth -= 1;
                        self.line("} catch e {");
                        self.line("    exception.print(e)");
                        self.line("}");
                    }
                }
            }
            Stmt::Decl(Decl::Var(v)) => {
                for d in &v.decls {
                    if let Pat::Ident(i) = &d.name {
                        self.module_vars.insert(escape_name(&i.id.sym));
                    }
                }
                self.var_decl(v, true)
            }
            Stmt::Empty(_) => {}
            // `exports.types = {}`: the module's variable `types`.
            // `exports.ANY = ANY`: the module's variable `ANY` is the export.
            Stmt::Expr(ExprStmt { expr, .. }) if named_export(expr).is_some_and(|(k, v)| matches!(v, Expr::Ident(i) if *i.sym == *k) && self.module_vars.contains(&escape_name(&k))) => {}
            Stmt::Expr(ExprStmt { expr, .. }) if named_export(expr).is_some() => {
                let (key, value) = named_export(expr).expect("checked");
                let (v, _) = self.expr(value);
                self.line(&format!("var {}: Any = {}", escape_name(&key), v));
            }
            // `populateMaps(...)` when the module loads: kept in a variable,
            // as a module runs only declarations.
            Stmt::Expr(ExprStmt { expr, .. }) if matches!(&**expr, Expr::Call(_)) => {
                let (v, _) = self.expr(expr);
                self.inits += 1;
                self.line(&format!("var init{}: Any = {}", self.inits, v));
            }
            // Any other code the module runs when it loads (`for (...) table[k] = v`,
            // `rules.forEach(add)`): a function, called by a variable's value, as
            // a module runs only declarations. Its `var`s stay the module's.
            other => {
                let mut scan = Scan::default();
                scan.stmt(other);
                for n in &scan.declared {
                    self.line(&format!("var {}: Any = nil", escape_name(n)));
                }
                self.inits += 1;
                let f = format!("init{}_run", self.inits);
                // The module's own set-up, not something it offers.
                self.line(&format!("private func {}() -> Any {{", f));
                self.depth += 1;
                self.scopes.push(scan.declared.iter().cloned().collect());
                self.params.push(HashSet::new());
                let saved = (std::mem::take(&mut self.post), std::mem::replace(&mut self.branch, 0));
                self.stmt(other);
                (self.post, self.branch) = saved;
                self.params.pop();
                self.scopes.pop();
                self.line("return true");
                self.depth -= 1;
                self.line("}");
                self.line(&format!("var init{}: Any = {}()", self.inits, f));
            }
        }
    }

    fn function(&mut self, name: &str, f: &Function) {
        let mut scan = Scan::default();
        if let Some(body) = &f.body {
            body.stmts.iter().for_each(|s| scan.stmt(s));
        }
        let mut params = Vec::new();
        let mut copies = Vec::new();
        if self.this_scope {
            params.push("this_: Any".to_string());
        }
        let mut names: HashSet<String> = f.params.iter().filter_map(|p| param_name(&p.pat)).collect();
        for p in &f.params {
            // `{ separator = '_' } = {}`: an options object, its fields each a name here.
            let (pattern, whole) = match &p.pat {
                Pat::Object(o) => (Some(o), None),
                Pat::Assign(a) => match &*a.left {
                    Pat::Object(o) => (Some(o), Some(&a.right)),
                    _ => (None, None),
                },
                _ => (None, None),
            };
            if let Some(o) = pattern {
                self.fresh += 1;
                let given = format!("options{}", self.fresh);
                params.push(format!("{}_: Any", given));
                match whole {
                    Some(d) => {
                        let (d, _) = self.expr(d);
                        copies.push(format!("var {}: Any = if {}_ == nil {{ {} }} else {{ {}_ }}", given, given, d, given));
                    }
                    None => copies.push(format!("var {}: Any = {}_", given, given)),
                }
                for prop in &o.props {
                    let (key, local, default) = match prop {
                        ObjectPatProp::Assign(a) => (a.key.sym.to_string(), a.key.sym.to_string(), a.value.as_deref()),
                        ObjectPatProp::KeyValue(kv) => {
                            let key = match &kv.key {
                                PropName::Ident(k) => k.sym.to_string(),
                                PropName::Str(k) => k.value.to_string_lossy().to_string(),
                                _ => {
                                    self.unsupported(kv.key.span(), "a computed key in a parameter");
                                    continue;
                                }
                            };
                            match &*kv.value {
                                Pat::Ident(i) => (key, i.id.sym.to_string(), None),
                                Pat::Assign(a) if a.left.as_ident().is_some() => (key, a.left.as_ident().expect("checked").id.sym.to_string(), Some(&*a.right)),
                                other => {
                                    self.unsupported(other.span(), "a nested pattern in a parameter");
                                    continue;
                                }
                            }
                        }
                        ObjectPatProp::Rest(r) => {
                            self.unsupported(r.span, "`...rest` in a parameter");
                            continue;
                        }
                    };
                    let n = escape_name(&local);
                    copies.push(format!("var {}: Any = js.get({}, {})", n, given, quote(&key)));
                    if let Some(d) = default {
                        let (d, _) = self.expr(d);
                        copies.push(format!("if {} == nil {{ {} = {} }}", n, n, d));
                    }
                    names.insert(local);
                }
                continue;
            }
            match &p.pat {
                // `source = 'default'`: what an `undefined` argument becomes.
                Pat::Assign(a) if a.left.as_ident().is_some() => {
                    let n = escape_name(&a.left.as_ident().expect("checked").id.sym);
                    let (d, _) = self.expr(&a.right);
                    params.push(format!("{}_: Any", n));
                    copies.push(format!("var {}: Any = if {}_ == nil {{ {} }} else {{ {}_ }}", n, n, d, n));
                }
                Pat::Ident(i) => {
                    let n = escape_name(&i.id.sym);
                    // A parameter can't be changed in Damn: change a copy.
                    // (A closure inside that changes it too: `obj = { set: (v) => { name = v } }`.)
                    if scan.assigned.contains(&*i.id.sym) || scan.declared.contains(&i.id.sym.to_string()) || f.body.as_ref().is_some_and(|b| assigned_anywhere(b, &i.id.sym)) {
                        params.push(format!("{}_: Any", n));
                        copies.push(format!("var {}: Any = {}_", n, n));
                    } else {
                        params.push(format!("{}: Any", n));
                    }
                }
                // `...rest`: what was passed after the others, from the list of all of them.
                Pat::Rest(_) if rest_param(f).is_some() => {
                    let (k, n) = rest_param(f).expect("checked");
                    copies.push(format!("var {}: Any = js.slice(arguments_, {}, nil)", escape_name(&n), k));
                    names.insert(n);
                }
                other => self.unsupported(other.span(), "a parameter that isn't a plain name"),
            }
        }
        if self.variadic.contains(name) {
            params.push("arguments_: Any".into());
        }
        if f.is_generator {
            self.unsupported(f.span, "a generator function");
        }
        let is_async = if f.is_async { "async " } else { "" };
        let throws = if self.throwing.contains(name) { " throws" } else { "" };
        let private = if self.private_funcs.contains(name) { "private " } else { "" };
        self.line(&format!("{}{}func {}({}){} -> Any {{", private, is_async, name, params.join(", "), throws));
        self.depth += 1;
        for c in copies {
            self.line(&c);
        }
        // A `var` belongs to the whole function, as in JavaScript.
        let hoisted = self.hoist(&scan.declared, &names);
        self.scopes.push(hoisted);
        self.params.push(names.clone());
        let saved = (std::mem::take(&mut self.post), std::mem::replace(&mut self.branch, 0));
        let stmts = f.body.as_ref().map(|b| b.stmts.as_slice()).unwrap_or(&[]);
        self.stmts(stmts);
        if !stmts.last().is_some_and(ends) {
            self.line("return nil");
        }
        (self.post, self.branch) = saved;
        self.scopes.pop();
        self.params.pop();
        self.depth -= 1;
        self.line("}");
        self.out.push('\n');
    }

    /// Declare a function's `var`s at its top: the names it gets.
    fn hoist(&mut self, declared: &[String], params: &HashSet<String>) -> HashSet<String> {
        let mut names = HashSet::new();
        for n in declared {
            if !params.contains(n) {
                self.line(&format!("var {}: Any = nil", escape_name(n)));
            }
            names.insert(n.clone());
        }
        names
    }

    /// `new F(...)`: a record of class F that F's body fills in, unless
    /// F returns an object of its own.
    fn constructor(&mut self, class: &str, params: usize) {
        let mut names: Vec<String> = (0..params).map(|i| format!("a{}", i)).collect();
        // `constructor(...args)`: every argument as a list, last.
        if self.variadic.contains(class) {
            names.push("arguments_".into());
        }
        let throws = if self.throwing.contains(class) { " throws" } else { "" };
        let typed: Vec<String> = names.iter().map(|n| format!("{}: Any", n)).collect();
        let private = if self.private_funcs.contains(&format!("{}_new", class)) { "private " } else { "" };
        self.line(&format!("{}func {}_new({}){} -> Any {{", private, class, typed.join(", "), throws));
        self.depth += 1;
        // (A `class`: its name from the table, which that defines.)
        let name = if self.tabled.contains(class) { format!("{}_class", class) } else { quote(class) };
        self.line(&format!("var this_: Any = {{\"__class\": {}}}", name));
        let mut args = vec!["this_".to_string()];
        args.extend(names);
        self.line(&format!("var result: Any = {}({})", class, args.join(", ")));
        self.line("if js.typeof(result) == \"object\" && !js.nullish(result) {");
        self.line("    return result");
        self.line("}");
        self.line("return this_");
        self.depth -= 1;
        self.line("}");
        self.out.push('\n');
    }

    fn stmts(&mut self, stmts: &[Stmt]) {
        // A function declared inside a function can be called before its
        // declaration: each is made first, a lambda in its variable.
        for s in stmts {
            if let Stmt::Decl(Decl::Fn(f)) = s {
                // (`replaceConfig.call(this, config)` inside a constructor:
                // its `this` is the constructor's.)
                self.own_method = self.this_scope && self.with_this.contains(&*f.ident.sym) && uses_this(&f.function);
                let lambda = self.callback(&Expr::Fn(FnExpr { ident: Some(f.ident.clone()), function: f.function.clone() }), 0);
                self.own_method = false;
                self.line(&format!("{} = {}", escape_name(&f.ident.sym), lambda));
            }
        }
        for s in stmts {
            if !matches!(s, Stmt::Decl(Decl::Fn(_))) {
                self.stmt(s);
            }
        }
    }

    fn var_decl(&mut self, v: &VarDecl, top: bool) {
        for d in &v.decls {
            // `const { ANY } = Comparator`, Comparator a module it requires:
            // that module's values and functions, by name here.
            if let (Pat::Object(o), Some(Expr::Ident(from))) = (&d.name, d.init.as_deref()) {
                if let Some(imp) = self.imports.get(&*from.sym).map(|i| (i.alias.clone(), i.lib.clone())) {
                    for prop in &o.props {
                        let (local, member) = match prop {
                            ObjectPatProp::Assign(a) if a.value.is_none() => (a.key.sym.to_string(), a.key.sym.to_string()),
                            ObjectPatProp::KeyValue(kv) => match (&kv.key, &*kv.value) {
                                (PropName::Ident(k), Pat::Ident(v)) => (v.id.sym.to_string(), k.sym.to_string()),
                                _ => {
                                    self.unsupported(d.span, "a nested pattern in what's taken from a module");
                                    continue;
                                }
                            },
                            _ => {
                                self.unsupported(d.span, "a default or `...rest` in what's taken from a module");
                                continue;
                            }
                        };
                        let m = escape_name(&member);
                        if imp.1.arity.contains_key(&m) {
                            self.picked.insert(local, (imp.0.clone(), imp.1.clone(), m));
                        } else if imp.1.values.contains(&m) {
                            self.picked_values.insert(local, format!("{}.{}", imp.0, m));
                        } else {
                            self.unsupported(d.span, &format!("`{}`, which the module doesn't have", member));
                        }
                    }
                    continue;
                }
            }
            // `var Arr = typeof Uint8Array !== 'undefined' ? Uint8Array : Array`:
            // a name for making a list of numbers.
            if let (Pat::Ident(i), Some(init)) = (&d.name, d.init.as_deref()) {
                if self.typed_constructor(init) {
                    self.typed.insert(i.id.sym.to_string());
                    continue;
                }
            }
            // `const counts = Object.create(null)`.
            if let (Pat::Ident(i), Some(Expr::Call(c))) = (&d.name, d.init.as_deref()) {
                if matches!(&c.callee, Callee::Expr(f) if matches!(&**f, Expr::Member(m) if matches!((&*m.obj, &m.prop), (Expr::Ident(o), MemberProp::Ident(p)) if &*o.sym == "Object" && &*p.sym == "create")))
                    && c.args.len() == 1
                    && matches!(&*c.args[0].expr, Expr::Lit(Lit::Null(_)))
                {
                    self.bare.insert(i.id.sym.to_string());
                }
            }
            // `const seen = new Set()`: its methods go to the runtime's set.
            if let (Pat::Ident(i), Some(Expr::New(n))) = (&d.name, d.init.as_deref()) {
                if matches!(&*n.callee, Expr::Ident(c) if matches!(&*c.sym, "Set" | "Map")) {
                    self.collections.insert(i.id.sym.to_string());
                }
            }
            // `const [type, subtype] = text.split('/')`: the list's items.
            if let (Pat::Array(a), Some(init)) = (&d.name, &d.init) {
                if a.elems.iter().all(|e| e.as_ref().is_none_or(|p| p.as_ident().is_some())) {
                    let (value, _) = self.expr(init);
                    self.fresh += 1;
                    let list = format!("items{}", self.fresh);
                    self.line(&format!("var {}: Any = {}", list, value));
                    for (k, e) in a.elems.iter().enumerate() {
                        let Some(p) = e else { continue };
                        let n = &p.as_ident().expect("checked").id.sym;
                        let item = format!("js.get({}, {})", list, k);
                        if !top && self.scopes.last().is_some_and(|s| s.contains(&**n)) {
                            self.line(&format!("{} = {}", escape_name(n), item));
                        } else {
                            self.line(&format!("var {}: Any = {}", escape_name(n), item));
                        }
                    }
                    continue;
                }
            }
            let Pat::Ident(i) = &d.name else {
                self.unsupported(d.span, "destructuring");
                continue;
            };
            let value = match &d.init {
                Some(e) => self.expr(e).0,
                None => "nil".into(),
            };
            self.remember_match(&i.id.sym, d.init.as_deref());
            if !top && self.scopes.last().is_some_and(|s| s.contains(&*i.id.sym)) {
                if d.init.is_some() {
                    self.line(&format!("{} = {}", escape_name(&i.id.sym), value));
                }
                continue;
            }
            let keyword = if top && v.kind == VarDeclKind::Const { "let" } else { "var" };
            self.line(&format!("{} {}: Any = {}", keyword, escape_name(&i.id.sym), value));
        }
    }

    /// Remember `name = re.exec(text)` (text a name) so `name.index` can be found again.
    fn remember_match(&mut self, name: &str, value: Option<&Expr>) {
        // Assigning to either name makes what we knew about it stale.
        self.matches.retain(|m, (_, _, text)| m != name && text != name);
        self.exec_states.remove(name);
        let Some(Expr::Call(c)) = value else { return };
        let Callee::Expr(callee) = &c.callee else { return };
        let Expr::Member(m) = &**callee else { return };
        if !matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "exec") || c.args.len() != 1 {
            return;
        }
        if let Some(state) = self.regex_state(&m.obj) {
            self.exec_states.insert(name.to_string(), state);
            return;
        }
        let (Some((exp, flags)), Expr::Ident(text)) = (self.regex_of(&m.obj), &*c.args[0].expr) else { return };
        self.matches.insert(name.to_string(), (exp, flags, escape_name(&text.sym)));
    }

    fn block(&mut self, s: &Stmt) {
        self.depth += 1;
        match s {
            Stmt::Block(b) => self.stmts(&b.stmts),
            other => self.stmt(other),
        }
        self.depth -= 1;
    }

    /// A statement, then what its `x++`s do after it.
    fn stmt(&mut self, s: &Stmt) {
        // In the tests, a check inside a block or a loop of a test.
        if self.lib.is_some() && self.this_scope && self.test_check(s) {
            return;
        }
        let mark = self.post.len();
        self.stmt_inner(s);
        // After a loop inside a labeled one: leave it as an inner `continue
        // OUTER` or `break OUTER` asked.
        if matches!(s, Stmt::For(_) | Stmt::ForOf(_) | Stmt::ForIn(_) | Stmt::While(_) | Stmt::DoWhile(_)) {
            let inside = self.loops.len();
            for (_, flag, at) in self.labels.clone().into_iter().rev() {
                if at >= inside {
                    continue;
                }
                if at + 1 == inside {
                    self.line(&format!("if {} == 1 {{", flag));
                    self.line(&format!("    {} = 0", flag));
                    for l in self.loops.last().cloned().unwrap_or_default() {
                        self.line(&format!("    {}", l));
                    }
                    self.line("    continue");
                    self.line("}");
                    self.line(&format!("if {} == 2 {{", flag));
                    self.line("    break");
                    self.line("}");
                } else {
                    self.line(&format!("if {} != 0 {{", flag));
                    self.line("    break");
                    self.line("}");
                }
                break;
            }
        }
        let after = self.post.split_off(mark);
        match s {
            _ if after.is_empty() => {}
            Stmt::Expr(_) | Stmt::Decl(_) => after.iter().for_each(|l| self.line(l)),
            Stmt::Return(_) => {}
            other => self.unsupported(other.span(), "`x++` inside the test of this statement"),
        }
    }

    fn stmt_inner(&mut self, s: &Stmt) {
        match s {
            Stmt::Decl(Decl::Var(v)) => self.var_decl(v, false),
            Stmt::Return(r) => {
                let v = match &r.arg {
                    Some(e) => self.expr(e).0,
                    None => "nil".into(),
                };
                self.line(&format!("return {}", v));
            }
            Stmt::Throw(t) => {
                self.thrown = matches!(t.arg.unwrap_parens(), Expr::New(_) | Expr::Call(_));
                let v = self.expr(&t.arg).0;
                self.thrown = false;
                self.line(&format!("throw {}", v));
            }
            Stmt::If(i) => {
                let test = self.cond(&i.test);
                self.line(&format!("if {} {{", test));
                self.block(&i.cons);
                let mut alt = i.alt.as_deref();
                while let Some(a) = alt {
                    if let Stmt::If(next) = a {
                        let at = self.out.len();
                        let test = self.cond(&next.test);
                        // (A test that needs lines of its own before it: an
                        // `if` inside the `else`.)
                        if self.out.len() != at {
                            self.out.truncate(at);
                            self.line("} else {");
                            self.depth += 1;
                            self.stmt(a);
                            self.depth -= 1;
                            break;
                        }
                        self.line(&format!("}} else if {} {{", test));
                        self.block(&next.cons);
                        alt = next.alt.as_deref();
                    } else {
                        self.line("} else {");
                        self.block(a);
                        alt = None;
                    }
                }
                self.line("}");
            }
            Stmt::Block(b) => self.stmts(&b.stmts),
            Stmt::Expr(e) => self.expr_stmt(&e.expr),
            Stmt::Switch(sw) => self.switch(sw),
            // `try { } catch (e) { } finally { }`: Damn's own.
            Stmt::Try(t) => {
                self.line("try {");
                self.depth += 1;
                self.stmts(&t.block.stmts);
                self.depth -= 1;
                if let Some(h) = &t.handler {
                    let name = match &h.param {
                        Some(Pat::Ident(i)) => escape_name(&i.id.sym),
                        None => {
                            self.fresh += 1;
                            format!("caught{}", self.fresh)
                        }
                        Some(other) => {
                            self.unsupported(other.span(), "a `catch` that takes its error apart");
                            "e".into()
                        }
                    };
                    self.line(&format!("}} catch {} {{", name));
                    self.depth += 1;
                    self.caught.push(name.clone());
                    self.stmts(&h.body.stmts);
                    self.caught.pop();
                    self.depth -= 1;
                } else {
                    // `try { } finally { }`: Damn's `try` has a `catch`, which
                    // passes the error on (after the `finally`).
                    self.fresh += 1;
                    let name = format!("caught{}", self.fresh);
                    self.line(&format!("}} catch {} {{", name));
                    self.line(&format!("    throw {}", name));
                }
                if let Some(f) = &t.finalizer {
                    self.line("} finally {");
                    self.depth += 1;
                    self.stmts(&f.stmts);
                    self.depth -= 1;
                }
                self.line("}");
            }
            Stmt::While(w) => {
                // A test that changes something runs at the top of each turn.
                let saved = std::mem::take(&mut self.out);
                let mark = self.post.len();
                self.depth += 1;
                let test = self.cond(&w.test);
                self.depth -= 1;
                let before = std::mem::replace(&mut self.out, saved);
                // `while (len--)`: the test sees the old value, then it changes.
                let after = self.post.split_off(mark);
                if before.is_empty() && after.is_empty() {
                    self.line(&format!("while {} {{", test));
                } else {
                    self.line("while true {");
                    self.out.push_str(&before);
                    if after.is_empty() {
                        self.line(&format!("    if !{} {{", wrap(&test)));
                    } else {
                        self.fresh += 1;
                        let t = format!("test{}", self.fresh);
                        self.line(&format!("    var {}: Bool = {}", t, test));
                        self.depth += 1;
                        after.iter().for_each(|l| self.line(l));
                        self.depth -= 1;
                        self.line(&format!("    if !{} {{", t));
                    }
                    self.line("        break");
                    self.line("    }");
                }
                self.loops.push(Vec::new());
                self.block(&w.body);
                self.loops.pop();
                self.line("}");
            }
            // `do { body } while (test)`: the test at the top of every turn but
            // the first, so a `continue` goes to it as JavaScript's does.
            Stmt::DoWhile(w) => {
                self.fresh += 1;
                let first = format!("first{}", self.fresh);
                self.line(&format!("var {}: Bool = true", first));
                self.line("while true {");
                self.line(&format!("    if !{} {{", first));
                let saved = std::mem::take(&mut self.out);
                let mark = self.post.len();
                self.depth += 2;
                let test = self.cond(&w.test);
                let before = std::mem::replace(&mut self.out, saved);
                self.out.push_str(&before);
                let after = self.post.split_off(mark);
                if after.is_empty() {
                    self.line(&format!("if !{} {{", wrap(&test)));
                } else {
                    self.fresh += 1;
                    let t = format!("test{}", self.fresh);
                    self.line(&format!("var {}: Bool = {}", t, test));
                    after.iter().for_each(|l| self.line(l));
                    self.line(&format!("if !{} {{", t));
                }
                self.line("    break");
                self.line("}");
                self.depth -= 2;
                self.line("    }");
                self.line(&format!("    {} = false", first));
                self.loops.push(Vec::new());
                self.block(&w.body);
                self.loops.pop();
                self.line("}");
            }
            // `for (init; test; update) body`: init, then a `while` that runs
            // the update at the end of the body and before each `continue`.
            Stmt::For(f) => {
                match &f.init {
                    Some(VarDeclOrExpr::VarDecl(v)) => self.var_decl(v, false),
                    Some(VarDeclOrExpr::Expr(e)) => match &**e {
                        Expr::Seq(q) => q.exprs.iter().for_each(|e| self.expr_stmt(e)),
                        e => self.expr_stmt(e),
                    },
                    None => {}
                }
                let mark = self.post.len();
                // `(end = s.indexOf('\n', start)) >= 0`: what the test changes
                // runs at the top of each turn, then the test.
                let saved = std::mem::take(&mut self.out);
                let depth = std::mem::replace(&mut self.depth, 0);
                let test = match &f.test {
                    Some(t) => self.cond(t),
                    None => "true".into(),
                };
                self.depth = depth;
                let before: Vec<String> = std::mem::replace(&mut self.out, saved).lines().map(str::to_string).collect();
                // `for (i = n; i-- !== 0;)`: the test sees the old value, then it changes.
                let after = self.post.split_off(mark);
                let (test, changes) = if after.is_empty() && before.is_empty() {
                    (test, Vec::new())
                } else {
                    self.fresh += 1;
                    let t = format!("test{}", self.fresh);
                    let mut lines = before;
                    lines.push(format!("var {}: Bool = {}", t, test));
                    lines.extend(after);
                    lines.push(format!("if !{} {{", t));
                    lines.push("    break".into());
                    lines.push("}".into());
                    ("true".to_string(), lines)
                };
                let update = match &f.update {
                    Some(u) => {
                        let saved = std::mem::take(&mut self.out);
                        let depth = std::mem::replace(&mut self.depth, 0);
                        self.expr_stmt(u);
                        self.depth = depth;
                        let code = std::mem::replace(&mut self.out, saved);
                        code.lines().map(str::to_string).collect()
                    }
                    None => Vec::new(),
                };
                self.line(&format!("while {} {{", test));
                self.depth += 1;
                changes.iter().for_each(|l| self.line(l));
                self.depth -= 1;
                self.loops.push(update.clone());
                self.block(&f.body);
                self.loops.pop();
                self.depth += 1;
                if !matches!(&*f.body, Stmt::Block(b) if b.stmts.last().is_some_and(|s| ends(s) || matches!(s, Stmt::Continue(_) | Stmt::Break(_)))) {
                    for l in &update {
                        self.line(l);
                    }
                }
                self.depth -= 1;
                self.line("}");
            }
            // `for (const x of xs)`: each item (each character of text);
            // `for (const k in o)`: each key (as text, a list's too).
            Stmt::ForOf(ForOfStmt { left, right, body, is_await: false, .. }) | Stmt::ForIn(ForInStmt { left, right, body, .. }) => {
                let of = matches!(s, Stmt::ForOf(_));
                // `[range, version, options = false]`: a name may have a default.
                let mut defaults: Vec<Option<Expr>> = Vec::new();
                let listed = matches!(left, ForHead::VarDecl(v) if v.decls.iter().any(|d| d.name.is_array()));
                let names: Option<Vec<Option<String>>> = match left {
                    ForHead::VarDecl(v) if v.decls.len() == 1 => match &v.decls[0].name {
                        Pat::Ident(i) => Some(vec![Some(i.id.sym.to_string())]),
                        Pat::Array(a) if of && a.elems.iter().all(|e| e.as_ref().is_none_or(|p| p.as_ident().is_some() || matches!(p, Pat::Assign(x) if x.left.as_ident().is_some()))) => {
                            defaults = a.elems.iter().map(|e| match e {
                                Some(Pat::Assign(x)) => Some((*x.right).clone()),
                                _ => None,
                            }).collect();
                            Some(a.elems.iter().map(|e| e.as_ref().map(|p| match p {
                                Pat::Assign(x) => x.left.as_ident().expect("checked").id.sym.to_string(),
                                p => p.as_ident().expect("checked").id.sym.to_string(),
                            })).collect())
                        }
                        _ => None,
                    },
                    ForHead::Pat(p) => p.as_ident().map(|i| vec![Some(i.id.sym.to_string())]),
                    _ => None,
                };
                let Some(names) = names else {
                    self.unsupported(left.span(), "this kind of loop variable");
                    return;
                };
                let (items, _) = self.expr(right);
                self.fresh += 1;
                let item = format!("item{}", self.fresh);
                let source = if of { format!("js.iterate({})", items) } else { format!("js.iterate(js.keys({}))", items) };
                self.line(&format!("for {} in {} {{", item, source));
                self.depth += 1;
                // Hoisted (a function's `var`s): set; else (a test's body) its own.
                let known = |p: &Self, n: &str| p.scopes.iter().chain(&p.params).any(|s| s.contains(n));
                for (k, n) in names.iter().enumerate() {
                    let Some(n) = n else { continue };
                    let value = if !listed { item.clone() } else { format!("js.get({}, {})", item, k) };
                    if known(self, n) {
                        self.line(&format!("{} = {}", escape_name(n), value));
                    } else {
                        self.line(&format!("var {}: Any = {}", escape_name(n), value));
                    }
                    // Its default, when the item has nothing there.
                    if let Some(Some(d)) = defaults.get(k) {
                        let d = self.expr(d).0;
                        self.line(&format!("if {} == nil {{", escape_name(n)));
                        self.line(&format!("    {} = {}", escape_name(n), d));
                        self.line("}");
                    }
                }
                self.depth -= 1;
                self.loops.push(Vec::new());
                self.block(body);
                self.loops.pop();
                self.line("}");
            }
            Stmt::Empty(_) => {}
            Stmt::Break(b) if b.label.is_none() => self.line("break"),
            Stmt::Continue(c) if c.label.is_none() && !self.loops.is_empty() => {
                for l in self.loops.last().cloned().unwrap_or_default() {
                    self.line(&l);
                }
                self.line("continue");
            }
            // `OUTER: for (...) {...}`: the loop, with a flag for its inner loops.
            Stmt::Labeled(l) if matches!(&*l.body, Stmt::For(_) | Stmt::ForOf(_) | Stmt::ForIn(_) | Stmt::While(_) | Stmt::DoWhile(_)) => {
                self.fresh += 1;
                let flag = format!("leave{}", self.fresh);
                self.line(&format!("var {}: Int = 0", flag));
                self.labels.push((l.label.sym.to_string(), flag, self.loops.len()));
                self.stmt(&l.body);
                self.labels.pop();
            }
            // `continue OUTER` and `break OUTER`: plain in the labeled loop
            // itself; from a loop inside it, the flag, and out of this loop.
            Stmt::Continue(ContinueStmt { label: Some(name), .. }) | Stmt::Break(BreakStmt { label: Some(name), .. })
                if self.labels.iter().any(|(n, _, _)| *n == *name.sym) =>
            {
                let (_, flag, at) = self.labels.iter().rev().find(|(n, _, _)| *n == *name.sym).cloned().expect("checked");
                let is_continue = matches!(s, Stmt::Continue(_));
                if at + 1 == self.loops.len() {
                    if is_continue {
                        for l in self.loops.last().cloned().unwrap_or_default() {
                            self.line(&l);
                        }
                        self.line("continue");
                    } else {
                        self.line("break");
                    }
                } else {
                    self.line(&format!("{} = {}", flag, if is_continue { 1 } else { 2 }));
                    self.line("break");
                }
            }
            other => self.unsupported(other.span(), statement_name(other)),
        }
    }

    /// `switch`: cases that share a body (no statements of their own) each
    /// get a copy of it; a body must end with `break`, `return` or `throw`.
    fn switch<'a>(&mut self, sw: &'a SwitchStmt) {
        // A case that isn't a literal (`case QRMaskPattern.PATTERN000:`),
        // which Damn's `switch` doesn't take: the same `if`s JavaScript
        // runs, `===` to each in turn, on the value worked out once.
        let literal = |t: &Expr| match t.unwrap_parens() {
            Expr::Lit(Lit::Str(_) | Lit::Num(_) | Lit::Bool(_)) => true,
            Expr::Unary(u) => u.op == UnaryOp::Minus && matches!(&*u.arg, Expr::Lit(Lit::Num(_))),
            _ => false,
        };
        if sw.cases.iter().filter_map(|c| c.test.as_deref()).any(|t| !literal(t)) {
            if let Some(chain) = switch_as_ifs(sw) {
                self.stmt(&chain);
                return;
            }
        }
        let (subject, kind) = self.expr(&sw.discriminant);
        self.line(&format!("switch {} {{", subject));
        self.depth += 1;
        let mut waiting: Vec<Option<&Expr>> = Vec::new();
        for (n, c) in sw.cases.iter().enumerate() {
            waiting.push(c.test.as_deref());
            if c.cons.is_empty() && n + 1 < sw.cases.len() {
                continue;
            }
            // `case 'pre': { ... break }`: the block's statements.
            let flat = |c: &'a SwitchCase| -> Vec<&'a Stmt> {
                match c.cons.as_slice() {
                    [Stmt::Block(b)] => b.stmts.iter().collect(),
                    cons => cons.iter().collect(),
                }
            };
            let stops = |body: &Vec<&Stmt>| body.last().is_some_and(|s| ends(s) || matches!(s, Stmt::Break(b) if b.label.is_none()) || matches!(s, Stmt::Continue(_)));
            // A case that falls through into the next (`/* fallthrough */`):
            // the next ones' statements too, up to one that stops.
            let mut body = flat(c);
            let mut next = n;
            while !stops(&body) && next + 1 < sw.cases.len() {
                next += 1;
                body.extend(flat(&sw.cases[next]));
            }
            let body: Vec<&Stmt> = match body.last() {
                Some(Stmt::Break(b)) if b.label.is_none() => body[..body.len() - 1].to_vec(),
                _ => body,
            };
            for test in waiting.drain(..) {
                match test {
                    Some(t) => {
                        // A number matches a number of the same kind: Float, as JavaScript's are.
                        let value = match (kind, t) {
                            (Kind::Num, Expr::Lit(Lit::Num(n))) if n.value.fract() == 0.0 && n.value.abs() < 1e15 => format!("{}.0", n.value as i64),
                            _ => self.expr(t).0,
                        };
                        self.line(&format!("case {} then {{", value));
                    }
                    None => self.line("else {"),
                }
                self.depth += 1;
                for s in &body {
                    self.stmt(s);
                }
                self.depth -= 1;
                self.line("}");
            }
        }
        // Without `default`, another value does nothing (Damn wants it said).
        if sw.cases.iter().all(|c| c.test.is_some()) {
            self.line("else {");
            self.line("}");
        }
        self.depth -= 1;
        self.line("}");
    }

    fn expr_stmt(&mut self, e: &Expr) {
        // In the tests, an assertion anywhere (in a loop, an `if`): an `expect`.
        if self.lib.is_some() {
            let named = self.named_assertion(e);
            if let Some(check) = expectation(e).or_else(|| assertion(named.as_ref().unwrap_or(e))) {
                self.expectation(check);
                return;
            }
            // Another of assert's checks (chai's `assert.isObject`): the test
            // is left out, not ported as a method of nothing.
            if let Expr::Call(CallExpr { callee: Callee::Expr(f), span, .. }) = e {
                if let Expr::Member(m) = &**f {
                    if let (Expr::Ident(o), MemberProp::Ident(p)) = (&*m.obj, &m.prop) {
                        if &*o.sym == "assert" && self.is_global(&m.obj, "assert") {
                            self.unsupported(*span, &format!("the check `assert.{}`", p.sym));
                            return;
                        }
                    }
                }
            }
        }
        if matches!(e, Expr::Call(CallExpr { callee: Callee::Expr(f), .. }) if matches!(&**f, Expr::Ident(i) if &*i.sym == SETTLE_TIMERS)) {
            self.line("let _ = timer.settle()");
            return;
        }
        match e {
            Expr::Seq(q) => q.exprs.iter().for_each(|e| self.expr_stmt(e)),
            Expr::Assign(a) if LogicalAssigns::as_if(a).is_some() => {
                let (stmt, _) = LogicalAssigns::as_if(a).expect("checked");
                self.stmt(&stmt);
            }
            // `[a, b] = f()`: the list once, then each name from it.
            Expr::Assign(AssignExpr { left: AssignTarget::Pat(AssignTargetPat::Array(arr)), op: AssignOp::Assign, right, span })
                if arr.elems.iter().all(|e| e.as_ref().is_none_or(|p| p.as_ident().is_some())) =>
            {
                let (v, _) = self.expr(right);
                self.fresh += 1;
                let t = format!("parts{}", self.fresh);
                self.line(&format!("var {}: Any = {}", t, v));
                if let Some(scope) = self.scopes.last_mut() {
                    scope.insert(t.clone());
                }
                for (k, e) in arr.elems.iter().enumerate() {
                    let Some(p) = e else { continue };
                    let name = p.as_ident().expect("checked");
                    let read = Expr::Member(MemberExpr {
                        span: *span,
                        obj: Box::new(Expr::Ident(Ident::new_no_ctxt(t.as_str().into(), *span))),
                        prop: MemberProp::Computed(ComputedPropName { span: *span, expr: Box::new(Expr::Lit(Lit::Num(Number { span: *span, value: k as f64, raw: None }))) }),
                    });
                    let assign = Expr::Assign(AssignExpr { span: *span, op: AssignOp::Assign, left: AssignTarget::Simple(SimpleAssignTarget::Ident(name.clone())), right: Box::new(read) });
                    self.expr_stmt(&assign);
                }
            }
            Expr::Assign(a) => {
                if let AssignTarget::Simple(SimpleAssignTarget::Member(m)) = &a.left {
                    self.member_assign(m, a);
                    return;
                }
                let target = match &a.left {
                    AssignTarget::Simple(SimpleAssignTarget::Ident(i)) => {
                        let v = if a.op == AssignOp::Assign { Some(&*a.right) } else { None };
                        self.remember_match(&i.id.sym, v);
                        escape_name(&i.id.sym)
                    }
                    other => {
                        self.unsupported(other.span(), "this assignment");
                        return;
                    }
                };
                let value = self.expr(&a.right).0;
                let value = self.compound(a, &target, value);
                self.line(&format!("{} = {}", target, value));
            }
            // `this.major++`: `this.major -= -1`, a number's change (never text's).
            Expr::Update(u) if matches!(&*u.arg, Expr::Member(_)) => {
                let change = member_change(u);
                self.expr_stmt(&change);
            }
            Expr::Update(u) => {
                let Expr::Ident(i) = &*u.arg else {
                    self.unsupported(u.span, "`++` or `--` on something other than a name");
                    return;
                };
                let n = escape_name(&i.sym);
                self.remember_match(&i.sym, None);
                let op = if u.op == UpdateOp::PlusPlus { "+" } else { "-" };
                self.line(&format!("{} = {} {} 1", n, n, op));
            }
            other => {
                let v = self.expr(other).0;
                // A method chosen as it runs, as a statement: no brackets.
                let v = match v.strip_prefix("(if ").and_then(|r| r.strip_suffix(')')) {
                    Some(inner) if balanced(inner) => format!("if {}", inner),
                    _ => v,
                };
                self.line(&v);
            }
        }
    }

    /// `f()?.x`: what `?.` tests, worked out once into a name first, when
    /// it calls something (inner `?.`s first: `m.get(k)?.at(-1)?.code`).
    fn lower_optional(&mut self, o: &OptChainExpr) -> OptChainExpr {
        let mut o = o.clone();
        let optional = o.optional;
        let is_call = matches!(&*o.base, OptChainBase::Call(_));
        let target: &mut Box<Expr> = match &mut *o.base {
            OptChainBase::Member(m) => &mut m.obj,
            OptChainBase::Call(c) => &mut c.callee,
        };
        if let Expr::OptChain(inner) = &**target {
            let inner = self.lower_optional(inner);
            *target = Box::new(Expr::OptChain(inner));
        }
        // A method's `this` stays with it: `a.b?.()` isn't split.
        let is_method = is_call && matches!(&**target, Expr::Member(_));
        if optional && !pure(target) && !is_method {
            let (v, _) = self.expr(target);
            self.fresh += 1;
            let t = format!("tested{}", self.fresh);
            self.line(&format!("var {}: Any = {}", t, v));
            let span = target.span();
            *target = Box::new(Expr::Ident(Ident::new_no_ctxt(t.as_str().into(), span)));
            // A name of this scope (so it's read as itself).
            if let Some(scope) = self.scopes.last_mut() {
                scope.insert(t);
            }
        }
        o
    }

    /// `x op= v`: the new value of x.
    fn compound(&mut self, a: &AssignExpr, target: &str, value: String) -> String {
        let bit = |op: &str| format!("js.bit({}, {}, {})", target, quote(op), value);
        match a.op {
            AssignOp::Assign => value,
            AssignOp::AddAssign => format!("js.add({}, {})", target, value),
            AssignOp::SubAssign => format!("js.sub({}, {})", target, value),
            AssignOp::MulAssign => format!("js.mul({}, {})", target, value),
            AssignOp::DivAssign => format!("js.div({}, {})", target, value),
            AssignOp::ModAssign => format!("js.mod({}, {})", target, value),
            AssignOp::BitOrAssign => bit("|"),
            AssignOp::BitAndAssign => bit("&"),
            AssignOp::BitXorAssign => bit("^"),
            AssignOp::LShiftAssign => bit("<<"),
            AssignOp::RShiftAssign => bit(">>"),
            AssignOp::ZeroFillRShiftAssign => bit(">>>"),
            _ => {
                self.unsupported(a.span, "this kind of assignment");
                value
            }
        }
    }

    /// `o.k = v`, `o[k] = v` (a list grows to take it), `list.length = n`.
    fn member_assign(&mut self, m: &MemberExpr, a: &AssignExpr) {
        // (A function set on `this` in a constructor keeps that object as
        // its `this`: it's called as its method, `this.parse(...)`.)
        if self.this_scope && matches!(&*m.obj, Expr::This(_)) && matches!(&*a.right, Expr::Fn(_)) && a.op == AssignOp::Assign {
            self.own_method = true;
        }
        // `re.lastIndex = i`, for a regular expression with `g` or `y`.
        if let (Some(state), MemberProp::Ident(p)) = (self.regex_state(&m.obj), &m.prop) {
            if &*p.sym == "lastIndex" {
                let current = format!("js.get({}, \"lastIndex\")", state);
                let value = self.expr(&a.right).0;
                let value = self.compound(a, &current, value);
                self.line(&format!("js.set({}, \"lastIndex\", {})", state, value));
                return;
            }
        }
        // `r.f = v`, where a class has the setter `f`: its setter when r is
        // of that class, else r's field.
        if let MemberProp::Ident(p) = &m.prop {
            let candidates = self.method_candidates(&format!("__set_{}", p.sym));
            if !candidates.is_empty() {
                let target = if pure(&m.obj) {
                    self.expr(&m.obj).0
                } else {
                    let v = self.expr(&m.obj).0;
                    self.fresh += 1;
                    let t = format!("target{}", self.fresh);
                    self.line(&format!("var {}: Any = {}", t, v));
                    t
                };
                let current = if a.op == AssignOp::Assign { String::new() } else { self.expr(&Expr::Member(m.clone())).0 };
                let value = self.expr(&a.right).0;
                let value = self.compound(a, &current, value);
                self.fresh += 1;
                let v = format!("value{}", self.fresh);
                self.line(&format!("var {}: Any = {}", v, value));
                let mut set = format!("{}[{}] = {}", wrap(&target), quote(&p.sym), v);
                for (class, f, _) in candidates.into_iter().rev() {
                    set = format!("if js.instanceOf({}, {}) {{ {}({}, {}) }} else {{ {} }}", target, quote(&class), f, target, v, set);
                }
                self.line(&set);
                return;
            }
        }
        let obj = self.expr(&m.obj).0;
        // (Another module's value, `PATTERNS.label = 'SQL'`: maybe a list.)
        let theirs = matches!((&*m.obj, &m.prop), (Expr::Ident(i), MemberProp::Ident(p)) if &*p.sym != "length" && (self.picked_values.contains_key(&*i.sym) || self.imports.contains_key(&*i.sym)));
        if theirs || ArrayFields::holds(&m.obj, &m.prop) {
            let key = quote(&string_key(&m.prop).expect("an identifier"));
            let current = format!("js.get({}, {})", obj, key);
            let value = self.expr(&a.right).0;
            let value = self.compound(a, &current, value);
            self.line(&format!("js.set({}, {}, {})", obj, key, value));
            return;
        }
        match &m.prop {
            MemberProp::Ident(p) if &*p.sym == "length" && a.op == AssignOp::Assign => {
                let value = self.expr(&a.right).0;
                self.line(&format!("js.setLength({}, {})", obj, value));
            }
            MemberProp::Ident(_) | MemberProp::Computed(_) if string_key(&m.prop).is_some() => {
                let target = format!("{}[{}]", wrap(&obj), quote(&string_key(&m.prop).expect("checked")));
                let value = self.expr(&a.right).0;
                let value = self.compound(a, &target, value);
                self.line(&format!("{} = {}", target, value));
            }
            MemberProp::Computed(c) => {
                if a.op != AssignOp::Assign && !(pure(&m.obj) && pure(&c.expr)) {
                    self.unsupported(a.span, "`op=` on an element whose place calls or changes something");
                }
                let mut key = self.expr(&c.expr).0;
                // `array[index] = ++index`: JavaScript finds the place before
                // the value changes what it's made of.
                if changes_something(&a.right) && !matches!(&*c.expr, Expr::Lit(_)) {
                    self.fresh += 1;
                    let place = format!("key{}", self.fresh);
                    self.line(&format!("var {}: Any = {}", place, key));
                    key = place;
                }
                let value = self.expr(&a.right).0;
                let current = format!("js.get({}, {})", obj, key);
                let value = self.compound(a, &current, value);
                self.line(&format!("js.set({}, {}, {})", obj, key, value));
            }
            _ => self.unsupported(a.span, "this assignment"),
        }
    }

    // ---------- expressions

    /// A condition: a `Bool` (JavaScript's truthiness for anything else).
    fn cond(&mut self, e: &Expr) -> String {
        match e {
            Expr::Bin(b) if matches!(b.op, BinaryOp::LogicalAnd | BinaryOp::LogicalOr) => {
                let l = self.cond(&b.left);
                self.branch += 1;
                let r = self.cond(&b.right);
                self.branch -= 1;
                format!("{} {} {}", wrap(&l), if b.op == BinaryOp::LogicalAnd { "&&" } else { "||" }, wrap(&r))
            }
            Expr::Unary(u) if u.op == UnaryOp::Bang => format!("!{}", wrap(&self.cond(&u.arg))),
            Expr::Paren(p) => self.cond(&p.expr),
            _ => {
                let (t, k) = self.expr(e);
                if k == Kind::Bool {
                    t
                } else {
                    format!("js.truthy({})", t)
                }
            }
        }
    }

    /// A function called where it's written: for what an expression does on
    /// the way to its value, in a place where a statement before it would
    /// come too early (one side of `||`, a part of a longer expression).
    fn in_place(&mut self, write: impl FnOnce(&mut Self) -> String) -> String {
        let saved = (std::mem::take(&mut self.post), std::mem::replace(&mut self.branch, 0), std::mem::take(&mut self.out));
        self.depth += 1;
        let mut value = write(self);
        let post = std::mem::take(&mut self.post);
        if !post.is_empty() {
            // `n++` gives the old value: kept, then changed.
            self.fresh += 1;
            let kept = format!("kept{}", self.fresh);
            self.line(&format!("let {}: Any = {}", kept, value));
            for change in post {
                self.line(&change);
            }
            value = kept;
        }
        self.line(&format!("return {}", value));
        self.depth -= 1;
        let body = std::mem::replace(&mut self.out, saved.2);
        (self.post, self.branch) = (saved.0, saved.1);
        format!("js.invoke(() -> {{\n{}{}}}, [])", body, "    ".repeat(self.depth))
    }

    fn expr(&mut self, e: &Expr) -> (String, Kind) {
        match e {
            Expr::Lit(l) => self.lit(l),
            Expr::Ident(i) if !self.rows.contains(&*i.sym) && self.lookup(&i.sym).is_some() => {
                let (e, vis) = self.lookup(&i.sym).expect("checked");
                let saved = std::mem::replace(&mut self.visible, vis);
                let r = self.expr(&e);
                self.visible = saved;
                r
            }
            Expr::This(t) => {
                if !self.this_scope {
                    self.unsupported(t.span, "`this` outside a constructor or method");
                }
                ("this_".into(), Kind::Any)
            }
            // `a || (b = c)`, `t && n++`: what happens only on one side, or in
            // its place among the rest, is a function called there.
            Expr::Assign(_) | Expr::Update(_) if self.branch > 0 => (self.in_place(|p| p.expr(e).0), Kind::Any),
            // `(a, b, c)`: each in its turn, and the last one's value.
            Expr::Seq(q) if !q.exprs.is_empty() => {
                let text = self.in_place(|p| {
                    let (last, first) = q.exprs.split_last().expect("checked");
                    for e in first {
                        p.expr_stmt(e);
                        for change in std::mem::take(&mut p.post) {
                            p.line(&change);
                        }
                    }
                    p.expr(last).0
                });
                (text, Kind::Any)
            }
            // `xs[i++] = v` as a value: v, kept, then given to the place.
            Expr::Assign(a) if a.op == AssignOp::Assign && matches!(&a.left, AssignTarget::Simple(SimpleAssignTarget::Member(m)) if !pure(&Expr::Member(m.clone()))) && !changes_something(&a.right) => {
                self.fresh += 1;
                let held = format!("held{}", self.fresh);
                let value = self.expr(&a.right).0;
                self.line(&format!("var {}: Any = {}", held, value));
                if let Some(s) = self.scopes.last_mut() {
                    s.insert(held.clone());
                }
                let mut kept = a.clone();
                kept.right = Box::new(Expr::Ident(Ident::new_no_ctxt(held.as_str().into(), a.span)));
                self.expr_stmt(&Expr::Assign(kept));
                (held, Kind::Any)
            }
            Expr::Assign(a) => {
                self.expr_stmt(e);
                match &a.left {
                    AssignTarget::Simple(SimpleAssignTarget::Ident(i)) => (escape_name(&i.id.sym), Kind::Any),
                    AssignTarget::Simple(SimpleAssignTarget::Member(m)) if pure(&Expr::Member(m.clone())) => self.member(m),
                    _ => {
                        self.unsupported(a.span, "using the value of this assignment");
                        ("nil".into(), Kind::Any)
                    }
                }
            }
            // `xs[i]++` as a value: the change first (`++xs[i]` is the new value),
            // or the old value kept, then the change.
            Expr::Update(u) if matches!(&*u.arg, Expr::Member(_)) && self.branch == 0 => {
                let change = member_change(u);
                if u.prefix {
                    self.expr_stmt(&change);
                    return (self.expr(&u.arg).0, Kind::Any);
                }
                self.fresh += 1;
                let old = format!("old{}", self.fresh);
                let value = self.expr(&u.arg).0;
                self.line(&format!("var {}: Any = js.number({})", old, value));
                self.expr_stmt(&change);
                (old, Kind::Any)
            }
            Expr::Update(u) => {
                let Expr::Ident(i) = &*u.arg else {
                    self.unsupported(u.span, "`++` or `--` on something other than a name");
                    return ("nil".into(), Kind::Any);
                };
                let n = escape_name(&i.sym);
                let change = format!("{} = {} {} 1", n, n, if u.op == UpdateOp::PlusPlus { "+" } else { "-" });
                if u.prefix {
                    self.line(&change);
                    (n, Kind::Any)
                } else {
                    // Its old value is used: the variable changes after the statement.
                    self.post.push(change);
                    (n, Kind::Any)
                }
            }
            Expr::Ident(i) => match &*i.sym {
                // Another module's function that reads `arguments`, as a
                // value: one that gives it them.
                n if self.imports.get(n).is_some_and(|imp| imp.lib.variadic.contains(&imp.lib.name) && !imp.lib.classes.contains_key(&imp.lib.name)) && !self.scopes.iter().chain(&self.params).any(|s| s.contains(n)) => {
                    let imp = &self.imports[n];
                    (format!("({})", calling(&format!("{}.{}", imp.alias, imp.lib.name), imp.lib.arity.get(&imp.lib.name).copied().unwrap_or(0), true)), Kind::Any)
                }
                n if self.unavailable.contains(n) && !self.scopes.iter().chain(&self.params).any(|s| s.contains(n)) => {
                    self.unsupported(i.span, &format!("`{}`, which comes from something that isn't ported", n));
                    ("nil".into(), Kind::Any)
                }
                "undefined" => ("nil".into(), Kind::Any),
                n if self.picked_values.contains_key(n) && !self.scopes.iter().chain(&self.params).any(|s| s.contains(n)) => (self.picked_values[n].clone(), Kind::Any),
                "arguments" => ("arguments_".into(), Kind::Any),
                "NaN" => ("js.number(\"NaN\")".into(), Kind::Num),
                "Infinity" => ("js.number(\"Infinity\")".into(), Kind::Num),
                // A named regular expression passed on: a value of its own.
                n if self.regexes.contains_key(n) && !self.scopes.iter().chain(&self.params).any(|s| s.contains(n)) => {
                    let (exp, flags) = self.regexes[n].clone();
                    (format!("js.regex({}, {})", quote(&exp), quote(&flags)), Kind::Any)
                }
                // A module of several things, as one value: a record of them.
                n if self.imports.get(n).is_some_and(|i| i.lib.name.is_empty()) => {
                    let i = &self.imports[n];
                    (module_record(&i.alias, &i.lib), Kind::Any)
                }
                n if self.imports.contains_key(n) => {
                    let i = &self.imports[n];
                    (format!("{}.{}", i.alias, i.lib.name), Kind::Any)
                }
                // A class taken from another module, as a value (`Parser =
                // _Parser`): a function that makes one, which `new` of the
                // value calls.
                n if self.picked.get(n).is_some_and(|(_, lib, f)| lib.classes.contains_key(f) && lib.arity.contains_key(&format!("{}_new", f)) && !lib.variadic.contains(&format!("{}_new", f)))
                    && !self.scopes.iter().chain(&self.params).any(|s| s.contains(n)) =>
                {
                    let (alias, lib, f) = self.picked[n].clone();
                    let k = lib.arity[&format!("{}_new", f)];
                    let names: Vec<String> = (0..k).map(|i| format!("a{}", i)).collect();
                    let typed: Vec<String> = names.iter().map(|a| format!("{}: Any", a)).collect();
                    (format!("(({}) -> {{ return {}.{}_new({}) }})", typed.join(", "), alias, f, names.join(", ")), Kind::Any)
                }
                // A function taken from another module, as a value (`marked.getDefaults
                // = _getDefaults`): a function that calls it.
                n if self.picked.get(n).is_some_and(|(_, lib, f)| lib.arity.contains_key(f) && !lib.classes.contains_key(f)) && !self.scopes.iter().chain(&self.params).any(|s| s.contains(n)) => {
                    let (alias, lib, f) = self.picked[n].clone();
                    (format!("({})", calling(&format!("{}.{}", alias, f), lib.arity[&f], lib.variadic.contains(&f))), Kind::Any)
                }
                // A function of the package used as a value: a lambda that calls it.
                n if self.arity.contains_key(&escape_name(n)) && !self.scopes.iter().chain(&self.params).any(|s| s.contains(n)) => (self.callback(e, 0), Kind::Any),
                // `xs.filter(Boolean)`, `.map(String)`, `.map(Number)`: the conversion.
                n @ ("Boolean" | "String" | "Number") if !self.scopes.iter().chain(&self.params).any(|s| s.contains(n)) && !self.values.contains(n) => {
                    let f = match n {
                        "Boolean" => "js.truthy(x)",
                        "String" => "js.str(x)",
                        _ => "js.number(x)",
                    };
                    (format!("((x: Any, unused1: Any, unused2: Any) -> {})", f), Kind::Any)
                }
                // A browser's own globals (`typeof window !== 'undefined'` says
                // they aren't there, as on Node): undefined.
                n @ ("window" | "self" | "document" | "navigator") if !self.scopes.iter().chain(&self.params).any(|s| s.contains(n)) && !self.values.contains(n) && !self.module_vars.contains(&escape_name(n)) => ("nil".into(), Kind::Any),
                // JavaScript's own objects used as values (`Reflect`, `String`, `Symbol`...).
                n if JS_GLOBALS.contains(&n) && !self.scopes.iter().chain(&self.params).any(|s| s.contains(n)) && !self.values.contains(n) && !self.module_vars.contains(&escape_name(n)) => {
                    self.unsupported(i.span, &format!("`{}` as a value", n));
                    ("nil".into(), Kind::Any)
                }
                n => (escape_name(n), Kind::Any),
            },
            Expr::Paren(p) => {
                let (t, k) = self.expr(&p.expr);
                (format!("({})", t), k)
            }
            Expr::Unary(u) => self.unary(u),
            Expr::Bin(b) => self.binary(b),
            Expr::Cond(c) => {
                let test = self.cond(&c.test);
                self.branch += 1;
                let (a, ka) = self.expr(&c.cons);
                let (b, kb) = self.expr(&c.alt);
                self.branch -= 1;
                (format!("if {} {{ {} }} else {{ {} }}", test, a, b), if ka == kb { ka } else { Kind::Any })
            }
            Expr::Call(c) => self.call(c),
            // String.raw`\d+${x}`: the text as written (backslashes kept), and the values.
            Expr::TaggedTpl(t)
                if matches!(&*t.tag, Expr::Member(m) if matches!(&*m.obj, Expr::Ident(o) if &*o.sym == "String") && matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "raw")) =>
            {
                let mut parts = Vec::new();
                for (i, q) in t.tpl.quasis.iter().enumerate() {
                    let text = q.raw.to_string();
                    if !text.is_empty() || (parts.is_empty() && t.tpl.exprs.is_empty()) {
                        parts.push(quote(&text));
                    }
                    if let Some(e) = t.tpl.exprs.get(i) {
                        let (v, _) = self.expr(e);
                        parts.push(format!("js.str({})", v));
                    }
                }
                (if parts.len() == 1 { parts.remove(0) } else { format!("({})", parts.join(" + ")) }, Kind::Str)
            }
            // `${a} and ${b}`: each value as JavaScript writes it (String(x)), joined.
            Expr::Tpl(t) => {
                let mut parts = Vec::new();
                for (i, q) in t.quasis.iter().enumerate() {
                    let Some(text) = &q.cooked else {
                        self.unsupported(q.span, "a template string with a bad escape");
                        continue;
                    };
                    let text = text.to_atom_lossy().to_string();
                    if !text.is_empty() || (parts.is_empty() && t.exprs.is_empty()) {
                        parts.push(quote(&text));
                    }
                    if let Some(e) = t.exprs.get(i) {
                        let (v, _) = self.expr(e);
                        parts.push(self.text_of(v, pure(e)));
                    }
                }
                (if parts.len() == 1 { parts.remove(0) } else { format!("({})", parts.join(" + ")) }, Kind::Str)
            }
            // `a?.b`, `a?.m(x)`: nothing (undefined) when `a` is null or undefined.
            Expr::OptChain(o) => {
                // `stack.pop()?.code`: the call runs once, into a name, first
                // (not inside `?:`, `||` or `&&`, where it might not run).
                let lowered;
                let o = if self.branch == 0 {
                    lowered = self.lower_optional(o);
                    &lowered
                } else {
                    o
                };
                let mut tests = Vec::new();
                let plain = without_optional(o, &mut tests);
                if !tests.iter().all(pure) {
                    self.unsupported(o.span, "`?.` after something that calls a function");
                }
                self.branch += 1;
                let guard: Vec<String> = tests.iter().map(|t| format!("js.nullish({})", self.expr(t).0)).collect();
                let (v, _) = self.expr(&plain);
                self.branch -= 1;
                (format!("if {} {{ nil }} else {{ {} }}", guard.join(" || "), v), Kind::Any)
            }
            Expr::New(n) => self.new_expr(n),
            // `Object.prototype.toString` as a value (not called): a function, as in
            // JavaScript; called on nothing, it names a plain object.
            Expr::Member(_) if proto_method(e, "Object") == Some("toString") => ("(() -> \"[object Object]\")".into(), Kind::Any),
            // `o === Object.prototype` (a guard against prototype pollution): a
            // port's records are never one of these, so a value nothing equals.
            Expr::Member(m)
                if matches!((&*m.obj, &m.prop), (Expr::Ident(o), MemberProp::Ident(p)) if &*p.sym == "prototype" && JS_GLOBALS.contains(&&*o.sym)) =>
            {
                let Expr::Ident(o) = &*m.obj else { unreachable!() };
                (quote(&format!("\u{0}{}.prototype", o.sym)), Kind::Any)
            }
            Expr::Member(m) if self.is_global(&m.obj, "process") => {
                // `process.env` on its own (`process.env && ...`): something, not nothing.
                // Its variables are `env.get`, below.
                if matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "env") {
                    return ("{}".into(), Kind::Any);
                }
                if matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "argv") {
                    return ("[\"damn\", \"program\", ...env.args()]".into(), Kind::Any);
                }
                // `process.stdout.isTTY`: whether colours show.
                if matches!(&m.prop, MemberProp::Ident(p) if matches!(&*p.sym, "stdout" | "stderr")) {
                    return ("{\"isTTY\": env.terminal()}".into(), Kind::Any);
                }
                self.unsupported(m.span, "`process` other than `process.env`");
                ("nil".into(), Kind::Any)
            }
            Expr::Member(m) if matches!(&*m.obj, Expr::Member(inner) if self.is_global(&inner.obj, "process") && matches!(&inner.prop, MemberProp::Ident(p) if &*p.sym == "env")) => {
                let key = match &m.prop {
                    MemberProp::Ident(p) => quote(&p.sym),
                    MemberProp::Computed(c) => format!("js.str({})", self.expr(&c.expr).0),
                    MemberProp::PrivateName(_) => "\"\"".into(),
                };
                (format!("env.get({})", key), Kind::Any)
            }
            // `map.keys().next().value`: the first key (nil when there's none).
            Expr::Member(m) if first_of_iterator(m).is_some() => {
                let (of, which) = first_of_iterator(m).expect("checked");
                let target = self.expr(of).0;
                (format!("js.get(js.method({}, {}, []), 0)", target, quote(which)), Kind::Any)
            }
            // `r.range`, where a class has the getter `range`: its getter when r
            // is of that class, else r's field.
            Expr::Member(m) if matches!(&m.prop, MemberProp::Ident(p) if !self.method_candidates(&format!("__get_{}", p.sym)).is_empty()) => {
                let MemberProp::Ident(p) = &m.prop else { unreachable!("checked") };
                let candidates = self.method_candidates(&format!("__get_{}", p.sym));
                // (Something worked out where a line before it would run too
                // early, as inside `?:`: a function of it.)
                let inline = (!pure(&m.obj) && self.branch > 0).then(|| self.expr(&m.obj).0);
                let target = if inline.is_some() {
                    "of".to_string()
                } else if pure(&m.obj) {
                    self.expr(&m.obj).0
                } else {
                    let v = self.expr(&m.obj).0;
                    self.fresh += 1;
                    let t = format!("target{}", self.fresh);
                    self.line(&format!("var {}: Any = {}", t, v));
                    t
                };
                let mut read = format!("js.get({}, {})", target, quote(&p.sym));
                for (class, f, _) in candidates.into_iter().rev() {
                    read = format!("if js.instanceOf({}, {}) {{ {}({}) }} else {{ {} }}", target, quote(&class), f, target, read);
                }
                if let Some(of) = inline {
                    return (format!("js.invoke((of: Any) -> {{ return {} }}, [{}])", read, of), Kind::Any);
                }
                // In brackets: a value inside others (`expect (if ...) == 1`).
                (format!("({})", read), Kind::Any)
            }
            Expr::Member(m) => self.member(m),
            Expr::Array(a) => {
                let mut items = Vec::new();
                for x in a.elems.iter() {
                    match x {
                        Some(ExprOrSpread { spread: None, expr }) => items.push(self.expr(expr).0),
                        // `[...map.values()]`, `[...text]`: the items of anything iterable.
                        Some(ExprOrSpread { spread: Some(_), expr }) => {
                            let v = self.expr(expr).0;
                            items.push(format!("...js.arrayFrom({}, nil)", v));
                        }
                        _ => self.unsupported(a.span, "a hole in an array"),
                    }
                }
                (format!("[{}]", items.join(", ")), Kind::Any)
            }
            Expr::Object(o) => self.object(o),
            // `await f(x)` of an async function; of anything else, its value.
            Expr::Await(a) => {
                let (value, kind) = self.expr(&a.arg);
                let names = self.async_names();
                let whole = value.ends_with(')') && value.find('(').is_some_and(|at| names.contains(&value[..at]) && balanced(&value[at + 1..value.len() - 1]));
                if whole { (format!("await {}", value), Kind::Any) } else { (value, kind) }
            }
            // (`async` ones aren't ported: `callback` would hand them back.)
            Expr::Arrow(a) if a.is_async || a.is_generator => {
                self.unsupported(a.span, "an async function");
                ("nil".into(), Kind::Any)
            }
            Expr::Fn(f) if f.function.is_async || f.function.is_generator => {
                self.unsupported(f.function.span, "an async function");
                ("nil".into(), Kind::Any)
            }
            Expr::Fn(_) | Expr::Arrow(_) => (self.callback(e, 0), Kind::Any),
            other => {
                self.unsupported(other.span(), expression_name(other));
                ("nil".into(), Kind::Any)
            }
        }
    }

    fn lit(&mut self, l: &Lit) -> (String, Kind) {
        match l {
            Lit::Num(n) => (number_text(n.value, n.raw.as_deref()), Kind::Num),
            Lit::Str(s) => (quote(&s.value.to_atom_lossy()), Kind::Str),
            Lit::Bool(b) => (b.value.to_string(), Kind::Bool),
            // `null` and `undefined` are different values in JavaScript.
            Lit::Null(_) => ("js.nullValue()".into(), Kind::Any),
            // A regular expression kept or passed as a value: its methods run on it.
            Lit::Regex(r) => (format!("js.regex({}, {})", quote(&r.exp), quote(&r.flags)), Kind::Any),
            other => {
                self.unsupported(other.span(), "this literal (a regular expression only works with `.exec` or `.test`)");
                ("nil".into(), Kind::Any)
            }
        }
    }

    fn unary(&mut self, u: &UnaryExpr) -> (String, Kind) {
        match u.op {
            UnaryOp::Bang => (format!("!{}", wrap(&self.cond(&u.arg))), Kind::Bool),
            // `typeof process === 'object'`: a port runs as it does on Node, where
            // `process` is there and a browser's `window` and `document` aren't.
            UnaryOp::TypeOf if self.is_global(&u.arg, "process") || self.is_global(&u.arg, "globalThis") => ("\"object\"".into(), Kind::Str),
            UnaryOp::TypeOf if ["window", "document", "navigator", "self", "Deno", "Bun"].iter().any(|g| self.is_global(&u.arg, g)) => ("\"undefined\"".into(), Kind::Str),
            // `typeof PAPA_BROWSER_CONTEXT`: a name nothing here defines.
            UnaryOp::TypeOf if matches!(&*u.arg, Expr::Ident(i) if self.undefined_name(&i.sym)) => ("\"undefined\"".into(), Kind::Str),
            // `typeof range.raw`: what any value has there, text's too (nothing).
            UnaryOp::TypeOf if matches!(&*u.arg, Expr::Member(m) if matches!(&m.prop, MemberProp::Ident(_)) && first_of_iterator(m).is_none()) => {
                let Expr::Member(m) = &*u.arg else { unreachable!("checked") };
                let MemberProp::Ident(p) = &m.prop else { unreachable!("checked") };
                let obj = self.expr(&m.obj).0;
                (format!("js.typeof(js.get({}, {}))", obj, quote(&p.sym)), Kind::Str)
            }
            UnaryOp::TypeOf => (format!("js.typeof({})", self.expr(&u.arg).0), Kind::Str),
            // `-0`: a zero with a sign, which a whole number hasn't.
            UnaryOp::Minus if matches!(u.arg.unwrap_parens(), Expr::Lit(Lit::Num(n)) if n.value == 0.0) => ("(-0.0)".into(), Kind::Num),
            UnaryOp::Minus => {
                let (t, k) = self.expr(&u.arg);
                if k == Kind::Num {
                    (format!("-{}", wrap(&t)), Kind::Num)
                } else {
                    (format!("-js.number({})", t), Kind::Num)
                }
            }
            UnaryOp::Plus => (format!("js.number({})", self.expr(&u.arg).0), Kind::Num),
            // `~x` is `x ^ -1` (on 32 bits, as JavaScript's bit operators).
            UnaryOp::Tilde => (format!("js.bit({}, \"^\", -1)", self.expr(&u.arg).0), Kind::Num),
            // `delete o[k]`, `delete o.k`: the key taken out.
            UnaryOp::Delete if matches!(&*u.arg, Expr::Member(m) if matches!(m.prop, MemberProp::Ident(_) | MemberProp::Computed(_))) => {
                let Expr::Member(m) = &*u.arg else { unreachable!("checked") };
                let obj = self.expr(&m.obj).0;
                let key = match &m.prop {
                    MemberProp::Ident(p) => quote(&p.sym),
                    MemberProp::Computed(c) => self.expr(&c.expr).0,
                    _ => unreachable!("checked"),
                };
                (format!("js.deleteKey({}, {})", obj, key), Kind::Bool)
            }
            // `void 0`, TypeScript's undefined: nothing.
            UnaryOp::Void if matches!(&*u.arg, Expr::Lit(_)) => ("nil".into(), Kind::Any),
            _ => {
                self.unsupported(u.span, "this unary operator");
                ("nil".into(), Kind::Any)
            }
        }
    }

    /// `C.prototype`, for a class C of the package: C's name.
    fn prototype_of(&self, e: &Expr) -> Option<String> {
        let Expr::Member(m) = e.unwrap_parens() else { return None };
        let (Expr::Ident(c), MemberProp::Ident(p)) = (&*m.obj, &m.prop) else { return None };
        (&*p.sym == "prototype").then(|| self.class_of(&c.sym)).flatten().map(|(prefix, class)| self.class_name(&prefix, &class))
    }

    /// What `__class` holds for a class: its name from the table (`Doc`, or
    /// `Doc#2` when another package's class has that name), else its name.
    fn class_name(&self, prefix: &str, class: &str) -> String {
        if !prefix.is_empty() || self.tabled.contains(class) { format!("{}{}_class", prefix, class) } else { quote(class) }
    }

    fn binary(&mut self, b: &BinExpr) -> (String, Kind) {
        use BinaryOp::*;
        // `Object.getPrototypeOf(x) === C.prototype`: x was made as a C
        // itself (not as a class that extends C).
        if matches!(b.op, EqEqEq | NotEqEq | EqEq | NotEq) {
            for (a, c) in [(&b.left, &b.right), (&b.right, &b.left)] {
                let Some(class) = self.prototype_of(c) else { continue };
                let Expr::Call(call) = a.unwrap_parens() else { continue };
                let Callee::Expr(callee) = &call.callee else { continue };
                let Expr::Member(m) = &**callee else { continue };
                let is_get = matches!((&*m.obj, &m.prop), (Expr::Ident(o), MemberProp::Ident(f)) if &*o.sym == "Object" && &*f.sym == "getPrototypeOf");
                if !is_get || call.args.len() != 1 || call.args[0].spread.is_some() {
                    continue;
                }
                let v = self.expr(&call.args[0].expr).0;
                let op = if matches!(b.op, EqEqEq | EqEq) { "==" } else { "!=" };
                return (format!("(js.typeof({v}) == \"object\" && !js.nullish({v}) && js.get({v}, \"__class\") {op} {class})"), Kind::Bool);
            }
        }
        // `str.constructor === Date`: whether it's one of JavaScript's own
        // (whose values have no class above it).
        if matches!(b.op, EqEqEq | NotEqEq | EqEq | NotEq) {
            for (a, c) in [(&b.left, &b.right), (&b.right, &b.left)] {
                if let (Expr::Member(m), Expr::Ident(class)) = (&**a, &**c) {
                    if matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "constructor") && ["Date", "RegExp", "Map", "Set", "Array"].contains(&&*class.sym) && self.is_global(c, &class.sym) {
                        let v = self.expr(&m.obj).0;
                        let test = format!("js.builtInstanceOf({}, {})", v, quote(&class.sym));
                        return (if matches!(b.op, EqEqEq | EqEq) { test } else { format!("!{}", test) }, Kind::Bool);
                    }
                }
            }
        }
        if matches!(b.op, LogicalAnd | LogicalOr) {
            let (l, kl) = self.expr(&b.left);
            self.branch += 1;
            let (r, kr) = self.expr(&b.right);
            self.branch -= 1;
            if kl == Kind::Bool && kr == Kind::Bool {
                return (format!("{} {} {}", wrap(&l), if b.op == LogicalAnd { "&&" } else { "||" }, wrap(&r)), Kind::Bool);
            }
            // The value of `a || b` is `a` or `b`: `a` is read twice, so
            // anything more than a name is worked out once, before.
            let l = if cheap(&b.left) {
                l
            } else if self.branch == 0 {
                self.fresh += 1;
                let t = format!("or{}", self.fresh);
                self.line(&format!("var {}: Any = {}", t, l));
                t
            } else if !pure(&b.left) {
                // Inside another `?:`, `||` or `&&`: a lambda called with `a`
                // reads it once, where it's reached.
                self.fresh += 1;
                let v = format!("v{}", self.fresh);
                let truthy = if kl == Kind::Bool { v.clone() } else { format!("js.truthy({})", v) };
                let (yes, no) = if b.op == LogicalOr { (v.clone(), r) } else { (r, v.clone()) };
                return (format!("(({}: Any) -> {{ return if {} {{ {} }} else {{ {} }} }})({})", v, truthy, yes, no, l), Kind::Any);
            } else {
                l
            };
            let truthy = if kl == Kind::Bool { l.clone() } else { format!("js.truthy({})", l) };
            let text = if b.op == LogicalOr {
                format!("if {} {{ {} }} else {{ {} }}", truthy, l, r)
            } else {
                format!("if {} {{ {} }} else {{ {} }}", truthy, r, l)
            };
            return (text, if kl == kr { kl } else { Kind::Any });
        }
        // Bit operators on numbers written out: worked out here.
        if matches!(b.op, LShift | RShift | ZeroFillRShift | BitOr | BitAnd | BitXor) {
            return match const_num(&Expr::Bin(b.clone())) {
                Some(v) => (number_text(v, None), Kind::Num),
                None => {
                    let (l, r) = (self.expr(&b.left).0, self.expr(&b.right).0);
                    (format!("js.bit({}, {}, {})", l, quote(b.op.as_str()), r), Kind::Num)
                }
            };
        }
        if b.op == InstanceOf {
            let class = match &*b.right {
                Expr::Ident(i) => self.class_of(&i.sym),
                _ => None,
            };
            // `v instanceof Array` (or RegExp, Error, Map, Set, Date, Object, Function):
            // JavaScript's own classes, as each target holds their values.
            if let (None, Expr::Ident(i)) = (&class, &*b.right) {
                if BUILT_IN_CLASSES.contains(&&*i.sym) {
                    let l = self.expr(&b.left).0;
                    return (format!("js.builtInstanceOf({}, {})", l, quote(&i.sym)), Kind::Bool);
                }
            }
            if let (None, Expr::Ident(i)) = (&class, &*b.right) {
                if ["File", "Blob", "FileList", "Element", "HTMLElement", "Node", "Window", "Event"].contains(&&*i.sym) && !self.scopes.iter().chain(&self.params).any(|s| s.contains(&*i.sym)) && !self.module_vars.contains(&escape_name(&i.sym)) {
                    let _ = self.expr(&b.left);
                    return ("false".into(), Kind::Bool);
                }
            }
            let Some((_, class)) = class else {
                self.unsupported(b.span, "`instanceof` something other than a constructor of the package");
                return ("false".into(), Kind::Bool);
            };
            let l = self.expr(&b.left).0;
            // (`isA`: the class, or one that extends it.)
            return (format!("js.isA({}, {})", l, quote(&class)), Kind::Bool);
        }
        // `o.toString !== Object.prototype.toString`: whether o has a
        // toString of its own (a function), not the one every object has.
        if matches!(b.op, EqEq | EqEqEq | NotEq | NotEqEq) {
            for (own, proto) in [(&b.left, &b.right), (&b.right, &b.left)] {
                if let (Expr::Member(m), Some(name)) = (own.unwrap_parens(), proto_method(proto, "Object").or_else(|| empty_object_method(proto))) {
                    if matches!(&m.prop, MemberProp::Ident(p) if *p.sym == *name) {
                        let o = self.expr(&m.obj).0;
                        let not = if matches!(b.op, EqEq | EqEqEq) { "!" } else { "" };
                        return (format!("{}js.ownFunction({}, {})", not, o, quote(name)), Kind::Bool);
                    }
                }
            }
        }
        let (l, kl) = self.expr(&b.left);
        let (r, kr) = self.expr(&b.right);
        let (l, r) = (wrap(&l), wrap(&r));
        match b.op {
            // `x == null`: undefined or null.
            EqEq | NotEq if is_nullish_lit(&b.left) || is_nullish_lit(&b.right) => {
                let other = if is_nullish_lit(&b.right) { &l } else { &r };
                let not = if b.op == NotEq { "!" } else { "" };
                (format!("{}js.nullish({})", not, other), Kind::Bool)
            }
            // `m === null` of a match: nil, as no match gives here.
            EqEqEq | NotEqEq
                if [(&b.left, &b.right), (&b.right, &b.left)].iter().any(|(x, n)| matches!(n.unwrap_parens(), Expr::Lit(Lit::Null(_))) && matches!(x.unwrap_parens(), Expr::Ident(i) if self.match_results.contains(&*i.sym))) =>
            {
                let other = if matches!(b.right.unwrap_parens(), Expr::Lit(Lit::Null(_))) { &l } else { &r };
                let not = if b.op == NotEqEq { "!" } else { "" };
                (format!("{}js.nullish({})", not, other), Kind::Bool)
            }
            // Text, a number or a Bool on either side: by value. Two values
            // that may be lists or records: whether they're the same one.
            EqEqEq | NotEqEq if kl == Kind::Any && kr == Kind::Any && !by_value(&b.left) && !by_value(&b.right) => {
                let not = if b.op == NotEqEq { "!" } else { "" };
                (format!("{}js.same({}, {})", not, unwrap(&l), unwrap(&r)), Kind::Bool)
            }
            // `==`: text and numbers alike (`"5" == 5`).
            EqEq | NotEq if !(kl == kr && kl != Kind::Any) && !plain_text(&b.left) && !plain_text(&b.right) => {
                let not = if b.op == NotEq { "!" } else { "" };
                (format!("{}js.like({}, {})", not, unwrap(&l), unwrap(&r)), Kind::Bool)
            }
            EqEq | EqEqEq => (format!("{} == {}", l, r), Kind::Bool),
            NotEq | NotEqEq => (format!("{} != {}", l, r), Kind::Bool),
            Lt | Gt | LtEq | GtEq if (kl == Kind::Num && kr == Kind::Num) || (kl == Kind::Str && kr == Kind::Str) => {
                (format!("{} {} {}", l, b.op.as_str(), r), Kind::Bool)
            }
            // JavaScript compares anything: undefined, text with numbers...
            Lt | Gt | LtEq | GtEq => (format!("js.compare({}, {}, {})", unwrap(&l), quote(b.op.as_str()), unwrap(&r)), Kind::Bool),
            Add if kl == Kind::Num && kr == Kind::Num => (format!("{} + {}", l, r), Kind::Num),
            Add => {
                let k = if kl == Kind::Str || kr == Kind::Str { Kind::Str } else { Kind::Any };
                (format!("js.add({}, {})", unwrap(&l), unwrap(&r)), k)
            }
            Sub if kl == Kind::Num && kr == Kind::Num => (format!("{} - {}", l, r), Kind::Num),
            Mul if kl == Kind::Num && kr == Kind::Num => (format!("{} * {}", l, r), Kind::Num),
            // `undefined - 1` is NaN in JavaScript, not an error.
            Sub => (format!("js.sub({}, {})", unwrap(&l), unwrap(&r)), Kind::Num),
            Mul => (format!("js.mul({}, {})", unwrap(&l), unwrap(&r)), Kind::Num),
            Div => (format!("js.div({}, {})", unwrap(&l), unwrap(&r)), Kind::Num),
            Mod => (format!("js.mod({}, {})", unwrap(&l), unwrap(&r)), Kind::Num),
            NullishCoalescing => (format!("{} ?? {}", l, r), Kind::Any),
            // `key in object`: whether the object has the key.
            In => (format!("js.hasKey({}, {})", unwrap(&r), unwrap(&l)), Kind::Bool),
            Exp => (format!("math.pow(js.number({}), js.number({}))", unwrap(&l), unwrap(&r)), Kind::Num),
            _ => {
                self.unsupported(b.span, &format!("the `{}` operator", b.op.as_str()));
                ("nil".into(), Kind::Any)
            }
        }
    }

    fn args(&mut self, args: &[ExprOrSpread]) -> Vec<String> {
        let mut out = Vec::new();
        for a in args {
            if a.spread.is_some() {
                self.unsupported(a.expr.span(), "a spread argument");
            }
            out.push(self.expr(&a.expr).0);
        }
        out
    }

    /// The arguments, a spread one (`...xs`) written `...xs`: for a list of
    /// them all (`js.invoke(f, [a, ...xs])`) or `pass`, which checks it.
    fn spread_args(&mut self, args: &[ExprOrSpread]) -> Vec<String> {
        args.iter()
            .map(|a| {
                let e = self.expr(&a.expr).0;
                if a.spread.is_some() { format!("...js.arrayFrom({}, nil)", e) } else { e }
            })
            .collect()
    }

    fn call(&mut self, c: &CallExpr) -> (String, Kind) {
        let Callee::Expr(callee) = &c.callee else {
            self.unsupported(c.span, "this call");
            return ("nil".into(), Kind::Any);
        };
        match &**callee {
            Expr::Ident(i) if self.unavailable.contains(&*i.sym) && !self.scopes.iter().chain(&self.params).any(|s| s.contains(&*i.sym)) => {
                self.unsupported(i.span, &format!("`{}`, which comes from something that isn't ported", i.sym));
                ("nil".into(), Kind::Any)
            }
            // `super(a)` in a constructor: the parent's constructor, with `this`.
            Expr::Ident(i) if &*i.sym == SUPER_CALL && self.constructing.is_some() => {
                let class = self.constructing.clone().expect("checked");
                let parent = self.extends[&class].clone();
                let (f, arity) = match parent.split_once('.') {
                    Some((binding, name)) => match self.imports.get(binding) {
                        Some(imp) => (format!("{}.{}", imp.alias, escape_name(name)), imp.lib.arity.get(&escape_name(name)).copied()),
                        None => {
                            self.unsupported(c.span, &format!("extending `{}`, which isn't a class of the package", parent));
                            return ("nil".into(), Kind::Any);
                        }
                    },
                    None => (escape_name(&parent), self.arity.get(&escape_name(&parent)).copied()),
                };
                let mut args = vec!["this_".to_string()];
                args.extend(self.args(&c.args));
                let args = self.pad_with(arity, args, c.span);
                (format!("{}({})", f, args.join(", ")), Kind::Any)
            }
            Expr::Ident(i) => {
                let n = &*i.sym;
                let spread = c.args.iter().any(|a| a.spread.is_some());
                let args = if spread { self.spread_args(&c.args) } else { self.args(&c.args) };
                let one = |a: &Vec<String>| a.first().cloned().unwrap_or_else(|| "nil".into());
                // A test with an async part is left out: it can only fail.
                if n == ASYNC_STUB && self.lib.is_some() && self.testing {
                    let what = match c.args.first().map(|a| &*a.expr) {
                        Some(Expr::Lit(Lit::Str(s))) => s.value.to_atom_lossy().to_string(),
                        _ => String::new(),
                    };
                    self.unsupported(c.span, what.split(" (").next().unwrap_or("async code"));
                    return ("nil".into(), Kind::Any);
                }
                if spread && (matches!(n, "String" | "Number" | "Boolean" | "parseFloat" | "parseInt" | "isFinite" | "Symbol" | "isNaN") || self.builtins.contains_key(n) || self.class_of(n).is_some() || self.deep_equal.contains(n)) {
                    self.unsupported(c.span, "a spread argument");
                    return ("nil".into(), Kind::Any);
                }
                match n {
                    "String" if c.args.len() == 1 && c.args[0].spread.is_none() => {
                        let is_pure = pure(&c.args[0].expr);
                        return (self.text_of(one(&args), is_pure), Kind::Str);
                    }
                    "String" => return (format!("js.str({})", one(&args)), Kind::Str),
                    // (Only in `damnFetch`, see `FETCH`.)
                    "damnHttp" if args.len() == 4 => return (format!("http.fetch({})", args.join(", ")), Kind::Any),
                    // `throw Error('x')`, without `new`: the same error.
                    n if ERRORS.contains(&n) && !self.values.contains(n) => {
                        return (self.error(n, args.first()), Kind::Any)
                    }
                    WITH_STATICS => return (format!("js.withFields({})", args.join(", ")), Kind::Any),
                    "Number" => return (format!("js.number({})", one(&args)), Kind::Num),
                    "Boolean" => return (format!("js.truthy({})", one(&args)), Kind::Bool),
                    "parseFloat" => return (format!("js.parseFloat({})", one(&args)), Kind::Num),
                    "parseInt" => {
                        let radix = args.get(1).cloned().unwrap_or_else(|| "nil".into());
                        return (format!("js.parseInt({}, {})", one(&args), radix), Kind::Num);
                    }
                    "isFinite" => return (format!("js.isFinite({})", one(&args)), Kind::Bool),
                    // `Symbol('SemVer ANY')`: a value equal only to itself.
                    "Symbol" if !self.scopes.iter().chain(&self.params).any(|s| s.contains("Symbol")) => return (format!("unique.create({})", one(&args)), Kind::Any),
                    "isNaN" => return (format!("js.isNaN({})", one(&args)), Kind::Bool),
                    // `encodeURI(href)`, `encodeURIComponent(q)`: UTF-8, %XX.
                    "encodeURI" | "encodeURIComponent" if args.len() == 1 && !self.scopes.iter().chain(&self.params).any(|s| s.contains(n)) => {
                        return (format!("js.encodeUri(js.str({}), {})", args[0], n == "encodeURIComponent"), Kind::Str);
                    }
                    // `setTimeout(self.resume, 3)`: later, through the program's timers.
                    "setTimeout" if !args.is_empty() && !self.scopes.iter().chain(&self.params).any(|s| s.contains("setTimeout")) && !self.arity.contains_key("setTimeout") => {
                        let ms = args.get(1).cloned().unwrap_or_else(|| "0".into());
                        // (`setTimeout(f, ms, a, b)` gives f what comes after.)
                        let given = args.get(2..).unwrap_or_default().join(", ");
                        return (format!("timer.after(math.floor(js.number({})), () -> {{ js.invoke({}, [{}]) }})", ms, args[0], given), Kind::Any);
                    }
                    "setInterval" if !args.is_empty() && self.is_free(n) => {
                        let ms = args.get(1).cloned().unwrap_or_else(|| "0".into());
                        let given = args.get(2..).unwrap_or_default().join(", ");
                        return (format!("timer.every(math.floor(js.number({})), () -> {{ js.invoke({}, [{}]) }})", ms, args[0], given), Kind::Any);
                    }
                    "clearTimeout" | "clearInterval" if args.len() == 1 && self.is_free(n) => {
                        return (format!("((v1: Any) -> {{ if !js.nullish(v1) {{ timer.cancel(v1) }} }})({})", args[0]), Kind::Any);
                    }
                    _ => {}
                }
                // A `class` called without `new` throws, which the port can't say.
                let strict = self.imports.get(n).is_some_and(|i| i.lib.strict_classes.contains(&i.lib.name)) || self.strict_classes.contains(n);
                if strict && !self.scopes.iter().chain(&self.params).any(|s| s.contains(n)) {
                    self.unsupported(i.span, &format!("calling the class `{}` without `new`", n));
                    return ("nil".into(), Kind::Any);
                }
                // A constructor called without `new` has no `this`.
                let mut args = args;
                if self.class_of(n).is_some() || (self.this_funcs.contains(&escape_name(n)) && !self.scopes.iter().chain(&self.params).any(|s| s.contains(n))) {
                    args.insert(0, "nil".into());
                }
                if let Some(f) = self.builtins.get(n) {
                    return (format!("{}({})", f, args.join(", ")), Kind::Any);
                }
                if let Some(i) = self.imports.get(n) {
                    let (alias, lib) = (i.alias.clone(), i.lib.clone());
                    let args = self.pass(lib.variadic.contains(&lib.name), lib.arity.get(&lib.name).copied(), args, c.span);
                    return (format!("{}.{}({})", alias, lib.name, args.join(", ")), Kind::Any);
                }
                if let Some((alias, lib, f)) = self.picked.get(n).cloned() {
                    let args = self.pass(lib.variadic.contains(&f), lib.arity.get(&f).copied(), args, c.span);
                    return (format!("{}.{}({})", alias, f, args.join(", ")), Kind::Any);
                }
                let f = escape_name(n);
                // `f(...xs)` of a function that takes so many: what there are of them.
                if spread && self.arity.contains_key(&f) && !self.variadic.contains(&f) && !self.this_funcs.contains(&f) {
                    let value = self.expr(&Expr::Ident(Ident::new_no_ctxt(n.into(), c.span))).0;
                    return (format!("js.invoke({}, [{}])", value, args.join(", ")), Kind::Any);
                }
                if self.arity.contains_key(&f) {
                    let args = self.pad(&f, args, c.span);
                    return (format!("{}({})", f, args.join(", ")), Kind::Any);
                }
                if self.deep_equal.contains(n) && args.len() == 2 {
                    return (format!("({} == {})", args[0], args[1]), Kind::Bool);
                }
                // A value of the library that holds a function (`export const nanoid = ...`).
                if let Some(v) = self.picked_values.get(n).filter(|_| !self.scopes.iter().chain(&self.params).any(|s| s.contains(n))).cloned() {
                    return (format!("js.invoke({}, [{}])", v, args.join(", ")), Kind::Any);
                }
                // A variable or parameter that holds a function: called as JavaScript calls it.
                if self.scopes.iter().chain(&self.params).any(|s| s.contains(n)) || self.values.contains(&escape_name(n)) || self.module_vars.contains(&escape_name(n)) {
                    return (format!("js.invoke({}, [{}])", escape_name(n), args.join(", ")), Kind::Any);
                }
                // `Array(n)`, without `new`: the same list of n empty places.
                if n == "Array" && args.len() == 1 {
                    return (format!("js.array({})", args[0]), Kind::Any);
                }
                // A test's `const add = curry(f)`, then `add(1)`.
                if self.test_functions.contains(n) {
                    return (format!("js.invoke({}, [{}])", escape_name(n), args.join(", ")), Kind::Any);
                }
                self.unsupported(i.span, &format!("calling `{}`", n));
                ("nil".into(), Kind::Any)
            }
            Expr::Member(m) => self.method_call(m, &c.args, c.span),
            // `(function (E) {...})(E || (E = {}))`: the function, called at once.
            e if matches!(e.unwrap_parens(), Expr::Fn(_) | Expr::Arrow(_)) => {
                let f = self.callback(e.unwrap_parens(), 0);
                let args = self.args(&c.args);
                (format!("js.invoke({}, [{}])", f, args.join(", ")), Kind::Any)
            }
            // `repeat()(s)`: the function a call gives, called as JavaScript calls it.
            e if matches!(e.unwrap_parens(), Expr::Call(_)) => {
                let (f, _) = self.expr(e.unwrap_parens());
                let args = self.args(&c.args);
                (format!("js.invoke({}, [{}])", f, args.join(", ")), Kind::Any)
            }
            // `(options.format ?? fmt)(x)`: the function it gives, called.
            e if matches!(e.unwrap_parens(), Expr::Cond(_) | Expr::Bin(_)) => {
                let (f, _) = self.expr(e.unwrap_parens());
                let args = self.args(&c.args);
                (format!("js.invoke({}, [{}])", f, args.join(", ")), Kind::Any)
            }
            _ => {
                self.unsupported(c.span, "calling something other than a name or a method");
                ("nil".into(), Kind::Any)
            }
        }
    }

    /// What a name in the tests stands for (a helper's parameter): the
    /// expression, and how far down it can see.
    fn lookup(&self, name: &str) -> Option<(Expr, Scope)> {
        let mut at = self.visible;
        while let Some(i) = at {
            if let Some(b) = self.frames[i].0.get(name) {
                return Some(b.clone());
            }
            at = self.frames[i].1;
        }
        None
    }

    /// A value as text, as JavaScript makes it (`String(x)`, `${x}`): with
    /// its class's own `toString` when the package's classes have one.
    fn text_of(&mut self, v: String, is_pure: bool) -> String {
        let candidates = self.method_candidates("toString");
        if candidates.is_empty() || (!is_pure && self.branch > 0) {
            return format!("js.str({})", v);
        }
        let target = if is_pure {
            v
        } else {
            self.fresh += 1;
            let t = format!("text{}", self.fresh);
            self.line(&format!("var {}: Any = {}", t, v));
            t
        };
        let mut read = format!("js.str({})", target);
        for (class, f, n) in candidates.into_iter().rev() {
            // (`toString(compact)`: nothing for what it takes.)
            let given = format!("{}{}", target, ", nil".repeat(n.unwrap_or(1).saturating_sub(1)));
            read = format!("if js.instanceOf({}, {}) {{ js.str({}({})) }} else {{ {} }}", target, quote(&class), f, given, read);
        }
        format!("({})", read)
    }

    /// `this.items`, where the module sets `items` to a new Map or Set.
    fn collection_field(&self, e: &Expr) -> bool {
        matches!(e, Expr::Member(o) if matches!(&o.prop, MemberProp::Ident(p) if self.collections.contains(&format!(".{}", p.sym))))
    }

    /// The constructor a name is: the call prefix (`alias.` or none) and class.
    fn class_of(&self, name: &str) -> Option<(String, String)> {
        if let Some(c) = self.classes.get(name) {
            return Some((String::new(), c.clone()));
        }
        // `const { Shape } = require('./shape')`: a class taken by name.
        if let Some((alias, lib, f)) = self.picked.get(name) {
            if lib.classes.contains_key(f) {
                return Some((format!("{}.", alias), f.clone()));
            }
        }
        let i = self.imports.get(name)?;
        i.lib.classes.contains_key(&i.lib.name).then(|| (format!("{}.", i.alias), i.lib.name.clone()))
    }

    /// The method `m` of the package's classes: the function to call (with
    /// `this` first) and its parameters, if exactly one class has it.
    fn method_of(&self, m: &str) -> Option<Option<(String, Option<usize>)>> {
        let mut found: Vec<(String, Option<usize>)> = Vec::new();
        for f in self.methods.get(m).into_iter().flatten() {
            found.push((f.clone(), self.arity.get(f).copied()));
        }
        for i in self.imports.values() {
            for methods in i.lib.classes.values() {
                if let Some(f) = methods.get(m) {
                    found.push((format!("{}.{}", i.alias, f), i.lib.arity.get(f).copied()));
                }
            }
        }
        found.dedup();
        match found.len() {
            0 => None,
            1 => Some(found.pop()),
            _ => Some(None),
        }
    }

    /// Every class's method `m`, here and in the modules this one takes from:
    /// (class, function to call with `this` first, its parameters).
    fn method_candidates(&mut self, m: &str) -> Vec<(String, String, Option<usize>)> {
        let mut found: Vec<(String, String, Option<usize>)> = Vec::new();
        for (class, f) in self.method_classes.get(m).into_iter().flatten() {
            found.push((class.clone(), f.clone(), self.arity.get(f).copied()));
        }
        let mut imports: Vec<&Import> = self.imports.values().collect();
        imports.sort_by(|a, b| a.alias.cmp(&b.alias));
        for i in imports {
            let mut classes: Vec<(&String, &HashMap<String, String>)> = i.lib.classes.iter().collect();
            classes.sort_by(|a, b| a.0.cmp(b.0));
            for (class, methods) in classes {
                if let Some(f) = methods.get(m) {
                    let entry = (class.clone(), format!("{}.{}", i.alias, f), i.lib.arity.get(f).copied());
                    if !found.iter().any(|(c, _, _)| *c == entry.0) {
                        found.push(entry);
                    }
                }
            }
        }
        // The package's other classes: their module imported here when called.
        let mut more = Vec::new();
        for (alias, lib) in &self.package_classes {
            let mut classes: Vec<(&String, &HashMap<String, String>)> = lib.classes.iter().collect();
            classes.sort_by(|a, b| a.0.cmp(b.0));
            for (class, methods) in classes {
                if let Some(f) = methods.get(m) {
                    if !found.iter().any(|(c, _, _)| c == class) && self.classes.get(class.as_str()).is_none() {
                        found.push((class.clone(), format!("{}.{}", alias, f), lib.arity.get(f).copied()));
                        more.push((alias.clone(), lib.module.clone()));
                    }
                }
            }
        }
        self.class_imports.extend(more);
        found
    }

    /// A named regular expression with `g` or `y`: its state's name.
    fn regex_state(&self, e: &Expr) -> Option<String> {
        let Expr::Ident(i) = e else { return None };
        if self.scopes.iter().chain(&self.params).any(|s| s.contains(&*i.sym)) {
            return None;
        }
        let (_, flags) = self.regexes.get(&*i.sym)?;
        (flags.contains('g') || flags.contains('y')).then(|| format!("{}_state", escape_name(&i.sym)))
    }

    /// The pattern and flags of a regular expression written here or named.
    fn regex_of(&self, e: &Expr) -> Option<(String, String)> {
        match e {
            Expr::Lit(Lit::Regex(r)) => Some((r.exp.to_string(), r.flags.to_string())),
            // (Not a parameter or a local of the same name.)
            Expr::Ident(i) if !self.scopes.iter().chain(&self.params).any(|s| s.contains(&*i.sym)) => self.regexes.get(&*i.sym).cloned(),
            Expr::Paren(p) => self.regex_of(&p.expr),
            _ => None,
        }
    }

    /// A function written as a value, as a lambda with at least `at_least`
    /// parameters (JavaScript calls a callback with more than it names).
    fn callback(&mut self, e: &Expr, at_least: usize) -> String {
        let (params, body): (Vec<&Pat>, Option<&BlockStmtOrExpr>) = match e {
            Expr::Fn(f) if !f.function.is_async && !f.function.is_generator => {
                (f.function.params.iter().map(|p| &p.pat).collect(), None)
            }
            Expr::Arrow(a) if !a.is_async => (a.params.iter().collect(), Some(&*a.body)),
            // A function of the package by name: a lambda that calls it.
            Expr::Ident(i) if self.arity.contains_key(&escape_name(&i.sym)) || self.imports.contains_key(&*i.sym) => {
                let (f, n) = match self.imports.get(&*i.sym) {
                    Some(imp) => (format!("{}.{}", imp.alias, imp.lib.name), imp.lib.arity.get(&imp.lib.name).copied().unwrap_or(0)),
                    None => (escape_name(&i.sym), self.arity[&escape_name(&i.sym)]),
                };
                // (One that can throw is a lambda that calls it: what it throws
                // goes up through whoever calls the lambda.)
                // A constructor of this module (`Papa.Parser = Parser`): a
                // function that makes one, which `new` of the value calls.
                if let Some((prefix, class)) = self.class_of(&i.sym) {
                    let f = format!("{}_new", class);
                    match (prefix.is_empty(), self.arity.get(&f).copied()) {
                        (true, Some(n)) => {
                            let names: Vec<String> = (0..n.max(at_least)).map(|k| format!("a{}", k)).collect();
                            let typed: Vec<String> = names.iter().map(|n| format!("{}: Any", n)).collect();
                            return format!("({}) -> {{\n{}    return {}({})\n{}}}", typed.join(", "), "    ".repeat(self.depth), f, names[..n].join(", "), "    ".repeat(self.depth));
                        }
                        _ => self.unsupported(i.span, "passing a constructor as a value"),
                    }
                }
                // (One that takes `...rest`, or reads `arguments`: all it's given, as a list.)
                if self.imports.get(&*i.sym).map_or(self.variadic.contains(&f), |imp| imp.lib.variadic.contains(&imp.lib.name)) {
                    return calling(&f, n, true);
                }
                let names: Vec<String> = (0..n.max(at_least)).map(|k| format!("a{}", k)).collect();
                let typed: Vec<String> = names.iter().map(|n| format!("{}: Any", n)).collect();
                return format!("({}) -> {{\n{}    return {}({})\n{}}}", typed.join(", "), "    ".repeat(self.depth), f, names[..n].join(", "), "    ".repeat(self.depth));
            }
            // Any other value (`cond ? function () {...} : compare`): passed
            // as it is, and called as JavaScript would call it.
            other => return self.expr(other).0,
        };
        let stmts: &[Stmt] = match (e, body) {
            (Expr::Fn(f), _) => f.function.body.as_ref().map(|b| b.stmts.as_slice()).unwrap_or(&[]),
            (_, Some(BlockStmtOrExpr::BlockStmt(b))) => b.stmts.as_slice(),
            _ => &[],
        };
        let mut scan = Scan::default();
        stmts.iter().for_each(|s| scan.stmt(s));
        // A `function` (not a method) that reads `this`: the `this` it's
        // called with comes first, as `this_` (`js.thisFunction` below).
        let takes_this = !self.own_method && matches!(e, Expr::Fn(f) if uses_this(&f.function));
        // A `function` that reads `arguments`: room for what callers pass, all of it in a list.
        let reads_arguments = matches!(e, Expr::Fn(f) if uses_arguments(&f.function));
        // `(...args) => ...`: room for what callers pass; `args` is the rest, as a list.
        let rest = match params.last() {
            Some(Pat::Rest(r)) => match &*r.arg {
                Pat::Ident(i) => Some((params.len() - 1, escape_name(&i.id.sym))),
                other => {
                    self.unsupported(other.span(), "a `...rest` that isn't a plain name");
                    None
                }
            },
            _ => None,
        };
        let params: Vec<&Pat> = if rest.is_some() { params[..params.len() - 1].to_vec() } else { params };
        let takes_all = reads_arguments || rest.is_some();
        let named = params.len();
        let saved = std::mem::take(&mut self.out);
        let mut names = Vec::new();
        self.depth += 1;
        for p in &params {
            // `(size = defaultSize) => ...`: the default when nothing (undefined) is given.
            if let Pat::Assign(a) = p {
                if let Some(i) = a.left.as_ident() {
                    let n = escape_name(&i.id.sym);
                    names.push(format!("{}_: Any", n));
                    let (d, _) = self.expr(&a.right);
                    self.line(&format!("var {}: Any = if {}_ == nil {{ {} }} else {{ {}_ }}", n, n, d, n));
                    continue;
                }
            }
            let Pat::Ident(i) = p else {
                self.unsupported(p.span(), "a parameter that isn't a plain name");
                continue;
            };
            let n = escape_name(&i.id.sym);
            if scan.assigned.contains(&*i.id.sym) {
                names.push(format!("{}_: Any", n));
                self.line(&format!("var {}: Any = {}_", n, n));
            } else {
                names.push(format!("{}: Any", n));
            }
        }
        if takes_all {
            // All it's given comes as one list (`js.variadic` below), its
            // `this` first: the parameters are what's there.
            let copies = std::mem::take(&mut self.out);
            if takes_this {
                self.line("var this_: Any = js.get(all_, 0)");
            }
            let first = usize::from(takes_this);
            if reads_arguments {
                self.line(&format!("var arguments_: Any = js.slice(all_, {}, nil)", first));
            }
            for (k, n) in std::mem::take(&mut names).iter().enumerate() {
                self.line(&format!("let {} = js.get(all_, {})", n, k + first));
            }
            self.out.push_str(&copies);
            if let Some((k, n)) = &rest {
                self.line(&format!("var {}: Any = js.slice(all_, {}, nil)", n, k + first));
            }
            names.push("all_: Any".into());
        }
        while !takes_all && names.len() < at_least {
            names.push(format!("unused{}: Any", names.len()));
        }
        let mut params: HashSet<String> = params.iter().filter_map(|p| param_name(p)).collect();
        if let Some((_, n)) = &rest {
            params.insert(n.clone());
        }
        if reads_arguments {
            params.insert("arguments".into());
        }
        let hoisted = self.hoist(&scan.declared, &params);
        self.scopes.push(hoisted);
        self.params.push(params);
        let saved_state = (std::mem::take(&mut self.post), std::mem::replace(&mut self.branch, 0));
        // A `function` has a `this` of its own; an arrow function uses the one outside.
        let saved_this = self.this_scope;
        if matches!(e, Expr::Fn(_)) && !std::mem::take(&mut self.own_method) {
            self.this_scope = takes_this;
        }
        match body {
            Some(BlockStmtOrExpr::Expr(x)) => {
                let v = self.expr(x).0;
                self.line(&format!("return {}", v));
            }
            _ => {
                self.stmts(stmts);
                if !stmts.last().is_some_and(ends) {
                    self.line("return nil");
                }
            }
        }
        self.this_scope = saved_this;
        (self.post, self.branch) = saved_state;
        self.scopes.pop();
        self.params.pop();
        self.depth -= 1;
        let inner = std::mem::replace(&mut self.out, saved);
        if takes_all {
            let f = format!("js.variadic(({}) -> {{\n{}{}}}, {})", names.join(", "), inner, "    ".repeat(self.depth), named + usize::from(takes_this));
            return if takes_this { format!("js.thisFunction({})", f) } else { f };
        }
        if takes_this {
            names.insert(0, "this_: Any".into());
            return format!("js.thisFunction(({}) -> {{\n{}{}}})", names.join(", "), inner, "    ".repeat(self.depth));
        }
        format!("({}) -> {{\n{}{}}}", names.join(", "), inner, "    ".repeat(self.depth))
    }

    /// The arguments for ported function `f`: missing ones are `nil`, as in JavaScript.
    fn pad(&mut self, f: &str, args: Vec<String>, span: Span) -> Vec<String> {
        let n = self.arity.get(f).copied();
        let variadic = self.variadic.contains(f);
        self.pass(variadic, n, args, span)
    }

    /// The arguments for a function taking `n`; one that reads `arguments`
    /// gets them all as a list too, last.
    fn pass(&mut self, variadic: bool, n: Option<usize>, mut args: Vec<String>, span: Span) -> Vec<String> {
        // `f(a, ...xs)`: only into the rest of a function that takes one, after
        // the arguments it names.
        if let Some(first) = args.iter().position(|a| a.starts_with("...")) {
            if !variadic || n.is_none_or(|n| first < n) {
                self.unsupported(span, "a spread argument");
                return args;
            }
        }
        if !variadic {
            return self.pad_with(n, args, span);
        }
        let all = format!("[{}]", args.join(", "));
        args.truncate(n.unwrap_or(args.len()));
        let mut args = self.pad_with(n, args, span);
        args.push(all);
        args
    }

    /// The arguments of method `f` (taking `n`, `this` first) called on
    /// `target`: one with a `...rest` (or that reads `arguments`) gets
    /// every argument as a list too, last.
    fn pass_method(&mut self, f: &str, n: Option<usize>, target: String, args: Vec<String>, span: Span) -> Vec<String> {
        let variadic = self.variadic.contains(f)
            || f.split_once('.').is_some_and(|(alias, g)| self.imports.values().any(|i| i.alias == alias && i.lib.variadic.contains(g)));
        if !variadic {
            let mut a = vec![target];
            a.extend(args);
            return self.pad_with(n, a, span);
        }
        let fixed = n.unwrap_or(1).saturating_sub(1);
        if args.iter().position(|a| a.starts_with("...")).is_some_and(|first| first < fixed) {
            self.unsupported(span, "a spread argument");
        }
        let all = format!("[{}]", args.join(", "));
        let mut a = vec![target];
        a.extend(args.into_iter().take(fixed));
        while a.len() < fixed + 1 {
            a.push("nil".into());
        }
        a.push(all);
        a
    }

    fn pad_with(&mut self, n: Option<usize>, mut args: Vec<String>, span: Span) -> Vec<String> {
        let n = n.unwrap_or(args.len());
        // Extra arguments that are names or numbers do nothing in JavaScript
        // (they're worked out and not used), so they go.
        if args.len() > n && args[n..].iter().all(|a| only_reads(a)) {
            args.truncate(n);
        }
        if args.len() > n {
            self.unsupported(span, "passing more arguments than the function takes");
        }
        while args.len() < n {
            args.push("nil".into());
        }
        args
    }

    fn method_call(&mut self, m: &MemberExpr, args: &[ExprOrSpread], span: Span) -> (String, Kind) {
        // `_Lexer.lex(src)`: the static of a class taken from another module.
        if let MemberProp::Ident(p) = &m.prop {
            if let Some((name, Some(n))) = self.imported_static(&m.obj, &p.sym) {
                let a = self.spread_args(args);
                let a = self.pass(false, Some(n), a, span);
                return (format!("{}({})", name, a.join(", ")), Kind::Any);
            }
        }
        let MemberProp::Ident(prop) = &m.prop else {
            // `o[key](a)`: the function kept under the key, called (as a
            // record's function is: `o.f(a)`).
            if let MemberProp::Computed(c) = &m.prop {
                let target = self.expr(&m.obj).0;
                let key = self.expr(&c.expr).0;
                let a = self.spread_args(args);
                return (format!("js.callField({}, {}, [{}])", target, key, a.join(", ")), Kind::Any);
            }
            self.unsupported(span, "calling a computed method");
            return ("nil".into(), Kind::Any);
        };
        let method = &*prop.sym;
        // `post(x).then(f)`: a Promise, which the port hasn't.
        if matches!(method, "then" | "catch" | "finally") && KEEP_ASYNC.with(|k| k.get()) && matches!(m.obj.unwrap_parens(), Expr::Call(_)) {
            self.unsupported(span, &format!("`.{}` of a Promise", method));
            return ("nil".into(), Kind::Any);
        }
        // `console.error('SEMVER', ...args)`: one line on Damn's console, the
        // values with a space between, as Node writes them.
        if self.is_global(&m.obj, "console") && matches!(method, "log" | "info" | "debug" | "warn" | "error") {
            let mut a = Vec::new();
            for x in args {
                let v = self.expr(&x.expr).0;
                a.push(if x.spread.is_some() { format!("...{}", v) } else { v });
            }
            let line = match a.as_slice() {
                [one] if args[0].spread.is_none() => format!("js.str({})", one),
                _ => format!("js.join([{}], \" \")", a.join(", ")),
            };
            return (format!("console.{}({})", method, line), Kind::Any);
        }
        // A set's or a map's own methods.
        if (m.obj.as_ident().is_some_and(|o| self.collections.contains(&*o.sym)) || self.collection_field(&m.obj))
            && matches!(method, "has" | "add" | "delete" | "clear" | "get" | "set" | "forEach" | "keys" | "values" | "entries")
        {
            let target = self.expr(&m.obj).0;
            let a = self.args(args);
            let call = format!("js.method({}, {}, [{}])", target, quote(method), a.join(", "));
            return if matches!(method, "has" | "delete") { (format!("js.truthy({})", call), Kind::Bool) } else { (call, Kind::Any) };
        }
        // `/re/flags.exec(text)` and `.test(text)`.
        if let Some((exp, flags)) = self.regex_of(&m.obj) {
            let a = self.args(args);
            let text = a.first().cloned().unwrap_or_else(|| "nil".into());
            let call = match self.regex_state(&m.obj) {
                Some(state) => format!("js.execFrom({}, {}, {}, {})", state, quote(&exp), quote(&flags), text),
                None => format!("js.exec({}, {}, {})", quote(&exp), quote(&flags), text),
            };
            return match method {
                "exec" => (call, Kind::Any),
                "test" => (format!("({} != nil)", call), Kind::Bool),
                _ => {
                    self.unsupported(span, &format!("the regular expression method `{}`", method));
                    ("nil".into(), Kind::Any)
                }
            };
        }
        // `o.hasOwnProperty(k)`, `Object.prototype.hasOwnProperty.call(o, k)`,
        // `hasOwn.call(o, k)` (a name for it): whether o has the key.
        if method == "hasOwnProperty" && args.len() == 1 {
            let (o, k) = (self.expr(&m.obj).0, self.expr(&args[0].expr).0);
            return (format!("js.hasKey({}, {})", o, k), Kind::Bool);
        }
        if method == "call" && args.len() == 3 - 1 && (is_proto_method(&m.obj, "Object", "hasOwnProperty") || m.obj.as_ident().is_some_and(|i| self.proto_names.get(&*i.sym).is_some_and(|p| p == "Object.hasOwnProperty"))) {
            let (o, k) = (self.expr(&args[0].expr).0, self.expr(&args[1].expr).0);
            return (format!("js.hasKey({}, {})", o, k), Kind::Bool);
        }
        // `Object.prototype.toString.call(v)`, or a name for it: "[object Array]".
        if method == "call" && args.len() == 1 && (is_proto_method(&m.obj, "Object", "toString") || m.obj.as_ident().is_some_and(|i| self.proto_names.get(&*i.sym).is_some_and(|p| p == "Object.toString"))) {
            return (format!("js.typeTag({})", self.expr(&args[0].expr).0), Kind::Str);
        }
        // `C.prototype.m.call(o, a)` (what `super.m(a)` is): C's method, or
        // the one C has from its parent, called on o.
        if method == "call" && !args.is_empty() {
            if let Expr::Member(pm) = &*m.obj {
                if let MemberProp::Ident(name) = &pm.prop {
                    if let Some((f, n)) = self.prototype_method(&pm.obj, &name.sym) {
                        let a = self.args(args);
                        let a = self.pad_with(Some(n), a, span);
                        return (format!("{}({})", f, a.join(", ")), Kind::Any);
                    }
                }
            }
        }
        // `String.prototype.replace.call(s, a, b)`, or a name for it: s.replace(a, b).
        if method == "call" && !args.is_empty() {
            let proto = match &*m.obj {
                Expr::Ident(i) => self.proto_names.get(&*i.sym).cloned(),
                other => ["String", "Array"].iter().find_map(|c| proto_method(other, c).map(|f| format!("{}.{}", c, f))),
            };
            if let Some(p) = proto.filter(|p| !p.starts_with("Object.")) {
                let (_, f) = p.split_once('.').expect("Class.method");
                let call = MemberExpr { span, obj: args[0].expr.clone(), prop: MemberProp::Ident(IdentName::new(f.into(), span)) };
                return self.method_call(&call, &args[1..], span);
            }
        }
        // `xs.push.apply(xs, more)`: xs's method with the list's items.
        if method == "apply" && args.len() == 2 {
            if let Expr::Member(inner) = &*m.obj {
                if let MemberProp::Ident(name) = &inner.prop {
                    if JS_METHODS.contains(&&*name.sym) || name.sym == "push" {
                        let (target, list) = (self.expr(&args[0].expr).0, self.expr(&args[1].expr).0);
                        return (format!("js.method({}, {}, {})", target, quote(&name.sym), list), Kind::Any);
                    }
                }
            }
        }
        // `Base.call(this, config)`, `replaceConfig.call(this, config)`: a
        // constructor or a function that uses `this`, with that `this`.
        if let (Expr::Ident(o), "call") = (&*m.obj, method) {
            let own = escape_name(&o.sym);
            if !args.is_empty() && (self.this_funcs.contains(&own) || self.classes.contains_key(&own)) && !self.scopes.iter().chain(&self.params).any(|s| s.contains(&*o.sym)) {
                let a = self.args(args);
                let a = self.pad_with(self.arity.get(&own).copied(), a, span);
                return (format!("{}({})", own, a.join(", ")), Kind::Any);
            }
        }
        // `f.apply(self, arguments)` of a function held in a variable: called
        // with the list (a ported function keeps the `this` it was made with).
        if let (Expr::Ident(o), "call" | "apply") = (&*m.obj, method) {
            if !args.is_empty() && self.scopes.iter().chain(&self.params).any(|s| s.contains(&*o.sym)) && !self.arity.contains_key(&escape_name(&o.sym)) {
                let f = escape_name(&o.sym);
                let list = if method == "apply" {
                    args.get(1).map(|a| self.expr(&a.expr).0).unwrap_or_else(|| "[]".into())
                } else {
                    format!("[{}]", self.args(&args[1..]).join(", "))
                };
                let this = self.expr(&args[0].expr).0;
                return (format!("js.callWith({}, {}, {})", f, this, list), Kind::Any);
            }
        }
        // `f.call(this, a)` of a function of the package: f(a); `f.apply(null, list)`: f called with the list.
        if let (Expr::Ident(o), "call" | "apply") = (&*m.obj, method) {
            if matches!(args.first().map(|a| a.expr.unwrap_parens()), Some(Expr::This(_) | Expr::Lit(Lit::Null(_))) | None)
                || args.first().is_some_and(|a| matches!(&*a.expr, Expr::Ident(u) if &*u.sym == "undefined"))
            {
                // A function of the package that reads `arguments`: the list is
                // its `arguments`, and its named parameters the list's first items.
                let own = escape_name(&o.sym);
                if method == "apply" && self.variadic.contains(&own) && self.arity.contains_key(&own) && args.len() == 2 {
                    let n = self.arity[&own];
                    let list = self.expr(&args[1].expr).0;
                    if n == 0 || matches!(&*args[1].expr, Expr::Ident(_)) {
                        let mut a: Vec<String> = (0..n).map(|i| format!("js.get({}, {})", list, i)).collect();
                        a.push(list);
                        return (format!("{}({})", own, a.join(", ")), Kind::Any);
                    }
                }
                let f = self.expr(&Expr::Ident(o.clone())).0;
                let rest = args.get(1..).unwrap_or(&[]);
                let list = if method == "apply" {
                    rest.first().map(|a| self.expr(&a.expr).0).unwrap_or_else(|| "[]".into())
                } else {
                    format!("[{}]", self.args(rest).join(", "))
                };
                return (format!("js.invoke({}, {})", f, list), Kind::Any);
            }
        }
        // `ext[name].call({ parser: this }, token)`, `fns.add.call(d, x)`: a
        // function read from a record, called with that `this` and the
        // arguments (a ported function keeps the `this` it was made with, as
        // one held in a variable does above).
        if matches!(method, "call" | "apply")
            && matches!(&*m.obj, Expr::Member(inner) if matches!(&inner.prop, MemberProp::Computed(_) | MemberProp::Ident(_)) && pure(&inner.obj))
            && !args.is_empty()
            && !is_array_slice(&m.obj)
        {
            let f = self.expr(&m.obj).0;
            let this = self.expr(&args[0].expr).0;
            let list = if method == "apply" {
                args.get(1).map(|a| self.expr(&a.expr).0).unwrap_or_else(|| "[]".into())
            } else {
                format!("[{}]", self.args(&args[1..]).join(", "))
            };
            return (format!("js.callWith({}, {}, {})", f, this, list), Kind::Any);
        }
        // `f.call(self, a)`, `(function () {...}).apply(self, list)` of any
        // other function value: called with that `this`.
        if matches!(method, "call" | "apply")
            && !args.is_empty()
            && args.iter().all(|a| a.spread.is_none())
            && matches!(m.obj.unwrap_parens(), Expr::Ident(o) if !self.classes.contains_key(&escape_name(&o.sym)) && !self.arity.contains_key(&escape_name(&o.sym)))
        {
            let f = self.expr(&m.obj).0;
            let this = self.expr(&args[0].expr).0;
            let list = if method == "apply" {
                args.get(1).map(|a| self.expr(&a.expr).0).unwrap_or_else(|| "[]".into())
            } else {
                format!("[{}]", self.args(&args[1..]).join(", "))
            };
            return (format!("js.callWith({}, {}, {})", f, this, list), Kind::Any);
        }
        // `Array.prototype.slice.call(arguments, 1)`.
        if method == "call" && is_array_slice(&m.obj) && !args.is_empty() {
            let mut a = self.args(args);
            while a.len() < 3 {
                a.push("nil".into());
            }
            return (format!("js.slice({})", a.join(", ")), Kind::Any);
        }
        // `exports.lookup(x)` inside the module: its own function.
        if is_exports(&m.obj) && self.arity.contains_key(&escape_name(method)) {
            let f = escape_name(method);
            let a = self.args(args);
            let a = self.pad(&f, a, span);
            return (format!("{}({})", f, a.join(", ")), Kind::Any);
        }
        // `bytes.format(x)`: a function another module exports.
        if let Expr::Ident(o) = &*m.obj {
            let here = self.scopes.iter().chain(&self.params).any(|s| s.contains(&*o.sym));
            if let Some(i) = self.imports.get(&*o.sym).filter(|_| !here) {
                let (alias, lib) = (i.alias.clone(), i.lib.clone());
                let f = escape_name(method);
                // `pluralize.plural(word)`: a value of the module that holds a function.
                if !lib.arity.contains_key(&f) && lib.values.contains(&f) {
                    let a = self.args(args);
                    return (format!("js.invoke({}.{}, [{}])", alias, f, a.join(", ")), Kind::Any);
                }
                // `REGEX.test(id)`: a method of the value the module is.
                if !lib.arity.contains_key(&f) && !lib.arity.contains_key(&lib.name) && lib.values.contains(&lib.name) {
                    let a = self.spread_args(args);
                    return (format!("js.method({}.{}, {}, [{}])", alias, lib.name, quote(method), a.join(", ")), Kind::Any);
                }
                if !lib.arity.contains_key(&f) {
                    self.unsupported(span, &format!("`{}`, which the module doesn't have", method));
                }
                let a = self.spread_args(args);
                let a = self.pass(lib.variadic.contains(&f), lib.arity.get(&f).copied(), a, span);
                return (format!("{}.{}({})", alias, f, a.join(", ")), Kind::Any);
            }
        }
        // `this.m(...)` in a class with the only `m`: that function.
        if matches!(&*m.obj, Expr::This(_)) && !self.inherits {
            if let Some(Some((f, n))) = self.method_of(method) {
                let target = self.expr(&m.obj).0;
                let given = if args.iter().any(|a| a.spread.is_some()) { self.spread_args(args) } else { self.args(args) };
                let a = self.pass_method(&f, n, target, given, span);
                return (format!("{}({})", f, a.join(", ")), Kind::Any);
            }
        }
        // `x.m(...)` where a class of the package has `m`: x's class picks the
        // function when the program runs; another value (a Map's `get`, a
        // string's `trim`) has JavaScript's own.
        // (`Object.keys(o)` is JavaScript's, whatever a class calls its own.)
        let builtin = m.obj.as_ident().is_some_and(|o| matches!(&*o.sym, "Math" | "JSON" | "Object" | "Array" | "Number" | "String" | "Date" | "Symbol") && self.is_global(&m.obj, &o.sym));
        let candidates = if builtin { Vec::new() } else { self.method_candidates(method) };
        if !candidates.is_empty() {
            let target = self.expr(&m.obj).0;
            let target = if pure(&m.obj) {
                target
            } else if self.branch == 0 {
                self.fresh += 1;
                let t = format!("target{}", self.fresh);
                self.line(&format!("var {}: Any = {}", t, target));
                t
            } else {
                self.unsupported(span, &format!("calling `{}` on something worked out inside `?:`, `||` or `&&`", method));
                return ("nil".into(), Kind::Any);
            };
            let a = if args.iter().any(|a| a.spread.is_some()) { self.spread_args(args) } else { self.args(args) };
            let mut call = format!("js.method({}, {}, [{}])", target, quote(method), a.join(", "));
            for (class, f, n) in candidates.into_iter().rev() {
                let given = self.pass_method(&f, n, target.clone(), a.clone(), span);
                call = format!("if js.instanceOf({}, {}) {{ {}({}) }} else {{ {} }}", target, quote(&class), f, given.join(", "), call);
            }
            return (format!("({})", call), Kind::Any);
        }
        // `crypto.getRandomValues(xs)`, or of `xs.subarray(from, to)`: the
        // list filled in place with random bytes.
        if matches!(m.obj.as_ident().map(|o| &*o.sym), Some("crypto")) && method == "getRandomValues" && args.len() == 1 {
            if let Expr::Call(sub) = args[0].expr.unwrap_parens() {
                if let Callee::Expr(c) = &sub.callee {
                    if let Expr::Member(sm) = c.unwrap_parens() {
                        if matches!(&sm.prop, MemberProp::Ident(p) if &*p.sym == "subarray") && (1..=2).contains(&sub.args.len()) {
                            let list = self.expr(&sm.obj).0;
                            let a = self.args(&sub.args);
                            return (format!("js.fillRandom({}, {}, {})", list, a[0], a.get(1).cloned().unwrap_or_else(|| "nil".into())), Kind::Any);
                        }
                    }
                }
            }
            let a = self.args(args);
            return (format!("js.fillRandom({}, nil, nil)", a[0]), Kind::Any);
        }
        // `Buffer.alloc(n)` and `Buffer.allocUnsafe(n)`: n bytes, here n zeros.
        if matches!(m.obj.as_ident().map(|o| &*o.sym), Some("Buffer")) && matches!(method, "alloc" | "allocUnsafe" | "allocUnsafeSlow") && args.len() == 1 {
            let a = self.args(args);
            return (format!("js.typedArray({})", a[0]), Kind::Any);
        }
        // `Uint8Array.of(a, b)`: a list of those.
        if m.obj.as_ident().is_some_and(|o| TYPED_ARRAYS.contains(&&*o.sym)) && method == "of" {
            let a = self.spread_args(args);
            // (A byte keeps its last 8 bits.)
            match m.obj.as_ident().map(|o| &*o.sym) {
                Some("Uint8Array") => return (format!("js.map([{}], (x: Any, i: Any, all: Any) -> {{ return js.bit(x, \"&\", 255) }})", a.join(", ")), Kind::Any),
                Some("Uint32Array") => return (format!("js.map([{}], (x: Any, i: Any, all: Any) -> {{ return js.bit(x, \">>>\", 0) }})", a.join(", ")), Kind::Any),
                Some("Float64Array") => return (format!("js.typedArray([{}])", a.join(", ")), Kind::Any),
                _ => {
                    self.unsupported(span, "`of` of this kind of array");
                    return ("nil".into(), Kind::Any);
                }
            }
        }
        // `Uint8Array.from(x, f)`: a list of numbers, as `Array.from` gives.
        if m.obj.as_ident().is_some_and(|o| TYPED_ARRAYS.contains(&&*o.sym)) && method == "from" && (1..=2).contains(&args.len()) {
            let a = self.args(args);
            return (format!("js.typedArray(js.arrayFrom({}, {}))", a[0], a.get(1).cloned().unwrap_or_else(|| "nil".into())), Kind::Any);
        }
        if let Some(o) = m.obj.as_ident().filter(|o| matches!(&*o.sym, "Math" | "JSON" | "Object" | "Array" | "Number" | "String" | "Date" | "Symbol")) {
            let spread = &*o.sym == "Math" && matches!(method, "max" | "min") && args.iter().any(|a| a.spread.is_some());
            let a = if spread { self.spread_args(args) } else { self.args(args) };
            let math = |f: &str| format!("math.{}({})", f, a.join(", "));
            match (&*o.sym, method) {
                ("Math", "random") if a.is_empty() => return (math("random"), Kind::Num),
                ("Math", "abs") => return (math("abs"), Kind::Num),
                ("Math", f @ ("floor" | "ceil")) if a.len() == 1 => return (format!("js.{}({})", f, a[0]), Kind::Num),
                ("Math", "sqrt") => return (math("sqrt"), Kind::Num),
                ("Math", "pow") => return (math("pow"), Kind::Num),
                // (Of any number of them, or of a list's: `Math.max(...xs)`.)
                ("Math", f @ ("max" | "min")) if a.len() != 2 || spread => {
                    let none = format!("js.number(\"{}Infinity\")", if f == "max" { "-" } else { "" });
                    return (format!("js.reduce([{}], (m: Any, n: Any, i: Any, all: Any) -> {{ return math.{}(js.number(m), js.number(n)) }}, [{}], false)", a.join(", "), f, none), Kind::Num);
                }
                ("Math", "max") if a.len() == 2 => return (math("max"), Kind::Num),
                ("Math", "min") if a.len() == 2 => return (math("min"), Kind::Num),
                ("Math", "round") => return (format!("js.round({})", a.join(", ")), Kind::Num),
                // `Symbol.for('k')`: the one symbol of that name, here a text
                // no program writes.
                ("Symbol", "for") if a.len() == 1 => return (format!("js.add(\"@@symbol:\", {})", a[0]), Kind::Any),
                // JavaScript's Date: `Date.now()`, `Date.UTC(y, m, d)`, `Date.parse(text)`.
                ("Date", "now") => return ("js.dateNow()".into(), Kind::Num),
                ("Date", "UTC") => return (format!("js.dateUTC([{}])", a.join(", ")), Kind::Num),
                ("Date", "parse") if a.len() == 1 => return (format!("js.dateParse({})", a[0]), Kind::Num),
                ("Number", "isFinite") if a.len() == 1 => return (format!("js.numberIsFinite({})", a[0]), Kind::Bool),
                ("Number", "parseInt") if !a.is_empty() => {
                    return (format!("js.parseInt({}, {})", a[0], a.get(1).cloned().unwrap_or_else(|| "nil".into())), Kind::Num)
                }
                ("Number", "parseFloat") if a.len() == 1 => return (format!("js.parseFloat({})", a[0]), Kind::Num),
                ("Number", "isNaN") if a.len() == 1 => return (format!("js.numberIsNaN({})", a[0]), Kind::Bool),
                ("Number", "isInteger") if a.len() == 1 => return (format!("js.numberIsInteger({})", a[0]), Kind::Bool),
                ("Math", f @ ("log" | "log2" | "log10" | "exp" | "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "atan2" | "hypot")) => {
                    let a: Vec<String> = a.iter().map(|x| format!("js.number({})", x)).collect();
                    return (format!("math.{}({})", f, a.join(", ")), Kind::Num);
                }
                ("Math", "trunc") if a.len() == 1 => return (format!("js.trunc({})", a[0]), Kind::Num),
                ("Math", "clz32") if a.len() == 1 => return (format!("js.clz32({})", a[0]), Kind::Num),
                ("Math", "sign") if a.len() == 1 => return (format!("js.sign({})", a[0]), Kind::Num),
                // `[[key, value], ...]`, the values, and a record of such pairs.
                ("Object", "entries") if a.len() == 1 => return (format!("js.invoke((of: Any) -> {{ return js.arrayFrom(js.keys(of), (k: Any, i: Any) -> {{ return [k, js.get(of, k)] }}) }}, [{}])", a[0]), Kind::Any),
                ("Object", "values") if a.len() == 1 => return (format!("js.invoke((of: Any) -> {{ return js.arrayFrom(js.keys(of), (k: Any, i: Any) -> {{ return js.get(of, k) }}) }}, [{}])", a[0]), Kind::Any),
                ("Object", "fromEntries") if a.len() == 1 => {
                    let pad = "    ".repeat(self.depth);
                    return (format!("js.invoke((of: Any) -> {{\n{pad}    var made: Any = {{}}\n{pad}    for pair in js.iterate(of) {{\n{pad}        js.set(made, js.str(js.get(pair, 0)), js.get(pair, 1))\n{pad}    }}\n{pad}    return made\n{pad}}}, [{}])", a[0]), Kind::Any);
                }
                ("Object", "keys") if a.len() == 1 => return (format!("js.keys({})", a[0]), Kind::Any),
                // `Object.hasOwn(o, k)`: whether o has the key itself.
                ("Object", "hasOwn") if a.len() == 2 => return (format!("js.hasKey({}, {})", a[0], a[1]), Kind::Bool),
                // A frozen object is the object: a port doesn't change what it froze.
                ("Object", "freeze") if a.len() == 1 => return (a[0].clone(), Kind::Any),
                // `Object.assign(target, a, b)`: their own fields copied onto target, which it gives back.
                ("Object", "assign") if !a.is_empty() => return (format!("js.assign({}, [{}])", a[0], a[1..].join(", ")), Kind::Any),
                ("Array", "isArray") if a.len() == 1 => return (format!("js.isArray({})", a[0]), Kind::Bool),
                // `String.fromCharCode(a, b)`: text from UTF-16 code units.
                ("String", "fromCharCode") => return (format!("js.fromCharCode([{}])", a.join(", ")), Kind::Str),
                // `String.fromCodePoint(n)`: text from code points (past U+FFFF too).
                ("String", "fromCodePoint") => return (format!("js.fromCodePoint([{}])", a.join(", ")), Kind::Str),
                // `Array.from(set)`, `Array.from({length: n}, (_, i) => ...)`.
                ("Array", "from") if (1..=2).contains(&a.len()) => {
                    return (format!("js.arrayFrom({}, {})", a[0], a.get(1).cloned().unwrap_or_else(|| "nil".into())), Kind::Any)
                }
                ("Object", "create") if a.len() == 1 && matches!(&*args[0].expr, Expr::Lit(Lit::Null(_))) => return ("{}".into(), Kind::Any),
                // `Object.create(C.prototype)`: an empty C, its methods C's.
                ("Object", "create") if a.len() == 1 && self.prototype_of(&args[0].expr).is_some() => {
                    let class = self.prototype_of(&args[0].expr).expect("checked");
                    return (format!("{{\"__class\": {}}}", class), Kind::Any);
                }
                ("JSON", "stringify") if a.len() == 1 => return (format!("json.stringify({})", a[0]), Kind::Str),
                ("JSON", "parse") if a.len() == 1 => return (format!("json.parse({})", a[0]), Kind::Any),
                ("Math" | "JSON" | "Object" | "Array" | "Number" | "String", _) => {
                    self.unsupported(span, &format!("`{}.{}`", o.sym, method));
                    return ("nil".into(), Kind::Any);
                }
                _ => {}
            }
        }
        // Methods of text and lists.
        let (target, of) = self.expr(&m.obj);
        if method == "replace" && args.len() == 2 && !matches!(args[1].expr.unwrap_parens(), Expr::Fn(_) | Expr::Arrow(_)) {
            if let Some((exp, flags)) = self.regex_of(&args[0].expr) {
                // (A name may hold a function: what's replaced goes through it.)
                return match self.expr(&args[1].expr) {
                    (r, Kind::Str) => (format!("js.replace({}, {}, {}, {})", target, quote(&exp), quote(&flags), r), Kind::Str),
                    (r, _) => (format!("js.method({}, \"replace\", [js.regex({}, {}), {}])", target, quote(&exp), quote(&flags), r), Kind::Any),
                };
            }
        }
        // `text.replace(pattern, replacement)` where either is only known when it runs
        // (a regular expression or text; text or a function).
        if matches!(method, "replace" | "replaceAll") && args.len() == 2 {
            let pattern = self.expr(&args[0].expr).0;
            let with = match args[1].expr.unwrap_parens() {
                e @ (Expr::Fn(_) | Expr::Arrow(_)) => self.callback(e, 0),
                e => self.expr(e).0,
            };
            return (format!("js.method({}, {}, [{}, {}])", target, quote(method), pattern, with), Kind::Any);
        }
        if method == "split" && !args.is_empty() && !matches!(&*args[0].expr, Expr::Lit(Lit::Str(_))) {
            let a = self.args(args);
            return (format!("js.method({}, \"split\", [{}])", target, a.join(", ")), Kind::Any);
        }
        if matches!(method, "map" | "filter" | "every" | "some" | "forEach" | "find" | "findIndex") && args.len() == 1 {
            let f = self.callback(&args[0].expr, 3);
            let kind = match method {
                "every" | "some" => Kind::Bool,
                "findIndex" => Kind::Num,
                _ => Kind::Any,
            };
            return (format!("js.{}({}, {})", method, target, f), kind);
        }
        // `xs.reduce((sum, x) => sum + x, 0)`, with or without its start.
        if matches!(method, "reduce" | "reduceRight") && (1..=2).contains(&args.len()) {
            let f = self.callback(&args[0].expr, 4);
            let start = match args.get(1) {
                Some(s) => format!("[{}]", self.expr(&s.expr).0),
                None => "[]".into(),
            };
            return (format!("js.reduce({}, {}, {}, {})", target, f, start, method == "reduceRight"), Kind::Any);
        }
        if method == "sort" && args.len() <= 1 {
            let f = match args.first() {
                Some(a) => self.callback(&a.expr, 2),
                None => "nil".into(),
            };
            return (format!("js.sort({}, {})", target, f), Kind::Any);
        }
        // `[].concat(...lists)`, `o.add(...pair)`: as many as there are then.
        if args.iter().any(|a| a.spread.is_some()) {
            let a = self.spread_args(args);
            return (format!("js.method({}, {}, [{}])", target, quote(method), a.join(", ")), Kind::Any);
        }
        let a = self.args(args);
        let string = |f: &str, extra: &[String]| {
            let mut all = vec![target.clone()];
            all.extend(extra.iter().cloned());
            format!("string.{}({})", f, all.join(", "))
        };
        match (method, a.len()) {
            // (Of what may not be text: as JavaScript, which throws on nothing.)
            ("toLowerCase" | "toUpperCase" | "trim", 0) if of != Kind::Str => (format!("js.method({}, {}, [])", target, quote(method)), Kind::Any),
            ("toLowerCase", 0) => (string("toLower", &[]), Kind::Str),
            ("toUpperCase", 0) => (string("toUpper", &[]), Kind::Str),
            ("trim", 0) => (string("trim", &[]), Kind::Str),
            ("startsWith", 1) => (string("startsWith", &a), Kind::Bool),
            ("endsWith", 1) => (string("endsWith", &a), Kind::Bool),
            // `s.startsWith(x, at)`: from `at` on (as substring, clamped);
            // `s.endsWith(x, end)`: the text before `end`.
            ("matchAll", 1) => (format!("js.matchAll({}, {})", target, a[0]), Kind::Any),
            ("startsWith", 2) => (format!("string.startsWith(js.substring({}, {}, nil), {})", target, a[1], a[0]), Kind::Bool),
            ("endsWith", 2) => (format!("string.endsWith(js.substring({}, 0, {}), {})", target, a[1], a[0]), Kind::Bool),
            ("toString", 0) => (format!("js.toString({})", target), Kind::Any),
            // `d.valueOf()`: a date's time, anything else itself.
            ("valueOf", 0) if !target.contains('(') => (format!("(if js.builtInstanceOf({t}, \"Date\") {{ js.number({t}) }} else {{ {t} }})", t = target), Kind::Any),
            // `n.toString(16)`: a number in a base.
            ("toString", 1) if !matches!(args[0].expr.unwrap_parens(), Expr::Lit(Lit::Str(_))) => (format!("js.radix({}, {})", target, a[0]), Kind::Str),
            // A buffer's bytes as text: one character a byte (latin1), or UTF-8.
            ("toString", 1) if matches!(args[0].expr.unwrap_parens(), Expr::Lit(Lit::Str(s)) if matches!(&*s.value.to_string_lossy(), "latin1" | "binary" | "ascii")) => {
                (format!("js.fromCharCode({})", target), Kind::Str)
            }
            ("toString", 1) if matches!(args[0].expr.unwrap_parens(), Expr::Lit(Lit::Str(s)) if matches!(&*s.value.to_string_lossy(), "utf8" | "utf-8")) => {
                (format!("string.fromBytes({})", target), Kind::Str)
            }
            // A Map's or a Set's, as a list.
            ("keys" | "values" | "entries", 0) => (format!("js.method({}, {}, [])", target, quote(method)), Kind::Any),
            ("normalize", 0) => (format!("unicode.normalize({}, \"NFC\")", self.text_of(target.to_string(), pure(&m.obj))), Kind::Str),
            ("normalize", 1) => (format!("unicode.normalize({}, js.str({} ?? \"NFC\"))", self.text_of(target.to_string(), pure(&m.obj)), a[0]), Kind::Str),
            ("toFixed", 0) => (format!("js.toFixed({}, 0)", target), Kind::Str),
            ("toFixed", 1) => (format!("js.toFixed({}, {})", target, a[0]), Kind::Str),
            ("split", 1) => (format!("js.split({}, {})", target, a[0]), Kind::Any),
            ("charCodeAt", 0) => (format!("js.charCodeAt({}, 0)", target), Kind::Num),
            ("charCodeAt", 1) => (format!("js.charCodeAt({}, {})", target, a[0]), Kind::Num),
            ("substring", 1) => (format!("js.substring({}, {}, nil)", target, a[0]), Kind::Str),
            ("substring", 2) => (format!("js.substring({}, {}, {})", target, a[0], a[1]), Kind::Str),
            ("indexOf", 1) => (format!("js.indexOf({}, {}, nil)", target, a[0]), Kind::Num),
            ("indexOf", 2) => (format!("js.indexOf({}, {}, {})", target, a[0], a[1]), Kind::Num),
            ("lastIndexOf", 1) => (format!("js.lastIndexOf({}, {}, nil)", target, a[0]), Kind::Num),
            ("lastIndexOf", 2) => (format!("js.lastIndexOf({}, {}, {})", target, a[0], a[1]), Kind::Num),
            ("substr", 1) => (format!("js.substr({}, {}, nil)", target, a[0]), Kind::Str),
            ("substr", 2) => (format!("js.substr({}, {}, {})", target, a[0], a[1]), Kind::Str),
            ("slice", 0) => (format!("js.slice({}, nil, nil)", target), Kind::Any),
            ("slice", 1) => (format!("js.slice({}, {}, nil)", target, a[0]), Kind::Any),
            ("slice", 2) => (format!("js.slice({}, {}, {})", target, a[0], a[1]), Kind::Any),
            ("push", 1) => (format!("js.push({}, {})", target, a[0]), Kind::Num),
            ("push", _) => (format!("js.number(js.method({}, \"push\", [{}]))", target, a.join(", ")), Kind::Num),
            ("join", 0) => (format!("js.join({}, nil)", target), Kind::Str),
            ("join", 1) => (format!("js.join({}, {})", target, a[0]), Kind::Str),
            // `res.getHeader(name)`: a function kept in an object, called.
            // (A built-in method of text, lists or numbers isn't this: it's
            // reported, so a missing one doesn't fail only when it runs.)
            // `overrides.has(x)` of a value that may be a Map or a Set: a
            // function the value keeps, or else the collection's method.
            // `it.next()`: an iterator's own `next`, or `matchAll`'s.
            (m @ ("has" | "add" | "delete" | "clear" | "get" | "set" | "next"), _) if self.branch == 0 || !target.contains('(') => {
                let t = if target.contains('(') {
                    self.fresh += 1;
                    let t = format!("target{}", self.fresh);
                    self.line(&format!("var {}: Any = {}", t, target));
                    t
                } else {
                    target.clone()
                };
                (
                    format!(
                        "(if js.get({t}, {m}) == nil {{ js.method({t}, {m}, [{a}]) }} else {{ js.callField({t}, {m}, [{a}]) }})",
                        t = t,
                        m = quote(m),
                        a = a.join(", ")
                    ),
                    Kind::Any,
                )
            }
            // `tag.keys(source)`: the built-in `keys` takes nothing, so this is
            // a function the object holds.
            (m @ ("keys" | "values" | "entries"), 1..) => (format!("js.callField({}, {}, [{}])", target, quote(m), a.join(", ")), Kind::Any),
            (m, _) if !BUILT_IN_METHODS.contains(&m) => (format!("js.callField({}, {}, [{}])", target, quote(m), a.join(", ")), Kind::Any),
            // The rest of text's and lists' methods that take no function.
            ("includes", _) => (format!("js.truthy(js.method({}, \"includes\", [{}]))", target, a.join(", ")), Kind::Bool),
            ("test", 1) => (format!("js.truthy(js.method({}, \"test\", [{}]))", target, a[0]), Kind::Bool),
            (m, _) if JS_METHODS.contains(&m) => (format!("js.method({}, {}, [{}])", target, quote(m), a.join(", ")), Kind::Any),
            _ => {
                self.unsupported(span, &format!("the method `{}`", method));
                ("nil".into(), Kind::Any)
            }
        }
    }

    /// `new TypeError(message)`. An `Error` thrown where it's made, which
    /// nothing can give fields to, is an exception of Damn's own.
    fn error(&self, name: &str, message: Option<&String>) -> String {
        match (name, message) {
            ("Error", m) if self.thrown => format!("exception.create(js.str({}))", m.map_or("\"\"", |m| m)),
            (_, m) => format!("js.error({}, {})", quote(name), m.map_or("nil", |m| m)),
        }
    }

    fn new_expr(&mut self, n: &NewExpr) -> (String, Kind) {
        if let Expr::Ident(i) = &*n.callee {
            if ERRORS.contains(&&*i.sym) {
                let args = self.args(n.args.as_deref().unwrap_or(&[]));
                return (self.error(&i.sym, args.first()), Kind::Any);
            }
        }
        // `new RegExp(source, flags)`: a regular expression as a value.
        if matches!(&*n.callee, Expr::Ident(i) if &*i.sym == "RegExp") && n.args.as_ref().is_some_and(|a| (1..=2).contains(&a.len())) {
            let args = self.args(n.args.as_deref().unwrap_or(&[]));
            let flags = args.get(1).cloned().unwrap_or_else(|| "\"\"".into());
            return (format!("js.regex({}, {})", args[0], flags), Kind::Any);
        }
        // `new Uint8Array(n)` (or a name for it): a list of n zeros, or of
        // the numbers it's given. Typed arrays are lists of numbers here.
        if self.typed_constructor(&n.callee) && n.args.as_ref().is_none_or(|a| a.len() <= 1) {
            let args = self.args(n.args.as_deref().unwrap_or(&[]));
            return (args.first().map_or("[]".into(), |a| format!("js.typedArray({})", a)), Kind::Any);
        }
        // `new Set(items)`, `new Map(pairs)`: JavaScript's collections.
        if let Expr::Ident(i) = &*n.callee {
            // (A WeakMap or WeakSet is one too: keyed by its objects, by identity
            // as a Map is, only it doesn't let them go before it does.)
            if matches!(&*i.sym, "Set" | "Map" | "WeakSet" | "WeakMap") && n.args.as_ref().is_none_or(|a| a.len() <= 1) {
                let args = self.args(n.args.as_deref().unwrap_or(&[]));
                let kind = if matches!(&*i.sym, "Set" | "WeakSet") { "set" } else { "map" };
                return (format!("js.collection({}, {})", quote(kind), args.first().cloned().unwrap_or_else(|| "nil".into())), Kind::Any);
            }
        }
        // `new Date(...)`: JavaScript's dates (see the `js` module). `new
        // d.constructor(v)`, for a date d (date-fns' `constructFrom`), too.
        let is_date = matches!(&*n.callee, Expr::Ident(i) if &*i.sym == "Date" && self.is_global(&n.callee, "Date"))
            || matches!(&*n.callee, Expr::Member(m) if matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "constructor"));
        if is_date {
            let args = self.args(n.args.as_deref().unwrap_or(&[]));
            return (format!("js.date([{}])", args.join(", ")), Kind::Any);
        }
        // `new C(0)` for a variable or parameter C (a constructor passed in).
        if let Expr::Ident(i) = &*n.callee {
            if self.scopes.iter().chain(&self.params).any(|s| s.contains(&*i.sym)) {
                let args = self.args(n.args.as_deref().unwrap_or(&[]));
                return (format!("js.construct({}, [{}])", escape_name(&i.sym), args.join(", ")), Kind::Any);
            }
        }
        // `new Array(n)`: a list of n empty places.
        if matches!(&*n.callee, Expr::Ident(i) if &*i.sym == "Array") && n.args.as_ref().is_some_and(|a| a.len() == 1) {
            let args = self.args(n.args.as_deref().unwrap_or(&[]));
            return (format!("js.array({})", args[0]), Kind::Any);
        }
        if let Expr::Ident(i) = &*n.callee {
            if let Some((prefix, class)) = self.class_of(&i.sym) {
                let given = n.args.as_deref().unwrap_or(&[]);
                let args = if given.iter().any(|a| a.spread.is_some()) { self.spread_args(given) } else { self.args(given) };
                let f = format!("{}_new", class);
                let lib = match prefix.is_empty() {
                    true => None,
                    false => self.imports.get(&*i.sym).map(|imp| &imp.lib).or_else(|| self.picked.get(&*i.sym).map(|(_, lib, _)| lib)),
                };
                let (count, variadic) = match lib {
                    None => (self.arity.get(&f).copied(), self.variadic.contains(&f)),
                    Some(lib) => (lib.arity.get(&f).copied(), lib.variadic.contains(&f)),
                };
                let args = self.pass(variadic, count, args, n.span);
                return (format!("{}{}({})", prefix, f, args.join(", ")), Kind::Any);
            }
        }
        // `new semver.SemVer('1.2.3')`: a class another module offers.
        if let Expr::Member(m) = &*n.callee {
            if let (Expr::Ident(o), MemberProp::Ident(p)) = (&*m.obj, &m.prop) {
                if let Some(imp) = self.imports.get(&*o.sym) {
                    if imp.lib.classes.contains_key(&*p.sym) && !self.scopes.iter().chain(&self.params).any(|s| s.contains(&*o.sym)) {
                        let (alias, lib) = (imp.alias.clone(), imp.lib.clone());
                        let f = format!("{}_new", p.sym);
                        let given = n.args.as_deref().unwrap_or(&[]);
                        let args = if given.iter().any(|a| a.spread.is_some()) { self.spread_args(given) } else { self.args(given) };
                        let args = self.pass(lib.variadic.contains(&f), lib.arity.get(&f).copied(), args, n.span);
                        return (format!("{}.{}({})", alias, f, args.join(", ")), Kind::Any);
                    }
                }
            }
        }
        // `new Papa.Parser(config)`: a constructor the value holds, called
        // as JavaScript calls it.
        if let Expr::Member(m) = &*n.callee {
            if matches!(&m.prop, MemberProp::Ident(_)) && !matches!(&*m.obj, Expr::Ident(o) if JS_GLOBALS.contains(&&*o.sym) && !self.module_vars.contains(&escape_name(&o.sym)) && !self.scopes.iter().chain(&self.params).any(|s| s.contains(&*o.sym))) {
                let f = self.expr(&n.callee).0;
                let args = self.args(n.args.as_deref().unwrap_or(&[]));
                return (format!("js.construct({}, [{}])", f, args.join(", ")), Kind::Any);
            }
        }
        self.unsupported(n.span, "`new` of anything but an error or a constructor of the package");
        ("nil".into(), Kind::Any)
    }

    /// Whether `e` names a typed array's constructor: `Uint8Array` and the
    /// like, a name given one, or `typeof Uint8Array !== 'undefined' ? Uint8Array : Array`.
    fn typed_constructor(&self, e: &Expr) -> bool {
        match e.unwrap_parens() {
            Expr::Ident(i) => TYPED_ARRAYS.contains(&&*i.sym) || self.typed.contains(&*i.sym),
            Expr::Cond(c) => {
                let either = |x: &Expr| self.typed_constructor(x) || matches!(x.unwrap_parens(), Expr::Ident(i) if &*i.sym == "Array");
                either(&c.cons) && either(&c.alt) && (self.typed_constructor(&c.cons) || self.typed_constructor(&c.alt))
            }
            _ => false,
        }
    }

    /// `C.k` of a class C taken from another module, whose static k is a
    /// function or a value there: its name in that module, and whether it's
    /// a function (with its parameters).
    /// `C.prototype` and a method of class C (one that doesn't take every
    /// argument as a list): the function and how many it takes, `this` first.
    fn prototype_method(&self, proto: &Expr, method: &str) -> Option<(String, usize)> {
        let Expr::Member(pm) = proto.unwrap_parens() else { return None };
        let (Expr::Ident(c), MemberProp::Ident(p)) = (&*pm.obj, &pm.prop) else { return None };
        if &*p.sym != "prototype" || self.scopes.iter().chain(&self.params).any(|s| s.contains(&*c.sym)) {
            return None;
        }
        let (prefix, class) = self.class_of(&c.sym)?;
        if prefix.is_empty() {
            // Its own method, or the one it has from a parent (`super.m()`).
            let mut class = class;
            for _ in 0..32 {
                // (After the class's name a method keeps its own: `Shape_describe`.)
                for f in [format!("{}_{}", class, method), format!("{}_{}", class, escape_name(method))] {
                    if let Some(n) = self.arity.get(&f) {
                        return (!self.variadic.contains(&f)).then_some((f, *n));
                    }
                }
                match self.extends.get(&class) {
                    Some(parent) if !parent.contains('.') => class = escape_name(parent),
                    _ => return None,
                }
            }
            return None;
        }
        let lib = self.picked.get(&*c.sym).map(|(_, lib, _)| lib).or_else(|| self.imports.get(&*c.sym).map(|i| &i.lib))?;
        let f = lib.classes.get(&class)?.get(method)?;
        let n = *lib.arity.get(f)?;
        (!lib.variadic.contains(f)).then(|| (format!("{}{}", prefix, f), n))
    }

    fn imported_static(&self, obj: &Expr, k: &str) -> Option<(String, Option<usize>)> {
        let Expr::Ident(o) = obj else { return None };
        if self.scopes.iter().chain(&self.params).any(|s| s.contains(&*o.sym)) {
            return None;
        }
        let (alias, lib, f) = self.picked.get(&*o.sym)?;
        let n = escape_name(&static_name(f, k));
        if let Some(arity) = lib.arity.get(&n) {
            return Some((format!("{}.{}", alias, n), Some(*arity)));
        }
        lib.values.contains(&n).then(|| (format!("{}.{}", alias, n), None))
    }

    fn member(&mut self, m: &MemberExpr) -> (String, Kind) {
        // JavaScript's Math constants (`Math.PI`): their values.
        if let (Expr::Ident(o), MemberProp::Ident(p)) = (&*m.obj, &m.prop) {
            if &*o.sym == "Math" && !self.scopes.iter().chain(&self.params).any(|s| s.contains("Math")) {
                let v = match &*p.sym {
                    "PI" => Some("math.pi"),
                    "E" => Some("math.e"),
                    "LN2" => Some("0.6931471805599453"),
                    "LN10" => Some("2.302585092994046"),
                    "LOG2E" => Some("1.4426950408889634"),
                    "LOG10E" => Some("0.4342944819032518"),
                    "SQRT2" => Some("1.4142135623730951"),
                    "SQRT1_2" => Some("0.7071067811865476"),
                    _ => None,
                };
                if let Some(v) = v {
                    return (v.to_string(), Kind::Num);
                }
            }
        }
        // `this.constructor.name`: the name of the object's class.
        if let (Expr::Member(of), MemberProp::Ident(p)) = (m.obj.unwrap_parens(), &m.prop) {
            if &*p.sym == "name" && matches!(&*of.obj, Expr::This(_)) && matches!(&of.prop, MemberProp::Ident(c) if &*c.sym == "constructor") {
                let this = self.expr(&of.obj).0;
                return (format!("js.get({}, \"__class\")", this), Kind::Any);
            }
        }
        if ArrayFields::holds(&m.obj, &m.prop) {
            let obj = self.expr(&m.obj).0;
            return (format!("js.get({}, {})", obj, quote(&string_key(&m.prop).expect("an identifier"))), Kind::Any);
        }
        if let MemberProp::Ident(p) = &m.prop {
            match self.imported_static(&m.obj, &p.sym) {
                Some((name, None)) => return (name, Kind::Any),
                // `_Lexer.lex` as a value: a function that calls the static.
                Some((name, Some(n))) => {
                    let names: Vec<String> = (0..n).map(|i| format!("a{}", i)).collect();
                    let typed: Vec<String> = names.iter().map(|a| format!("{}: Any", a)).collect();
                    return (format!("(({}) -> {{ return {}({}) }})", typed.join(", "), name, names.join(", ")), Kind::Any);
                }
                None => {}
            }
            // `C.prototype` as a value (`const proto = C.prototype;
            // proto.parse`): C's own methods, each a function that takes the
            // `this` it's called with.
            if &*p.sym == "prototype" {
                if let Expr::Ident(c) = &*m.obj {
                    if let Some((prefix, class)) = self.class_of(&c.sym).filter(|(prefix, _)| prefix.is_empty()) {
                        let _ = prefix;
                        return (format!("js.prototype({}_class)", class), Kind::Any);
                    }
                }
            }
            // `C.prototype.m` as a value: C's method, a function that takes
            // the `this` it's called with (`fns.emStrong.call(lexer, src)`).
            if let Some((f, n)) = self.prototype_method(&m.obj, &p.sym) {
                let names: Vec<String> = (0..n.max(1)).map(|i| if i == 0 { "this_".to_string() } else { format!("a{}", i) }).collect();
                let typed: Vec<String> = names.iter().map(|a| format!("{}: Any", a)).collect();
                return (format!("js.thisFunction(({}) -> {{ return {}({}) }})", typed.join(", "), f, names.join(", ")), Kind::Any);
            }
        }
        // `Number.POSITIVE_INFINITY` and Number's other constants.
        if let (Expr::Ident(o), MemberProp::Ident(p)) = (&*m.obj, &m.prop) {
            if &*o.sym == "Number" {
                let v = match &*p.sym {
                    "POSITIVE_INFINITY" => Some("js.number(\"Infinity\")"),
                    "NEGATIVE_INFINITY" => Some("js.number(\"-Infinity\")"),
                    "NaN" => Some("js.number(\"NaN\")"),
                    "MAX_SAFE_INTEGER" => Some("9007199254740991.0"),
                    "MIN_SAFE_INTEGER" => Some("-9007199254740991.0"),
                    "EPSILON" => Some("2.220446049250313e-16"),
                    "MAX_VALUE" => Some("1.7976931348623157e308"),
                    "MIN_VALUE" => Some("5e-324"),
                    _ => None,
                };
                if let Some(v) = v {
                    return (v.to_string(), Kind::Num);
                }
            }
        }
        // `x.__proto__` and what's read from it: JavaScript's lookup.
        let proto = |p: &MemberProp| matches!(p, MemberProp::Ident(i) if &*i.sym == "__proto__");
        if proto(&m.prop) || matches!(&*m.obj, Expr::Member(o) if proto(&o.prop)) {
            if let MemberProp::Ident(p) = &m.prop {
                let obj = self.expr(&m.obj).0;
                return (format!("js.get({}, {})", obj, quote(&p.sym)), Kind::Any);
            }
        }
        // `match.index`, where `match = re.exec(text)`.
        if let (Expr::Ident(o), MemberProp::Ident(p)) = (&*m.obj, &m.prop) {
            if &*p.sym == "index" {
                if let Some((exp, flags, text)) = self.matches.get(&*o.sym).cloned() {
                    return (format!("js.search({}, {}, {})", text, quote(&exp), quote(&flags)), Kind::Num);
                }
                if let Some(state) = self.exec_states.get(&*o.sym) {
                    return (format!("js.number(js.get({}, \"index\"))", state), Kind::Num);
                }
            }
            // `match.index`, `.input` and `.groups` of what `exec` gave,
            // read from beside its items.
            if matches!(&*p.sym, "index" | "input" | "groups") && self.match_results.contains(&*o.sym) {
                return (format!("js.get({}, {})", escape_name(&o.sym), quote(&p.sym)), Kind::Any);
            }
            // `err.message` in a `catch`: the exception's message.
            if &*p.sym == "message" && self.caught.contains(&escape_name(&o.sym)) {
                return (format!("exception.message({})", escape_name(&o.sym)), Kind::Str);
            }
            // `err.code`: whatever was thrown, a field of it or nothing.
            if self.caught.contains(&escape_name(&o.sym)) {
                return (format!("js.get({}, {})", escape_name(&o.sym), quote(&p.sym)), Kind::Any);
            }
            if &*p.sym == "lastIndex" {
                if let Some(state) = self.regex_state(&m.obj) {
                    return (format!("js.number(js.get({}, \"lastIndex\"))", state), Kind::Num);
                }
            }
        }
        if let MemberProp::Ident(p) = &m.prop {
            let key = escape_name(&p.sym);
            // `exports.types` inside the module: its variable.
            if is_exports(&m.obj) && self.values.contains(&key) {
                if self.scopes.iter().chain(&self.params).any(|s| s.contains(&*p.sym)) {
                    self.unsupported(m.span, &format!("`exports.{}` where `{}` is also a local name", p.sym, p.sym));
                }
                return (key, Kind::Any);
            }
            // `mime.types`: a variable another module exports.
            if let Expr::Ident(o) = &*m.obj {
                if let Some(i) = self.imports.get(&*o.sym) {
                    if i.lib.values.contains(&key) {
                        return (format!("{}.{}", i.alias, key), Kind::Any);
                    }
                    // `identifiers.compareIdentifiers` as a value: a lambda that calls it.
                    if let Some(n) = i.lib.arity.get(&key).copied() {
                        // (A class: a function that makes one, which `new` of the value calls.)
                        let new = format!("{}_new", key);
                        let (key, n) = match i.lib.arity.get(&new) {
                            Some(n) if i.lib.classes.contains_key(&key) => (new, *n),
                            _ => (key, n),
                        };
                        return (calling(&format!("{}.{}", i.alias, key), n, i.lib.variadic.contains(&key)), Kind::Any);
                    }
                }
            }
        }
        // `counts[header]` of an object with no prototype: what it holds.
        if let (Expr::Ident(o), MemberProp::Computed(c)) = (&*m.obj, &m.prop) {
            if self.bare.contains(&*o.sym) && matches!(&*c.expr, Expr::Ident(_) | Expr::Lit(_)) {
                let (obj, key) = (self.expr(&m.obj).0, self.expr(&c.expr).0);
                return (format!("(if js.hasKey({o}, {k}) {{ js.get({o}, {k}) }} else {{ nil }})", o = obj, k = key), Kind::Any);
            }
        }
        let (obj, _) = self.expr(&m.obj);
        match &m.prop {
            MemberProp::Ident(p) if &*p.sym == "size" && m.obj.as_ident().is_some_and(|o| self.collections.contains(&*o.sym)) => {
                (format!("js.number(js.get({}, \"size\"))", obj), Kind::Num)
            }
            // `this.map.size`: a Map's or a Set's size, or a record's key.
            MemberProp::Ident(p) if &*p.sym == "size" => (format!("js.get({}, \"size\")", obj), Kind::Any),
            MemberProp::Ident(p) if &*p.sym == "length" => (format!("{}.length", wrap(&obj)), Kind::Num),
            // In the tests, what they read is looked up as JavaScript does (a list's
            // or a number's key is undefined).
            MemberProp::Ident(p) if self.lib.is_some() => (format!("js.get({}, {})", obj, quote(&p.sym)), Kind::Any),
            // `f.prototype` of a value (date-fns' `isConstructor`): a ported
            // function has none, as `js.get` says on every target.
            // (`value[Symbol.toPrimitive]`, of a value that may be a list.)
            MemberProp::Computed(c) if matches!(&*c.expr, Expr::Lit(Lit::Str(k)) if k.value.to_string_lossy().starts_with("@@symbol:")) => {
                let key = self.expr(&c.expr).0;
                (format!("js.get({}, {})", obj, key), Kind::Any)
            }
            MemberProp::Ident(p) if matches!(&*p.sym, "prototype" | "constructor") => (format!("js.get({}, {})", obj, quote(&p.sym)), Kind::Any),
            // `this.validate` where a class may extend this one, or a class's
            // method read off an object: its class's (or a parent's) method,
            // as JavaScript's prototype chain gives, unless it has its own.
            MemberProp::Ident(p) if self.inherits && (matches!(&*m.obj, Expr::This(_)) || !self.method_candidates(&p.sym).is_empty()) => {
                (format!("js.get({}, {})", obj, quote(&p.sym)), Kind::Any)
            }
            MemberProp::Ident(p) => (format!("{}[{}]", wrap(&obj), quote(&p.sym)), Kind::Any),
            MemberProp::Computed(c) => match &*c.expr {
                Expr::Lit(Lit::Str(k)) if self.lib.is_some() => (format!("js.get({}, {})", obj, quote(&k.value.to_atom_lossy())), Kind::Any),
                Expr::Lit(Lit::Str(k)) => (format!("{}[{}]", wrap(&obj), quote(&k.value.to_atom_lossy())), Kind::Any),
                // `a[i]`: undefined past the end, a character of text.
                key => {
                    let key = self.expr(key).0;
                    (format!("js.get({}, {})", obj, key), Kind::Any)
                }
            },
            MemberProp::PrivateName(p) => {
                self.unsupported(p.span, "a private field");
                ("nil".into(), Kind::Any)
            }
        }
    }

    fn object(&mut self, o: &ObjectLit) -> (String, Kind) {
        // `{...a, b: 1}`: the parts merged in order, as `Object.assign` would.
        if o.props.iter().any(|p| matches!(p, PropOrSpread::Spread(_))) {
            let mut parts = Vec::new();
            let mut run: Vec<PropOrSpread> = Vec::new();
            for p in &o.props {
                match p {
                    PropOrSpread::Spread(s) => {
                        if !run.is_empty() {
                            parts.push(self.object(&ObjectLit { span: o.span, props: std::mem::take(&mut run) }).0);
                        }
                        parts.push(self.expr(&s.expr).0);
                    }
                    other => run.push(other.clone()),
                }
            }
            if !run.is_empty() {
                parts.push(self.object(&ObjectLit { span: o.span, props: run }).0);
            }
            return (format!("js.merge([{}])", parts.join(", ")), Kind::Any);
        }
        // `{ a: 1, [key]: value }`: an object whose keys are set in turn.
        let computed = |p: &PropOrSpread| match p {
            PropOrSpread::Prop(p) => match &**p {
                Prop::KeyValue(KeyValueProp { key: PropName::Computed(k), value }) => Some((k.expr.clone(), value.clone())),
                Prop::Method(m) if !uses_this(&m.function) => match &m.key {
                    PropName::Computed(k) => Some((k.expr.clone(), Box::new(Expr::Fn(FnExpr { ident: None, function: m.function.clone() })))),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        };
        if let Some(first) = o.props.iter().position(|p| computed(p).is_some()) {
            self.fresh += 1;
            let made = format!("made{}", self.fresh);
            let text = self.in_place(|p| {
                let start = p.object(&ObjectLit { span: o.span, props: o.props[..first].to_vec() }).0;
                p.line(&format!("var {}: Any = {}", made, start));
                for prop in &o.props[first..] {
                    match computed(prop) {
                        Some((key, value)) => {
                            let key = p.expr(&key).0;
                            let value = match &*value {
                                f @ (Expr::Fn(_) | Expr::Arrow(_)) => p.callback(f, 0),
                                e => p.expr(e).0,
                            };
                            p.line(&format!("js.set({}, {}, {})", made, key, value));
                        }
                        None => {
                            let more = p.object(&ObjectLit { span: o.span, props: vec![prop.clone()] }).0;
                            p.line(&format!("{} = js.merge([{}, {}])", made, made, more));
                        }
                    }
                }
                made.clone()
            });
            return (text, Kind::Any);
        }
        let mut fields = Vec::new();
        for p in &o.props {
            let PropOrSpread::Prop(p) = p else {
                self.unsupported(o.span, "a spread in an object");
                continue;
            };
            match &**p {
                Prop::KeyValue(kv) => {
                    let key = match &kv.key {
                        PropName::Ident(i) => i.sym.to_string(),
                        PropName::Str(s) => s.value.to_atom_lossy().to_string(),
                        PropName::Num(n) => number_text(n.value, None),
                        other => {
                            self.unsupported(other.span(), "a computed key");
                            continue;
                        }
                    };
                    let value = self.expr(&kv.value).0;
                    fields.push(format!("{}: {}", quote(&key), value));
                }
                // `{ ordinalNumber }`: the name's value, as `{ ordinalNumber: ordinalNumber }`.
                Prop::Shorthand(i) => {
                    let value = self.expr(&Expr::Ident(i.clone())).0;
                    fields.push(format!("{}: {}", quote(&i.sym), value))
                }
                // `{ record(a) { ... } }`: a function kept in the object (no `this`).
                Prop::Method(m) if !m.function.is_async && !m.function.is_generator && !uses_this(&m.function) => {
                    let key = match &m.key {
                        PropName::Ident(i) => i.sym.to_string(),
                        PropName::Str(s) => s.value.to_atom_lossy().to_string(),
                        other => {
                            self.unsupported(other.span(), "a computed key");
                            continue;
                        }
                    };
                    let f = self.callback(&Expr::Fn(FnExpr { ident: None, function: m.function.clone() }), 0);
                    fields.push(format!("{}: {}", quote(&key), f));
                }
                other => self.unsupported(other.span(), "a method or getter in an object"),
            }
        }
        (format!("{{{}}}", fields.join(", ")), Kind::Any)
    }
}

// ---------------------------------------------------------------- the tests

/// Port mocha + expect.js (or node's assert) tests into `spec` / `feat` blocks.
#[cfg(test)]
fn port_tests(source: &str, label: &str, lib: &Rc<Library>) -> Result<String> {
    port_tests_in(source, label, lib, &HashMap::new(), &[], &TestFiles::default())
}

/// Where a test file is (its folder) and the package it's in: the sample
/// files it reads (`fs.readFileSync(__dirname + '/sample.csv', 'utf8')`)
/// are written into the port.
#[derive(Default)]
struct TestFiles {
    here: Option<PathBuf>,
    package: Option<PathBuf>,
}

/// `fs.readFileSync(__dirname + '/sample.csv', 'utf8')` (or
/// `path.join(__dirname, 'sample.csv')`) of a small text file of the
/// package: its text, read while porting (on every target the same).
fn sample_files(body: &mut [Stmt], files: &TestFiles) {
    let (Some(here), Some(package)) = (&files.here, &files.package) else { return };
    struct Samples<'a> {
        here: &'a Path,
        package: PathBuf,
    }
    fn text(e: &Expr) -> Option<String> {
        match e {
            Expr::Lit(Lit::Str(s)) => Some(s.value.to_atom_lossy().to_string()),
            Expr::Tpl(t) if t.exprs.is_empty() => t.quasis.first().and_then(|q| q.cooked.as_ref()).map(|c| c.to_atom_lossy().to_string()),
            _ => None,
        }
    }
    fn is_dirname(e: &Expr) -> bool {
        matches!(e, Expr::Ident(i) if &*i.sym == "__dirname")
    }
    impl Samples<'_> {
        /// The file a path written in the tests names, under the test's folder.
        fn file(&self, e: &Expr) -> Option<PathBuf> {
            let relative = match e {
                Expr::Bin(b) if b.op == BinaryOp::Add && is_dirname(&b.left) => text(&b.right)?,
                Expr::Call(CallExpr { callee: Callee::Expr(f), args, .. })
                    if args.len() >= 2
                        && is_dirname(&args[0].expr)
                        && matches!(&**f, Expr::Member(m) if matches!((&*m.obj, &m.prop), (Expr::Ident(o), MemberProp::Ident(p)) if &*o.sym == "path" && matches!(&*p.sym, "join" | "resolve"))) =>
                {
                    let mut parts = Vec::new();
                    for a in &args[1..] {
                        parts.push(text(&a.expr)?);
                    }
                    parts.join("/")
                }
                _ => return None,
            };
            let path = self.here.join(relative.trim_start_matches('/')).canonicalize().ok()?;
            path.starts_with(&self.package).then_some(path)
        }
    }
    impl swc_core::ecma::visit::VisitMut for Samples<'_> {
        fn visit_mut_expr(&mut self, e: &mut Expr) {
            use swc_core::ecma::visit::VisitMutWith;
            e.visit_mut_children_with(self);
            let Expr::Call(c) = e else { return };
            let Callee::Expr(f) = &c.callee else { return };
            let reads = matches!(&**f, Expr::Member(m) if matches!((&*m.obj, &m.prop), (Expr::Ident(o), MemberProp::Ident(p)) if &*o.sym == "fs" && &*p.sym == "readFileSync"));
            let as_text = match c.args.get(1).map(|a| &*a.expr) {
                Some(e @ Expr::Lit(Lit::Str(_))) => matches!(text(e).as_deref(), Some("utf8" | "utf-8")),
                Some(Expr::Object(o)) => o.props.iter().any(|p| matches!(p, PropOrSpread::Prop(p) if matches!(&**p, Prop::KeyValue(kv) if prop_key(&kv.key).as_deref() == Some("encoding") && matches!(text(&kv.value).as_deref(), Some("utf8" | "utf-8"))))),
                _ => false,
            };
            if !reads || !as_text || c.args.len() != 2 {
                return;
            }
            let Some(path) = self.file(&c.args[0].expr) else { return };
            if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(u64::MAX) > 256 * 1024 {
                return;
            }
            let Ok(contents) = std::fs::read_to_string(&path) else { return };
            *e = Expr::Lit(Lit::Str(Str::from(swc_core::atoms::Atom::from(contents.as_str()))));
        }
    }
    let Ok(package) = package.canonicalize() else { return };
    let here = here.canonicalize().unwrap_or_else(|_| here.clone());
    let mut v = Samples { here: &here, package };
    use swc_core::ecma::visit::VisitMutWith;
    for s in body.iter_mut() {
        s.visit_mut_with(&mut v);
    }
}

/// A test file, `lib` the library it tests, `required` the package's other
/// files it requires (by what it writes: `../../functions/gt`) and `classes`
/// the package's modules with classes (by the alias they'd be imported as):
/// a method of one, called in the tests, is theirs.
fn port_tests_in(source: &str, label: &str, lib: &Rc<Library>, required: &HashMap<String, Rc<Library>>, classes: &[(String, Rc<Library>)], files: &TestFiles) -> Result<String> {
    let (script, cm) = parse(source, label)?;
    let mut p = Porter::new(cm, label);
    p.file_bound = bound_names(&script);
    p.throwing = lib.throwing.clone();
    for l in required.values() {
        p.throwing.extend(l.throwing.iter().map(|f| format!("{}.{}", l.module, f)));
    }
    p.lib = Some(lib.clone());
    p.test_requires = required.clone();
    p.package_classes = classes.to_vec();
    let mut stmts = script.body.clone();
    tap_tests(&mut stmts);
    as_node_runs(&mut stmts);
    sample_files(&mut stmts, files);
    let mut body = Vec::new();
    for s in &stmts {
        p.requires(s, &mut body);
    }
    let mut header = format!("import \"./{}.dn\" as {}\n", lib.module, lib.module);
    let mut others: Vec<&String> = required.values().map(|l| &l.module).filter(|m| **m != lib.module).collect();
    others.sort();
    others.dedup();
    for m in &others {
        header.push_str(&format!("import \"./{}.dn\" as {}\n", m, m));
    }
    // The test file's own functions: helpers that write `describe`s or a
    // test's body are expanded where they're used; the others are ported.
    let mut rest = Vec::new();
    let mut ported: Vec<(String, &Function)> = Vec::new();
    for s in body {
        match s {
            Stmt::Decl(Decl::Fn(f)) if writes_suites(&f.function) || returned_test(&f.function).is_some() => {
                p.helpers.insert(f.ident.sym.to_string(), (*f.function).clone());
            }
            Stmt::Decl(Decl::Fn(f)) => ported.push((escape_name(&f.ident.sym), &f.function)),
            other => rest.push(other),
        }
    }
    for (n, f) in &ported {
        p.arity.insert(n.clone(), fixed_params(f));
    }
    // (A helper that throws, or calls what does, says so as the package's do.)
    let own: Vec<(String, &Function)> = ported.iter().map(|(n, f)| (n.clone(), *f)).collect();
    let more = throwing(&own, &p.throwing, &HashMap::new());
    p.throwing.extend(more);
    for (n, f) in &ported {
        p.function(n, f);
    }
    p.testing = true;
    // The file's own values that nothing changes: known while porting.
    {
        struct Changed(HashSet<String>);
        impl swc_core::ecma::visit::Visit for Changed {
            fn visit_assign_expr(&mut self, a: &AssignExpr) {
                if let AssignTarget::Simple(SimpleAssignTarget::Ident(i)) = &a.left {
                    self.0.insert(i.id.sym.to_string());
                }
                use swc_core::ecma::visit::VisitWith;
                a.visit_children_with(self);
            }
            fn visit_update_expr(&mut self, u: &UpdateExpr) {
                if let Expr::Ident(i) = &*u.arg {
                    self.0.insert(i.sym.to_string());
                }
            }
        }
        use swc_core::ecma::visit::VisitWith;
        let mut changed = Changed(HashSet::new());
        rest.iter().for_each(|s| s.visit_with(&mut changed));
        for s in &rest {
            let Stmt::Decl(Decl::Var(v)) = s else { continue };
            for d in &v.decls {
                if let (Pat::Ident(i), Some(init @ Expr::Lit(Lit::Bool(_) | Lit::Num(_) | Lit::Str(_) | Lit::Null(_)))) = (&d.name, d.init.as_deref()) {
                    if !changed.0.contains(&*i.id.sym) {
                        p.top_known.insert(i.id.sym.to_string(), init.clone());
                    }
                }
            }
        }
    }
    let items: Vec<(Stmt, Scope)> = rest.into_iter().map(|s| (s.clone(), None)).collect();
    p.suite(&items, &[], &[]);
    p.finish()?;
    if !p.left_out.is_empty() {
        eprintln!("  Left out {} of the tests in {} (what they use isn't ported yet):", p.left_out.len(), label);
        for t in p.left_out.iter().take(5) {
            eprintln!("    {}", t);
        }
    }
    if !p.out.contains("\n    it ") && !p.out.contains("feat ") && !p.out.contains("\n        it ") {
        return Err(CompileError::new("none of its tests could be ported yet".to_string()));
    }
    // The class modules its method calls may reach.
    for (alias, module) in &p.class_imports {
        if *module != lib.module && !others.contains(&module) {
            header.push_str(&format!("import \"./{}.dn\" as {}\n", module, alias));
        } else {
            // Already imported under its own name: call it by that.
            p.out = p.out.replace(&format!("{}.", alias), &format!("{}.", module));
        }
    }
    Ok(format!("{}\n{}", header, p.out))
}

/// The top of a test file written for both a browser and Node, as Node runs
/// it: `if (typeof module !== 'undefined') { chai = require('chai') }` is
/// its branch for Node, `try { new XMLHttpRequest(); XHR = true } catch (e) {}`
/// (a browser's API, which Node hasn't) does nothing, `var chai;` declares
/// what a `require` gives, and `var assert = chai.assert` is chai's own.
fn as_node_runs(body: &mut Vec<Stmt>) {
    let mut out: Vec<Stmt> = Vec::new();
    let mut queue: Vec<Stmt> = std::mem::take(body).into_iter().rev().collect();
    while let Some(s) = queue.pop() {
        match &s {
            Stmt::If(i) if node_value(&i.test).is_some() => {
                let branch = if node_value(&i.test).unwrap_or(false) { Some(&*i.cons) } else { i.alt.as_deref() };
                let stmts = match branch {
                    Some(Stmt::Block(b)) => b.stmts.clone(),
                    Some(other) => vec![other.clone()],
                    None => vec![],
                };
                queue.extend(stmts.into_iter().rev());
            }
            Stmt::Try(t) if t.finalizer.is_none() && t.handler.as_ref().is_some_and(|h| h.body.stmts.is_empty()) && throws_in_node(&t.block.stmts) => {}
            // `(typeof window !== "undefined" ? describe : describe.skip)(...)`.
            Stmt::Expr(ExprStmt { expr, span }) => {
                let mut s2 = s.clone();
                if let Expr::Call(c) = &**expr {
                    if let Callee::Expr(callee) = &c.callee {
                        if let Expr::Paren(ParenExpr { expr: inner, .. }) = &**callee {
                            if let Expr::Cond(cond) = &**inner {
                                if let Some(v) = node_value(&cond.test) {
                                    let mut call = c.clone();
                                    call.callee = Callee::Expr(if v { cond.cons.clone() } else { cond.alt.clone() });
                                    s2 = Stmt::Expr(ExprStmt { span: *span, expr: Box::new(Expr::Call(call)) });
                                }
                            }
                        }
                    }
                }
                out.push(s2)
            }
            _ => out.push(s),
        }
    }
    // What `x = require(...)` gives: its `var x;` goes, and `x.assert` is chai's.
    let mut required_names: HashSet<String> = HashSet::new();
    let mut frameworks: HashSet<String> = HashSet::new();
    for s in &out {
        if let Stmt::Expr(ExprStmt { expr, .. }) = s {
            if let Expr::Assign(a) = &**expr {
                if let (AssignTarget::Simple(SimpleAssignTarget::Ident(i)), Some(what)) = (&a.left, required(&a.right)) {
                    required_names.insert(i.id.sym.to_string());
                    if FRAMEWORKS.contains(&what.as_str()) {
                        frameworks.insert(i.id.sym.to_string());
                    }
                }
            }
        }
        if let Stmt::Decl(Decl::Var(v)) = s {
            for d in &v.decls {
                if let (Pat::Ident(i), Some(what)) = (&d.name, d.init.as_deref().and_then(required)) {
                    if FRAMEWORKS.contains(&what.as_str()) {
                        frameworks.insert(i.id.sym.to_string());
                    }
                }
            }
        }
    }
    out.retain(|s| {
        let Stmt::Decl(Decl::Var(v)) = s else { return true };
        let declares_required = v.decls.iter().all(|d| d.init.is_none() && matches!(&d.name, Pat::Ident(i) if required_names.contains(&*i.id.sym)));
        let frameworks_own = v.decls.iter().all(|d| {
            matches!(d.init.as_deref(), Some(Expr::Member(m)) if matches!((&*m.obj, &m.prop), (Expr::Ident(o), MemberProp::Ident(p))
                if frameworks.contains(&*o.sym) && matches!(&*p.sym, "assert" | "expect") && matches!(&d.name, Pat::Ident(n) if n.id.sym == p.sym)))
        });
        !declares_required && !frameworks_own
    });
    *body = out;
}

/// A test about where the file runs (`typeof module !== 'undefined' &&
/// module.exports`, `typeof window === 'undefined'`), as it is in Node.
fn node_value(e: &Expr) -> Option<bool> {
    fn text(e: &Expr) -> Option<String> {
        match e {
            Expr::Lit(Lit::Str(s)) => Some(s.value.to_atom_lossy().to_string()),
            Expr::Paren(p) => text(&p.expr),
            Expr::Unary(u) if u.op == UnaryOp::TypeOf => match &*u.arg {
                Expr::Ident(i) => Some(
                    match &*i.sym {
                        "module" | "exports" | "process" | "global" | "globalThis" => "object",
                        "require" => "function",
                        "window" | "document" | "self" | "navigator" | "importScripts" | "XMLHttpRequest" | "FileReaderSync" => "undefined",
                        _ => return None,
                    }
                    .to_string(),
                ),
                _ => None,
            },
            _ => None,
        }
    }
    match e {
        Expr::Paren(p) => node_value(&p.expr),
        Expr::Unary(u) if u.op == UnaryOp::Bang => node_value(&u.arg).map(|v| !v),
        Expr::Bin(b) if matches!(b.op, BinaryOp::EqEqEq | BinaryOp::EqEq | BinaryOp::NotEqEq | BinaryOp::NotEq) => {
            let same = text(&b.left)? == text(&b.right)?;
            Some(same == matches!(b.op, BinaryOp::EqEqEq | BinaryOp::EqEq))
        }
        Expr::Bin(b) if b.op == BinaryOp::LogicalAnd => Some(node_value(&b.left)? && node_value(&b.right)?),
        Expr::Bin(b) if b.op == BinaryOp::LogicalOr => Some(node_value(&b.left)? || node_value(&b.right)?),
        // `module.exports`: there in Node.
        Expr::Member(m) if matches!((&*m.obj, &m.prop), (Expr::Ident(o), MemberProp::Ident(p)) if &*o.sym == "module" && &*p.sym == "exports") => Some(true),
        _ => None,
    }
}

/// What a module offers, as a record: its values, and functions that call its own.
fn module_record(alias: &str, lib: &Library) -> String {
    let methods: HashSet<&String> = lib.classes.values().flat_map(|m| m.values()).collect();
    let mut fields: Vec<(&String, String)> = lib.values.iter().map(|v| (v, format!("{}.{}", alias, v))).collect();
    for (f, n) in &lib.arity {
        let class = lib.classes.contains_key(f);
        let own = lib.private.contains(f) || methods.contains(f) || f.contains("__") || f.strip_suffix("_new").is_some_and(|c| lib.classes.contains_key(c));
        if own || lib.values.contains(f) {
            continue;
        }
        let new = format!("{}_new", f);
        let (call, n) = match lib.arity.get(&new) {
            Some(n) if class => (new, *n),
            _ => (f.clone(), *n),
        };
        fields.push((f, calling(&format!("{}.{}", alias, call), n, lib.variadic.contains(f))));
    }
    fields.sort();
    let fields: Vec<String> = fields.iter().map(|(k, v)| format!("{}: {}", quote(k), v)).collect();
    format!("{{{}}}", fields.join(", "))
}

/// A function that calls `f` (of `n` parameters, and with `variadic` all
/// it's given as a list, last), as a value. What the caller leaves out at
/// the end isn't in the list.
fn calling(f: &str, n: usize, variadic: bool) -> String {
    let given: Vec<String> = (0..n).map(|i| format!("a{}", i)).collect();
    let typed: Vec<String> = given.iter().map(|a| format!("{}: Any", a)).collect();
    if !variadic {
        return format!("({}) -> {{ return {}({}) }}", typed.join(", "), f, given.join(", "));
    }
    let mut call: Vec<String> = (0..n).map(|k| format!("js.get(all, {})", k)).collect();
    call.push("all".into());
    format!("js.variadic((all: Any) -> {{ return {}({}) }}, {})", f, call.join(", "), n)
}

/// Does the first of these statements that does something use a browser's
/// own API (so in Node it throws before the rest runs)?
fn throws_in_node(stmts: &[Stmt]) -> bool {
    struct Browser(bool);
    impl swc_core::ecma::visit::Visit for Browser {
        fn visit_ident(&mut self, i: &Ident) {
            if matches!(&*i.sym, "XMLHttpRequest" | "FileReaderSync" | "FileReader" | "Worker" | "document" | "window" | "navigator" | "importScripts") {
                self.0 = true;
            }
        }
    }
    use swc_core::ecma::visit::VisitWith;
    stmts.first().is_some_and(|s| {
        let mut b = Browser(false);
        s.visit_with(&mut b);
        b.0
    }) || stmts.iter().take_while(|s| !matches!(s, Stmt::Expr(ExprStmt { expr, .. }) if matches!(&**expr, Expr::Assign(_)))).any(|s| {
        let mut b = Browser(false);
        s.visit_with(&mut b);
        b.0
    })
}

/// `for (var i = 0; i < CASES.length; i++) { generateTest(CASES[i]) }` over
/// a table written out in the tests: its body once for each row, `CASES[i]`
/// being that row and `i` its number.
fn unrolled(f: &ForStmt, known_array: impl Fn(&Expr) -> Option<Vec<Expr>>) -> Option<Vec<Stmt>> {
    let Some(VarDeclOrExpr::VarDecl(v)) = &f.init else { return None };
    let [d] = v.decls.as_slice() else { return None };
    let Pat::Ident(name) = &d.name else { return None };
    let i = name.id.sym.to_string();
    if !matches!(d.init.as_deref(), Some(Expr::Lit(Lit::Num(n))) if n.value == 0.0) {
        return None;
    }
    let Some(Expr::Bin(test)) = f.test.as_deref() else { return None };
    if test.op != BinaryOp::Lt || !matches!(&*test.left, Expr::Ident(l) if *l.sym == *i) {
        return None;
    }
    let Expr::Member(len) = &*test.right else { return None };
    if !matches!(&len.prop, MemberProp::Ident(p) if &*p.sym == "length") {
        return None;
    }
    let Expr::Ident(table) = &*len.obj else { return None };
    match f.update.as_deref() {
        Some(Expr::Update(u)) if u.op == UpdateOp::PlusPlus && matches!(&*u.arg, Expr::Ident(x) if *x.sym == *i) => {}
        _ => return None,
    }
    let rows = known_array(&len.obj)?;
    let stmts = match &*f.body {
        Stmt::Block(b) => b.stmts.clone(),
        other => vec![other.clone()],
    };
    struct Row<'a> {
        i: &'a str,
        table: &'a str,
        row: &'a Expr,
        k: usize,
    }
    impl swc_core::ecma::visit::VisitMut for Row<'_> {
        fn visit_mut_expr(&mut self, e: &mut Expr) {
            if let Expr::Member(m) = e {
                if let (Expr::Ident(t), MemberProp::Computed(c)) = (&*m.obj, &m.prop) {
                    if &*t.sym == self.table && matches!(&*c.expr, Expr::Ident(x) if &*x.sym == self.i) {
                        // `CASES[3]`: the row, by its number.
                        let _ = self.row;
                        let mut at = m.clone();
                        at.prop = MemberProp::Computed(ComputedPropName {
                            span: c.span,
                            expr: Box::new(Expr::Lit(Lit::Num(Number { span: c.span, value: self.k as f64, raw: None }))),
                        });
                        *e = Expr::Member(at);
                        return;
                    }
                }
            }
            if let Expr::Ident(x) = e {
                if &*x.sym == self.i {
                    *e = Expr::Lit(Lit::Num(Number { span: x.span, value: self.k as f64, raw: None }));
                    return;
                }
            }
            use swc_core::ecma::visit::VisitMutWith;
            e.visit_mut_children_with(self);
        }
    }
    let mut out = Vec::new();
    for (k, row) in rows.iter().enumerate() {
        let mut r = Row { i: &i, table: &table.sym, row, k };
        for s in &stmts {
            let mut s = s.clone();
            use swc_core::ecma::visit::VisitMutWith;
            s.visit_mut_with(&mut r);
            out.push(s);
        }
    }
    Some(out)
}

/// tap's tests (`const t = require('tap')`, `const { test } = require('tap')`):
/// `t.test(name, fn)` at the top is a `test`; in a test, a subtest's
/// statements are its own (in a block: a subtest only groups checks), and
/// `cases.forEach(([a, b]) => { ... })` with checks in it is a loop over them.
fn tap_tests(body: &mut Vec<Stmt>) {
    let mut names: HashSet<String> = HashSet::new();
    let mut uses_tap = false;
    for s in body.iter() {
        if let Stmt::Decl(Decl::Var(v)) = s {
            for d in &v.decls {
                if d.init.as_deref().and_then(required).as_deref() == Some("tap") {
                    uses_tap = true;
                    if let Pat::Ident(i) = &d.name {
                        names.insert(i.id.sym.to_string());
                    }
                }
            }
        }
    }
    if !uses_tap {
        return;
    }
    // tap's checks at the top of the file (outside any test) are a test of
    // their own: each run of them, the values between them staying shared.
    let is_test_call = |s: &Stmt| {
        let Stmt::Expr(ExprStmt { expr, .. }) = s else { return false };
        let Expr::Call(c) = &**expr else { return false };
        let Callee::Expr(f) = &c.callee else { return false };
        match &**f {
            Expr::Ident(i) => &*i.sym == "test",
            Expr::Member(m) => matches!((&*m.obj, &m.prop), (Expr::Ident(o), MemberProp::Ident(p)) if names.contains(&*o.sym) && &*p.sym == "test"),
            _ => false,
        }
    };
    let checks = |s: &Stmt| {
        use swc_core::ecma::visit::VisitWith;
        let mut f = UsesT(false);
        s.visit_with(&mut f);
        f.0
    };
    if names.contains("t") {
        let mut out: Vec<Stmt> = Vec::new();
        let mut run: Vec<Stmt> = Vec::new();
        let mut count = 0;
        let flush = |run: &mut Vec<Stmt>, out: &mut Vec<Stmt>, count: &mut usize| {
            if run.is_empty() {
                return;
            }
            *count += 1;
            let span = run[0].span();
            let title = if *count == 1 { "checks".to_string() } else { format!("checks {}", count) };
            let arrow = ArrowExpr {
                span,
                params: vec![Pat::Ident(BindingIdent { id: Ident::new_no_ctxt("t".into(), span), type_ann: None })],
                body: Box::new(BlockStmtOrExpr::BlockStmt(BlockStmt { span, stmts: std::mem::take(run), ..Default::default() })),
                ..Default::default()
            };
            let call = CallExpr {
                span,
                callee: Callee::Expr(Box::new(Expr::Ident(Ident::new_no_ctxt("test".into(), span)))),
                args: vec![
                    ExprOrSpread { spread: None, expr: Box::new(Expr::Lit(Lit::Str(Str::from(swc_core::atoms::Atom::from(title.as_str()))))) },
                    ExprOrSpread { spread: None, expr: Box::new(Expr::Arrow(arrow)) },
                ],
                ..Default::default()
            };
            out.push(Stmt::Expr(ExprStmt { span, expr: Box::new(Expr::Call(call)) }));
        };
        // A `require` stays where it is, as does a function.
        let kept = |s: &Stmt| match s {
            Stmt::Decl(Decl::Fn(_)) => true,
            Stmt::Decl(Decl::Var(v)) => v.decls.iter().all(|d| d.init.as_deref().is_some_and(|e| mentions_require_call(e))),
            _ => false,
        };
        for s in std::mem::take(body) {
            // A check, or what comes between checks (`const found = []`, a loop).
            let loose = !is_test_call(&s) && !kept(&s) && (checks(&s) || !run.is_empty());
            if loose {
                run.push(s);
            } else {
                flush(&mut run, &mut out, &mut count);
                out.push(s);
            }
        }
        flush(&mut run, &mut out, &mut count);
        *body = out;
    }
    let mut fresh = 0;
    for s in body.iter_mut() {
        let Stmt::Expr(ExprStmt { expr, .. }) = s else { continue };
        let Expr::Call(c) = &mut **expr else { continue };
        let Callee::Expr(f) = &mut c.callee else { continue };
        if let Expr::Member(m) = &**f {
            if let (Expr::Ident(o), MemberProp::Ident(p)) = (&*m.obj, &m.prop) {
                if names.contains(&*o.sym) && &*p.sym == "test" {
                    *f = Box::new(Expr::Ident(Ident::new_no_ctxt("test".into(), m.span)));
                }
            }
        }
        if !matches!(&**f, Expr::Ident(i) if &*i.sym == "test") {
            continue;
        }
        // `test(name, { skip: ... }, fn)`: the options aren't kept.
        if c.args.len() == 3 {
            c.args.remove(1);
        }
        if let Some(a) = c.args.get_mut(1) {
            tap_function(&mut a.expr, &mut fresh);
        }
    }
}

/// The statements of a test or a subtest's function, with tap's subtests
/// and loops of checks made plain (in place).
fn tap_function(e: &mut Expr, fresh: &mut usize) {
    match e {
        Expr::Arrow(a) => {
            if let BlockStmtOrExpr::Expr(x) = &*a.body {
                let stmts = vec![Stmt::Expr(ExprStmt { span: a.span, expr: x.clone() })];
                a.body = Box::new(BlockStmtOrExpr::BlockStmt(BlockStmt { span: a.span, stmts, ..Default::default() }));
            }
            if let BlockStmtOrExpr::BlockStmt(b) = &mut *a.body {
                b.stmts = tap_stmts(std::mem::take(&mut b.stmts), fresh);
            }
        }
        Expr::Fn(f) => {
            if let Some(b) = &mut f.function.body {
                b.stmts = tap_stmts(std::mem::take(&mut b.stmts), fresh);
            }
        }
        _ => {}
    }
}

fn tap_stmts(stmts: Vec<Stmt>, fresh: &mut usize) -> Vec<Stmt> {
    stmts.into_iter().map(|s| tap_stmt(s, fresh)).collect()
}

fn tap_stmt(s: Stmt, fresh: &mut usize) -> Stmt {
    /// Whether these statements check something with `t`.
    fn checks(s: &impl swc_core::ecma::visit::VisitWith<UsesT>) -> bool {
        let mut f = UsesT(false);
        s.visit_with(&mut f);
        f.0
    }
    match s {
        Stmt::Expr(ExprStmt { span, expr }) => {
            if let Expr::Call(c) = &*expr {
                if let Callee::Expr(f) = &c.callee {
                    if let Expr::Member(m) = &**f {
                        let method = match &m.prop {
                            MemberProp::Ident(p) => p.sym.to_string(),
                            _ => String::new(),
                        };
                        // `t.test(name, t => { ... })`: its checks, here.
                        if matches!(&*m.obj, Expr::Ident(o) if &*o.sym == "t") && method == "test" && (2..=3).contains(&c.args.len()) && c.args.iter().all(|a| a.spread.is_none()) {
                            let mut fun = c.args.last().expect("checked").expr.clone();
                            if let Some(stmts) = test_function_body(&mut fun, fresh) {
                                return Stmt::Block(BlockStmt { span, stmts, ..Default::default() });
                            }
                        }
                        // `cases.forEach(([a, b], i) => { ... t.equal(...) })`: a loop.
                        if method == "forEach" && c.args.len() == 1 && c.args[0].spread.is_none() {
                            if let Some(lp) = each_as_loop(&m.obj, &c.args[0].expr, fresh) {
                                if checks(&lp) {
                                    return lp;
                                }
                            }
                        }
                    }
                }
            }
            Stmt::Expr(ExprStmt { span, expr })
        }
        Stmt::Block(mut b) => {
            b.stmts = tap_stmts(b.stmts, fresh);
            Stmt::Block(b)
        }
        Stmt::If(mut i) => {
            i.cons = Box::new(tap_stmt(*i.cons, fresh));
            i.alt = i.alt.map(|a| Box::new(tap_stmt(*a, fresh)));
            Stmt::If(i)
        }
        Stmt::ForOf(mut f) => {
            f.body = Box::new(tap_stmt(*f.body, fresh));
            Stmt::ForOf(f)
        }
        Stmt::For(mut f) => {
            f.body = Box::new(tap_stmt(*f.body, fresh));
            Stmt::For(f)
        }
        Stmt::Labeled(mut l) => {
            l.body = Box::new(tap_stmt(*l.body, fresh));
            Stmt::Labeled(l)
        }
        other => other,
    }
}

/// A test function written there, with `t` (or nothing) for its parameter:
/// its statements, made plain.
fn test_function_body(e: &mut Expr, fresh: &mut usize) -> Option<Vec<Stmt>> {
    let ok = match e {
        Expr::Arrow(a) => !a.is_async && !a.is_generator && (a.params.is_empty() || matches!(a.params.as_slice(), [Pat::Ident(i)] if &*i.id.sym == "t")),
        Expr::Fn(f) => !f.function.is_async && (f.function.params.is_empty() || matches!(f.function.params.as_slice(), [p] if matches!(&p.pat, Pat::Ident(i) if &*i.id.sym == "t"))),
        _ => false,
    };
    if !ok {
        return None;
    }
    tap_function(e, fresh);
    body_of(e)
}

/// `xs.forEach((x, i) => { ... })` as `each: for (const x of xs) { ... }`
/// (`return` in it is `continue each`; the index counts up from 0).
fn each_as_loop(list: &Expr, callback: &Expr, fresh: &mut usize) -> Option<Stmt> {
    let (params, body, span): (Vec<Pat>, Vec<Stmt>, Span) = match callback {
        Expr::Arrow(a) if !a.is_async && !a.is_generator => {
            let body = match &*a.body {
                BlockStmtOrExpr::BlockStmt(b) => b.stmts.clone(),
                BlockStmtOrExpr::Expr(x) => vec![Stmt::Expr(ExprStmt { span: a.span, expr: x.clone() })],
            };
            (a.params.clone(), body, a.span)
        }
        Expr::Fn(f) if !f.function.is_async && !f.function.is_generator => {
            (f.function.params.iter().map(|p| p.pat.clone()).collect(), f.function.body.as_ref()?.stmts.clone(), f.function.span)
        }
        _ => return None,
    };
    if params.is_empty() || params.len() > 2 || matches!(&params[0], Pat::Rest(_) | Pat::Assign(_)) {
        return None;
    }
    *fresh += 1;
    let label = Ident::new_no_ctxt(format!("each{}", fresh).into(), span);
    let mut stmts: Vec<Stmt> = body.into_iter().map(|s| returns_continue(s, &label)).collect();
    let index = match params.get(1) {
        Some(Pat::Ident(i)) => Some(i.id.clone()),
        Some(_) => return None,
        None => None,
    };
    if let Some(i) = &index {
        // `i += 1` first: the index of this item.
        stmts.insert(0, Stmt::Expr(ExprStmt {
            span,
            expr: Box::new(Expr::Update(UpdateExpr { span, op: UpdateOp::PlusPlus, prefix: false, arg: Box::new(Expr::Ident(i.clone())) })),
        }));
    }
    let stmts = tap_stmts(stmts, fresh);
    let decl = VarDecl {
        span,
        kind: VarDeclKind::Const,
        decls: vec![VarDeclarator { span, name: params[0].clone(), init: None, definite: false }],
        ..Default::default()
    };
    let lp = Stmt::Labeled(LabeledStmt {
        span,
        label,
        body: Box::new(Stmt::ForOf(ForOfStmt {
            span,
            is_await: false,
            left: ForHead::VarDecl(Box::new(decl)),
            right: Box::new(list.clone()),
            body: Box::new(Stmt::Block(BlockStmt { span, stmts, ..Default::default() })),
        })),
    });
    Some(match index {
        Some(i) => {
            let start = VarDecl {
                span,
                kind: VarDeclKind::Let,
                decls: vec![VarDeclarator {
                    span,
                    name: Pat::Ident(BindingIdent { id: i, type_ann: None }),
                    init: Some(Box::new(Expr::Unary(UnaryExpr { span, op: UnaryOp::Minus, arg: Box::new(Expr::Lit(Lit::Num(Number { span, value: 1.0, raw: None }))) }))),
                    definite: false,
                }],
                ..Default::default()
            };
            Stmt::Block(BlockStmt { span, stmts: vec![Stmt::Decl(Decl::Var(Box::new(start))), lp], ..Default::default() })
        }
        None => lp,
    })
}

/// A callback's `return` (not one of a function inside it): `continue label`.
fn returns_continue(s: Stmt, label: &Ident) -> Stmt {
    let cont = |span| Stmt::Continue(ContinueStmt { span, label: Some(label.clone()) });
    match s {
        Stmt::Return(r) => match r.arg {
            None => cont(r.span),
            Some(e) => Stmt::Block(BlockStmt { span: r.span, stmts: vec![Stmt::Expr(ExprStmt { span: r.span, expr: e }), cont(r.span)], ..Default::default() }),
        },
        Stmt::Block(mut b) => {
            b.stmts = b.stmts.into_iter().map(|s| returns_continue(s, label)).collect();
            Stmt::Block(b)
        }
        Stmt::If(mut i) => {
            i.cons = Box::new(returns_continue(*i.cons, label));
            i.alt = i.alt.map(|a| Box::new(returns_continue(*a, label)));
            Stmt::If(i)
        }
        Stmt::For(mut f) => {
            f.body = Box::new(returns_continue(*f.body, label));
            Stmt::For(f)
        }
        Stmt::ForOf(mut f) => {
            f.body = Box::new(returns_continue(*f.body, label));
            Stmt::ForOf(f)
        }
        Stmt::ForIn(mut f) => {
            f.body = Box::new(returns_continue(*f.body, label));
            Stmt::ForIn(f)
        }
        Stmt::While(mut w) => {
            w.body = Box::new(returns_continue(*w.body, label));
            Stmt::While(w)
        }
        Stmt::DoWhile(mut w) => {
            w.body = Box::new(returns_continue(*w.body, label));
            Stmt::DoWhile(w)
        }
        Stmt::Labeled(mut l) => {
            l.body = Box::new(returns_continue(*l.body, label));
            Stmt::Labeled(l)
        }
        Stmt::Try(mut t) => {
            t.block.stmts = t.block.stmts.into_iter().map(|s| returns_continue(s, label)).collect();
            if let Some(h) = &mut t.handler {
                h.body.stmts = std::mem::take(&mut h.body.stmts).into_iter().map(|s| returns_continue(s, label)).collect();
            }
            if let Some(f) = &mut t.finalizer {
                f.stmts = std::mem::take(&mut f.stmts).into_iter().map(|s| returns_continue(s, label)).collect();
            }
            Stmt::Try(t)
        }
        Stmt::Switch(mut sw) => {
            for case in &mut sw.cases {
                case.cons = std::mem::take(&mut case.cons).into_iter().map(|s| returns_continue(s, label)).collect();
            }
            Stmt::Switch(sw)
        }
        other => other,
    }
}

/// Finds `t.something` (tap's checks).
struct UsesT(bool);

impl swc_core::ecma::visit::Visit for UsesT {
    fn visit_member_expr(&mut self, m: &MemberExpr) {
        if matches!(&*m.obj, Expr::Ident(o) if &*o.sym == "t") {
            self.0 = true;
        }
        use swc_core::ecma::visit::VisitWith;
        m.visit_children_with(self);
    }
}

/// Does this function call `describe` (so it writes suites)?
fn writes_suites(f: &Function) -> bool {
    f.body.as_ref().is_some_and(|b| b.stmts.iter().any(|s| matches!(suite_kind(s), Some("describe"))))
}

/// `function (...) { return function () { ... } }`: the test it returns.
fn returned_test(f: &Function) -> Option<&Function> {
    let body = f.body.as_ref()?;
    let [Stmt::Return(ReturnStmt { arg: Some(e), .. })] = body.stmts.as_slice() else { return None };
    match &**e {
        Expr::Fn(inner) if inner.function.params.is_empty() => Some(&inner.function),
        _ => None,
    }
}

/// Methods JavaScript's own values have (text, lists, numbers, objects).
/// JavaScript's global objects: not values a port has (yet).
const JS_GLOBALS: &[&str] = &[
    "Reflect", "Proxy", "Symbol", "String", "Number", "Boolean", "Object", "Array", "Function", "Promise", "Map", "Set", "WeakMap",
    "WeakSet", "Date", "Intl", "Math", "JSON", "globalThis", "window", "global", "self", "document", "process", "Buffer", "BigInt",
    "Uint8Array", "Uint16Array", "Uint32Array", "Int8Array", "Int16Array", "Int32Array", "Float32Array", "Float64Array", "ArrayBuffer",
    "DataView", "TextEncoder", "TextDecoder", "URL", "URLSearchParams", "console", "require", "module", "exports", "Error", "TypeError",
    "RangeError", "SyntaxError", "crypto",
];

/// JavaScript's classes whose `instanceof` the targets answer.
/// JavaScript's own errors, made with or without `new`.
const ERRORS: &[&str] = &["Error", "TypeError", "RangeError", "SyntaxError", "ReferenceError", "EvalError", "URIError"];

const BUILT_IN_CLASSES: &[&str] = &["Array", "RegExp", "Error", "TypeError", "RangeError", "SyntaxError", "ReferenceError", "EvalError", "URIError", "Map", "Set", "Date", "Object", "Function", "String", "Number", "Boolean", "Promise"];

/// JavaScript's typed arrays: lists of numbers in a port.
const TYPED_ARRAYS: &[&str] = &[
    "Uint8Array", "Uint8ClampedArray", "Int8Array", "Uint16Array", "Int16Array", "Uint32Array", "Int32Array", "Float32Array", "Float64Array",
];

/// Methods `js.method` gives JavaScript's meaning to, on every target.
const JS_METHODS: &[&str] = &[
    "at", "charAt", "codePointAt", "concat", "padStart", "padEnd", "repeat", "trimStart", "trimEnd", "trimLeft", "trimRight",
    "toLocaleLowerCase", "toLocaleUpperCase", "flat", "reverse", "toReversed", "pop", "shift", "unshift", "fill", "splice",
    "match", "search", "exec", "localeCompare", "with", "toSpliced", "copyWithin",
];

const BUILT_IN_METHODS: &[&str] = &[
    "at", "charAt", "charCodeAt", "codePointAt", "concat", "endsWith", "includes", "indexOf", "lastIndexOf", "localeCompare",
    "match", "matchAll", "normalize", "padEnd", "padStart", "repeat", "replace", "replaceAll", "search", "slice", "split",
    "startsWith", "substring", "substr", "toLowerCase", "toUpperCase", "toLocaleLowerCase", "toLocaleUpperCase", "toString",
    "trim", "trimStart", "trimEnd", "trimLeft", "trimRight", "valueOf", "copyWithin", "entries", "every", "fill", "filter",
    "find", "findIndex", "findLast", "findLastIndex", "flat", "flatMap", "forEach", "join", "keys", "map", "pop", "push",
    "reduce", "reduceRight", "reverse", "shift", "some", "sort", "splice", "toReversed", "toSorted", "toSpliced", "unshift",
    "values", "with", "toFixed", "toExponential", "toPrecision", "hasOwnProperty", "isPrototypeOf", "propertyIsEnumerable",
    "toLocaleString", "call", "apply", "bind", "exec", "test",
];

/// `JSON.stringify` of a text: quoted, with `"`, `\\` and control characters escaped.
fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A JavaScript value worked out while porting (a test's title).
#[derive(Clone)]
enum Known {
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
}

impl Known {
    fn truthy(&self) -> bool {
        match self {
            Known::Undefined | Known::Null => false,
            Known::Bool(b) => *b,
            Known::Num(n) => *n != 0.0 && !n.is_nan(),
            Known::Str(s) => !s.is_empty(),
        }
    }

    fn text(&self) -> String {
        match self {
            Known::Undefined => "undefined".into(),
            Known::Null => "null".into(),
            Known::Bool(b) => b.to_string(),
            Known::Num(n) if n.fract() == 0.0 && n.abs() < 1e21 => format!("{}", *n as i64),
            Known::Num(n) => format!("{}", n),
            Known::Str(s) => s.clone(),
        }
    }
}

/// `require` frameworks.
const FRAMEWORKS: &[&str] = &[
    "expect.js", "chai", "assert", "should", "mocha", "ava", "@jest/globals", "vitest", "node:test", "node:assert", "node:assert/strict",
    "assert/strict", "tsd", "tape", "tap", "node:test", "uvu", "uvu/assert",
];

/// Which mocha call a statement is: `describe`, `it`, `skip` (a pending
/// test), `before` or `after`.
fn suite_kind(s: &Stmt) -> Option<&'static str> {
    let Stmt::Expr(ExprStmt { expr, .. }) = s else { return None };
    let Expr::Call(c) = &**expr else { return None };
    let Callee::Expr(f) = &c.callee else { return None };
    match &**f {
        Expr::Ident(i) => match &*i.sym {
            "describe" | "context" => Some("describe"),
            "it" | "specify" | "test" => Some("it"),
            "before" | "beforeEach" => Some("before"),
            "after" | "afterEach" => Some("after"),
            _ => None,
        },
        Expr::Member(m) => match (&*m.obj, &m.prop) {
            (Expr::Ident(o), MemberProp::Ident(p)) if matches!(&*o.sym, "it" | "describe" | "specify" | "context") && &*p.sym == "skip" => Some("skip"),
            _ => None,
        },
        Expr::Paren(p) => match &*p.expr {
            Expr::Cond(c) if is_test_fn(&c.cons) && is_test_fn(&c.alt) => Some("it"),
            _ => None,
        },
        _ => None,
    }
}

/// `it` or `it.skip` (and `test`, `specify`).
fn is_test_fn(e: &Expr) -> bool {
    match e {
        Expr::Ident(i) => matches!(&*i.sym, "it" | "test" | "specify"),
        Expr::Member(m) => matches!((&*m.obj, &m.prop), (Expr::Ident(o), MemberProp::Ident(p)) if matches!(&*o.sym, "it" | "test" | "specify") && matches!(&*p.sym, "skip" | "only")),
        _ => false,
    }
}

/// Does this function write tests (`it(...)`) but no `describe`s?
fn writes_tests(f: &Function) -> bool {
    f.body.as_ref().is_some_and(|b| b.stmts.iter().any(|s| matches!(suite_kind(s), Some("it" | "skip")))) && !writes_suites(f)
}

fn call_args(s: &Stmt) -> &[ExprOrSpread] {
    match s {
        Stmt::Expr(ExprStmt { expr, .. }) => match &**expr {
            Expr::Call(c) => &c.args,
            _ => &[],
        },
        _ => &[],
    }
}

/// What `with_done` writes for `timer.settle()` (not a name a package has).
const SETTLE_TIMERS: &str = "__elysium_settle_timers";

/// mocha's `function (done) { ... }`: its statements, with `done()` setting
/// a flag the test checks at its end (`done(error)` keeps the error), after
/// the timers waiting have run (`timer.settle()`), so a test whose callback
/// never runs fails. `done` used another way: none.
fn with_done(e: &Expr) -> Option<Vec<Stmt>> {
    let (param, stmts) = match e {
        Expr::Fn(f) if f.function.params.len() == 1 => (&f.function.params[0].pat, f.function.body.as_ref()?.stmts.clone()),
        Expr::Arrow(a) if a.params.len() == 1 => match &*a.body {
            BlockStmtOrExpr::BlockStmt(b) => (&a.params[0], b.stmts.clone()),
            BlockStmtOrExpr::Expr(x) => (&a.params[0], vec![Stmt::Expr(ExprStmt { span: a.span, expr: x.clone() })]),
        },
        _ => return None,
    };
    let Pat::Ident(name) = param else { return None };
    let done = name.id.sym.to_string();
    let span = name.id.span;
    let ident = |n: &str| Expr::Ident(Ident::new_no_ctxt(n.into(), span));
    struct Done<'a> {
        name: &'a str,
        other: bool,
    }
    impl swc_core::ecma::visit::VisitMut for Done<'_> {
        fn visit_mut_expr(&mut self, e: &mut Expr) {
            if let Expr::Call(c) = e {
                if matches!(&c.callee, Callee::Expr(f) if matches!(&**f, Expr::Ident(i) if &*i.sym == self.name)) && c.args.len() <= 1 {
                    let span = c.span;
                    let set = |target: &str, value: Expr| {
                        Expr::Assign(AssignExpr {
                            span,
                            op: AssignOp::Assign,
                            left: AssignTarget::Simple(SimpleAssignTarget::Ident(BindingIdent { id: Ident::new_no_ctxt(target.into(), span), type_ann: None })),
                            right: Box::new(value),
                        })
                    };
                    let mut exprs = vec![Box::new(set("doneCalled", Expr::Lit(Lit::Bool(Bool { span, value: true }))))];
                    if let Some(a) = c.args.first() {
                        let mut arg = (*a.expr).clone();
                        arg.visit_mut_with(self);
                        exprs.push(Box::new(set("doneError", arg)));
                    }
                    // A statement of its own (`done();`): its statements.
                    *e = if exprs.len() == 1 { *exprs.pop().expect("one") } else { Expr::Seq(SeqExpr { span, exprs }) };
                    return;
                }
            }
            if matches!(e, Expr::Ident(i) if &*i.sym == self.name) {
                self.other = true;
            }
            use swc_core::ecma::visit::VisitMutWith;
            e.visit_mut_children_with(self);
        }
    }
    use swc_core::ecma::visit::VisitMutWith;
    let mut v = Done { name: &done, other: false };
    let mut body = stmts;
    for s in body.iter_mut() {
        s.visit_mut_with(&mut v);
    }
    if v.other {
        return None;
    }
    let var = |n: &str, init: Option<Expr>| {
        Stmt::Decl(Decl::Var(Box::new(VarDecl {
            span,
            kind: VarDeclKind::Var,
            decls: vec![VarDeclarator { span, name: Pat::Ident(BindingIdent { id: Ident::new_no_ctxt(n.into(), span), type_ann: None }), init: init.map(Box::new), definite: false }],
            ..Default::default()
        })))
    };
    let check = |method: &str, arg: Expr| {
        Stmt::Expr(ExprStmt {
            span,
            expr: Box::new(Expr::Call(CallExpr {
                span,
                callee: Callee::Expr(Box::new(Expr::Member(MemberExpr {
                    span,
                    obj: Box::new(ident("assert")),
                    prop: MemberProp::Ident(IdentName::new(method.into(), span)),
                }))),
                args: vec![ExprOrSpread { spread: None, expr: Box::new(arg) }],
                ..Default::default()
            })),
        })
    };
    let mut out = vec![var("doneCalled", Some(Expr::Lit(Lit::Bool(Bool { span, value: false })))), var("doneError", Some(Expr::Lit(Lit::Null(Null { span }))))];
    out.extend(body);
    // The callback may come from a timer (`setTimeout(..., 500)`, or the
    // package's own): the timers waiting run first, as mocha waits.
    out.push(Stmt::Expr(ExprStmt {
        span,
        expr: Box::new(Expr::Call(CallExpr { span, callee: Callee::Expr(Box::new(ident(SETTLE_TIMERS))), ..Default::default() })),
    }));
    out.push(check("ok", ident("doneCalled")));
    out.push(check("isNull", ident("doneError")));
    Some(out)
}

/// The statements of a function written there with no parameters.
fn body_of(e: &Expr) -> Option<Vec<Stmt>> {
    match e {
        // No parameters, or ava's, tape's and node:test's `t`.
        Expr::Fn(f) if f.function.params.is_empty() || (f.function.params.len() == 1 && matches!(&f.function.params[0].pat, Pat::Ident(i) if &*i.id.sym == "t")) => {
            Some(f.function.body.as_ref()?.stmts.clone())
        }
        Expr::Arrow(a) if a.params.is_empty() || (a.params.len() == 1 && matches!(&a.params[0], Pat::Ident(i) if &*i.id.sym == "t")) => match &*a.body {
            BlockStmtOrExpr::BlockStmt(b) => Some(b.stmts.clone()),
            BlockStmtOrExpr::Expr(x) => Some(vec![Stmt::Expr(ExprStmt { span: a.span, expr: x.clone() })]),
        },
        _ => None,
    }
}

impl Porter {
    /// Note what each `x = require(...)` binds (and drop it); keep the rest.
    fn requires<'a>(&mut self, s: &'a Stmt, rest: &mut Vec<&'a Stmt>) {
        match s {
            // `if (typeof require !== 'undefined') { ... }`: only requires.
            Stmt::If(i) if i.alt.is_none() && mentions_require(&i.test) => {
                let inner: Vec<&Stmt> = match &*i.cons {
                    Stmt::Block(b) => b.stmts.iter().collect(),
                    other => vec![other],
                };
                for s in inner {
                    self.requires(s, rest);
                }
            }
            Stmt::Expr(ExprStmt { expr, .. }) => match &**expr {
                Expr::Assign(a) => match (&a.left, required(&a.right)) {
                    (AssignTarget::Simple(SimpleAssignTarget::Ident(i)), Some(what)) => self.bind(&i.id.sym, &what, a.span),
                    _ => rest.push(s),
                },
                _ => rest.push(s),
            },
            Stmt::Decl(Decl::Var(v)) if v.decls.iter().all(|d| d.init.as_deref().and_then(required).is_some()) => {
                for d in &v.decls {
                    match (&d.name, d.init.as_deref().and_then(required)) {
                        (Pat::Ident(i), Some(what)) => self.bind(&i.id.sym, &what, d.span),
                        // `const { closestMatch } = require('./index.js')` (an
                        // `import leven, {closestMatch}`): the library's functions by name.
                        (Pat::Object(o), Some(what)) => {
                            for prop in &o.props {
                                let (local, member) = match prop {
                                    ObjectPatProp::Assign(a) if a.value.is_none() => (a.key.sym.to_string(), a.key.sym.to_string()),
                                    ObjectPatProp::KeyValue(kv) => match (&kv.key, &*kv.value) {
                                        (PropName::Ident(k), Pat::Ident(v)) => (v.id.sym.to_string(), k.sym.to_string()),
                                        _ => continue,
                                    },
                                    _ => continue,
                                };
                                // `const { equal, throws } = require('node:assert')`: assert's own.
                                if FRAMEWORKS.contains(&what.as_str()) && what.contains("assert") {
                                    self.assert_names.insert(local, member);
                                    continue;
                                }
                                let lib = self.lib.clone().filter(|_| what.starts_with('.'));
                                match lib {
                                    Some(lib) if lib.arity.contains_key(&escape_name(&member)) => {
                                        self.picked.insert(local, (lib.module.clone(), lib.clone(), escape_name(&member)));
                                    }
                                    // A value it exports (`export const PI = 3.14`, or a
                                    // function passed on from another module).
                                    Some(lib) if lib.values.contains(&escape_name(&member)) => {
                                        self.picked_values.insert(local, format!("{}.{}", lib.module, escape_name(&member)));
                                    }
                                    _ => {
                                        self.unavailable.insert(local);
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => rest.push(s),
        }
    }

    fn bind(&mut self, name: &str, module: &str, span: Span) {
        if let Some(lib) = self.test_requires.get(module).cloned() {
            self.imports.insert(name.to_string(), Import { alias: lib.module.clone(), lib });
        } else if module.starts_with('.') && !self.test_requires.is_empty() {
            // A file of the package (or a fixture) that didn't port: the tests
            // that use it are left out.
            self.unavailable.insert(name.to_string());
        } else if module.starts_with('.') {
            let lib = self.lib.clone().expect("the tests have their library");
            self.imports.insert(name.to_string(), Import { alias: lib.module.clone(), lib });
        } else if module == "deep-equal" {
            // A test helper, like `assert.deepEqual`: the same comparison.
            self.deep_equal.insert(name.to_string());
        } else if !FRAMEWORKS.contains(&module) {
            // Node's own modules and other packages: tests that use them are left out.
            let _ = span;
            self.unavailable.insert(name.to_string());
        }
    }

    /// Work out a test title while porting.
    fn known(&mut self, e: &Expr) -> Option<Known> {
        Some(match e {
            Expr::Lit(Lit::Str(s)) => Known::Str(s.value.to_atom_lossy().to_string()),
            Expr::Lit(Lit::Num(n)) => Known::Num(n.value),
            Expr::Lit(Lit::Bool(b)) => Known::Bool(b.value),
            Expr::Lit(Lit::Null(_)) => Known::Null,
            Expr::Ident(i) if &*i.sym == "undefined" => Known::Undefined,
            Expr::Ident(i) => match self.lookup(&i.sym) {
                Some((e, vis)) => {
                    let saved = std::mem::replace(&mut self.visible, vis);
                    let v = self.known(&e);
                    self.visible = saved;
                    v?
                }
                None => {
                    let e = self.top_known.get(&*i.sym)?.clone();
                    self.known(&e)?
                }
            },
            Expr::Paren(p) => self.known(&p.expr)?,
            // `` `generates ${n} IDs` ``, of values known while porting.
            Expr::Tpl(t) => {
                let mut out = String::new();
                for (k, q) in t.quasis.iter().enumerate() {
                    out.push_str(&q.cooked.as_ref().map(|c| c.to_atom_lossy().to_string()).unwrap_or_else(|| q.raw.to_string()));
                    if let Some(x) = t.exprs.get(k) {
                        out.push_str(&self.known(x)?.text());
                    }
                }
                Known::Str(out)
            }
            // `JSON.stringify(x)` of a string, number, boolean or null.
            Expr::Call(CallExpr { callee: Callee::Expr(f), args, .. })
                if args.len() == 1
                    && matches!(&**f, Expr::Member(m) if matches!((&*m.obj, &m.prop), (Expr::Ident(o), MemberProp::Ident(p)) if &*o.sym == "JSON" && &*p.sym == "stringify")) =>
            {
                match self.known(&args[0].expr)? {
                    Known::Str(s) => Known::Str(json_string(&s)),
                    Known::Num(n) if !n.is_finite() => Known::Str("null".into()),
                    Known::Undefined => Known::Undefined,
                    other => Known::Str(other.text()),
                }
            }
            Expr::Unary(u) if u.op == UnaryOp::Bang => Known::Bool(!self.known(&u.arg)?.truthy()),
            Expr::Cond(c) => {
                if self.known(&c.test)?.truthy() {
                    self.known(&c.cons)?
                } else {
                    self.known(&c.alt)?
                }
            }
            Expr::Bin(b) if b.op == BinaryOp::Add => match (self.known(&b.left)?, self.known(&b.right)?) {
                (Known::Num(x), Known::Num(y)) => Known::Num(x + y),
                (l, r) => Known::Str(format!("{}{}", l.text(), r.text())),
            },
            // `a === b` of values known while porting.
            Expr::Bin(b) if matches!(b.op, BinaryOp::EqEqEq | BinaryOp::NotEqEq) => {
                let same = match (self.known(&b.left)?, self.known(&b.right)?) {
                    (Known::Str(x), Known::Str(y)) => x == y,
                    (Known::Num(x), Known::Num(y)) => x == y,
                    (Known::Bool(x), Known::Bool(y)) => x == y,
                    (Known::Undefined, Known::Undefined) | (Known::Null, Known::Null) => true,
                    _ => false,
                };
                Known::Bool(same == (b.op == BinaryOp::EqEqEq))
            }
            // `test.description`, of a record written out in the tests (a
            // field it hasn't is undefined).
            Expr::Member(MemberExpr { obj, prop: MemberProp::Ident(p), .. }) => {
                let (record, vis) = self.record_value(obj)?;
                let saved = std::mem::replace(&mut self.visible, vis);
                let mut v = Some(Known::Undefined);
                for prop in &record.props {
                    let PropOrSpread::Prop(prop) = prop else {
                        v = None;
                        break;
                    };
                    let (key, value) = match &**prop {
                        Prop::KeyValue(kv) => (prop_key(&kv.key), Some(&*kv.value)),
                        Prop::Shorthand(i) => (Some(i.sym.to_string()), None),
                        _ => (None, None),
                    };
                    if key.as_deref() == Some(&*p.sym) {
                        v = match value {
                            Some(x) => self.known(x),
                            None => None,
                        };
                        break;
                    }
                }
                self.visible = saved;
                v?
            }
            // `test[0]` of an array written out in the tests.
            Expr::Member(m) => {
                let MemberProp::Computed(c) = &m.prop else { return None };
                let Some(Known::Num(i)) = self.known(&c.expr) else { return None };
                let array = self.array_value(&m.obj)?;
                let item = array.0.get(i as usize)?.clone();
                let saved = std::mem::replace(&mut self.visible, array.1);
                let v = self.known(&item);
                self.visible = saved;
                v?
            }
            _ => return None,
        })
    }

    /// The record literal an expression stands for while porting, and where it was written.
    fn record_value(&mut self, e: &Expr) -> Option<(ObjectLit, Scope)> {
        match e {
            Expr::Object(o) => Some((o.clone(), self.visible)),
            Expr::Paren(p) => self.record_value(&p.expr),
            // `CASES[3]`, of a table written out in the tests.
            Expr::Member(MemberExpr { obj, prop: MemberProp::Computed(c), .. }) => {
                let Some(Known::Num(i)) = self.known(&c.expr) else { return None };
                // A table of the file's own (`var CASES = [...]` at its top) or one in reach.
                let (items, at) = match self.array_value(obj) {
                    Some(found) => found,
                    None => (self.known_array(obj)?, None),
                };
                let item = items.get(i as usize)?.clone();
                let saved = std::mem::replace(&mut self.visible, at);
                let v = self.record_value(&item);
                self.visible = saved;
                v
            }
            Expr::Ident(i) => {
                let (bound, vis) = self.lookup(&i.sym)?;
                let saved = std::mem::replace(&mut self.visible, vis);
                let v = self.record_value(&bound);
                self.visible = saved;
                v.map(|(o, at)| (o, at.or(vis)))
            }
            _ => None,
        }
    }

    /// The array literal an expression stands for while porting, and where it was written.
    fn array_value(&mut self, e: &Expr) -> Option<(Vec<Expr>, Scope)> {
        match e {
            Expr::Array(a) if a.elems.iter().all(|x| x.as_ref().is_some_and(|x| x.spread.is_none())) => {
                Some((a.elems.iter().flatten().map(|x| (*x.expr).clone()).collect(), self.visible))
            }
            Expr::Paren(p) => self.array_value(&p.expr),
            Expr::Ident(i) => {
                let (bound, vis) = self.lookup(&i.sym)?;
                let saved = std::mem::replace(&mut self.visible, vis);
                let v = self.array_value(&bound);
                self.visible = saved;
                v.map(|(items, at)| (items, at.or(vis)))
            }
            _ => None,
        }
    }

    /// The statements of a `describe` (each with how far down it sees):
    /// its own tests become one `spec`, inner `describe`s their own; a
    /// helper that writes `describe`s is expanded with its arguments.
    /// (A setup is `before`'s statements, run at the start of each test, or
    /// `after`'s, at its end: the bool says which.)
    fn suite(&mut self, items: &[(Stmt, Scope)], names: &[String], setups: &[(Vec<Stmt>, Scope, bool)]) {
        // `func()`, a function a helper was given: its statements, here.
        let mut flat: Vec<(Stmt, Scope)> = Vec::new();
        let mut queue: Vec<(Stmt, Scope)> = items.iter().rev().cloned().collect();
        while let Some((s, vis)) = queue.pop() {
            if let Stmt::Expr(ExprStmt { expr, .. }) = &s {
                if let Expr::Call(CallExpr { callee: Callee::Expr(f), args, .. }) = &**expr {
                    if let (Expr::Ident(i), true) = (&**f, args.is_empty()) {
                        self.visible = vis;
                        if let Some((bound, at)) = self.lookup(&i.sym) {
                            if let Some(stmts) = body_of(&bound) {
                                queue.extend(stmts.into_iter().rev().map(|s| (s, at)));
                                continue;
                            }
                        }
                    }
                }
                if is_directive(expr) {
                    continue;
                }
            }
            // `function generateTest(test) { it(test.description, ...) }` in
            // a `describe`: expanded where it's called.
            if let Stmt::Decl(Decl::Fn(f)) = &s {
                if writes_suites(&f.function) || writes_tests(&f.function) || returned_test(&f.function).is_some() {
                    self.helpers.insert(f.ident.sym.to_string(), (*f.function).clone());
                    continue;
                }
            }
            if let Stmt::For(f) = &s {
                self.visible = vis;
                if let Some(stmts) = unrolled(f, |e| self.known_array(e)) {
                    queue.extend(stmts.into_iter().rev().map(|s| (s, vis)));
                    continue;
                }
            }
            if let Stmt::Expr(ExprStmt { expr, .. }) = &s {
                // `generateTest(row)`, a helper that writes only tests: its
                // tests join this spec.
                if let Some((f, args)) = self.helper_call(expr) {
                    if writes_tests(&f) {
                        let at = self.frame(&f, &args, vis);
                        for b in f.body.iter().flat_map(|b| b.stmts.iter()).rev() {
                            queue.push((b.clone(), Some(at)));
                        }
                        continue;
                    }
                }
                // `(test.disabled ? it.skip : it)(title, fn)`: the one it is.
                if let Expr::Call(c) = &**expr {
                    if let Callee::Expr(callee) = &c.callee {
                        if let Expr::Paren(ParenExpr { expr: inner, .. }) = &**callee {
                            if let Expr::Cond(cond) = &**inner {
                                self.visible = vis;
                                if let Some(k) = self.known(&cond.test) {
                                    let chosen = if k.truthy() { cond.cons.clone() } else { cond.alt.clone() };
                                    let mut call = c.clone();
                                    call.callee = Callee::Expr(chosen);
                                    queue.push((Stmt::Expr(ExprStmt { span: c.span, expr: Box::new(Expr::Call(call)) }), vis));
                                    continue;
                                }
                            }
                        }
                    }
                }
            }
            // `if (test[0] !== test[1]) { it(...) }` with a test known while porting.
            if let Stmt::If(i) = &s {
                self.visible = vis;
                if let Some(k) = self.known(&i.test) {
                    let branch = if k.truthy() { Some(&*i.cons) } else { i.alt.as_deref() };
                    let stmts = match branch {
                        Some(Stmt::Block(b)) => b.stmts.clone(),
                        Some(other) => vec![other.clone()],
                        None => vec![],
                    };
                    queue.extend(stmts.into_iter().rev().map(|s| (s, vis)));
                    continue;
                }
            }
            flat.push((s, vis));
        }

        let mut setups = setups.to_vec();
        let mut tests: Vec<(Stmt, Scope)> = Vec::new();
        let mut inner: Vec<(Stmt, Scope)> = Vec::new();
        for (s, vis) in flat {
            self.visible = vis;
            match suite_kind(&s) {
                Some(kind @ ("before" | "after")) => match call_args(&s).first().and_then(|a| body_of(&a.expr)) {
                    Some(body) => setups.push((body, vis, kind == "after")),
                    None => self.unsupported(s.span(), &format!("a `{}` that isn't a function written there", kind)),
                },
                Some("it") => tests.push((s, vis)),
                Some("skip") => {}
                Some(_) => inner.push((s, vis)),
                None => match &s {
                    // `let { nanoid, urlAlphabet } = type === 'node' ? node : browser`:
                    // the library's functions and values, by name.
                    Stmt::Decl(Decl::Var(v)) if v.decls.iter().all(|d| matches!(d.name, Pat::Object(_)) && d.init.is_some()) && v.decls.iter().all(|d| self.namespace_of(d.init.as_deref().unwrap()).is_some()) => {
                        for d in &v.decls {
                            let Pat::Object(o) = &d.name else { continue };
                            let ns = self.namespace_of(d.init.as_deref().unwrap()).unwrap_or_default();
                            let Some(imp) = self.imports.get(&ns).map(|i| (i.alias.clone(), i.lib.clone())) else { continue };
                            for prop in &o.props {
                                let (local, member) = match prop {
                                    ObjectPatProp::Assign(a) if a.value.is_none() => (a.key.sym.to_string(), a.key.sym.to_string()),
                                    ObjectPatProp::KeyValue(kv) => match (&kv.key, &*kv.value) {
                                        (PropName::Ident(k), Pat::Ident(v)) => (v.id.sym.to_string(), k.sym.to_string()),
                                        _ => continue,
                                    },
                                    _ => continue,
                                };
                                let m = escape_name(&member);
                                if imp.1.arity.contains_key(&m) {
                                    self.picked.insert(local, (imp.0.clone(), imp.1.clone(), m));
                                } else if imp.1.values.contains(&m) {
                                    self.picked_values.insert(local, format!("{}.{}", imp.0, m));
                                } else {
                                    self.unavailable.insert(local);
                                }
                            }
                        }
                    }
                    // Values it shares with its tests go to the top of the file.
                    Stmt::Decl(Decl::Var(v)) => {
                        for d in &v.decls {
                            if let (Pat::Ident(i), Some(Expr::Array(a))) = (&d.name, d.init.as_deref()) {
                                if a.elems.iter().all(|x| x.as_ref().is_some_and(|x| x.spread.is_none())) {
                                    let items = a.elems.iter().flatten().map(|x| (*x.expr).clone()).collect();
                                    self.arrays.insert(i.id.sym.to_string(), items);
                                }
                            }
                            if let Pat::Ident(i) = &d.name {
                                if !self.hoisted.insert(i.id.sym.to_string()) {
                                    self.unsupported(d.span, &format!("two `describe`s sharing a value named `{}`", i.id.sym));
                                }
                            }
                        }
                        // A value that can't be ported: the tests that use it are left out.
                        let (problems, out) = (self.problems.len(), self.out.len());
                        self.var_decl(v, true);
                        if self.problems.len() > problems {
                            self.problems.truncate(problems);
                            self.out.truncate(out);
                            for d in &v.decls {
                                if let Pat::Ident(i) = &d.name {
                                    self.unavailable.insert(i.id.sym.to_string());
                                }
                            }
                        }
                    }
                    Stmt::Expr(ExprStmt { expr, .. }) if self.helper_call(expr).is_some() || self.each_call(expr).is_some() => {
                        inner.push((s.clone(), vis))
                    }
                    Stmt::ForOf(fo) if self.for_of_items(fo).is_some() => inner.push((s.clone(), vis)),
                    other => self.unsupported(other.span(), "a statement in the tests outside `describe` and `it`"),
                },
            }
        }

        if !tests.is_empty() {
            // ava's and node's `test(...)` at the top: a spec named after the package.
            let title = match names.is_empty() {
                true => self.lib.as_ref().map(|l| l.module.clone()).unwrap_or_else(|| "tests".into()),
                false => names.join(" "),
            };
            self.line(&format!("spec {} {{", quote(&title)));
            self.depth += 1;
            for (t, vis) in &tests {
                let (problems, out) = (self.problems.len(), self.out.len());
                self.feat(t, *vis, &setups);
                if let Some(called) = unawaited(&self.out[out..], &self.async_names()) {
                    self.unsupported(t.span(), &format!("calling the async function `{}` in a test", called));
                }
                if self.problems.len() > problems {
                    let why = self.problems[problems].trim().to_string();
                    self.problems.truncate(problems);
                    self.out.truncate(out);
                    let name = call_args(t).first().and_then(|a| self.known(&a.expr)).map(|k| k.text()).unwrap_or_default();
                    self.left_out.push(format!("\"{}\" ({})", name, why));
                }
            }
            self.depth -= 1;
            self.line("}");
            self.out.push('\n');
        }

        for (s, vis) in inner {
            self.visible = vis;
            if let Some("describe") = suite_kind(&s) {
                let args = call_args(&s);
                let title = args.first().and_then(|a| self.known(&a.expr));
                let body = args.get(1).and_then(|a| body_of(&a.expr));
                let (Some(title), Some(body), 2) = (title, body, args.len()) else {
                    self.unsupported(s.span(), "a `describe` whose title isn't known while porting");
                    continue;
                };
                let mut names = names.to_vec();
                names.push(title.text());
                let items: Vec<(Stmt, Scope)> = body.into_iter().map(|b| (b, vis)).collect();
                self.suite(&items, &names, &setups);
                continue;
            }
            // `whenAccept('x', function () { ... })`: the helper's body, its
            // parameters standing for the arguments.
            // `for (const form of ['NFC', 'NFD']) { test(...) }`: as `forEach`.
            if let Stmt::ForOf(fo) = &s {
                if let Some((f, items)) = self.for_of_items(fo) {
                    for (k, item) in items.into_iter().enumerate() {
                        let index = Expr::Lit(Lit::Num(Number { span: f.span, value: k as f64, raw: None }));
                        let at = self.frame(&f, &[item, index], vis);
                        let body: Vec<(Stmt, Scope)> = f.body.iter().flat_map(|b| b.stmts.iter()).map(|b| (b.clone(), Some(at))).collect();
                        self.suite(&body, names, &setups);
                    }
                }
                continue;
            }
            let Stmt::Expr(ExprStmt { expr, .. }) = &s else { continue };
            // `types.forEach(function (type) { it(...) })`: the function's
            // body once for each item, `type` standing for it.
            if let Some((f, items)) = self.each_call(expr) {
                for (k, item) in items.into_iter().enumerate() {
                    let index = Expr::Lit(Lit::Num(Number { span: f.span, value: k as f64, raw: None }));
                    let at = self.frame(&f, &[item, index], vis);
                    let body: Vec<(Stmt, Scope)> = f.body.iter().flat_map(|b| b.stmts.iter()).map(|b| (b.clone(), Some(at))).collect();
                    self.suite(&body, names, &setups);
                }
                continue;
            }
            let Some((f, args)) = self.helper_call(expr) else { continue };
            let at = self.frame(&f, &args, vis);
            let mut items = Vec::new();
            for b in f.body.iter().flat_map(|b| b.stmts.iter()) {
                match b {
                    // The helper's own values: worked out where they're used.
                    Stmt::Decl(Decl::Var(v)) if v.decls.iter().all(|d| d.name.is_ident() && d.init.is_some()) => {
                        for d in &v.decls {
                            let name = d.name.as_ident().expect("checked").id.sym.to_string();
                            self.frames[at].0.insert(name, (*d.init.clone().expect("checked"), Some(at)));
                        }
                    }
                    other => items.push((other.clone(), Some(at))),
                }
            }
            self.suite(&items, names, &setups);
        }
    }

    /// An array the tests write out: `[a, b]`, a name for one, or
    /// `A.concat(B, ...)` of them.
    fn known_array(&self, e: &Expr) -> Option<Vec<Expr>> {
        match e {
            Expr::Array(a) if a.elems.iter().all(|x| x.as_ref().is_some_and(|x| x.spread.is_none())) => {
                Some(a.elems.iter().flatten().map(|x| (*x.expr).clone()).collect())
            }
            Expr::Ident(i) => self.arrays.get(&*i.sym).cloned(),
            Expr::Paren(p) => self.known_array(&p.expr),
            Expr::Call(c) => {
                let Callee::Expr(callee) = &c.callee else { return None };
                let Expr::Member(m) = &**callee else { return None };
                let MemberProp::Ident(p) = &m.prop else { return None };
                if &*p.sym != "concat" || c.args.iter().any(|a| a.spread.is_some()) {
                    return None;
                }
                let mut items = self.known_array(&m.obj)?;
                for a in &c.args {
                    items.extend(self.known_array(&a.expr)?);
                }
                Some(items)
            }
            _ => None,
        }
    }

    /// `for (const x of [a, b]) { ... }` in the tests: the body as a
    /// function of x, and the items.
    fn for_of_items(&self, fo: &ForOfStmt) -> Option<(Function, Vec<Expr>)> {
        let ForHead::VarDecl(v) = &fo.left else { return None };
        let [d] = v.decls.as_slice() else { return None };
        let Pat::Ident(name) = &d.name else { return None };
        let items = self.known_array(&fo.right)?;
        let stmts = match &*fo.body {
            Stmt::Block(b) => b.stmts.clone(),
            other => vec![other.clone()],
        };
        // Only a loop that writes tests: one that checks things is a test's own code.
        if !stmts.iter().any(|s| suite_kind(s).is_some()) {
            return None;
        }
        let function = Function {
            params: vec![Param { span: fo.span, decorators: vec![], pat: Pat::Ident(name.clone()) }],
            decorators: vec![],
            span: fo.span,
            ctxt: Default::default(),
            body: Some(BlockStmt { span: fo.span, ctxt: Default::default(), stmts }),
            is_generator: false,
            is_async: false,
            type_params: None,
            return_type: None,
        };
        Some((function, items))
    }

    /// `xs.forEach(function (x) { ... })` over an array written out in the
    /// tests: the function and the items.
    fn each_call(&self, e: &Expr) -> Option<(Function, Vec<Expr>)> {
        let Expr::Call(c) = e else { return None };
        let Callee::Expr(callee) = &c.callee else { return None };
        let Expr::Member(m) = &**callee else { return None };
        let MemberProp::Ident(p) = &m.prop else { return None };
        if &*p.sym != "forEach" || c.args.len() != 1 {
            return None;
        }
        let Expr::Fn(f) = &*c.args[0].expr else { return None };
        let items = self.known_array(&m.obj)?;
        Some(((*f.function).clone(), items))
    }

    /// `helper(args)`, where helper is one of the test file's own.
    fn helper_call(&self, e: &Expr) -> Option<(Function, Vec<Expr>)> {
        let Expr::Call(c) = e else { return None };
        let Callee::Expr(f) = &c.callee else { return None };
        let Expr::Ident(i) = &**f else { return None };
        let helper = self.helpers.get(&*i.sym)?;
        Some((helper.clone(), c.args.iter().map(|a| (*a.expr).clone()).collect()))
    }

    /// A new scope for a helper's body: its parameters stand for its
    /// arguments (which belong to `vis`).
    fn frame(&mut self, f: &Function, args: &[Expr], vis: Scope) -> usize {
        let mut frame = HashMap::new();
        for (k, p) in f.params.iter().enumerate() {
            let Pat::Ident(i) = &p.pat else {
                self.unsupported(p.span, "a helper parameter that isn't a plain name");
                continue;
            };
            let value = args.get(k).cloned().unwrap_or_else(|| Expr::Ident(Ident::new("undefined".into(), p.span, Default::default())));
            frame.insert(i.id.sym.to_string(), (value, vis));
        }
        self.frames.push((frame, vis));
        self.frames.len() - 1
    }

    /// `it(title, function () { ... })` (or a helper that returns the
    /// function): a `feat`, its `before`s first; mocha's `this` is `this_`.
    fn feat(&mut self, s: &Stmt, vis: Scope, setups: &[(Vec<Stmt>, Scope, bool)]) {
        self.visible = vis;
        let args = call_args(s);
        let Some(title) = args.first().and_then(|a| self.known(&a.expr)) else {
            self.unsupported(s.span(), "an `it` whose title isn't known while porting");
            return;
        };
        let Some(test) = args.get(1) else { return };
        // The body, and how far down it sees.
        let (body, at) = match body_of(&test.expr).or_else(|| with_done(&test.expr)) {
            Some(b) => (b, vis),
            None => match self.helper_call(&test.expr) {
                Some((f, a)) if returned_test(&f).is_some() => {
                    let body = returned_test(&f).and_then(|g| g.body.as_ref()).map(|b| b.stmts.clone()).unwrap_or_default();
                    let at = self.frame(&f, &a, vis);
                    (body, Some(at))
                }
                _ => {
                    self.unsupported(test.expr.span(), "a test that isn't a function written there");
                    return;
                }
            },
        };
        self.line(&format!("feat {} {{", quote(&title.text())));
        self.depth += 1;
        let saved_this = std::mem::replace(&mut self.this_scope, true);
        // `generateTest(CASES[i])`'s `test`: the row, once.
        let mut rows = HashSet::new();
        {
            struct Names(HashSet<String>);
            impl swc_core::ecma::visit::Visit for Names {
                fn visit_ident(&mut self, i: &Ident) {
                    self.0.insert(i.sym.to_string());
                }
            }
            use swc_core::ecma::visit::VisitWith;
            let mut used = Names(HashSet::new());
            body.iter().for_each(|b| b.visit_with(&mut used));
            let mut names: Vec<String> = used.0.into_iter().collect();
            names.sort();
            self.visible = at;
            for n in names {
                if self.rows.contains(&n) {
                    continue;
                }
                let Some((value, vis)) = self.lookup(&n) else { continue };
                if !matches!(value.unwrap_parens(), Expr::Object(_) | Expr::Array(_) | Expr::Member(MemberExpr { prop: MemberProp::Computed(_), .. })) {
                    continue;
                }
                // A row of a table that didn't port as a value (its rows hold
                // functions): the row written out, which a test can port.
                let mut value = value;
                if let Expr::Member(MemberExpr { obj, prop: MemberProp::Computed(c), .. }) = value.unwrap_parens() {
                    if let (Expr::Ident(t), Expr::Lit(Lit::Num(k))) = (&**obj, &*c.expr) {
                        if self.unavailable.contains(&*t.sym) {
                            if let Some(row) = self.known_array(obj).and_then(|rows| rows.get(k.value as usize).cloned()) {
                                value = row;
                            }
                        }
                    }
                }
                let saved = std::mem::replace(&mut self.visible, vis);
                let (v, _) = self.expr(&value);
                self.visible = saved;
                self.line(&format!("let {}: Any = {}", escape_name(&n), v));
                rows.insert(n);
            }
        }
        for s in &body {
            let Stmt::Decl(Decl::Var(v)) = s else { continue };
            for d in &v.decls {
                if let (Pat::Ident(i), Some(Expr::Call(_))) = (&d.name, d.init.as_deref()) {
                    self.test_functions.insert(i.id.sym.to_string());
                }
            }
        }
        self.scopes.push(rows.iter().map(|n| escape_name(n)).collect());
        let all_rows: HashSet<String> = rows.iter().cloned().chain(self.rows.iter().cloned()).collect();
        let outer_rows = std::mem::replace(&mut self.rows, all_rows);
        let start = self.out.len();
        for (stmts, v, _) in setups.iter().filter(|s| !s.2) {
            self.visible = *v;
            for st in stmts {
                self.test_stmt(st);
            }
        }
        self.visible = at;
        for st in &body {
            self.test_stmt(st);
        }
        for (stmts, v, _) in setups.iter().filter(|s| s.2) {
            self.visible = *v;
            for st in stmts {
                self.test_stmt(st);
            }
        }
        if self.out[start..].contains("this_") {
            let indent = "    ".repeat(self.depth);
            self.out.insert_str(start, &format!("{}var this_: Any = {{}}\n", indent));
        }
        self.test_functions.clear();
        self.this_scope = saved_this;
        self.rows = outer_rows;
        self.scopes.pop();
        self.depth -= 1;
        self.line("}");
    }

    fn test_stmt(&mut self, s: &Stmt) {
        if !self.test_check(s) {
            self.stmt(s);
        }
    }

    /// A test's check (written out), or ava's and tap's `t.plan(2)`,
    /// `t.pass()`, `t.log(x)`: nothing to check. Whether it was one.
    fn test_check(&mut self, s: &Stmt) -> bool {
        let Stmt::Expr(ExprStmt { expr, .. }) = s else { return false };
        if let Expr::Call(CallExpr { callee: Callee::Expr(f), .. }) = &**expr {
            if matches!(&**f, Expr::Member(m) if matches!(&*m.obj, Expr::Ident(o) if &*o.sym == "t") && matches!(&m.prop, MemberProp::Ident(p) if matches!(&*p.sym, "plan" | "pass" | "log" | "timeout" | "teardown" | "end" | "comment"))) {
                return true;
            }
        }
        let named = self.named_assertion(expr);
        if let Some(check) = expectation(expr).or_else(|| assertion(named.as_ref().unwrap_or(expr))) {
            self.expectation(check);
            return true;
        }
        // Another of tap's checks (`t.match(found, {shape})`, `t.has`): the
        // test is left out, not ported as a method of nothing.
        if let Expr::Call(CallExpr { callee: Callee::Expr(f), span, .. }) = &**expr {
            if let Expr::Member(m) = &**f {
                if let (Expr::Ident(o), MemberProp::Ident(p)) = (&*m.obj, &m.prop) {
                    if &*o.sym == "t" && !self.scopes.iter().chain(&self.params).any(|s| s.contains("t")) {
                        self.unsupported(*span, &format!("tap's `t.{}` of these values", p.sym));
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Whether working out `e` may throw: a `throw`, or a call of something
    /// of this module or another that can.
    fn may_throw(&self, e: &Expr) -> bool {
        let mut scan = Scan::default();
        scan.expr(e);
        // (`SCHEMA.withTags(...)`, as `#withTags`: a class's method that throws.)
        let method = |c: &str| c.strip_prefix('#').and_then(|m| self.method_classes.get(m)).is_some_and(|fs| fs.iter().any(|(_, f)| self.throwing.contains(f) || self.imported_throwing.contains(f)));
        scan.throws || scan.calls.iter().any(|c| method(c) || self.throwing.contains(c) || self.imported_throwing.contains(c) || self.throwing.contains(&format!("{}_new", c)))
    }

    /// Whether `e` is JavaScript's own global `name`, not a variable of the package.
    /// A name that neither the package nor JavaScript defines (a global a
    /// browser or a build tool would give).
    fn undefined_name(&self, n: &str) -> bool {
        let e = escape_name(n);
        !self.file_bound.contains(n)
            && !self.scopes.iter().chain(&self.params).any(|s| s.contains(n))
            && !self.values.contains(n)
            && !self.module_vars.contains(&e)
            && !self.arity.contains_key(&e)
            && !self.imports.contains_key(n)
            && !self.picked.contains_key(n)
            && !self.picked_values.contains_key(n)
            && !self.classes.contains_key(&e)
            && !self.regexes.contains_key(n)
            && !JS_GLOBALS.contains(&n)
            && !BUILT_IN_CLASSES.contains(&n)
            && !["undefined", "NaN", "Infinity", "arguments", "parseInt", "parseFloat", "isNaN", "isFinite", "setTimeout", "clearTimeout", "setInterval", "clearInterval", "queueMicrotask", "structuredClone", "encodeURIComponent", "decodeURIComponent", "encodeURI", "decodeURI", "escape", "unescape", "eval", "fetch", "atob", "btoa"].contains(&n)
    }

    /// Whether a name is JavaScript's own here: nothing in the module has it.
    fn is_free(&self, name: &str) -> bool {
        !self.scopes.iter().chain(&self.params).any(|s| s.contains(name)) && !self.arity.contains_key(name) && !self.values.contains(name) && !self.module_vars.contains(&escape_name(name)) && !self.imports.contains_key(name)
    }

    fn is_global(&self, e: &Expr, name: &str) -> bool {
        matches!(e.unwrap_parens(), Expr::Ident(i) if &*i.sym == name)
            && !self.scopes.iter().chain(&self.params).any(|s| s.contains(name))
            && !self.values.contains(name)
            && !self.module_vars.contains(&escape_name(name))
            && !self.imports.contains_key(name)
    }

    /// The namespace import an expression stands for while porting: `node`,
    /// or `type === 'node' ? node : browser` with `type` known.
    fn namespace_of(&mut self, e: &Expr) -> Option<String> {
        match e.unwrap_parens() {
            Expr::Ident(i) if self.imports.contains_key(&*i.sym) => Some(i.sym.to_string()),
            Expr::Cond(c) => {
                let pick = if self.known(&c.test)?.truthy() { c.cons.clone() } else { c.alt.clone() };
                self.namespace_of(&pick)
            }
            _ => None,
        }
    }

    /// `equal(a, b)`, imported from assert by name: `assert.equal(a, b)`.
    fn named_assertion(&self, e: &Expr) -> Option<Expr> {
        let Expr::Call(c) = e else { return None };
        let Callee::Expr(f) = &c.callee else { return None };
        let Expr::Ident(i) = &**f else { return None };
        let member = self.assert_names.get(&*i.sym)?;
        let mut call = c.clone();
        call.callee = Callee::Expr(Box::new(Expr::Member(MemberExpr {
            span: Default::default(),
            obj: Box::new(Expr::Ident(Ident::new_no_ctxt("assert".into(), Default::default()))),
            prop: MemberProp::Ident(IdentName::new(member.as_str().into(), Default::default())),
        })));
        Some(Expr::Call(call))
    }

    fn expectation(&mut self, x: Expectation) {
        let not = if x.negated { "!" } else { "" };
        match x.assertion {
            "be" | "equal" | "eql" | "strictEqual" | "deepEqual" | "deepStrictEqual" if x.args.len() == 1 => {
                let (a, _) = self.expr(x.subject);
                let (b, _) = self.expr(&x.args[0].expr);
                self.line(&format!("expect {} {} {}", a, if x.negated { "!=" } else { "==" }, b));
            }
            "ok" => {
                let (a, _) = self.expr(x.subject);
                self.line(&format!("expect {}js.truthy({})", not, a));
            }
            "undefined" => {
                let (a, _) = self.expr(x.subject);
                self.line(&format!("expect {} {} nil", a, if x.negated { "!=" } else { "==" }));
            }
            "null" => {
                let (a, _) = self.expr(x.subject);
                self.line(&format!("expect {} {} js.nullValue()", a, if x.negated { "!=" } else { "==" }));
            }
            "contain" if x.args.len() == 1 => {
                let (a, _) = self.expr(x.subject);
                let (b, _) = self.expr(&x.args[0].expr);
                self.line(&format!("expect {}js.truthy(js.method({}, \"includes\", [{}]))", not, a, b));
            }
            // chai's `include(a, b)`: text or a list that has b, or a record
            // with b's fields (`nested`: `"a.b"` is the field b of the field a).
            "include" | "nestedInclude" if x.args.len() == 1 => {
                let (a, _) = self.expr(x.subject);
                let (b, _) = self.expr(&x.args[0].expr);
                self.fresh += 1;
                let (va, vb, ok) = (format!("whole{}", self.fresh), format!("part{}", self.fresh), format!("has{}", self.fresh));
                self.line(&format!("let {}: Any = {}", va, a));
                self.line(&format!("let {}: Any = {}", vb, b));
                self.line(&format!("var {} = true", ok));
                self.line(&format!("if js.typeof({}) == \"string\" || js.isArray({}) {{", va, va));
                self.line(&format!("    {} = js.truthy(js.method({}, \"includes\", [{}]))", ok, va, vb));
                self.line("} else {");
                self.line(&format!("    for k in js.iterate(js.keys({})) {{", vb));
                if x.assertion == "nestedInclude" {
                    self.line(&format!("        var at: Any = {}", va));
                    self.line("        for part in js.str(k).split(\".\") { at = js.get(at, part) }");
                    self.line(&format!("        if at != js.get({}, k) {{ {} = false }}", vb, ok));
                } else {
                    self.line(&format!("        if js.get({}, k) != js.get({}, k) {{ {} = false }}", va, vb, ok));
                }
                self.line("    }");
                self.line("}");
                self.line(&format!("expect {}{}", not, ok));
            }
            "length" if x.args.len() == 1 => {
                let (a, _) = self.expr(x.subject);
                let (b, _) = self.expr(&x.args[0].expr);
                self.line(&format!("expect js.get({}, \"length\") {} {}", a, if x.negated { "!=" } else { "==" }, b));
            }
            "match" if x.args.len() == 1 => {
                let (a, _) = self.expr(x.subject);
                let re = match &*x.args[0].expr {
                    Expr::Lit(Lit::Regex(r)) => format!("js.regex({}, {})", quote(&r.exp), quote(&r.flags)),
                    other => self.expr(other).0,
                };
                self.line(&format!("expect {}js.truthy(js.method({}, \"test\", [{}]))", not, re, a));
            }
            "a" | "an" if x.args.len() == 1 => {
                let (a, _) = self.expr(x.subject);
                let (t, _) = self.expr(&x.args[0].expr);
                self.line(&format!("expect {}(js.typeof({}) == {})", not, a, t));
            }
            "throwError" | "throwException" | "throw" | "throws" if x.args.is_empty() => {
                // The function's body runs here, in a `try`.
                self.fresh += 1;
                let flag = format!("threw{}", self.fresh);
                self.line(&format!("var {} = false", flag));
                self.line("try {");
                self.depth += 1;
                match x.subject {
                    Expr::Fn(f) if f.function.params.is_empty() => {
                        self.stmts(f.function.body.as_ref().map(|b| b.stmts.as_slice()).unwrap_or(&[]));
                    }
                    Expr::Arrow(a) if a.params.is_empty() => match &*a.body {
                        BlockStmtOrExpr::BlockStmt(b) => self.stmts(&b.stmts),
                        BlockStmtOrExpr::Expr(e) => self.expr_stmt(e),
                    },
                    // `f.bind(null, a, b)`: the call `f(a, b)`.
                    Expr::Call(CallExpr { callee: Callee::Expr(b), args, .. })
                        if matches!(&**b, Expr::Member(m) if matches!(&m.prop, MemberProp::Ident(p) if &*p.sym == "bind"))
                            && matches!(args.first().map(|a| &*a.expr), Some(Expr::Lit(Lit::Null(_))) | Some(Expr::This(_)) | None) =>
                    {
                        let Expr::Member(m) = &**b else { unreachable!() };
                        let call = Expr::Call(CallExpr {
                            span: m.span,
                            callee: Callee::Expr(m.obj.clone()),
                            args: args.iter().skip(1).cloned().collect(),
                            ..Default::default()
                        });
                        self.expr_stmt(&call);
                    }
                    other => self.unsupported(other.span(), "expecting a throw from something other than a function written there"),
                }
                self.depth -= 1;
                self.line("} catch e {");
                self.line(&format!("    {} = true", flag));
                if let Some(Expr::Lit(Lit::Regex(r))) = x.matching {
                    self.line(&format!(
                        "    expect js.exec({}, {}, exception.message(e)) != nil",
                        quote(&r.exp.to_string()),
                        quote(&r.flags.to_string())
                    ));
                }
                self.line("}");
                self.line(&format!("expect {}{}", not, flag));
            }
            other => self.unsupported(x.subject.span(), &format!("the expect.js assertion `{}`", other)),
        }
    }
}

struct Expectation<'a> {
    subject: &'a Expr,
    negated: bool,
    assertion: &'a str,
    args: &'a [ExprOrSpread],
    /// `assert.throws(f, /re/)`: what the error's message must match.
    matching: Option<&'a Expr>,
}

/// `expect(x).to.not.be(y)`: subject x, negated, `be`, [y].
fn expectation(e: &Expr) -> Option<Expectation<'_>> {
    let Expr::Call(call) = e else { return None };
    let Callee::Expr(callee) = &call.callee else { return None };
    let Expr::Member(m) = &**callee else { return None };
    let MemberProp::Ident(last) = &m.prop else { return None };
    let mut negated = false;
    let mut at = &*m.obj;
    loop {
        match at {
            Expr::Member(inner) => {
                if let MemberProp::Ident(p) = &inner.prop {
                    if &*p.sym == "not" {
                        negated = !negated;
                    }
                }
                at = &inner.obj;
            }
            Expr::Call(c) => {
                let Callee::Expr(f) = &c.callee else { return None };
                let Expr::Ident(i) = &**f else { return None };
                if &*i.sym != "expect" || c.args.len() != 1 {
                    return None;
                }
                // jest's (and vitest's) names.
                let (assertion, negated, args, matching): (&str, bool, &[ExprOrSpread], Option<&Expr>) = match &*last.sym {
                    "toBe" | "toEqual" | "toStrictEqual" => ("equal", negated, &call.args, None),
                    "toBeTruthy" => ("ok", negated, &[], None),
                    "toBeFalsy" => ("ok", !negated, &[], None),
                    "toBeUndefined" => ("undefined", negated, &[], None),
                    "toBeDefined" => ("undefined", !negated, &[], None),
                    "toBeNull" => ("null", negated, &[], None),
                    "toContain" => ("contain", negated, &call.args, None),
                    "toHaveLength" => ("length", negated, &call.args, None),
                    "toMatch" => ("match", negated, &call.args, None),
                    "toThrow" | "toThrowError" => match call.args.first().map(|a| &*a.expr) {
                        Some(e @ Expr::Lit(Lit::Regex(_))) => ("throw", negated, &[], Some(e)),
                        // A message to find in the error: not checked.
                        Some(Expr::Lit(Lit::Str(_))) | None => ("throw", negated, &[], None),
                        Some(_) => return None,
                    },
                    other => (other, negated, &call.args, None),
                };
                return Some(Expectation { subject: &c.args[0].expr, negated, assertion, args, matching });
            }
            _ => return None,
        }
    }
}

/// node's `assert`: `assert.equal(a, b)`, `assert(x)`, `assert.throws(f)`
/// (a message after the values is left out).
fn assertion(e: &Expr) -> Option<Expectation<'_>> {
    let Expr::Call(call) = e else { return None };
    let Callee::Expr(callee) = &call.callee else { return None };
    let mut ava = false;
    let method: &str = match &**callee {
        Expr::Ident(i) if &*i.sym == "assert" => "ok",
        Expr::Member(m) => match (&*m.obj, &m.prop) {
            (Expr::Ident(o), MemberProp::Ident(p)) if &*o.sym == "assert" => &p.sym,
            // ava: `t.is(a, b)`, `t.deepEqual`, `t.true`, `t.throws`...
            (Expr::Ident(o), MemberProp::Ident(p)) if &*o.sym == "t" => {
                ava = true;
                &p.sym
            }
            _ => return None,
        },
        _ => return None,
    };
    let args = call.args.as_slice();
    let ava_names = match method {
        // ava, tape and node:test's `t`.
        "is" | "deepEqual" | "equal" | "equals" | "strictEqual" | "deepStrictEqual" | "same" | "isEqual" | "strictSame" => Some(("equal", false, 2)),
        "not" | "notDeepEqual" | "notEqual" | "notStrictEqual" | "notDeepStrictEqual" | "notSame" | "strictNotSame" => Some(("equal", true, 2)),
        // tap's `t.match(text, /re/)` (its other matches compare shapes).
        "match" if matches!(args.get(1).map(|a| &*a.expr), Some(Expr::Lit(Lit::Regex(_)))) => Some(("match", false, 2)),
        "notMatch" if matches!(args.get(1).map(|a| &*a.expr), Some(Expr::Lit(Lit::Regex(_)))) => Some(("match", true, 2)),
        "true" | "truthy" | "ok" | "assert" => Some(("ok", false, 1)),
        "false" | "falsy" | "notOk" | "error" | "ifError" => Some(("ok", true, 1)),
        "throws" => Some(("throws", false, 1)),
        "notThrows" | "doesNotThrow" => Some(("throws", true, 1)),
        "regex" => Some(("match", false, 2)),
        "notRegex" => Some(("match", true, 2)),
        _ => None,
    };
    if ava {
        let (assertion, negated, values) = ava_names?;
        // `t.throws(f, {message: '...'})`: the message isn't checked;
        // tap's `t.throws(f, /re/, 'what')` checks it matches.
        // (tap's `t.ok(x, 'what', { extra })` too.)
        let extra = 2;
        if args.len() < values || args.len() > values + extra {
            return None;
        }
        let matching = match (assertion, args.get(1).map(|a| &*a.expr)) {
            ("throws", Some(e @ Expr::Lit(Lit::Regex(_)))) => Some(e),
            _ => None,
        };
        return Some(Expectation { subject: &args[0].expr, negated, assertion, args: &args[1..values], matching });
    }
    let (assertion, negated, values): (&str, bool, usize) = match method {
        "equal" | "strictEqual" | "deepEqual" | "deepStrictEqual" => ("equal", false, 2),
        "notEqual" | "notStrictEqual" | "notDeepEqual" | "notDeepStrictEqual" => ("equal", true, 2),
        "ok" => ("ok", false, 1),
        "throws" => ("throws", false, 1),
        "doesNotThrow" => ("throws", true, 1),
        "match" => ("match", false, 2),
        "doesNotMatch" => ("match", true, 2),
        // chai's `assert`.
        "isOk" => ("ok", false, 1),
        "isNotOk" => ("ok", true, 1),
        "isNull" => ("null", false, 1),
        "isNotNull" => ("null", true, 1),
        "isUndefined" => ("undefined", false, 1),
        "isDefined" => ("undefined", true, 1),
        "deepInclude" | "include" => ("include", false, 2),
        "notDeepInclude" | "notInclude" => ("include", true, 2),
        "deepNestedInclude" | "nestedInclude" => ("nestedInclude", false, 2),
        "notDeepNestedInclude" | "notNestedInclude" => ("nestedInclude", true, 2),
        _ => return None,
    };
    if args.len() < values || args.len() > values + 1 {
        return None;
    }
    // `assert.throws(f, /re/)`: the error's message matches.
    let matching = match (method, args.get(1).map(|a| &*a.expr)) {
        ("throws", Some(e @ Expr::Lit(Lit::Regex(_)))) => Some(e),
        _ => None,
    };
    Some(Expectation { subject: &args[0].expr, negated, assertion, args: &args[1..values], matching })
}

/// `require('x')`: x.
fn required(e: &Expr) -> Option<String> {
    let Expr::Call(c) = e else { return None };
    let Callee::Expr(f) = &c.callee else { return None };
    let Expr::Ident(i) = &**f else { return None };
    if &*i.sym != "require" {
        return None;
    }
    match c.args.first().map(|a| &*a.expr) {
        Some(Expr::Lit(Lit::Str(s))) => Some(s.value.to_atom_lossy().to_string()),
        _ => None,
    }
}

/// Whether working out some ported code does nothing but read: names, text,
/// numbers, and calls of what only reads (`js.get(o, "k")`).
fn only_reads(code: &str) -> bool {
    let mut word = String::new();
    let mut text = false;
    let mut before = ' ';
    for c in code.chars() {
        if text {
            text = c != '"' || before == '\\';
        } else if c == '"' {
            text = true;
            word.clear();
        } else if c.is_alphanumeric() || c == '_' || c == '.' {
            word.push(c);
        } else if c == '(' {
            if !(word.is_empty() || matches!(word.as_str(), "js.get" | "js.add" | "js.str" | "js.truthy" | "js.nullish" | "js.typeof" | "js.compare")) {
                return false;
            }
            word.clear();
        } else if c.is_whitespace() || "[],)+-*<>=!&|?".contains(c) {
            word.clear();
        } else {
            return false;
        }
        before = if before == '\\' && c == '\\' { ' ' } else { c };
    }
    true
}

/// `require('x')`, or something read from it (`require('tap').test`).
fn mentions_require_call(e: &Expr) -> bool {
    match e.unwrap_parens() {
        Expr::Member(m) => mentions_require_call(&m.obj),
        e => required(e).is_some(),
    }
}

fn mentions_require(e: &Expr) -> bool {
    match e {
        Expr::Ident(i) => &*i.sym == "require",
        Expr::Unary(u) => mentions_require(&u.arg),
        Expr::Bin(b) => mentions_require(&b.left) || mentions_require(&b.right),
        Expr::Paren(p) => mentions_require(&p.expr),
        _ => false,
    }
}

// ---------------------------------------------------------------- helpers

/// Does this statement always leave (so nothing after it runs)?
fn ends(s: &Stmt) -> bool {
    match s {
        Stmt::Return(_) | Stmt::Throw(_) => true,
        Stmt::If(i) => ends(&i.cons) && i.alt.as_deref().is_some_and(ends),
        Stmt::Block(b) => b.stmts.last().is_some_and(ends),
        _ => false,
    }
}

/// A name, a literal or a field of a name: cheap to read twice.
fn cheap(e: &Expr) -> bool {
    match e {
        Expr::Ident(_) | Expr::Lit(_) | Expr::This(_) => true,
        Expr::Member(m) => matches!(m.prop, MemberProp::Ident(_)) && cheap(&m.obj),
        Expr::Paren(p) => cheap(&p.expr),
        _ => false,
    }
}

/// `o.k` or `o["k"]`: k.
fn string_key(p: &MemberProp) -> Option<String> {
    match p {
        MemberProp::Ident(i) => Some(i.sym.to_string()),
        MemberProp::Computed(c) => match &*c.expr {
            Expr::Lit(Lit::Str(s)) => Some(s.value.to_atom_lossy().to_string()),
            _ => None,
        },
        _ => None,
    }
}

/// `null` or `undefined` written out.
fn is_nullish_lit(e: &Expr) -> bool {
    match e {
        Expr::Lit(Lit::Null(_)) => true,
        Expr::Ident(i) => &*i.sym == "undefined",
        Expr::Paren(p) => is_nullish_lit(&p.expr),
        _ => false,
    }
}

/// `a?.b?.m(x)` as `a.b.m(x)`, with what each `?.` tests (`a`, then `a.b`).
fn without_optional(o: &OptChainExpr, tests: &mut Vec<Expr>) -> Expr {
    let plain = |e: &Expr, tests: &mut Vec<Expr>| match e {
        Expr::OptChain(inner) => without_optional(inner, tests),
        other => other.clone(),
    };
    match &*o.base {
        OptChainBase::Member(m) => {
            let obj = plain(&m.obj, tests);
            if o.optional {
                tests.push(obj.clone());
            }
            Expr::Member(MemberExpr { span: m.span, obj: Box::new(obj), prop: m.prop.clone() })
        }
        OptChainBase::Call(c) => {
            let callee = plain(&c.callee, tests);
            if o.optional {
                tests.push(callee.clone());
            }
            Expr::Call(CallExpr { span: c.span, ctxt: c.ctxt, callee: Callee::Expr(Box::new(callee)), args: c.args.clone(), type_args: None })
        }
    }
}

/// Whether a variable is assigned or stepped anywhere in a body, the
/// closures in it included.
fn assigned_anywhere(body: &BlockStmt, name: &str) -> bool {
    use swc_core::ecma::visit::{Visit, VisitWith};
    struct Find<'a>(&'a str, bool);
    impl Visit for Find<'_> {
        fn visit_assign_expr(&mut self, a: &AssignExpr) {
            if matches!(&a.left, AssignTarget::Simple(SimpleAssignTarget::Ident(i)) if &*i.id.sym == self.0) {
                self.1 = true;
            }
            a.visit_children_with(self);
        }
        fn visit_update_expr(&mut self, u: &UpdateExpr) {
            if matches!(&*u.arg, Expr::Ident(i) if &*i.sym == self.0) {
                self.1 = true;
            }
            u.visit_children_with(self);
        }
    }
    let mut f = Find(name, false);
    body.visit_with(&mut f);
    f.1
}

/// Safe to work out twice: calls nothing and changes nothing.
/// Whether an expression assigns or steps a variable (`++i`, `x = 1`).
fn changes_something(e: &Expr) -> bool {
    use swc_core::ecma::visit::{Visit, VisitWith};
    struct Find(bool);
    impl Visit for Find {
        fn visit_update_expr(&mut self, _: &UpdateExpr) {
            self.0 = true;
        }
        fn visit_assign_expr(&mut self, _: &AssignExpr) {
            self.0 = true;
        }
        // A function's own changes happen when it's called, not here.
        fn visit_function(&mut self, _: &Function) {}
        fn visit_arrow_expr(&mut self, _: &ArrowExpr) {}
    }
    let mut f = Find(false);
    e.visit_with(&mut f);
    f.0
}

fn pure(e: &Expr) -> bool {
    match e {
        Expr::Ident(_) | Expr::Lit(_) | Expr::This(_) => true,
        Expr::Member(m) => pure(&m.obj) && !matches!(&m.prop, MemberProp::Computed(c) if !pure(&c.expr)),
        Expr::Paren(p) => pure(&p.expr),
        Expr::Unary(u) => u.op != UnaryOp::Delete && pure(&u.arg),
        Expr::Bin(b) => pure(&b.left) && pure(&b.right),
        Expr::Cond(c) => pure(&c.test) && pure(&c.cons) && pure(&c.alt),
        Expr::Tpl(t) => t.exprs.iter().all(|e| pure(e)),
        _ => false,
    }
}

/// A number worked out from numbers written out (`1 << 10`), as JavaScript would.
fn const_num(e: &Expr) -> Option<f64> {
    match e {
        Expr::Lit(Lit::Num(n)) => Some(n.value),
        Expr::Paren(p) => const_num(&p.expr),
        Expr::Unary(u) if u.op == UnaryOp::Minus => const_num(&u.arg).map(|v| -v),
        Expr::Bin(b) => {
            let (l, r) = (const_num(&b.left)?, const_num(&b.right)?);
            let (li, ri) = (l as i64 as i32, r as i64 as i32);
            Some(match b.op {
                BinaryOp::Add => l + r,
                BinaryOp::Sub => l - r,
                BinaryOp::Mul => l * r,
                BinaryOp::Div => l / r,
                BinaryOp::LShift => li.wrapping_shl(ri as u32 & 31) as f64,
                BinaryOp::RShift => li.wrapping_shr(ri as u32 & 31) as f64,
                BinaryOp::ZeroFillRShift => ((li as u32) >> (ri as u32 & 31)) as f64,
                BinaryOp::BitOr => (li | ri) as f64,
                BinaryOp::BitAnd => (li & ri) as f64,
                BinaryOp::BitXor => (li ^ ri) as f64,
                _ => return None,
            })
        }
        _ => None,
    }
}

/// Parentheses around anything but a single word, number, string or call.
/// A value compared as it is: a literal, `undefined`, `typeof x`.
fn by_value(e: &Expr) -> bool {
    match e.unwrap_parens() {
        Expr::Lit(l) => !matches!(l, Lit::Regex(_)),
        Expr::Ident(i) => matches!(&*i.sym, "undefined" | "NaN" | "Infinity"),
        Expr::Unary(u) => u.op != UnaryOp::Delete,
        _ => false,
    }
}

/// Text that isn't a number (`x == "left"`), or what `typeof` says: `==` is
/// `===` of it.
fn plain_text(e: &Expr) -> bool {
    match e.unwrap_parens() {
        Expr::Lit(Lit::Str(s)) => {
            let t = s.value.to_string_lossy();
            !t.trim().is_empty() && t.trim().parse::<f64>().is_err()
        }
        Expr::Unary(u) => u.op == UnaryOp::TypeOf,
        _ => false,
    }
}

fn wrap(t: &str) -> String {
    let plain = !t.contains(' ') || (t.starts_with('"') && t.ends_with('"') && !t[1..t.len() - 1].contains('"'));
    let closed = t.starts_with('(') && balanced_outer(t);
    if plain || closed {
        t.to_string()
    } else {
        format!("({})", t)
    }
}

fn unwrap(t: &str) -> String {
    if t.starts_with('(') && balanced_outer(t) {
        t[1..t.len() - 1].to_string()
    } else {
        t.to_string()
    }
}

/// Is `t` one parenthesised group, `( ... )`, that closes at its end?
fn balanced_outer(t: &str) -> bool {
    let mut depth = 0;
    let mut in_str = false;
    let mut escaped = false;
    for (i, c) in t.char_indices() {
        if in_str {
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_str = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 && i + 1 != t.len() {
                    return false;
                }
            }
            _ => {}
        }
    }
    t.ends_with(')')
}

/// A JavaScript number as Damn writes it: whole numbers stay whole.
fn number_text(v: f64, raw: Option<&str>) -> String {
    let written_whole = raw.is_none_or(|r| !r.contains(['.', 'e', 'E']));
    if v.fract() == 0.0 && v.abs() < 9.007_199_254_740_992e15 && written_whole {
        format!("{}", v as i64)
    } else {
        let t = format!("{:?}", v);
        if t.contains(['.', 'e', 'E']) || t.contains("inf") || t.contains("NaN") {
            t
        } else {
            format!("{}.0", t)
        }
    }
}

/// A Damn string literal.
fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            // Control characters, and ones that don't show or reorder text
            // (zero-width, bidi marks): as escapes, so what's shown is what's there.
            c if (c as u32) < 0x20 || (0x7F..0xA0).contains(&(c as u32)) || crate::epm::review::hidden(c) => {
                let _ = write!(out, "\\u{{{:x}}}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Damn's words, which a JavaScript name can't be.
const KEYWORDS: &[&str] = &[
    "let", "var", "func", "if", "else", "then", "for", "in", "while", "break", "continue", "return", "match", "case", "try", "catch",
    "finally", "async", "await", "spawn", "throw", "throws", "class", "init", "enum", "component", "state", "bc", "because", "only",
    "unsafe", "weak", "unowned", "typealias", "import", "as", "true", "false", "nil", "do", "render", "extension", "spec", "describe",
    "feat", "it", "expect", "todo", "question", "bench", "bm", "stub", "switch", "private", "lazy", "parallel", "schedule", "wait",
    "worker", "is", "seal", "and", "or", "type", "js", "http", "math", "string", "json", "regex", "exception", "unicode", "env", "timer", "unique", "main", "self", "super",
];

/// A JavaScript name as a Damn name: words Damn keeps get a `_`.
fn escape_name(n: &str) -> String {
    let n = n.replace('$', "_");
    if KEYWORDS.contains(&n.as_str()) {
        format!("{}_", n)
    } else {
        n
    }
}

fn statement_name(s: &Stmt) -> &'static str {
    match s {
        Stmt::For(_) => "a `for` loop",
        Stmt::ForIn(_) => "a `for ... in` loop",
        Stmt::ForOf(_) => "a `for ... of` loop",
        Stmt::DoWhile(_) => "a `do ... while` loop",
        Stmt::Try(_) => "`try`",
        Stmt::Labeled(_) => "a label",
        Stmt::Continue(_) => "`continue`",
        Stmt::Decl(Decl::Fn(_)) => "a function inside a function",
        Stmt::Decl(Decl::Class(_)) => "a class",
        _ => "this statement",
    }
}

fn expression_name(e: &Expr) -> &'static str {
    match e {
        Expr::This(_) => "`this`",
        Expr::Fn(_) | Expr::Arrow(_) => "a function as a value",
        Expr::Tpl(_) => "a template string",
        Expr::Seq(_) => "the comma operator",
        Expr::Class(_) => "a class",
        Expr::Await(_) => "`await`",
        Expr::Assign(_) => "an assignment inside an expression",
        Expr::Update(_) => "`++` or `--` inside an expression",
        _ => "this expression",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Port one file's source, as the package's only module.
    fn port_source(source: &str, name: &str) -> Result<(Rc<Library>, String)> {
        let mut modules = Modules { dir: PathBuf::from("."), package: name.into(), done: HashMap::new(), stack: Vec::new(), code: Vec::new(), outlines: HashMap::new(), outlining: 0, left_out: Vec::new(), inherits: false, left_out_funcs: Vec::new() };
        let (lib, code) = port_library(&mut modules, Path::new("./index.js"), source, "index.js", name)?;
        Ok((Rc::new(lib), code))
    }

    #[test]
    fn hidden_characters_are_written_as_escapes() {
        assert_eq!(quote("a\u{200B}b\u{202E}c\u{7}"), "\"a\\u{200b}b\\u{202e}c\\u{7}\"");
        assert_eq!(quote("é ok"), "\"é ok\"");
    }

    #[test]
    fn names_numbers_and_text() {
        assert_eq!(identifier_for("left-pad"), "leftPad");
        assert_eq!(identifier_for("@scope/ms"), "ms");
        assert_eq!(escape_name("match"), "match_");
        assert_eq!(number_text(1000.0, Some("1000")), "1000");
        assert_eq!(number_text(365.25, Some("365.25")), "365.25");
        assert_eq!(number_text(1.0, Some("1.0")), "1.0");
        assert_eq!(quote("a\"b\\c\n"), "\"a\\\"b\\\\c\\n\"");
        assert_eq!(wrap("a + b"), "(a + b)");
        assert_eq!(wrap("f(a, b)"), "(f(a, b))");
        assert_eq!(wrap("(a) + (b)"), "((a) + (b))");
        assert_eq!(wrap("\"x y\""), "\"x y\"");
    }

    #[test]
    fn a_small_module_and_its_tests() {
        let (lib, code) = port_source(
            "var s = 1000;\nmodule.exports = function (val, options) {\n  options = options || {};\n  if (typeof val === 'string') return val.length + 's';\n  throw new Error('bad ' + val);\n};\n",
            "secs",
        )
        .unwrap();
        assert!(code.contains("func secs(val: Any, options_: Any) throws -> Any {"), "{}", code);
        assert!(code.contains("options = if js.truthy(options) { options } else { {} }"), "{}", code);
        assert!(code.contains("return js.add(val.length, \"s\")"), "{}", code);
        let tests = port_tests(
            "if (typeof require !== 'undefined') { expect = require('expect.js'); secs = require('./'); }\ndescribe('secs', function () {\n  it('works', function () {\n    expect(secs('ab')).to.be('2s');\n    expect(function () { secs(1); }).to.throwError();\n  });\n});\n",
            "test.js",
            &lib,
        )
        .unwrap();
        assert!(tests.contains("import \"./secs.dn\" as secs"), "{}", tests);
        assert!(tests.contains("expect secs.secs(\"ab\", nil) == \"2s\""), "{}", tests);
        assert!(tests.contains("expect threw1"), "{}", tests);
    }

    #[test]
    fn try_in_the_library() {
        let (lib, code) = port_source(
            "module.exports = safe\nmodule.exports.strict = strict\nfunction parse (t) { if (!t) throw new Error('none'); return t }\nfunction safe (t) { try { return parse(t) } catch (err) { return null } finally { t = 1 } }\nfunction strict (t) { try { return parse(t) } catch (e) { throw new Error('strict: ' + e.message) } }\n",
            "safe",
        )
        .unwrap();
        // A caught throw doesn't make the function `throws`; a rethrow does.
        assert!(!lib.throwing.contains("safe") && lib.throwing.contains("strict") && lib.throwing.contains("parse"), "{:?}", lib.throwing);
        assert!(code.contains("    try {\n        return parse(t)\n    } catch err {\n        return js.nullValue()\n    } finally {\n"), "{}", code);
        assert!(code.contains("exception.message(e)"), "{}", code);
    }

    #[test]
    fn template_strings() {
        let (_, code) = port_source("module.exports = f\nfunction f (n) { return `${n} item${n === 1 ? '' : 's'}\\n` }\n", "f").unwrap();
        assert!(code.contains("return (js.str(n) + \" item\" + js.str(if n == 1 { \"\" } else { \"s\" }) + \"\\n\")"), "{}", code);
        let (_, code) = port_source("module.exports = f\nfunction f () { return `` }\n", "f").unwrap();
        assert!(code.contains("return \"\""), "{}", code);
    }

    #[test]
    fn what_it_cant_port_stops_it() {
        let e = port_source("module.exports = function (a) { outer: { if (a) { break outer; } } };", "f").err().unwrap();
        assert!(e.message.contains("index.js:1: a label isn't supported yet"), "{}", e.message);
    }

    #[test]
    fn classes_hoisting_and_changes_inside_expressions() {
        let (_, code) = port_source(
            "function C(x) { if (!(this instanceof C)) return new C(x); this.x = x; }\nC.prototype.get = function get(i) { var a = [1]; for (var i2 = 0, j = 0; i2 < 2; i2++) { a[j++] = i2; } a.length = j; return this.x || a; };\nC.prototype.fetch = C.prototype.get;\nmodule.exports = C;\n",
            "c",
        )
        .unwrap();
        assert!(code.contains("func C(this_: Any, x: Any) -> Any {"), "{}", code);
        assert!(code.contains("if !(js.isA(this_, \"C\")) {"), "{}", code);
        assert!(code.contains("func C_new(a0: Any) -> Any {"), "{}", code);
        assert!(code.contains("func C_get(this_: Any, i: Any) -> Any {"), "{}", code);
        assert!(code.contains("    var j: Any = nil\n"), "{}", code);
        assert!(code.contains("js.set(a, j, i2)\n        j = j + 1\n"), "{}", code);
        assert!(code.contains("js.setLength(a, j)"), "{}", code);
    }

    #[test]
    fn helpers_that_write_describes_are_expanded() {
        let (lib, _) = port_source("module.exports = function f(r) { return r.a; };\n", "f").unwrap();
        let tests = port_tests(
            "var assert = require('assert')\nvar f = require('..')\ndescribe('f', function () {\n  when(undefined, function () {\n    it('reads', function () { assert.strictEqual(f(this.r), undefined) })\n  })\n  when('x', function () {\n    it('reads', check('x'))\n  })\n})\nfunction check(v) { return function () { assert.strictEqual(f(this.r), v) } }\nfunction when(a, fn) {\n  var d = !a ? 'when none' : 'when ' + a\n  describe(d, function () { before(function () { this.r = { a: a } }); fn() })\n}\n",
            "test.js",
            &lib,
        )
        .unwrap();
        assert!(tests.contains("spec \"f when none\" {"), "{}", tests);
        assert!(tests.contains("spec \"f when x\" {"), "{}", tests);
        assert!(tests.contains("this_[\"r\"] = {\"a\": \"x\"}"), "{}", tests);
        assert!(tests.contains("expect f.f(js.get(this_, \"r\")) == \"x\""), "{}", tests);
    }

    /// What's printed has `/` on Windows too: both when the folder is the
    /// start of the file's path as written, and when only one is canonical.
    #[test]
    fn a_file_is_named_with_slashes() {
        let dir = std::env::temp_dir().join(format!("ely-file-label-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src").join("index.ts"), "").unwrap();
        let file = dir.join("src").join("index.ts");
        assert_eq!(file_label(&file, &dir), "src/index.ts");
        assert_eq!(file_label(&file.canonicalize().unwrap(), &dir), "src/index.ts");
        assert_eq!(file_label(&file, &dir.canonicalize().unwrap()), "src/index.ts");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_program_calls_a_port_as_javascript_does() {
        let code = "/// Summary: `add` of the package.\nfunc add(arguments_: Any) -> Any {\n    return js.get(arguments_, 0)\n}\n\nfunc tail(first: Any, arguments_: Any) throws -> Any {\n    var rest: Any = js.slice(arguments_, 1, nil)\n    return [first, rest, add([first]), \"add\"]\n}\n\nfunc chunk(xs: Any, size: Any) -> Any {\n    return m.add(xs)\n}\n\nfunc Box_open(this_: Any, arguments_: Any) -> Any {\n    return nil\n}\n";
        let (code, listed) = everyday_arguments(code);
        assert!(code.contains("/// Summary: `add` of the package.\nfunc add(...arguments_: Any) -> Any {\n    return add_args(arguments_)\n}"), "{}", code);
        assert!(code.contains("func add_args(arguments_: Any) -> Any {"), "{}", code);
        // `...rest` only reads what comes after `first`: both are parameters.
        assert!(code.contains("func tail(first: Any = nil, ...more: Any) throws -> Any {\n    return tail_args(first, [first, ...more])\n}"), "{}", code);
        // Calls inside go on giving a list; a text and another module's function aren't it.
        assert!(code.contains("return [first, rest, add_args([first]), \"add\"]"), "{}", code);
        assert!(code.contains("func chunk(xs: Any = nil, size: Any = nil) -> Any {\n    return m.add(xs)"), "{}", code);
        assert!(code.contains("func Box_open(this_: Any, arguments_: Any) -> Any {"), "{}", code);
        let user = call_listed("import \"./lib.dn\" as lib\n\nlet a: Any = lib.add([1]) + lib.chunk(2) + glib.add(3)\n", "lib", &listed);
        assert!(user.contains("lib.add_args([1]) + lib.chunk(2) + glib.add(3)"), "{}", user);
    }

    #[test]
    fn names_taken_from_the_library_in_its_tests() {
        let (lib, _) = port_source(
            "function make (n) { return function () { return 'xy'.slice(0, n) } }\nmodule.exports.short = make(1)\nmodule.exports.alphabet = 'xy'\n",
            "v",
        )
        .unwrap();
        let tests = port_tests(
            "var assert = require('assert')\nvar lib = require('..')\ndescribe('v', function () {\n  var { short, alphabet: letters } = 'node' === 'node' ? lib : lib\n  it('calls a value', function () { assert.equal(short(), 'x'); assert.equal(letters.length, 2) })\n  it('finally', function () { var n = 0; try { short() } finally { n = 1 } assert.equal(n, 1) })\n})\n",
            "test.js",
            &lib,
        )
        .unwrap();
        assert!(tests.contains("js.invoke(v.short, [])"), "{}", tests);
        assert!(tests.contains("v.alphabet.length"), "{}", tests);
        // `try { } finally { }`: a catch that passes the error on.
        assert!(tests.contains("} catch caught"), "{}", tests);
        assert!(tests.contains("throw caught"), "{}", tests);
    }

    #[test]
    fn node_globals_rest_parameters_and_chained_exports() {
        let (lib, code) = port_source("'use strict'\nconst debug = (typeof process === 'object' && process.env && process.env.ENVY_DEBUG && /\\benvy\\b/.test(process.env.ENVY_DEBUG))\n  ? (...args) => console.error('ENVY', ...args)\n  : () => {}\nexports = module.exports = {}\nconst seen = exports.seen = []\nexports.options = Object.freeze({ loose: true })\nexports.home = typeof window === 'undefined' ? 'node' : 'browser'\nexports.add = function (a) {\n  debug('add', a)\n  seen.push(a)\n  return seen.length\n}\nconst tally = (first, ...xs) => first + xs.length\nexports.count = function (a, b) { return tally(a, b, a) }\n", "envy").unwrap();
        // `process.env` is the environment; `typeof process` is Node's answer.
        assert!(code.contains("(\"object\" == \"object\") && js.truthy({})"), "{}", code);
        assert!(code.contains("js.truthy(env.get(\"ENVY_DEBUG\"))"), "{}", code);
        assert!(code.contains("if \"undefined\" == \"undefined\" { \"node\" }"), "{}", code);
        // `(...args) =>` and `console.error('ENVY', ...args)`.
        assert!(code.contains("var args: Any = js.slice(all_, 0, nil)"), "{}", code);
        assert!(code.contains("return console.error(js.join([\"ENVY\", ...args], \" \"))"), "{}", code);
        // A module's variable that holds a function, called.
        assert!(code.contains("js.invoke(debug, [\"add\", a])"), "{}", code);
        // `exports = module.exports = {}` goes; `const seen = exports.seen = []` is one variable.
        assert!(code.contains("var seen: Any = []"), "{}", code);
        assert!(code.contains("var options: Any = {\"loose\": true}"), "{}", code);
        // `function (first, ...xs)`: the rest from the list of all of them.
        assert!(code.contains("var xs: Any = js.slice(arguments_, 1, nil)"), "{}", code);
        assert!(code.contains("return tally(a, [a, b, a])"), "{}", code);
        assert!(lib.values.contains("seen") && lib.arity.get("count") == Some(&2), "{:?} {:?}", lib.values, lib.arity);
    }
}

/// A record key written out: `name`, `"name"` or `1`.
fn prop_key(k: &PropName) -> Option<String> {
    match k {
        PropName::Ident(i) => Some(i.sym.to_string()),
        PropName::Str(s) => Some(s.value.to_atom_lossy().to_string()),
        PropName::Num(n) => Some(Known::Num(n.value).text()),
        _ => None,
    }
}
