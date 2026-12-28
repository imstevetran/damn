//! npm packages used as they are, in web apps (RFC 0005): `import
//! "npm:react-day-picker" as days` makes its React components tags
//! (`<days.DayPicker ...>`), and `import "npm:react-day-picker/style.css"`
//! puts its style sheet in the page.
//!
//! The web build lists the packages (and React) in the project's
//! package.json, installs them with npm, and bundles what the page imports
//! with esbuild into `npm.js` (and `npm.css`), which the page loads before
//! `app.js`. Other targets have no DOM for React, so they refuse the import.

use crate::error::{self, CompileError};
use crate::frontend::ast;
use std::path::{Path, PathBuf};
use std::process::Command;

/// React and ReactDOM, unless the project's package.json names its own.
const REACT: &str = "^19.0.0";
/// The bundler, as a dev dependency of the project.
const ESBUILD: &str = "^0.28.0";

/// An import of an npm package used as it is: `"npm:<package>[/path]"`.
pub fn is_npm(path: &str) -> bool {
    path.trim().trim_matches('"').starts_with("npm:")
}

/// What follows `npm:`.
fn spec(path: &str) -> &str {
    path.trim().trim_matches('"').trim_start_matches("npm:")
}

/// A style sheet of a package (`npm:pkg/style.css`), put in the page.
fn is_css(path: &str) -> bool {
    spec(path).to_ascii_lowercase().ends_with(".css")
}

/// The package a path is in: `@scope/name/x` is `@scope/name`, `name/x` is `name`.
pub fn package_of(path: &str) -> String {
    let s = spec(path);
    let mut parts = s.split('/');
    let first = parts.next().unwrap_or("");
    if first.starts_with('@') {
        format!("{}/{}", first, parts.next().unwrap_or(""))
    } else {
        first.to_string()
    }
}

/// The import is well formed: a package name, and a name to use it by
/// (a style sheet needs none).
pub fn check_spec(path: &str, alias: &Option<String>) -> Result<(), String> {
    let p = package_of(path);
    let ok = !p.is_empty()
        && !p.ends_with('/')
        && p.chars().all(|c| c.is_ascii_alphanumeric() || "@/._-".contains(c))
        && !p.starts_with('.')
        && !spec(path).contains("..");
    if !ok {
        return Err(format!("`{}` doesn't name an npm package: write `import \"npm:react-day-picker\" as days`", path.trim().trim_matches('"')));
    }
    if alias.is_none() && !is_css(path) {
        return Err(format!(
            "an npm package is used by a name: `import \"{}\" as {}`, then its components are tags (`<{}.Component>`)",
            path.trim().trim_matches('"'),
            suggest_alias(&p),
            suggest_alias(&p)
        ));
    }
    Ok(())
}

