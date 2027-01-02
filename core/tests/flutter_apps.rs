//! Phase 7: example apps build into Flutter projects that pass `flutter
//! analyze` and the widget tests in `tests/flutter/<app>_*test.dart`
//! (tapping, typing, and time travel). Skipped (with a note) where Flutter
//! isn't installed.

mod common;
use common::at_once;
use std::path::Path;
use std::process::Command;

fn flutter(dir: &Path, args: &[&str]) -> (bool, String) {
    let out = Command::new("flutter").args(args).current_dir(dir).output().expect("flutter runs");
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    (out.status.success(), text)
}

/// Phase 7b: the changes a recording build prints, kept the way
/// `damn run --record` keeps them, make a file that a test replays.
fn record_and_replay(dir: &Path) -> Result<(), String> {
    let (ok, text) = flutter(dir, &["test", "--dart-define=ELYSIUM_RECORD=true", "test/todo_app_record_test.dart"]);
    if !ok {
        return Err(text);
    }
    let mut session = damn::driver::record::Session::default();
    for line in text.lines() {
        session.line(line);
    }
    if session.len() != 3 {
        return Err(format!("recorded {} changes, not 3:\n{}\n{}", session.len(), session.json(), text));
    }
    let file = dir.join("session.json");
    std::fs::write(&file, session.json()).unwrap();
    let define = format!("--dart-define=ELYSIUM_SESSION={}", file.display());
    let (ok, text) = flutter(dir, &["test", &define, "test/todo_app_session_file_test.dart"]);
    if !ok || !text.contains("All tests passed") {
        return Err(text);
    }
    Ok(())
}

