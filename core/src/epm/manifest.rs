use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error;

fn first_version() -> String {
    "0.1.0".into()
}

/// The structure of a damn.json project manifest.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Manifest {
    pub name: String,
    /// An app needn't give one (a package that's published does).
    #[serde(default = "first_version")]
    pub version: String,
    #[serde(default)]
    pub dependencies: HashMap<String, String>,
    #[serde(default)]
    pub environments: HashMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    /// UI build configuration (browser target: js|wasm, android, ios, etc.)
    #[serde(default)]
    pub ui: UiConfig,
    /// SSR (Server-Side Rendering) configuration — when the code targets a server runtime
    #[serde(default)]
    pub ssr: SsrConfig,
    /// Core modules (decision 24): files compiled to native code (or wasm),
    /// which the app's UI code calls through generated bindings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub core: Vec<String>,
    /// A program built for Windows: `"console": false` opens no console
    /// window (a server or tray tool started by a double-click).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub windows: Option<WindowsConfig>,
    /// The languages the app comes in (`["en", "es"]`), its default first:
    /// each has its messages in `messages/<language>.json`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub languages: Vec<String>,
    /// How a phone app or a game may be held: "landscape" (either side),
    /// "portrait" or "any". None: as the platform's own project says (any).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orientation: Option<Orientation>,
}

/// How a phone may be held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Orientation {
    Landscape,
    Portrait,
    Any,
}

/// How a program built for Windows starts.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct WindowsConfig {
    /// false: no console window (what it prints goes nowhere).
    #[serde(default = "yes")]
    pub console: bool,
}

fn yes() -> bool {
    true
}

/// UI build targets.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct UiConfig {
    /// Browser target configuration.
    #[serde(default)]
    pub browser: BrowserTarget,
    /// Phone apps (iOS and Android).
    #[serde(default)]
    pub mobile: MobileTarget,
    /// Apps on a computer.
    #[serde(default)]
    pub desktop: DesktopTarget,
    /// Games, which draw every pixel (decision 12).
    #[serde(default)]
    pub game: GameTarget,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            browser: BrowserTarget::default(),
            mobile: MobileTarget::default(),
            desktop: DesktopTarget::default(),
            game: GameTarget::default(),
        }
    }
}

/// `ui.desktop`: apps on a computer (a Mac app, so far).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct DesktopTarget {
    #[serde(default)]
    pub window: WindowSize,
}

/// `ui.desktop.window`: the size a window first opens at, and the least it takes.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowSize {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_height: Option<f64>,
}

/// `ui.mobile`: how phone apps are built.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct MobileTarget {
    /// "flutter" (the default): Flutter's widgets on both phones. "native":
    /// each phone's own, SwiftUI on iOS and Jetpack Compose on Android
    /// (decision 33).
    #[serde(default = "default_mobile_target")]
    pub target: String,
    /// The app's name on the phone, and its Flutter project name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The reverse domain for the app id: "com.example" gives com.example.<name>.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub org: Option<String>,
}

fn default_mobile_target() -> String {
    "flutter".to_string()
}

/// `ui.game`: how games are built.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct GameTarget {
    /// "native": the Damn game runtime through LLVM (Phase 10).
    #[serde(default = "default_game_target")]
    pub target: String,
    /// The window title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

fn default_game_target() -> String {
    "native".to_string()
}

/// Browser compilation target.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct BrowserTarget {
    /// Compilation target: "js" (default) or "wasm"
    #[serde(default = "default_browser_target")]
    pub target: String,
    /// The sites a built page runs on (`"shop.example.com"`, or
    /// `"*.example.com"` for its subdomains too); anywhere else it doesn't
    /// start. Empty: anywhere. `localhost` always works, for testing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub domains: Vec<String>,
    /// The picture on the launch screen, the page shows before its code has
    /// loaded (its colours are the theme's). None: the app's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch: Option<String>,
    /// Screens at real paths (`example.com/house/3`, through the history
    /// API) instead of in the address's hash (`#/house/3`). The site is at
    /// its domain's root, and its host serves index.html for any path (the
    /// build writes `404.html` and `_redirects` for the hosts that read them).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub paths: bool,
    /// With `paths`: the folder the site is served from (`"/docs/"`), when
    /// it isn't the domain's root. Its screens' paths are under it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// A <Game> view draws with WebGPU where the browser has it (the 2D
    /// canvas elsewhere). `false`: always the 2D canvas, and no renderer to
    /// build or load.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webgpu: Option<bool>,
    /// What search engines, link previews and analytics read in the page's
    /// `<head>`: its description, canonical address, preview picture,
    /// structured data and analytics tags.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<PageHead>,
    /// A folder whose files are copied as they are to the site's root
    /// (`robots.txt`, `sitemap.xml`, `llms.txt`, a favicon), with its folders.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public: Option<String>,
    /// Where the site is served, when that changes the files written:
    /// "cloudflare" (Workers static assets or Pages) applies _redirects
    /// before its files and refuses rules to an index.html, so its
    /// _redirects has only the language pages' rules, and no 404.html is
    /// written (its single-page fallback serves the other paths).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// The page works with no network after its first visit: a release
    /// build writes a service worker (`sw.js`) that keeps its files. `false`, for
    /// a site that had one: a `sw.js` that takes it away from its visitors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offline: Option<bool>,
}

