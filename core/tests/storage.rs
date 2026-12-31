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
