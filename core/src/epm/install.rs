use std::fs;
use std::path::Path;

use semver::Version;

use crate::epm::add::{add, AddOptions};
use crate::error;
use crate::manifest::{self, Manifest};
use crate::update;

/// Run `damn install`: get the packages damn.json names into damn_modules/,
/// each from where it came from, in the version damn.lock has of it.
///
/// A plain version (`^4.4.0`) is the Damn registry's package, and only that:
/// npm may have another by the name. The rest say their place (`npm:`,
/// `pypi:`, `file:`, or a git repository).
pub fn cmd_install(pkg_opt: Option<&str>) -> error::Result<()> {
    let cwd = std::env::current_dir()
        .map_err(|e| error::CompileError::new(format!("Cannot get current directory: {}", e)))?;
    let root = manifest::find_project_root(&cwd)
        .ok_or_else(|| error::CompileError::new("No damn.json found in current or parent directories"))?;
    let manifest_path = manifest::project_file(&root);
    let manifest_content = fs::read_to_string(&manifest_path)
        .map_err(|e| error::CompileError::new(format!("Cannot read {}: {}", manifest_path.display(), e)))?;
    let manifest: Manifest = serde_json::from_str(&manifest_content)
        .map_err(|e| error::CompileError::new(format!("Cannot parse {}: {}", manifest_path.display(), e)))?;

    let mut wanted: Vec<(String, String)> = match pkg_opt {
        None => manifest.dependencies.clone().into_iter().collect(),
        Some(pkg) => match manifest.dependencies.get(pkg) {
            Some(from) => vec![(pkg.to_string(), from.clone())],
            None => return Err(error::CompileError::new(format!("`{}` isn't in damn.json: `damn add {}` adds it", pkg, pkg))),
        },
    };
    wanted.sort();
    if wanted.is_empty() {
        println!("No dependencies in damn.json.");
        return Ok(());
    }

    let mods_dir = manifest::modules_dir(&root);
    let lock_path = root.join("damn.lock");
    let mut lock: serde_json::Value = fs::read_to_string(&lock_path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let mut failed = Vec::new();
    for (name, from) in &wanted {
        let dir = mods_dir.join(name);
        let plain = !from.contains(':') && crate::epm::git_source::parse(from).is_none();
        let range = update::parse_constraint(from);
        let fits = |v: &str| Version::parse(v).is_ok_and(|v| range.matches(&v));
        let here = installed_version(&dir);
        if let (Some(v), None) = (&here, pkg_opt) {
            if !plain || fits(v) {
                println!("`{}` {} is already there", name, v);
                continue;
            }
        }
        let locked = lock["packages"][name]["version"].as_str().filter(|v| fits(v));
        let spec = match (plain, locked) {
            (true, Some(v)) => format!("{}@{}", name, v),
            (true, None) if from.trim().is_empty() || from.trim() == "*" => name.clone(),
            (true, None) => format!("{}@{}", name, range),
            (false, _) => from.strip_prefix("file:").map_or(from.clone(), |p| root.join(p).to_string_lossy().to_string()),
        };
        if let Err(e) = add(&spec, &root, &AddOptions { private: true, force: true, installing: true, registry_only: plain }) {
            eprintln!("Couldn't install `{}` ({}): {}", name, from, e.message);
            failed.push(name.clone());
        }
    }

    // What's installed now, for the next computer to get the same.
    if !lock.is_object() {
        lock = serde_json::json!({});
    }
    lock["version"] = 1.into();
    let packages: serde_json::Map<String, serde_json::Value> = manifest
        .dependencies
        .iter()
        .filter_map(|(name, from)| Some((name.clone(), serde_json::json!({ "version": installed_version(&mods_dir.join(name))?, "from": from }))))
        .collect();
    lock["packages"] = packages.into_iter().collect::<std::collections::BTreeMap<_, _>>().into_iter().collect::<serde_json::Map<_, _>>().into();
    let text = serde_json::to_string_pretty(&lock).map_err(|e| error::CompileError::new(format!("Failed to serialize damn.lock: {}", e)))?;
    fs::write(&lock_path, text + "\n").map_err(|e| error::CompileError::new(format!("Failed to write {}: {}", lock_path.display(), e)))?;

    match failed.is_empty() {
        true => Ok(()),
        false => Err(error::CompileError::new(format!("not installed: {}", failed.join(", ")))),
    }
}

/// The version of the package in `dir`, when there's one.
fn installed_version(dir: &Path) -> Option<String> {
    let text = fs::read_to_string(manifest::project_file(dir)).ok()?;
    let manifest: serde_json::Value = serde_json::from_str(&text).ok()?;
    Some(manifest["version"].as_str().unwrap_or("0.0.0").to_string())
}
