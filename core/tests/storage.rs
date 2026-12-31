//! `storage` keeps its texts between runs, and the programs a computer runs
//! (Node, native, Dart) share one file in the app's data folder.

use std::path::Path;
use std::process::Command;

fn have(tool: &str) -> bool {
    Command::new(tool).arg("--version").output().is_ok()
}

fn visit(target: &str, data: &Path) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = Command::new(env!("CARGO_BIN_EXE_elysium"))
        .args(["run", "--target", target])
        .arg(root.join("tests/storage/visits.dn"))
        .env("ELYSIUM_DATA_DIR", data)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn storage_survives_a_restart_and_is_shared_by_the_targets() {
    let data = std::env::temp_dir().join(format!("ely-storage-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let mut targets = vec![];
    if have("node") {
        targets.push("js");
    }
    if have("cargo") {
        targets.push("native");
    }
    if have("dart") {
        targets.push("dart");
    }
    let mut n = 0;
    for t in &targets {
        for _ in 0..2 {
            n += 1;
            assert_eq!(visit(t, &data), format!("visit {}", n), "on {}", t);
        }
    }
    if n > 0 {
        let kept = std::fs::read_to_string(data.join("storage.json")).unwrap();
        assert!(kept.contains("\"visits\"") && kept.contains(&format!("\"{}\"", n)), "{}", kept);
    }
    let _ = std::fs::remove_dir_all(&data);
}

/// What an app kept while the language was called Elysium is still there: read
/// from the old folder until the app keeps something, then from the new one,
/// which every target shares.
#[cfg(not(windows))]
#[test]
fn what_was_kept_before_the_rename_is_found() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let home = std::env::temp_dir().join(format!("ely-storage-old-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let base = if cfg!(target_os = "macos") { home.join("Library/Application Support") } else { home.join(".local/share") };
    std::fs::create_dir_all(base.join("Elysium/visits")).unwrap();
    std::fs::write(base.join("Elysium/visits/storage.json"), "{\"visits\": \"7\"}").unwrap();
    // Built with this computer's own home, then run with that one.
    let n = 7;
    for (target, tool, file) in [("native", "cargo", "visits"), ("js", "node", "visits.js"), ("dart", "dart", "dart")] {
        if !have(tool) {
            continue;
        }
        let made = home.join(file);
        let b = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", target]).arg(root.join("tests/storage/visits.dn")).arg("-o").arg(&made).output().unwrap();
        assert!(b.status.success(), "{}", String::from_utf8_lossy(&b.stderr));
        // Each target finds the old file by itself.
        let _ = std::fs::remove_dir_all(base.join("Damn"));
        for kept in [n + 1, n + 2] {
            let mut run = match target {
                "native" => Command::new(&made),
                "js" => Command::new("node"),
                _ => Command::new("dart"),
            };
            if target != "native" {
                // (A Dart build is a folder.)
                run.arg(if target == "dart" { made.join("main.dart") } else { made.clone() });
            }
            let out = run.env("HOME", &home).env_remove("XDG_DATA_HOME").env_remove("ELYSIUM_DATA_DIR").env_remove("DAMN_DATA_DIR").env("ELYSIUM_APP", "visits").output().unwrap();
            assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), format!("visit {}", kept), "on {}: {}", target, String::from_utf8_lossy(&out.stderr));
        }
        assert!(std::fs::read_to_string(base.join("Damn/visits/storage.json")).unwrap().contains("\"9\""), "{}", target);
        assert!(std::fs::read_to_string(base.join("Elysium/visits/storage.json")).unwrap().contains("\"7\""));
    }
    let _ = std::fs::remove_dir_all(&home);
}

/// A built program (not one `damn run` starts, which passes settings on
/// itself) reads `DAMN_DATA_DIR`, the language's name for `ELYSIUM_DATA_DIR`.
#[test]
fn built_programs_read_settings_by_damns_name() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = std::env::temp_dir().join(format!("ely-damn-env-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let data = dir.join("data");
    let source = root.join("tests/storage/visits.dn");
    let build = |target: &str, out: &Path| {
        let b = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", target]).arg(&source).arg("-o").arg(out).output().unwrap();
        assert!(b.status.success(), "{}", String::from_utf8_lossy(&b.stderr));
    };
    let run = |program: &str, args: &[&Path]| {
        let out = Command::new(program).args(args).env_remove("ELYSIUM_DATA_DIR").env("DAMN_DATA_DIR", &data).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    let mut n = 0;
    if have("cargo") {
        let exe = dir.join("visits");
        build("native", &exe);
        n += 1;
        assert_eq!(run(exe.to_str().unwrap(), &[]), format!("visit {}", n), "native");
    }
    if have("node") {
        let js = dir.join("visits.js");
        build("js", &js);
        n += 1;
        assert_eq!(run("node", &[&js]), format!("visit {}", n), "js");
    }
    if have("dart") {
        let out = dir.join("dart");
        build("dart", &out);
        n += 1;
        assert_eq!(run("dart", &[Path::new("run"), &out.join("main.dart")]), format!("visit {}", n), "dart");
    }
    if n > 0 {
        assert!(data.join("storage.json").is_file());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `storage.session` (this run's alone, where there's no browser tab), and
/// the app going to the background and back, simulated.
#[test]
fn a_session_and_an_app_away() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for target in ["js", "native", "dart"] {
        if !have(match target { "js" => "node", "native" => "cargo", _ => "dart" }) {
            continue;
        }
        let data = std::env::temp_dir().join(format!("ely-session-{}-{}", target, std::process::id()));
        let out = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["run", "--target", target]).arg(root.join("tests/storage/session.dn")).env("ELYSIUM_DATA_DIR", &data).output().unwrap();
        let _ = std::fs::remove_dir_all(&data);
        let said = String::from_utf8_lossy(&out.stdout).split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(said, "2 9 gone [\"step\"] false true 0 false 1 1", "on {}: {}", target, String::from_utf8_lossy(&out.stderr));
    }
}
