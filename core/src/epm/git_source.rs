//! `damn add git+https://host/owner/repo[#ref]` and `github:owner/repo[#ref]`
//! (`#ref&path:packages/name` for one package of a repository with several):
//! a package straight from a git repository, a private one too. `git` itself
//! fetches it, so the sign-in it already has (a credential helper, an SSH
//! key, `gh auth`) is what's used: Damn never asks for a token or keeps one.

use crate::error::{CompileError, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

/// A package in a git repository.
#[derive(Debug, PartialEq, Clone)]
pub struct GitSource {
    /// What `git clone` is given.
    url: String,
    /// The branch, tag or commit after `#`.
    pub reference: Option<String>,
    /// The package's folder in it, after `path:` (as pnpm writes it).
    pub path: Option<String>,
}

/// Read a git source; None when `spec` isn't one (an npm name, a folder).
pub fn parse(spec: &str) -> Option<Result<GitSource>> {
    let (place, after) = match spec.split_once('#') {
        Some((p, r)) => (p, Some(r)),
        None => (spec, None),
    };
    let (mut reference, mut path) = (None, None);
    for part in after.iter().flat_map(|a| a.split('&')) {
        match part.strip_prefix("path:") {
            Some(p) => path = Some(p.trim_matches('/').to_string()),
            None => reference = Some(part.to_string()),
        }
    }
    let url = if let Some(path) = place.strip_prefix("github:") {
        let path = path.trim_end_matches(".git");
        let ok = |s: &str| !s.is_empty() && !s.starts_with(['-', '.']) && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
        match path.split_once('/') {
            Some((owner, repo)) if ok(owner) && ok(repo) => format!("https://github.com/{}/{}.git", owner, repo),
            _ => return Some(Err(CompileError::new(format!("`{}` isn't `github:owner/repo`", place)))),
        }
    } else if let Some(url) = place.strip_prefix("git+") {
        // Only what fetches: git also has addresses that run a command (`ext::`).
        if !["https://", "ssh://", "file://"].iter().any(|s| url.starts_with(s)) {
            return Some(Err(CompileError::new(format!("`{}` isn't a git address `damn add` takes: use git+https://, git+ssh:// or github:owner/repo", shown(place)))));
        }
        url.to_string()
    } else if place.starts_with("git@") && place.contains(':') || place.starts_with("ssh://") {
        place.to_string()
    } else {
        return None;
    };
    if reference.as_deref().is_some_and(|r| r.is_empty() || r.starts_with('-')) {
        return Some(Err(CompileError::new(format!("`{}`: after # goes a branch, a tag or a commit", shown(spec)))));
    }
    if path.as_deref().is_some_and(|p| p.is_empty() || p.contains('\\') || p.split('/').any(|s| s.is_empty() || s == "..")) {
        return Some(Err(CompileError::new(format!("`{}`: after path: goes a folder of the repository, like packages/name", shown(spec)))));
    }
    Some(Ok(GitSource { url, reference, path }))
}

/// An address without the sign-in some carry (`https://token@host/…`), so a
/// token is never printed or written to damn.json.
fn shown(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else { return url.to_string() };
    let end = rest.find('/').unwrap_or(rest.len());
    match rest[..end].rfind('@') {
        // (`ssh://git@host`: whom to sign in as, which it needs. Not a password.)
        Some(at) if scheme == "ssh" => format!("ssh://{}{}", rest[..at].split(':').next().unwrap_or(""), &rest[at..]),
        Some(at) => format!("{}://{}", scheme, &rest[at + 1..]),
        None => url.to_string(),
    }
}

impl GitSource {
    /// Where it is, to print and to write down.
    pub fn place(&self) -> String {
        shown(&self.url)
    }

    /// It as `damn add` takes it, for the project's damn.json (no token in it).
    pub fn spec(&self) -> String {
        let place = self.place();
        let base = match place.strip_prefix("https://github.com/").and_then(|p| p.strip_suffix(".git")) {
            Some(repo) => format!("github:{}", repo),
            None if place.contains("://") => format!("git+{}", place),
            None => place,
        };
        let after: Vec<String> = self.reference.clone().into_iter().chain(self.path.as_ref().map(|p| format!("path:{}", p))).collect();
        if after.is_empty() { base } else { format!("{}#{}", base, after.join("&")) }
    }

    /// Fetch it into `dir`.
    pub fn fetch(&self, dir: &Path) -> Result<PathBuf> {
        let git = |args: &[&str]| -> std::result::Result<(), String> {
            let mut c = Command::new("git");
            c.args(args);
            // Without a sign-in it fails, instead of waiting for someone to type one.
            if std::env::var_os("GIT_TERMINAL_PROMPT").is_none() {
                c.env("GIT_TERMINAL_PROMPT", "0");
            }
            match c.output() {
                Ok(o) if o.status.success() => Ok(()),
                Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().replace(&self.url, &self.place())),
                Err(e) => Err(format!("git didn't run ({}): install it first", e)),
            }
        };
        let into = dir.join("git");
        let to = into.to_string_lossy().to_string();
        std::fs::create_dir_all(dir).map_err(|e| CompileError::new(format!("couldn't create {}: {}", dir.display(), e)))?;
        let failed = |why: String| {
            CompileError::new(format!(
                "git couldn't fetch {}: {}\nFor a private repository, sign git in first (`gh auth login` then `gh auth setup-git`, or an SSH key with git@host:owner/repo). Damn uses git's own sign-in.",
                self.place(),
                why
            ))
        };
        match &self.reference {
            None => git(&["clone", "--quiet", "--depth", "1", "--", &self.url, &to]).map_err(failed)?,
            Some(r) => {
                // A branch or a tag; else a commit, which needs the history.
                if git(&["clone", "--quiet", "--depth", "1", "--branch", r, "--", &self.url, &to]).is_err() {
                    let _ = std::fs::remove_dir_all(&into);
                    git(&["clone", "--quiet", "--", &self.url, &to]).map_err(failed)?;
                    git(&["-C", &to, "checkout", "--quiet", "--detach", r]).map_err(|_| CompileError::new(format!("{} has no branch, tag or commit `{}`", self.place(), r)))?;
                }
            }
        }
        Ok(into)
    }

    /// The package's folder in the repository fetched at `root`.
    pub fn package_dir(&self, root: &Path) -> Result<PathBuf> {
        let Some(path) = &self.path else { return Ok(root.to_path_buf()) };
        // Resolved, so a link in the repository can't lead out of it.
        let inside = root.canonicalize().ok().zip(root.join(path).canonicalize().ok()).filter(|(r, d)| d.starts_with(r) && d.is_dir());
        inside.map(|(_, d)| d).ok_or_else(|| CompileError::new(format!("{} has no folder {}.{}", self.place(), path, self.choices(root))))
    }

    /// The packages a repository has, to choose from in an error.
    pub fn choices(&self, root: &Path) -> String {
        let all = packages_in(root);
        if all.is_empty() {
            return String::new();
        }
        let list: Vec<String> = all.iter().take(20).map(|(name, at)| format!("  {} ({})", at.strip_prefix(root).unwrap_or(at).display().to_string().replace('\\', "/"), name)).collect();
        let more = if all.len() > 20 { format!("\n  … and {} more", all.len() - 20) } else { String::new() };
        format!(" It holds these packages:\n{}{}\nAdd one with #path:<its folder>, or #<ref>&path:<its folder> (in quotes: a shell reads the &).", list.join("\n"), more)
    }
}

