//! What people and AI assistants are shown must work: every project
//! `elysium new` makes type-checks and passes its specs, and every Elysium
//! block in the guides for them (`docs/ai.md`, `docs/build.md`, `docs/SYNTAX.md`, `docs/UI.md`,
//! `docs/make/*.md`) type-checks.

use std::path::Path;
use std::process::Command;

fn elysium(args: &[&str], dir: &Path) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_elysium")).args(args).current_dir(dir).output().unwrap();
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

#[test]
fn every_starter_checks_and_passes_its_specs() {
    let work = std::env::temp_dir().join(format!("ely-starters-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();
    for (kind, entry) in [("app", "src/app.elyx"), ("web", "src/app.elyx"), ("game", "src/game.elyx"), ("cli", "src/main.ely"), ("server", "src/main.ely"), ("service", "src/main.ely")] {
        let name = format!("my-{}", kind);
        let (ok, text) = elysium(&["new", kind, &name], &work);
        assert!(ok, "elysium new {}: {}", kind, text);
        let dir = work.join(&name);
        for file in ["AGENTS.md", "CLAUDE.md", "GEMINI.md", ".github/copilot-instructions.md", ".cursor/rules/elysium.mdc", ".windsurf/rules/elysium.md", ".clinerules/elysium.md", ".kiro/steering/elysium.md", ".amazonq/rules/elysium.md", ".continue/rules/elysium.md", ".junie/guidelines.md", ".aider.conf.yml", ".cursor/skills/elysium/SKILL.md", ".claude/skills/elysium/SKILL.md", ".agents/skills/elysium/SKILL.md", "README.md", "elysium.json"] {
            assert!(dir.join(file).exists(), "{} has no {}", name, file);
        }
        let (ok, text) = elysium(&["check", entry], &dir);
        assert!(ok, "{}: {}", name, text);
        let (ok, text) = elysium(&["test", entry], &dir);
        assert!(ok && text.contains("ALL TESTS PASSED"), "{}: {}", name, text);
    }
    let (ok, text) = elysium(&["run", "--target", "js", "src/main.ely"], &work.join("my-cli"));
    assert!(ok && text.contains("notes.txt: 13 words on 2 lines"), "{}", text);
    // A name that isn't one, and a kind that isn't one.
    assert!(!elysium(&["new", "app", "my app"], &work).0);
    let (ok, text) = elysium(&["new", "spaceship", "x"], &work);
    assert!(!ok && text.contains("game"), "{}", text);
    std::fs::remove_dir_all(&work).unwrap();
}

/// The template gallery (`templates/<category>/<name>/`): every template
/// makes a project that type-checks, passes its specs and builds a page,
/// and every file in the folder is one the compiler carries.
#[test]
fn every_template_checks_passes_its_specs_and_builds() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("ely-templates-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();
    let (ok, list) = elysium(&["new", "--list"], &work);
    assert!(ok && list.contains("games:") && list.contains("platformer"), "{}", list);
    let mut carried = vec![];
    for t in elysium::driver::templates::TEMPLATES {
        for (path, _) in t.files {
            carried.push(format!("{}/{}/{}", t.category, t.name, path));
        }
        let name = format!("my-{}", t.name);
        let (ok, text) = elysium(&["new", t.category, t.name, &name], &work);
        assert!(ok, "elysium new {} {}: {}", t.category, t.name, text);
        let dir = work.join(&name);
        let manifest = std::fs::read_to_string(dir.join("elysium.json")).unwrap();
        assert!(manifest.contains(&format!("{}/{}", t.category, t.name)), "{}", manifest);
        let agents = std::fs::read_to_string(dir.join("AGENTS.md")).unwrap();
        assert!(agents.contains("template"), "{}", agents);
        let readme = std::fs::read_to_string(dir.join("README.md")).unwrap();
        assert!(!readme.contains("{Title}") && readme.contains("Make it yours"), "{}", readme);
        let (ok, text) = elysium(&["check", t.entry], &dir);
        assert!(ok, "{}: {}", name, text);
        for target in ["js", "native"] {
            let (ok, text) = elysium(&["test", "--target", target, t.entry], &dir);
            assert!(ok && text.contains("ALL TESTS PASSED"), "{} on {}: {}", name, target, text);
        }
        if t.kind == "board" {
            // A board's program (it runs for ever) builds for an ESP32 where the Arduino tools are.
            if Command::new("arduino-cli").arg("version").output().is_ok() {
                let (ok, text) = elysium(&["build", "--target", "arduino", t.entry, "-o", "build/sketch"], &dir);
                assert!(ok, "{} for an ESP32: {}", name, text);
            }
        } else {
            let (ok, text) = elysium(&["build", "--target", "web", t.entry, "-o", "build/site"], &dir);
            assert!(ok && dir.join("build/site/index.html").exists(), "{}: {}", name, text);
        }
    }
    // The folder holds only what the compiler carries.
    fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, base, out);
            } else {
                out.push(p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut found = vec![];
    walk(&root.join("templates"), &root.join("templates"), &mut found);
    found.sort();
    carried.sort();
    assert_eq!(found, carried, "templates/ and the compiler's TEMPLATES list differ");
    // A template that isn't one, and one without a name.
    let (ok, text) = elysium(&["new", "games", "kart", "x"], &work);
    assert!(!ok && text.contains("platformer"), "{}", text);
    let (ok, text) = elysium(&["new", "games", "platformer"], &work);
    assert!(!ok && text.contains("needs a name"), "{}", text);
    std::fs::remove_dir_all(&work).unwrap();
}

#[test]
fn the_guides_code_type_checks() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("ely-guides-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();
    // A project with the repository's packages, so a block that imports one
    // (`import "#/@elysium/bme280"`) is checked against the real package.
    std::fs::write(work.join("elysium.json"), "{\"name\": \"guides\", \"version\": \"0.1.0\"}\n").unwrap();
    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap() {
            let e = e.unwrap();
            let path = e.path();
            if path.is_dir() {
                copy(&path, &to.join(e.file_name()));
            } else if path.extension().is_some_and(|x| x == "ely" || x == "json") {
                std::fs::copy(&path, to.join(e.file_name())).unwrap();
            }
        }
    }
    copy(&root.parent().unwrap().join("packages/@elysium"), &work.join("packages/@elysium"));
    let mut n = 0;
    // (A block fenced ```elysium no-run, a sketch or a wrong way, isn't checked.)
    let mut guides = vec!["docs/ai.md".to_string(), "docs/build.md".to_string(), "docs/SYNTAX.md".to_string(), "docs/UI.md".to_string()];
    for dir in ["docs/make", "docs/guide"] {
        let mut names: Vec<String> = std::fs::read_dir(root.join(dir)).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).filter(|n| n.ends_with(".md")).collect();
        names.sort();
        guides.extend(names.into_iter().map(|n| format!("{}/{}", dir, n)));
    }
    // Every block is written out, then all are checked in one run.
    let mut blocks: Vec<(String, String, std::path::PathBuf)> = Vec::new();
    for guide in &guides {
        // Windows checkouts may have CRLF line ends.
        let text = std::fs::read_to_string(root.join(guide.as_str())).unwrap().replace("\r\n", "\n");
        for block in text.split("```elysium\n").skip(1) {
            let code = block.split("```").next().unwrap();
            // A spec block on its own needs the code it tests: those are shown, not checked.
            if code.trim_start().starts_with("spec ") {
                continue;
            }
            let ext = if code.contains("render {") { "elyx" } else { "ely" };
            let file = work.join(format!("block{}.{}", n, ext));
            std::fs::write(&file, code).unwrap();
            blocks.push((guide.clone(), code.to_string(), file));
            n += 1;
        }
    }
    assert!(n >= 5, "found only {} blocks", n);
    let mut args: Vec<&str> = vec!["check", "--format", "json"];
    args.extend(blocks.iter().map(|(_, _, f)| f.to_str().unwrap()));
    let (ok, out) = elysium(&args, &work);
    if !ok {
        let report: serde_json::Value = serde_json::from_str(out.lines().find(|l| l.starts_with('{')).unwrap_or("{}")).unwrap_or_default();
        let mut said = Vec::new();
        for p in report["problems"].as_array().cloned().unwrap_or_default() {
            let file = p["file"].as_str().unwrap_or("");
            let (guide, code) = blocks.iter().find(|(_, _, f)| f.ends_with(file) || file.ends_with(&*f.file_name().unwrap().to_string_lossy())).map(|(g, c, _)| (g.as_str(), c.as_str())).unwrap_or(("?", ""));
            said.push(format!("a block in {} doesn't type-check: line {}: {}\n{}", guide, p["line"], p["message"], code));
        }
        panic!("{}\n{}", said.join("\n\n"), if said.is_empty() { out.as_str() } else { "" });
    }
    std::fs::remove_dir_all(&work).unwrap();
}