#[test]
fn example_apps_pass_analyze_and_widget_tests() {
    if Command::new("flutter").arg("--version").output().is_err() {
        eprintln!("flutter isn't installed; skipping the Flutter app test");
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("ely-flutter-test-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap();
    let mut failures = Vec::new();
    // `shop` has a core module (decision 24): its build hook compiles Rust.
    let apps = [("todo_app", "todo_app.dnx"), ("counter", "counter.dnx"), ("shop", "shop/app.dnx"), ("paddle", "game/paddle.dn"), ("rocket", "game/rocket.dn"), ("fingers", "game/fingers.dn"), ("menu", "game/menu.dnx"), ("cubes", "game3d/cubes.dn"), ("arm", "game3d/arm.dn"), ("lights", "game3d/lights.dn"), ("lamp", "game3d/lamp.dn"), ("morph", "game3d/morph.dn"), ("roof", "game3d/roof.dn"), ("movie", "game/movie.dn"), ("starminer", "starminer/starminer.dn"), ("sprites", "sprites/sprites.dn"), ("lazy_panel", "../tests/screens/lazy_panel.dnx"), ("long_list", "../tests/screens/long_list.dnx"), ("kept_note", "kept_note.dnx"), ("children", "../tests/screens/children.dnx"), ("theme", "theme.dnx"), ("themed_menu", "game/themed_menu.dnx"), ("game_view", "game_view.dnx"), ("layout", "layout.dnx"), ("name_entry", "game/name_entry.dnx"), ("told_errors", "../tests/screens/told_errors.dnx"), ("captured", "../tests/screens/captured.dnx"), ("live_room", "live_room.dnx"), ("away", "../tests/screens/away.dnx"), ("engine_sound", "game/engine_sound.dn"), ("dialog", "game/dialog.dnx"), ("teams", "sprites/teams.dnx"), ("pinch", "../tests/screens/pinch.dnx"), ("frame_fails", "../tests/screens/frame_fails.dnx"), ("lines", "game3d/lines.dn"), ("cards3d", "game3d/cards.dn")];
    // Each app is a project of its own, built and tested by its own processes, so several go at once.
    let failed = at_once(&apps, 4, |&(app, source)| -> Vec<String> {
        let mut failed_here: Vec<String> = Vec::new();
        let dir = work.join(app);
        let build = Command::new(env!("CARGO_BIN_EXE_elysium"))
            .args(["build", "--target", "flutter"])
            .arg(root.join("examples").join(source))
            .arg("-o")
            .arg(&dir)
            .output()
            .unwrap();
        if !build.status.success() {
            failed_here.push(format!("{}: build failed\n{}", app, String::from_utf8_lossy(&build.stderr)));
            return failed_here;
        }
        std::fs::create_dir_all(dir.join("test")).unwrap();
        for entry in std::fs::read_dir(root.join("tests/flutter")).unwrap() {
            let path = entry.unwrap().path();
            let file = path.file_name().unwrap().to_string_lossy().to_string();
            if file.starts_with(&format!("{}_", app)) {
                std::fs::copy(&path, dir.join("test").join(&file)).unwrap();
            }
        }
        let (ok, text) = flutter(&dir, &["pub", "get", "--offline"]);
        if !ok {
            let (ok2, text2) = flutter(&dir, &["pub", "get"]);
            if !ok2 {
                failed_here.push(format!("{}: pub get failed\n{}\n{}", app, text, text2));
                return failed_here;
            }
        }
        let (_, text) = flutter(&dir, &["analyze"]);
        if !text.contains("No issues found") {
            failed_here.push(format!("{}: flutter analyze\n{}", app, text));
        }
        let (ok, text) = flutter(&dir, &["test"]);
        if !ok {
            failed_here.push(format!("{}: flutter test\n{}", app, text));
        }
        if app == "todo_app" {
            if let Err(e) = record_and_replay(&dir) {
                failed_here.push(format!("todo_app: --record\n{}", e));
            }
        }
            failed_here
    });
    failures.extend(failed.into_iter().flatten());
    let _ = std::fs::remove_dir_all(&work);
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// A game that reads controllers starts Flutter's binding before the
/// gamepads plugin listens: the app's main() makes the controllers first,
/// and the plugin asserted there, leaving a white screen (on iOS and Android).
#[test]
fn a_game_with_controllers_starts_flutter_first() {
    if Command::new("flutter").arg("--version").output().is_err() {
        eprintln!("flutter isn't installed; skipping the controllers test");
        return;
    }
    let work = std::env::temp_dir().join(format!("ely-flutter-pads-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();
    let src = work.join("pads.dn");
    std::fs::write(&src, "func main() {\n    input.bind(\"jump\", [\"Space\", \"pad:A\"])\n    game.run(\"Pads\", 320, 240, (dt) -> {\n        game.clear(if input.down(\"jump\") { \"#ff2d6f\" } else { \"#111111\" })\n    })\n}\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "flutter"]).arg(&src).arg("-o").arg(work.join("app")).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let pads = std::fs::read_to_string(work.join("app/lib/elysium_pads.dart")).unwrap();
    let binding = pads.find("WidgetsFlutterBinding.ensureInitialized()").expect("the binding is started");
    let listen = pads.find("Gamepads.list()").unwrap();
    assert!(binding < listen, "the binding starts before the plugin listens");
    // Android's window hands the controllers to the plugin, which reads
    // nothing without it (issue 22: every stick stayed at 0). A window
    // someone has changed stays theirs.
    let window = work.join("app/android/app/src/main/kotlin/com/example/pads/MainActivity.kt");
    let kotlin = std::fs::read_to_string(&window).unwrap();
    assert!(kotlin.starts_with("package com.example.pads\n") && kotlin.contains("class MainActivity : FlutterActivity(), GamepadsCompatibleActivity"), "{kotlin}");
    std::fs::write(&window, "package com.example.pads\n\nclass MainActivity : FlutterActivity() { /* mine */ }\n").unwrap();
    let again = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "flutter"]).arg(&src).arg("-o").arg(work.join("app")).output().unwrap();
    assert!(again.status.success());
    assert!(std::fs::read_to_string(&window).unwrap().contains("mine"));
    assert!(String::from_utf8_lossy(&again.stderr).contains("GamepadsCompatibleActivity"), "it says what to add");
    // The sticks, as Android's plugin tells of them: -1 to 1, down and right positive.
    std::fs::create_dir_all(work.join("app/test")).unwrap();
    std::fs::write(work.join("app/test/pads_test.dart"), include_str!("flutter/pads.dart")).unwrap();
    let (ok, text) = flutter(&work.join("app"), &["test", "test/pads_test.dart"]);
    assert!(ok, "{text}");
    let _ = std::fs::remove_dir_all(&work);
}