/// The npm packages in the folders under `root`, a few levels down: each
/// one's name and folder, in order.
pub fn packages_in(root: &Path) -> Vec<(String, PathBuf)> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<(String, PathBuf)>) {
        let mut dirs: Vec<_> = std::fs::read_dir(dir).map(|r| r.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect()).unwrap_or_default();
        dirs.sort();
        for d in dirs {
            let n = d.file_name().unwrap_or_default().to_string_lossy().to_string();
            if n.starts_with('.') || n == "node_modules" {
                continue;
            }
            let manifest: serde_json::Value = std::fs::read_to_string(d.join("package.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
            if let Some(name) = manifest["name"].as_str() {
                out.push((name.to_string(), d.clone()));
            }
            if depth > 1 {
                walk(&d, depth - 1, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, 4, &mut out);
    out
}

/// Is the folder only the top of several packages (npm's, yarn's or pnpm's
/// workspaces), with no code of its own to import?
pub fn is_workspace_root(dir: &Path) -> bool {
    let manifest: serde_json::Value = std::fs::read_to_string(dir.join("package.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let workspaces = !manifest["workspaces"].is_null() || dir.join("pnpm-workspace.yaml").is_file() || dir.join("lerna.json").is_file();
    workspaces && ["main", "module", "exports"].iter().all(|k| manifest[*k].is_null()) && !["index.js", "index.mjs", "index.cjs"].iter().any(|f| dir.join(f).is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_addresses() {
        let ok = |s: &str| parse(s).unwrap().unwrap();
        assert_eq!(ok("github:ann/lib#v1.2").url, "https://github.com/ann/lib.git");
        assert_eq!(ok("github:ann/lib#v1.2").reference.as_deref(), Some("v1.2"));
        assert_eq!(ok("git+ssh://git@host/ann/lib").url, "ssh://git@host/ann/lib");
        assert_eq!(ok("git@github.com:ann/lib.git").url, "git@github.com:ann/lib.git");
        assert_eq!(ok("github:ann/lib#v1&path:packages/a"), GitSource { url: "https://github.com/ann/lib.git".into(), reference: Some("v1".into()), path: Some("packages/a".into()) });
        assert_eq!(ok("github:ann/lib#path:/packages/a"), GitSource { url: "https://github.com/ann/lib.git".into(), reference: None, path: Some("packages/a".into()) });
        for name in ["ms", "ms@2.1.3", "@scope/x@^1", "pypi:six", "./my-lib"] {
            assert!(parse(name).is_none(), "{}", name);
        }
        for bad in ["git+ext::sh -c x", "git+http://host/a", "github:ann", "github:-a/b", "github:a/b/c", "github:a/b#--upload-pack=x", "github:a/b#", "github:a/b#path:../x", "github:a/b#v1&path:"] {
            assert!(parse(bad).unwrap().is_err(), "{}", bad);
        }
    }

    #[test]
    fn a_token_in_an_address_is_never_shown() {
        let s = parse("git+https://ann:sekret@host/ann/lib.git").unwrap().unwrap();
        assert_eq!(s.url, "https://ann:sekret@host/ann/lib.git");
        assert_eq!(s.place(), "https://host/ann/lib.git");
        assert_eq!(s.spec(), "git+https://host/ann/lib.git");
        let ssh = parse("git+ssh://git:sekret@host/ann/lib").unwrap().unwrap();
        assert_eq!(ssh.place(), "ssh://git@host/ann/lib");
        for spec in ["github:ann/lib", "github:ann/lib#v1", "github:ann/lib#v1&path:packages/a", "git+https://host/a/b#path:c", "git+ssh://git@host/a/b", "git@github.com:ann/lib.git#main"] {
            let read = parse(spec).unwrap().unwrap();
            assert_eq!(parse(&read.spec()).unwrap().unwrap(), read);
            assert_eq!(read.spec(), spec);
        }
        let e = parse("git+http://sekret@host/a").unwrap().unwrap_err();
        assert!(!format!("{:?}", e).contains("sekret"));
    }
}
