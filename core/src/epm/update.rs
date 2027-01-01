use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use semver::{Version, VersionReq};

use crate::error;
use crate::manifest::{self, Manifest};

/// Determine the project root by looking for `damn.json` walking up from `cwd`.
fn find_project_root(cwd: &Path) -> Option<PathBuf> {
    manifest::find_project_root(cwd)
}

/// A single entry in the registry index.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct RegistryEntry {
    pub name: String,
    pub description: Option<String>,
    pub versions: Vec<String>,
    /// The npm (or PyPI) package it's a port of.
    #[serde(default, rename = "portedFrom")]
    pub ported_from: serde_json::Value,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct RegistryIndex {
    pub packages: HashMap<String, RegistryEntry>,
}

/// Check for available updates for one dependency.
/// Returns `(current_version, best_new_version, constraint)`.
fn check_update(
    pkg_name: &str,
    current_constraint: &str,
    registry: &RegistryIndex,
    to_latest: bool,
) -> Option<(String, String, String)> {
    // `npm:`, `pypi:`, `file:` and git ones aren't the registry's to update.
    if current_constraint.contains(':') {
        return None;
    }
    let (_, entry) = find_in_registry(registry, pkg_name)?;
    let versions = &entry.versions;

    // Parse available versions into semver
    let mut parsed: Vec<Version> = versions
        .iter()
        .filter_map(|v| Version::parse(v.trim_start_matches('v')).ok())
        .collect();
    parsed.sort();
    parsed.reverse(); // newest first

    if parsed.is_empty() {
        return None;
    }

    if to_latest {
        // Show absolute latest version
        let latest = parsed[0].to_string();
        // Determine current constraint target
        let constraint_req = parse_constraint(current_constraint);
        let current_matched = parsed
            .iter()
            .find(|v| constraint_req.matches(v))
            .map(|v| v.to_string())
            .unwrap_or_else(|| "?".to_string());

        if latest != current_matched {
            return Some((current_matched, latest, current_constraint.to_string()));
        }
        return None;
    }

    // Normal mode: find latest version within the constraint range
    let constraint_req = parse_constraint(current_constraint);
    let current_matched = parsed
        .iter()
        .find(|v| constraint_req.matches(v))
        .map(|v| v.to_string())
        .unwrap_or_else(|| "?".to_string());

    let best_in_range = parsed
        .iter()
        .find(|v| constraint_req.matches(v))
        .map(|v| v.to_string());

    match best_in_range {
        Some(ref b) if *b != current_matched => Some((current_matched, b.clone(), current_constraint.to_string())),
        _ => None,
    }
}

pub fn parse_constraint(s: &str) -> VersionReq {
    let trimmed = s.trim();
    if trimmed.is_empty() || trimmed == "*" {
        return VersionReq::STAR;
    }
    if trimmed.contains('>') || trimmed.contains('<') || trimmed.contains('=') || trimmed.contains('^') || trimmed.contains('~') {
        VersionReq::parse(trimmed).unwrap_or(VersionReq::STAR)
    } else {
        // Bare version like "0.1.0" → caret "^0.1.0"
        VersionReq::parse(&format!("^{}", trimmed.trim_start_matches('v')))
            .unwrap_or(VersionReq::STAR)
    }
}

/// Run the `damn update` command.
/// Reads damn.json, queries the dpm registry, and reports/reconciles updates.
pub fn cmd_update(
    pkg_opt: Option<&str>,
    apply: bool,
    to_latest: bool,
    _force: bool,
) -> error::Result<()> {
    let cwd = std::env::current_dir().map_err(|e| error::CompileError::new(format!("Cannot get cwd: {}", e)))?;

    let root = find_project_root(&cwd)
        .ok_or_else(|| error::CompileError::new("No damn.json found in current or parent directories"))?;

    // Read manifest
    let manifest_path = crate::epm::manifest::project_file(&root);
    let manifest_content = fs::read_to_string(&manifest_path)
        .map_err(|e| error::CompileError::new(format!("Cannot read {}: {}", manifest_path.display(), e)))?;
    let mut manifest: Manifest = serde_json::from_str(&manifest_content)
        .map_err(|e| error::CompileError::new(format!("Cannot parse {}: {}", manifest_path.display(), e)))?;

    if manifest.dependencies.is_empty() {
        println!("No dependencies in damn.json.");
        return Ok(());
    }

    // Read the dpm registry index
    let registry = load_registry()?;

    let mut any_updates = false;
    let mut updates: Vec<(String, String, String)> = Vec::new(); // (pkg, current, available)

    let deps_to_check: Vec<(String, String)> = if let Some(pkg) = pkg_opt {
        match manifest.dependencies.get(pkg) {
            Some(constraint) => vec![(pkg.to_string(), constraint.clone())],
            None => {
                eprintln!("Package '{}' not found in dependencies.", pkg);
                return Err(error::CompileError::new("Package not found"));
            }
        }
    } else {
        manifest.dependencies.clone().into_iter().collect()
    };

    for (pkg_name, constraint) in &deps_to_check {
        // A package from git isn't the registry's one of that name.
        if crate::epm::git_source::parse(constraint).is_some() {
            println!("  {} — from {}: `damn install {}` fetches it again", pkg_name, constraint, pkg_name);
            continue;
        }
        match check_update(pkg_name, constraint, &registry, to_latest) {
            Some((current, available, _)) => {
                if current == available || current == "?" {
                    println!("  {} @ {} (current: {}) — up to date", pkg_name, available, current);
                    continue;
                }
                any_updates = true;
                let display_current = if current == "?" {
                    format!("? (constrained by {})", constraint)
                } else {
                    current.clone()
                };
                println!("  {}: {} → {}", pkg_name, display_current, available);
                updates.push((pkg_name.clone(), current, available));
            }
            None => {
                // Check if the package exists at all in the registry
                if registry.packages.contains_key(pkg_name) {
                    println!("  {} @ {} — up to date", pkg_name, constraint);
                } else {
                    println!("  {} — not found in registry", pkg_name);
                }
            }
        }
    }

    if !any_updates {
        println!("\nAll dependencies are up to date.");
        return Ok(());
    }

    if apply {
        // Apply updates to the manifest
        for (pkg_name, _current, available) in &updates {
            // Update the constraint to careted new version
            manifest.dependencies.insert(pkg_name.clone(), format!("^{}", available));
        }

        let json = serde_json::to_string_pretty(&manifest)
            .map_err(|e| error::CompileError::new(format!("Failed to serialize manifest: {}", e)))?;
        fs::write(&manifest_path, json + "\n")
            .map_err(|e| error::CompileError::new(format!("Failed to write {}: {}", manifest_path.display(), e)))?;

        println!("\n✓ Updated {} package(s) in damn.json", updates.len());
        println!("  Run `dpm install` to update the lockfile and installed packages.");
    } else {
        println!("\nUse `--apply` to write these updates to damn.json.");
    }

    Ok(())
}