/// A web page's `<head>` beyond its title (elysium.json `ui.browser.head`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct PageHead {
    /// What the page is, in a sentence: the search result's text, and the
    /// link preview's (`og:description`, `twitter:description`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The page's one address (`https://example.com/`): `<link
    /// rel="canonical">` and `og:url`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical: Option<String>,
    /// The link preview's picture: a file of the project (copied with the
    /// page) or a web address. With `canonical`, its address is a full one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// A JSON-LD file of the project (schema.org structured data), put in
    /// the page as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jsonld: Option<String>,
    /// The site's X (Twitter) account, `@name`: `twitter:site`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twitter: Option<String>,
    /// Analytics tags to load with the page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub analytics: Option<Analytics>,
}

/// The analytics a page loads, by the id each service gives the site.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Analytics {
    /// Google Analytics' measurement id (`G-XXXXXXX`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub google: Option<String>,
    /// Microsoft Clarity's project id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clarity: Option<String>,
}

impl Default for BrowserTarget {
    fn default() -> Self {
        Self {
            target: default_browser_target(),
            domains: Vec::new(),
            launch: None,
            paths: false,
            base: None,
            webgpu: None,
            head: None,
            public: None,
            host: None,
            offline: None,
        }
    }
}

fn default_browser_target() -> String {
    "js".to_string()
}

/// SSR (Server-Side Rendering) configuration.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SsrConfig {
    /// Whether SSR is enabled for this project.
    #[serde(default)]
    pub enabled: bool,
    /// The server runtime target (e.g. "node", "deno", "bun", "damn-server").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime: Option<String>,
}

impl Default for SsrConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            runtime: None,
        }
    }
}

/// The project file in `dir`: damn.json, or elysium.json in a project made
/// before the rename (it still works). A new project's is damn.json.
pub fn project_file(dir: &Path) -> PathBuf {
    let damn = dir.join("damn.json");
    if damn.exists() {
        return damn;
    }
    let old = dir.join("elysium.json");
    if old.exists() {
        old
    } else {
        damn
    }
}

/// The folder a project's packages are installed in: damn_modules, or
/// elysium_modules in a project that has that one.
pub fn modules_dir(root: &Path) -> PathBuf {
    let old = root.join("elysium_modules");
    if old.is_dir() && !root.join("damn_modules").is_dir() {
        old
    } else {
        root.join("damn_modules")
    }
}

/// Walk up from `dir` to find the project root (directory containing damn.json or elysium.json).
pub fn find_project_root(dir: &Path) -> Option<PathBuf> {
    let mut current = Some(dir.to_path_buf());
    while let Some(d) = current {
        if crate::epm::manifest::project_file(&d).exists() {
            return Some(d);
        }
        current = d.parent().map(|p| p.to_path_buf());
    }
    None
}

/// Load the project manifest from a path relative to the given file.
/// Walk up from the file's directory to find elysium.json.
pub fn load_manifest(from_dir: &Path) -> error::Result<Manifest> {
    let root = find_project_root(from_dir)
        .ok_or_else(|| error::CompileError::new(
            format!("Cannot find project root (damn.json) from `{}`", from_dir.display())
        ))?;
    let manifest_path = crate::epm::manifest::project_file(&root);
    let content = fs::read_to_string(&manifest_path)
        .map_err(|e| error::CompileError::new(
            format!("Cannot read {}: {}", manifest_path.display(), e)
        ))?;
    let manifest: Manifest = serde_json::from_str(&content)
        .map_err(|e| error::CompileError::new(
            format!("Cannot parse {}: {}", manifest_path.display(), e)
        ))?;
    Ok(manifest)
}

/// The project's damn.json for a build, which goes on without it: a file that
/// can't be read (no "name", a comma too many) is said once, or its
/// settings would be left out without a word.
pub fn manifest_or_note(root: &Path) -> Option<Manifest> {
    static SAID: std::sync::Once = std::sync::Once::new();
    match load_manifest(root) {
        Ok(m) => Some(m),
        Err(e) => {
            SAID.call_once(|| eprintln!("warning: the project's settings are left out. {}", e.message));
            None
        }
    }
}

/// A damn.json that can't be read, for a file or folder in its project: the
/// file, the line and column, and what's wrong. Nothing when it's fine or
/// there's none.
pub fn unreadable(of: &Path) -> Option<(PathBuf, usize, usize, String)> {
    let full = of.canonicalize().ok()?;
    let dir = if full.is_dir() { full } else { full.parent()?.to_path_buf() };
    let path = project_file(&find_project_root(&dir)?);
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => return Some((path, 0, 0, format!("can't be read: {}", e))),
    };
    let e = serde_json::from_str::<Manifest>(&text).err()?;
    Some((path, e.line(), e.column(), format!("the project's settings can't be read: {}", e)))
}

/// Resolve environment aliases from the project's elysium.json manifest.
/// Supports built-in envs (local, dev, test, prod) and custom aliases
/// defined in the `environments` field of the manifest.
pub fn resolve_env_alias(from_dir: &Path, env: &str) -> String {
    let manifest_path = crate::epm::manifest::project_file(&from_dir);
    if let Ok(content) = fs::read_to_string(manifest_path) {
        if let Ok(manifest) = serde_json::from_str::<HashMap<String, serde_json::Value>>(&content) {
            if let Some(envs) = manifest.get("environments") {
                if let Some(alias_map) = envs.as_object() {
                    if let Some(resolved) = alias_map.get(env) {
                        if let Some(val) = resolved.as_str() {
                            return val.to_string();
                        }
                    }
                }
            }
        }
    }
    env.to_string()
}
