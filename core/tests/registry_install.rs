//! Packages from the Damn registry: `damn add` sees what the registry has
//! now, and `damn install` gets a project's packages again on another
//! computer, each from where it came from.

use std::path::Path;
use std::process::Command;

fn run(program: &str, dir: &Path, args: &[&str]) {
    let o = Command::new(program).args(args).current_dir(dir).output().unwrap();
    assert!(o.status.success(), "{} {:?}: {}", program, args, String::from_utf8_lossy(&o.stderr));
}

fn commit(dir: &Path, message: &str) {
    run("git", dir, &["add", "-A"]);
    run("git", dir, &["-c", "user.name=t", "-c", "user.email=t@example.com", "commit", "--quiet", "-m", message]);
}

/// Put a package into the registry in `reg`: a function that gives `value`.
fn publish(reg: &Path, name: &str, npm: &str, versions: &[(&str, i32)]) {
    std::fs::create_dir_all(reg.join("packages/@npm")).unwrap();
    for (version, value) in versions {
        let work = reg.parent().unwrap().join("pack");
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(&work).unwrap();
        std::fs::write(work.join("damn.json"), format!(r#"{{"name":"{}","version":"{}","entry":"{}.dn"}}"#, name, version, name)).unwrap();
        std::fs::write(work.join(format!("{}.dn", name)), format!("/// Summary: Its value.\nfunc value() -> Int {{\n    {}\n}}\n", value)).unwrap();
        let tarball = format!("../registry/packages/@npm/{}-{}.tar.gz", name, version);
        run("tar", &work, &["-czf", &tarball, "damn.json", &format!("{}.dn", name)]);
    }
    let path = reg.join("registry.json");
    let mut index: serde_json::Value = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(serde_json::json!({"packages": {}}));
    let key = format!("@npm/{}", name);
    index["packages"][&key] = serde_json::json!({"name": key, "description": "", "portedFrom": {"npm": npm}, "versions": versions.iter().map(|v| v.0).collect::<Vec<_>>()});
    std::fs::write(path, index.to_string()).unwrap();
}

#[test]
fn packages_from_the_registry() {
    let root = std::env::temp_dir().join(format!("ely-registry-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (reg, app) = (root.join("registry"), root.join("app"));
    std::fs::create_dir_all(&reg).unwrap();
    std::fs::create_dir_all(&app).unwrap();
    run("git", &reg, &["init", "--quiet", "-b", "main"]);
    publish(&reg, "one", "one", &[("1.0.0", 10), ("1.2.0", 12), ("2.0.0", 20)]);
    commit(&reg, "one");
    let damn = |args: &[&str]| -> (bool, String) {
        let o = Command::new(env!("CARGO_BIN_EXE_damn"))
            .args(args)
            .current_dir(&app)
            .env("ELYSIUM_SHARE_DRY_RUN", "1")
            .env("DAMN_REGISTRY", reg.to_string_lossy().to_string())
            .env("DAMN_REGISTRY_CACHE", root.join("cache"))
            .output()
            .unwrap();
        (o.status.success(), String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr))
    };
    let depends = || -> serde_json::Value { serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(app.join("damn.json")).unwrap()).unwrap()["dependencies"].clone() };
    std::fs::write(app.join("damn.json"), r#"{"name": "app", "version": "1.0.0"}"#).unwrap();

    // The newest, or the version asked for.
    let (ok, said) = damn(&["add", "one"]);
    assert!(ok && said.contains("Added `one` 2.0.0 from the Damn registry"), "{}", said);
    let (ok, said) = damn(&["add", "one@^1", "--force"]);
    assert!(ok && said.contains("Added `one` 1.2.0 from the Damn registry"), "{}", said);

    // A package that got into the registry since.
    publish(&reg, "two", "two", &[("1.0.0", 2)]);
    publish(&reg, "three", "@scope/three", &[("3.0.0", 3)]);
    commit(&reg, "two and three");
    let (ok, said) = damn(&["add", "two"]);
    assert!(ok && said.contains("Added `two` 1.0.0 from the Damn registry"), "{}", said);
    let (ok, said) = damn(&["add", "@scope/three"]);
    assert!(ok && said.contains("Added `three` 3.0.0 from the Damn registry"), "{}", said);

    // One's own folder, which isn't npm's package of that name.
    std::fs::create_dir_all(root.join("my-lib")).unwrap();
    std::fs::write(root.join("my-lib/package.json"), r#"{"name":"my-lib","version":"1.0.0","license":"UNLICENSED","main":"index.js"}"#).unwrap();
    std::fs::write(root.join("my-lib/index.js"), "module.exports = (a, b) => a + b\n").unwrap();
    let (ok, said) = damn(&["add", "../my-lib", "--private"]);
    assert!(ok, "{}", said);
    assert_eq!(depends(), serde_json::json!({"one": "^1.2.0", "two": "^1.0.0", "three": "npm:@scope/three@3.0.0", "my-lib": "file:../my-lib"}));

    // Another computer: the same packages, and the versions damn.lock has.
    let (ok, said) = damn(&["install"]);
    assert!(ok && said.contains("`one` 1.2.0 is already there"), "{}", said);
    publish(&reg, "one", "one", &[("1.0.0", 10), ("1.2.0", 12), ("1.3.0", 13), ("2.0.0", 20)]);
    commit(&reg, "one 1.3.0");
    std::fs::remove_dir_all(app.join("damn_modules")).unwrap();
    let before = depends();
    let (ok, said) = damn(&["install"]);
    assert!(ok, "{}", said);
    assert_eq!(depends(), before);
    std::fs::write(app.join("app.dn"), "import \"#/one\" as one\nimport \"#/two\" as two\nimport \"#/three\" as three\nimport \"#/my-lib\" as myLib\n\nfunc main() {\n    print(one.value() + \" \" + two.value() + \" \" + three.value() + \" \" + myLib.myLib(2, 3))\n}\n").unwrap();
    let (_, said) = damn(&["run", "--target", "js", "app.dn"]);
    assert!(said.lines().any(|l| l == "12 2 3 5"), "{}", said);

    // A plain version the registry doesn't have is never npm's package instead.
    std::fs::write(app.join("damn.json"), r#"{"name": "app", "version": "1.0.0", "dependencies": {"ms": "^2.0.0"}}"#).unwrap();
    let (ok, said) = damn(&["install"]);
    assert!(!ok && said.contains("the Damn registry has no `ms`"), "{}", said);

    // Without the registry, the copy from last time does.
    std::fs::rename(&reg, root.join("gone")).unwrap();
    let (ok, said) = damn(&["add", "two", "--force"]);
    assert!(ok && said.contains("copy from last time") && said.contains("Added `two`"), "{}", said);
    let _ = std::fs::remove_dir_all(&root);
}