/// `elysium add` with a package folder (no network): the port is installed
/// with its license, its own tests run on it, the project can use it, and
/// sharing is prepared. A package with no license is refused with why.
/// `elysium publish` sends a package of one's own (a driver here) to the
/// registry as a pull request; a port or a package without a license isn't.
#[test]
fn publish_sends_a_package_of_ones_own() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let publish = |dir: &Path| {
        let out = Command::new(env!("CARGO_BIN_EXE_elysium")).arg("publish").arg(dir).env("ELYSIUM_SHARE_DRY_RUN", "1").output().unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stdout).to_string() + &*String::from_utf8_lossy(&out.stderr))
    };
    let (ok, text) = publish(&root.join("packages/@elysium/bme280"));
    assert!(ok && text.contains("a pull request to imstevetran/epm-registry would add @elysium/bme280 0.1.0"), "{}", text);
    let work = std::env::temp_dir().join(format!("ely-publish-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("elysium.json"), "{\"name\": \"@me/thing\", \"version\": \"1.0.0\", \"entry\": \"thing.ely\"}").unwrap();
    std::fs::write(work.join("thing.ely"), "func main() {}\n").unwrap();
    let (ok, text) = publish(&work);
    assert!(!ok && text.contains("names no license"), "{}", text);
    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn add_ports_a_package_into_the_project() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("ely-add-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();
    assert!(elysium(&["new", "cli", "tool"], &work).0);
    let dir = work.join("tool");
    let ms = root.join("tests/porter/ms");
    let out = Command::new(env!("CARGO_BIN_EXE_elysium"))
        .args(["add", ms.to_str().unwrap()])
        .env("ELYSIUM_SHARE_DRY_RUN", "1")
        .current_dir(&dir)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).to_string() + &*String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{}", text);
    assert!(text.contains("import \"#/ms\" as ms"), "{}", text);
    assert!(text.contains("ms.ms(val: Any, options_: Any)   (throws"), "{}", text);
    assert!(text.contains("Its own tests pass on the port"), "{}", text);
    assert!(text.contains("(dry run) a pull request"), "{}", text);
    assert!(dir.join("elysium_modules/ms/license.md").is_file());
    let manifest = std::fs::read_to_string(dir.join("elysium.json")).unwrap();
    assert!(manifest.contains("\"ms\": \"^2.1.3\""), "{}", manifest);

    std::fs::write(
        dir.join("src/main.ely"),
        "import \"#/ms\" as ms\n\nfunc main() {\n    try {\n        print(ms.ms(\"2 days\", nil))\n    } catch e {\n        print(e)\n    }\n}\n",
    )
    .unwrap();
    let (ok, text) = elysium(&["run", "--target", "js", "src/main.ely"], &dir);
    assert!(ok && text.contains("172800000"), "{}", text);
    // Again: it's there already.
    let (ok, text) = elysium(&["add", ms.to_str().unwrap(), "--private"], &dir);
    assert!(ok && text.contains("already in the project"), "{}", text);

    let closed = work.join("closed");
    std::fs::create_dir_all(&closed).unwrap();
    std::fs::write(closed.join("package.json"), r#"{"name": "closed", "version": "1.0.0", "license": "UNLICENSED"}"#).unwrap();
    std::fs::write(closed.join("index.js"), "module.exports = function () { return 1 }\n").unwrap();
    let (ok, text) = elysium(&["add", closed.to_str().unwrap()], &dir);
    assert!(!ok && text.contains("can't be ported") && text.contains("UNLICENSED"), "{}", text);
    assert!(!dir.join("elysium_modules/closed").exists());
    std::fs::remove_dir_all(&work).unwrap();
}

/// `elysium clean` empties the build cache and says how much it freed.
/// (A home folder of its own here, so the real cache isn't touched.)
#[cfg(unix)]
#[test]
fn clean_empties_the_cache() {
    let home = std::env::temp_dir().join(format!("ely-clean-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    // Where the cache is on macOS, and on Linux.
    let caches = [home.join("Library/Caches/elysium"), home.join(".cache/elysium")];
    for c in &caches {
        std::fs::create_dir_all(c.join("native/target/debug")).unwrap();
        std::fs::write(c.join("native/target/debug/big"), vec![0u8; 2_000_000]).unwrap();
    }
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_elysium"))
        .arg("clean")
        .env("HOME", &home)
        .env_remove("XDG_CACHE_HOME")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && said.contains("2.0 MB freed"), "{}{}", said, String::from_utf8_lossy(&out.stderr));
    assert!(caches.iter().filter(|c| !c.exists()).count() == 1, "one of {:?} is the cache, and it's gone", caches);
    std::fs::remove_dir_all(&home).unwrap();
}

/// `elysium fmt` lays a file out the one way; `--check` only reports. Every
/// example and package in the repository is already laid out that way.
#[test]
fn fmt_formats_and_checks() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = std::env::temp_dir().join(format!("ely-fmt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("app.ely");
    std::fs::write(&file, "func main() {\n  print(1)   \n\n\n}\n").unwrap();
    let (ok, text) = elysium(&["fmt", "--check", "app.ely"], &dir);
    assert!(!ok && text.contains("not formatted: app.ely"), "{}", text);
    let (ok, text) = elysium(&["fmt"], &dir);
    assert!(ok && text.contains("Formatted 1 file."), "{}", text);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "func main() {\n    print(1)\n\n}\n");
    assert!(elysium(&["fmt", "--check"], &dir).0);
    let _ = std::fs::remove_dir_all(&dir);
    let packages = root.parent().unwrap().join("packages/@elysium");
    let (ok, text) = elysium(&["fmt", "--check", "examples", packages.to_str().unwrap()], root);
    assert!(ok, "run `elysium fmt core/examples packages/@elysium`:\n{}", text);
}

/// On a computer without Rust (a fresh `npm install -g elysium-lang`),
/// `elysium run` runs the program on Node, and says so; a game says how
/// to get Rust or play it in the browser.
#[test]
fn run_without_rust_uses_node() {
    let Some(node) = std::env::split_paths(&std::env::var_os("PATH").unwrap()).find(|d| d.join("node").is_file() || d.join("node.exe").is_file()) else {
        return;
    };
    // PATH: node's folder (and the system's), if cargo isn't in them.
    let path = std::env::join_paths([node.clone(), "/usr/bin".into(), "/bin".into()]).unwrap();
    if std::env::split_paths(&path).any(|d| d.join("cargo").is_file() || d.join("cargo.exe").is_file()) {
        return;
    }
    let dir = std::env::temp_dir().join(format!("ely-norust-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("hi.ely"), "func main() {\n    print(\"hi \" + 41)\n}\n").unwrap();
    std::fs::write(dir.join("ball.ely"), "func main() {\n    game.run(\"Ball\", 100, 100, (dt) -> {\n        game.clear(\"black\")\n    })\n}\n").unwrap();
    let run = |file: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["run", file]).current_dir(&dir).env("PATH", &path).output().unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string())
    };
    let (ok, out, err) = run("hi.ely");
    assert!(ok && out == "hi 41\n" && err.contains("runs on Node"), "{}{}", out, err);
    let (ok, _, err) = run("ball.ely");
    assert!(!ok && err.contains("rustup.rs") && err.contains("elysium dev"), "{}", err);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The website's template gallery (docs/templates/) shows every template:
/// docs/data/templates.json lists them from the compiler's own list, and
/// each one that makes a page has its demo (a --release build) in
/// docs/templates/demo/. `ELY_UPDATE_TEMPLATES=1` writes both.
#[test]
fn the_gallery_page_shows_every_template() {
    use elysium::driver::templates::{CATEGORIES, TEMPLATES};
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let title = |name: &str| name.split(['-', '_']).map(|w| w[..1].to_uppercase() + &w[1..]).collect::<Vec<_>>().join(" ");
    let mut cats = vec![];
    for (c, about) in CATEGORIES {
        let mut list = vec![];
        for t in TEMPLATES.iter().filter(|t| t.category == *c) {
            let source = format!("https://github.com/imstevetran/elysium/tree/main/core/templates/{}/{}", t.category, t.name);
            let entry = t.files.iter().find(|(p, _)| *p == t.entry).map(|(_, s)| *s).unwrap_or("");
            let (demo, code) = if t.kind == "board" {
                // A board's card shows the start of its code instead of a page.
                let code: Vec<&str> = entry.lines().filter(|l| !l.starts_with("///")).skip_while(|l| l.trim().is_empty()).take(22).collect();
                (serde_json::Value::Null, serde_json::json!(code.join("\n").replace("{Title}", &title(t.name))))
            } else {
                (serde_json::json!(format!("demo/{}-{}/", t.category, t.name)), serde_json::Value::Null)
            };
            list.push(serde_json::json!({"name": t.name, "about": t.about, "demo": demo, "code": code, "source": source}));
        }
        cats.push(serde_json::json!({"name": c, "about": about, "templates": list}));
    }
    let json = serde_json::to_string_pretty(&serde_json::json!({"categories": cats})).unwrap() + "\n";
    let data = root.join("docs/data/templates.json");
    if std::env::var("ELY_UPDATE_TEMPLATES").is_ok() {
        std::fs::write(&data, &json).unwrap();
        let work = std::env::temp_dir().join(format!("ely-gallery-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(&work).unwrap();
        for t in TEMPLATES.iter().filter(|t| t.kind != "board") {
            let name = format!("my-{}", t.name);
            let (ok, text) = elysium(&["new", t.category, t.name, &name], &work);
            assert!(ok, "{}", text);
            let out = root.join("docs/templates/demo").join(format!("{}-{}", t.category, t.name));
            let _ = std::fs::remove_dir_all(&out);
            let (ok, text) = elysium(&["build", "--target", "web", "--release", t.entry, "-o", out.to_str().unwrap()], &work.join(&name));
            assert!(ok, "{}: {}", name, text);
        }
        let _ = std::fs::remove_dir_all(&work);
    }
    // (A Windows checkout has CRLF line endings.)
    assert_eq!(std::fs::read_to_string(&data).unwrap_or_default().replace("\r\n", "\n"), json.replace("\r\n", "\n"), "docs/data/templates.json is out of date: run with ELY_UPDATE_TEMPLATES=1");
    for t in TEMPLATES.iter().filter(|t| t.kind != "board") {
        let page = root.join("docs/templates/demo").join(format!("{}-{}", t.category, t.name)).join("index.html");
        assert!(page.is_file(), "{} has no demo: run with ELY_UPDATE_TEMPLATES=1", page.display());
    }
}

/// `elysium test --changed` runs only the spec files whose specs reach a
/// changed declaration through the calls (here two files away), not every
/// file that imports the changed one; `elysium impact` names the same.
#[test]
fn test_changed_runs_only_what_a_change_reaches() {
    if std::process::Command::new("git").arg("--version").output().is_err() {
        return;
    }
    let work = std::env::temp_dir().join(format!("ely-changed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(work.join("src")).unwrap();
    let git = |args: &[&str]| {
        let o = std::process::Command::new("git").args(args).current_dir(&work).output().unwrap();
        assert!(o.status.success(), "git {:?}: {}", args, String::from_utf8_lossy(&o.stderr));
    };
    std::fs::write(work.join("src/rates.ely"), "/// Summary: The tax rate, in percent.\nfunc rate() -> Int {\n    8\n}\n").unwrap();
    std::fs::write(work.join("src/price.ely"), "import \"./rates.ely\" as rates\n\n/// Summary: A price with tax.\nfunc withTax(c: Int) -> Int {\n    c + c * rates.rate() / 100\n}\n\n/// Summary: A price as text.\nfunc label(c: Int) -> String {\n    \"$\" + c\n}\n").unwrap();
    std::fs::write(work.join("src/cart.ely"), "import \"./price.ely\" as price\n\nspec \"cart\" {\n    it \"adds tax\" {\n        expect price.withTax(100) == 108\n    }\n}\n").unwrap();
    // names.ely imports price.ely too, but uses only its label, which the change doesn't reach.
    std::fs::write(work.join("src/names.ely"), "import \"./price.ely\" as price\n\nspec \"names\" {\n    it \"labels\" {\n        expect price.label(5) == \"$5\"\n    }\n}\n").unwrap();
    git(&["init", "-q"]);
    git(&["-c", "user.name=t", "-c", "user.email=t@example.com", "add", "."]);
    git(&["-c", "user.name=t", "-c", "user.email=t@example.com", "commit", "-q", "-m", "start"]);
    let (ok, out) = elysium(&["test", "src", "--changed"], &work);
    assert!(ok && out.contains("nothing to run"), "{}", out);
    // A change two imports away reaches cart's specs, not names'.
    std::fs::write(work.join("src/rates.ely"), "/// Summary: The tax rate, in percent.\nfunc rate() -> Int {\n    10\n}\n").unwrap();
    let (ok, out) = elysium(&["test", "src", "--changed"], &work);
    assert!(!ok, "the cart's spec should now fail:\n{}", out);
    assert!(out.contains("Running 1 of 4 test files") && out.contains("cart.ely") && !out.contains("names.ely"), "{}", out);
    let (ok, out) = elysium(&["impact", "src"], &work);
    assert!(ok, "{}", out);
    assert!(out.contains("rates.ely: rate (2)") && out.contains("withTax") && !out.contains("label"), "{}", out);
    assert!(out.contains("spec \"cart\" / adds tax") && !out.contains("names"), "{}", out);
    let (_, json) = elysium(&["impact", "src", "--format", "json"], &work);
    assert!(json.contains("\"kind\":\"func\"") && json.contains("\"name\":\"withTax\""), "{}", json);
    std::fs::remove_dir_all(&work).unwrap();
}
