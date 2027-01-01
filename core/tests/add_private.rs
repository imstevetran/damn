//! `damn add` with someone's own private package: from a folder and from a
//! git repository, ported with `--private` only, and never shared.

use std::path::Path;
use std::process::Command;

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git").arg("-C").arg(dir).args(["-c", "user.name=t", "-c", "user.email=t@example.com"]).args(args).output().unwrap();
    assert!(ok.status.success(), "git {:?}: {}", args, String::from_utf8_lossy(&ok.stderr));
}

/// Run `damn` in `dir`: did it work, and what it said. Sharing is a dry run.
fn damn(dir: &Path, args: &[&str]) -> (bool, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_damn")).args(args).current_dir(dir).env("ELYSIUM_SHARE_DRY_RUN", "1").output().unwrap();
    (o.status.success(), String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr))
}

#[test]
fn ones_own_private_package() {
    let root = std::env::temp_dir().join(format!("ely-add-private-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (lib, open, app) = (root.join("my-lib"), root.join("open-lib"), root.join("app"));
    for (dir, name, license, body) in [(&lib, "my-lib", "UNLICENSED", "a + b"), (&open, "open-lib", "MIT", "a * b")] {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("package.json"), format!(r#"{{"name":"{}","version":"1.0.0","license":"{}","main":"index.js"}}"#, name, license)).unwrap();
        std::fs::write(dir.join("index.js"), format!("module.exports = (a, b) => {}\n", body)).unwrap();
        git(dir, &["init", "--quiet", "-b", "main"]);
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "--quiet", "-m", "one"]);
        git(dir, &["tag", "v1"]);
    }
    std::fs::write(lib.join("index.js"), "module.exports = (a, b) => a - b\n").unwrap();
    git(&lib, &["commit", "--quiet", "-am", "two"]);
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(app.join("damn.json"), r#"{"name": "app"}"#).unwrap();
    std::fs::write(app.join("app.dn"), "import \"#/my-lib\" as myLib\n\nfunc main() {\n    print(myLib.myLib(5, 3))\n}\n").unwrap();
    let port = app.join("damn_modules/my-lib");

    // Refused unless it's asked for as private.
    let (ok, said) = damn(&app, &["add", "../my-lib"]);
    assert!(!ok && said.contains("UNLICENSED") && said.contains("--private"), "{}", said);
    assert!(!port.exists());
    let (ok, said) = damn(&app, &["add", "../my-lib", "--private"]);
    assert!(ok && said.contains("stays private to this project"), "{}", said);
    let (_, said) = damn(&app, &["run", "--target", "js", "app.dn"]);
    assert!(said.lines().any(|l| l == "2"), "{}", said);
    let (ok, said) = damn(&app, &["share", "my-lib"]);
    assert!(!ok && said.contains("stays in this project"), "{}", said);

    // From git, at a tag.
    let (ok, said) = damn(&app, &["add", &format!("git+file://{}#v1", lib.display()), "--private", "--force"]);
    assert!(ok, "{}", said);
    let (_, said) = damn(&app, &["run", "--target", "js", "app.dn"]);
    assert!(said.lines().any(|l| l == "8"), "{}", said);

    // An open license doesn't make a git repository public: never shared.
    let (ok, said) = damn(&app, &["add", &format!("git+file://{}", open.display())]);
    assert!(ok && said.contains("Kept in this project only"), "{}", said);
    let (ok, said) = damn(&app, &["share", "open-lib"]);
    assert!(!ok && said.contains("git repository"), "{}", said);

    // A repository of several packages: the error lists them; one is added
    // with the other it needs, from the repository and not from npm.
    let mono = root.join("mono");
    for (dir, text) in [
        ("package.json", r#"{"name":"mono","private":true,"workspaces":["packages/*"]}"#),
        ("packages/one/package.json", r#"{"name":"one-lib","version":"1.0.0","license":"UNLICENSED","main":"index.js","dependencies":{"ms":"workspace:*"}}"#),
        ("packages/one/index.js", "const two = require('ms')\nmodule.exports = (a) => two(a) + 1\n"),
        ("packages/two/package.json", r#"{"name":"ms","version":"1.0.0","license":"UNLICENSED","main":"index.js"}"#),
        ("packages/two/index.js", "module.exports = (a) => a * 10\n"),
        // Written in TypeScript, and built into a dist folder that isn't here.
        ("packages/three/package.json", r#"{"name":"three-lib","version":"1.0.0","license":"UNLICENSED","type":"module","main":"./dist/index.cjs","module":"./dist/index.js"}"#),
        ("packages/three/tsup.config.ts", "export default defineConfig({\n  entry: ['src/index.ts'],\n  format: ['esm', 'cjs'],\n})\n"),
        ("packages/three/src/index.ts", "import { twice } from './twice.js'\n\nexport function four(a: number): number {\n  return twice(twice(a))\n}\n"),
        ("packages/three/src/twice.ts", "export function twice(a: number): number {\n  return a * 2\n}\n"),
        ("packages/four/package.json", r#"{"name":"four-lib","version":"1.0.0","license":"UNLICENSED","main":"./dist/index.cjs"}"#),
    ] {
        std::fs::create_dir_all(mono.join(dir).parent().unwrap()).unwrap();
        std::fs::write(mono.join(dir), text).unwrap();
    }
    git(&mono, &["init", "--quiet", "-b", "main"]);
    git(&mono, &["add", "-A"]);
    git(&mono, &["commit", "--quiet", "-m", "one"]);
    let at = format!("git+file://{}", mono.display());
    for spec in [at.as_str(), "../mono"] {
        let (ok, said) = damn(&app, &["add", spec, "--private"]);
        assert!(!ok && said.contains("packages/one (one-lib)") && !said.contains("index.js"), "{}", said);
    }
    let (ok, said) = damn(&app, &["add", &format!("{}#path:packages/none", at), "--private"]);
    assert!(!ok && said.contains("no folder packages/none"), "{}", said);
    let (ok, said) = damn(&app, &["add", &format!("{}#main&path:packages/one", at), "--private"]);
    assert!(ok && said.contains("ms (UNLICENSED)"), "{}", said);
    std::fs::write(app.join("one.dn"), "import \"#/one-lib\" as oneLib\n\nfunc main() {\n    print(oneLib.oneLib(4))\n}\n").unwrap();
    let (_, said) = damn(&app, &["run", "--target", "js", "one.dn"]);
    assert!(said.lines().any(|l| l == "41"), "{}", said);

    // A main file that a build step makes: its source is ported, or it says so.
    let (ok, said) = damn(&app, &["add", &format!("{}#path:packages/three", at), "--private"]);
    assert!(ok && said.contains("src/index.ts"), "{}", said);
    std::fs::write(app.join("three.dn"), "import \"#/three-lib\" as threeLib\n\nfunc main() {\n    print(threeLib.four(4))\n}\n").unwrap();
    let (_, said) = damn(&app, &["run", "--target", "js", "three.dn"]);
    assert!(said.lines().any(|l| l == "16"), "{}", said);
    // The project's damn.json says where it came from, and `install` fetches it again.
    let spec = format!("{}#path:packages/three", at);
    assert!(std::fs::read_to_string(app.join("damn.json")).unwrap().contains(&spec.replace('\\', "\\\\")), "{}", said);
    let clone = root.join("clone");
    std::fs::create_dir_all(&clone).unwrap();
    std::fs::write(clone.join("damn.json"), serde_json::json!({"name": "clone", "dependencies": {"three-lib": spec}}).to_string()).unwrap();
    let (ok, said) = damn(&clone, &["install"]);
    assert!(ok && clone.join("damn_modules/three-lib/damn.json").is_file(), "{}", said);
    let (ok, said) = damn(&clone, &["install"]);
    assert!(ok && said.contains("already there"), "{}", said);
    let (ok, said) = damn(&app, &["add", &format!("{}#path:packages/four", at), "--private"]);
    assert!(!ok && said.contains("dist/index.cjs, which isn't there"), "{}", said);
    let _ = std::fs::remove_dir_all(&root);
}