fn suggest_alias(package: &str) -> String {
    let last = package.rsplit('/').next().unwrap_or(package);
    let mut out = String::new();
    let mut up = false;
    for c in last.chars() {
        if c == '-' || c == '.' || c == '_' {
            up = true;
        } else if up {
            out.extend(c.to_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    if out.is_empty() { "lib".into() } else { out }
}

/// The program's npm imports, in order: the path and the name it's used by.
pub fn imports(program: &ast::Program) -> Vec<(String, Option<String>)> {
    program
        .items
        .iter()
        .filter_map(|i| match &i.value {
            ast::Item::Import(p, a) if is_npm(p) => Some((p.trim().trim_matches('"').to_string(), a.clone())),
            _ => None,
        })
        .collect()
}

/// Only a page shows React components (and Node, for specs, where a React
/// tag draws nothing): elsewhere the build says so.
pub fn refuse(program: &ast::Program, target: &str) -> error::Result<()> {
    if matches!(target, "web" | "js") {
        return Ok(());
    }
    if let Some((path, _)) = imports(program).into_iter().next() {
        return Err(CompileError::new(format!(
            "`{}` is an npm package used as it is (a React component library): it runs on the web (--target web); for the other targets, show an Elysium view with `expect`/`actual`",
            package_of(&path)
        )));
    }
    Ok(())
}

fn npm() -> &'static str {
    if cfg!(windows) { "npm.cmd" } else { "npm" }
}

/// The folder whose package.json the packages go in: the project's root
/// (where elysium.json is), else the program's own folder.
pub fn project_dir(file: &Path) -> PathBuf {
    let here = file.canonicalize().ok().and_then(|f| f.parent().map(|d| d.to_path_buf())).unwrap_or_else(|| PathBuf::from("."));
    crate::epm::manifest::find_project_root(&here).unwrap_or(here)
}

/// Install the packages the program imports and bundle them into
/// `out/npm.js` (and `out/npm.css` when they have style), with
/// `out/licenses.txt`. Gives whether there's a style sheet.
pub fn bundle(file: &Path, program: &ast::Program, out: &Path, release: bool) -> error::Result<bool> {
    let wanted = imports(program);
    let project = project_dir(file);
    let pkg_file = project.join("package.json");
    let pkg: serde_json::Value = match std::fs::read_to_string(&pkg_file) {
        Ok(t) => serde_json::from_str(&t).map_err(|e| CompileError::new(format!("{}: {}", pkg_file.display(), e)))?,
        Err(_) => {
            let name: String = project
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' })
                .collect();
            serde_json::json!({"name": if name.is_empty() { "app".to_string() } else { name }, "private": true})
        }
    };
    if !pkg_file.exists() {
        let text = serde_json::to_string_pretty(&pkg).unwrap_or_default() + "\n";
        std::fs::write(&pkg_file, text).map_err(|e| CompileError::new(format!("can't write {}: {}", pkg_file.display(), e)))?;
    }
    let listed = |name: &str| ["dependencies", "devDependencies", "peerDependencies"].iter().any(|k| pkg.get(k).and_then(|d| d.get(name)).is_some());
    let missing = |name: &str| !project.join("node_modules").join(name).join("package.json").exists();
    let packages: Vec<String> = wanted.iter().map(|(p, _)| package_of(p)).collect();
    // What package.json doesn't list yet, npm adds (writing the version it
    // chose); React and ReactDOM are 19 unless the project names its own.
    let mut add: Vec<String> = Vec::new();
    for (name, version) in [("react", Some(REACT)), ("react-dom", Some(REACT))].into_iter().chain(packages.iter().map(|p| (p.as_str(), None))) {
        if !listed(name) && !add.iter().any(|a| a == name || a.starts_with(&format!("{}@", name))) {
            add.push(match version { Some(v) => format!("{}@{}", name, v), None => name.to_string() });
        }
    }
    let run_npm = |args: &[String]| -> error::Result<()> {
        let ran = Command::new(npm())
            .current_dir(&project)
            .args(["install", "--no-audit", "--no-fund", "--loglevel=error"])
            .args(args)
            .output()
            .map_err(|_| CompileError::new("a web build with `npm:` imports installs them with npm: install Node.js (it comes with npm), from https://nodejs.org"))?;
        if !ran.status.success() {
            return Err(CompileError::new(format!("npm couldn't install the packages in {}:\n{}", project.display(), String::from_utf8_lossy(&ran.stderr).trim())));
        }
        Ok(())
    };
    if !add.is_empty() {
        run_npm(&add)?;
    }
    if !listed("esbuild") {
        run_npm(&["--save-dev".to_string(), format!("esbuild@{}", ESBUILD)])?;
    }
    let names: Vec<String> = ["react", "react-dom", "esbuild"].iter().map(|s| s.to_string()).chain(packages.iter().cloned()).collect();
    if names.iter().any(|n| missing(n)) {
        run_npm(&[])?;
        if let Some(n) = names.iter().find(|n| missing(n)) {
            return Err(CompileError::new(format!("npm didn't install `{}` in {}", n, project.join("node_modules").display())));
        }
    }
    // The entry: React, the packages by name, and their style sheets.
    let work = project.join("node_modules").join(".elysium");
    std::fs::create_dir_all(&work).map_err(|e| CompileError::new(format!("can't make {}: {}", work.display(), e)))?;
    let mut entry = String::from("import * as React from \"react\";\nimport { createRoot } from \"react-dom/client\";\n");
    let mut mods = Vec::new();
    for (i, (path, alias)) in wanted.iter().enumerate() {
        let s = serde_json::to_string(spec(path)).unwrap_or_default();
        match alias {
            Some(a) if !is_css(path) => {
                entry.push_str(&format!("import * as m{} from {};\n", i, s));
                mods.push(format!("{}: m{}", serde_json::to_string(a).unwrap_or_default(), i));
            }
            _ => entry.push_str(&format!("import {};\n", s)),
        }
    }
    entry.push_str(&format!("globalThis.__elyNpm = {{ React, createRoot, modules: {{ {} }} }};\n", mods.join(", ")));
    std::fs::write(work.join("entry.mjs"), entry).map_err(|e| CompileError::new(e.to_string()))?;
    let _ = std::fs::remove_file(out.join("npm.css"));
    let build = format!(
        "import {{ build }} from \"esbuild\";\nawait build({{ entryPoints: [{}], bundle: true, format: \"iife\", outfile: {}, minify: {}, legalComments: \"none\", logLevel: \"error\", define: {{ \"process.env.NODE_ENV\": {} }}, loader: {{ \".js\": \"jsx\" }} }});\n",
        serde_json::to_string(&work.join("entry.mjs").to_string_lossy()).unwrap_or_default(),
        serde_json::to_string(&out.join("npm.js").to_string_lossy()).unwrap_or_default(),
        release,
        if release { "'\"production\"'" } else { "'\"development\"'" }
    );
    std::fs::write(work.join("build.mjs"), build).map_err(|e| CompileError::new(e.to_string()))?;
    let ran = Command::new("node")
        .arg(work.join("build.mjs"))
        .current_dir(&project)
        .output()
        .map_err(|_| CompileError::new("a web build with `npm:` imports bundles them with Node.js: install it from https://nodejs.org"))?;
    if !ran.status.success() {
        return Err(CompileError::new(format!("esbuild couldn't bundle the npm packages:\n{}", String::from_utf8_lossy(&ran.stderr).trim())));
    }
    // Their licenses come with them: each package's, beside the page.
    let mut lic = String::from("The npm packages in npm.js, used as published, with their licenses:\n\n");
    let mut seen = std::collections::BTreeSet::new();
    for n in names.iter().filter(|n| n.as_str() != "esbuild").cloned().chain(["scheduler".to_string()]) {
        if !seen.insert(n.clone()) {
            continue;
        }
        let dir = project.join("node_modules").join(&n);
        let Ok(t) = std::fs::read_to_string(dir.join("package.json")) else { continue };
        let meta: serde_json::Value = serde_json::from_str(&t).unwrap_or_default();
        lic.push_str(&format!("{} {}: {}\n", n, meta["version"].as_str().unwrap_or(""), meta["license"].as_str().unwrap_or("see its package")));
    }
    std::fs::write(out.join("licenses.txt"), lic).map_err(|e| CompileError::new(e.to_string()))?;
    Ok(out.join("npm.css").exists())
}