/// Where this computer keeps its copy of the registry. (`DAMN_REGISTRY_CACHE`
/// and `DAMN_REGISTRY`, a git address, name others: for tests, or a mirror.)
pub fn registry_cache() -> error::Result<PathBuf> {
    if let Some(dir) = std::env::var_os("DAMN_REGISTRY_CACHE") {
        return Ok(PathBuf::from(dir));
    }
    let home = dirs::home_dir().ok_or_else(|| error::CompileError::new("Cannot determine home directory"))?;
    Ok(home.join(".epm").join(".epm-registry"))
}

/// A package by the name someone asks for it: `date-fns` is `@npm/date-fns`.
/// npm's `@scope/x` and `x` are two packages, and only one has the name `@npm/x`.
pub fn find_in_registry<'a>(index: &'a RegistryIndex, name: &str) -> Option<(&'a str, &'a RegistryEntry)> {
    let module = name.rsplit('/').next().unwrap_or(name);
    [name.to_string(), format!("@npm/{}", module), format!("@elysium/{}", module)].into_iter().find_map(|key| {
        let (key, entry) = index.packages.get_key_value(&key)?;
        let same = key == name || match entry.ported_from["npm"].as_str() {
            Some(from) => from == name,
            None => !name.contains('/'),
        };
        same.then_some((key.as_str(), entry))
    })
}

/// The registry's index, brought up to date once a run. Without a network, the
/// copy from last time does.
pub fn load_registry() -> error::Result<RegistryIndex> {
    static SYNCED: std::sync::Once = std::sync::Once::new();
    let cache = registry_cache()?;
    let index_path = cache.join("registry.json");
    SYNCED.call_once(|| {
        if let Err(why) = sync_registry(&cache) {
            if index_path.exists() {
                eprintln!("Couldn't reach the Damn registry, so this uses the copy from last time ({}).", why);
            }
        }
    });

    let content = fs::read_to_string(&index_path)
        .map_err(|e| error::CompileError::new(format!("Cannot read registry index at {}: {}", index_path.display(), e)))?;
    serde_json::from_str::<RegistryIndex>(&content)
        .map_err(|e| error::CompileError::new(format!("Cannot parse registry index {}: {}", index_path.display(), e)))
}

/// Bring the copy of the registry up to date: whatever was there, it becomes
/// what the registry has now.
fn sync_registry(cache: &Path) -> Result<(), String> {
    let url = std::env::var("DAMN_REGISTRY").unwrap_or_else(|_| format!("https://github.com/{}.git", crate::epm::add::REGISTRY_REPO));
    let git = |args: &[&str]| -> Result<(), String> {
        let out = std::process::Command::new("git")
            // A slow or stuck connection gives up; nothing asks for a password.
            .args(["-c", "http.lowSpeedLimit=1000", "-c", "http.lowSpeedTime=15", "-C"])
            .arg(cache)
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .output()
            .map_err(|e| format!("git: {}", e))?;
        match out.status.success() {
            true => Ok(()),
            false => Err(String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("git failed").trim().to_string()),
        }
    };
    fs::create_dir_all(cache).map_err(|e| format!("{}: {}", cache.display(), e))?;
    if !cache.join(".git").exists() {
        git(&["init", "--quiet"])?;
    }
    git(&["fetch", "--quiet", "--depth", "1", &url, "HEAD"])?;
    git(&["reset", "--quiet", "--hard", "FETCH_HEAD"])
}
