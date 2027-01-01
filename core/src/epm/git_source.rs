//! `damn add git+https://host/owner/repo[#ref]` and `github:owner/repo[#ref]`:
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
}

/// Read a git source; None when `spec` isn't one (an npm name, a folder).
pub fn parse(spec: &str) -> Option<Result<GitSource>> {
    let (place, reference) = match spec.split_once('#') {
        Some((p, r)) => (p, Some(r.to_string())),
        None => (spec, None),
    };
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
    Some(Ok(GitSource { url, reference }))
}

/// An address without the sign-in some carry (`https://token@host/…`), so a
/// token is never printed or written to damn.json.
fn shown(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else { return url.to_string() };
    let end = rest.find('/').unwrap_or(rest.len());
    match rest[..end].rfind('@') {
        Some(at) => format!("{}://{}", scheme, &rest[at + 1..]),
        None => url.to_string(),
    }
}

impl GitSource {
    /// Where it is, to print and to write down.
    pub fn place(&self) -> String {
        shown(&self.url)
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
        for name in ["ms", "ms@2.1.3", "@scope/x@^1", "pypi:six", "./my-lib"] {
            assert!(parse(name).is_none(), "{}", name);
        }
        for bad in ["git+ext::sh -c x", "git+http://host/a", "github:ann", "github:-a/b", "github:a/b/c", "github:a/b#--upload-pack=x", "github:a/b#"] {
            assert!(parse(bad).unwrap().is_err(), "{}", bad);
        }
    }

    #[test]
    fn a_token_in_an_address_is_never_shown() {
        let s = parse("git+https://ann:sekret@host/ann/lib.git").unwrap().unwrap();
        assert_eq!(s.url, "https://ann:sekret@host/ann/lib.git");
        assert_eq!(s.place(), "https://host/ann/lib.git");
        let e = parse("git+http://sekret@host/a").unwrap().unwrap_err();
        assert!(!format!("{:?}", e).contains("sekret"));
    }
}
