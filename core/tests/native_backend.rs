//! Phase 8 (decision 23): the native backend (Damn → Rust → cargo) runs
//! every example with the same output and exit code as the JavaScript
//! backend. It uses `tests/js_expected/<name>.out`, unless
//! `tests/native_expected/<name>.out` exists (for examples whose output
//! names the target). Its specs pass too.
//! Skipped (with a note) where cargo isn't installed.

mod common;
use common::at_once;
use std::path::Path;
use std::process::Command;

fn have_cargo() -> bool {
    Command::new("cargo").arg("--version").output().is_ok()
}

#[test]
fn examples_run_natively_with_the_same_output() {
    if !have_cargo() {
        eprintln!("cargo isn't installed; skipping the native backend test");
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let expected_dir = root.join("tests/js_expected");
    let work = std::env::temp_dir().join(format!("ely-native-test-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap();
    let mut files: Vec<_> = std::fs::read_dir(&expected_dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().map_or(false, |e| e == "out"))
        .collect();
    files.sort();
    assert!(!files.is_empty());
    // Several at once: each builds in one of the build folders ELYSIUM_NATIVE_BUILDS allows.
    let failures: Vec<String> = at_once(&files, 4, |out_file| -> Option<String> {
        let name = out_file.file_stem().unwrap().to_string_lossy().to_string();
        // An app may be written with tags (`.elyx`).
        let example = root.join("examples").join(format!("{}.dn", name));
        let example = if example.exists() { example } else { example.with_extension("dnx") };
        // A UI app on the desktop opens a window (decision 27); the Flutter
        // tests check those.
        let source = std::fs::read_to_string(&example).unwrap_or_default();
        if source.lines().any(|l| l.starts_with("component ")) {
            return None;
        }
        let own = root.join("tests/native_expected").join(format!("{}.out", name));
        let expected = std::fs::read_to_string(if own.exists() { &own } else { &out_file }).unwrap();
        let expected_code: i32 = std::fs::read_to_string(expected_dir.join(format!("{}.exit", name)))
            .map(|s| s.trim().parse().unwrap())
            .unwrap_or(0);
        // A folder of its own: an example may write files, and several run at once.
        let own_work = work.join(&name);
        std::fs::create_dir_all(&own_work).unwrap();
        let run = Command::new(env!("CARGO_BIN_EXE_elysium"))
            .args(["run", "--target", "native"])
            .arg(&example)
            .current_dir(&own_work)
            .output()
            .expect("run elysium");
        let stdout = String::from_utf8_lossy(&run.stdout);
        let code = run.status.code().unwrap_or(-1);
        if stdout.trim_end() != expected.trim_end() || code != expected_code {
            return Some(format!(
                "{}: exit {} (expected {})\n--- got\n{}\n--- expected\n{}\n--- stderr\n{}",
                name,
                code,
                expected_code,
                stdout,
                expected,
                String::from_utf8_lossy(&run.stderr)
            ));
        }
        None
        })
    .into_iter()
    .flatten()
    .collect();
    let _ = std::fs::remove_dir_all(&work);
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

#[test]
fn specs_pass_natively() {
    if !have_cargo() {
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for name in ["spec_example", "spec_simple", "spec_keywords", "import_as_spec", "todo_question", "todo_app"] {
        let run = Command::new(env!("CARGO_BIN_EXE_elysium"))
            .args(["test", "--target", "native"])
            .arg({
                let e = root.join("examples").join(format!("{}.dn", name));
                if e.exists() { e } else { e.with_extension("dnx") }
            })
            .output()
            .expect("run damn test");
        let out = String::from_utf8_lossy(&run.stdout);
        assert!(run.status.success() && out.contains("ALL TESTS PASSED"), "{}:\n{}\n{}", name, out, String::from_utf8_lossy(&run.stderr));
    }
}

/// Decision 24: a core module built as a library is called from Dart
/// through dart:ffi, with floats, lists, text and errors crossing.
#[test]
fn core_module_is_called_from_dart() {
    if !have_cargo() || Command::new("dart").arg("--version").output().is_err() {
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("ely-core-lib-{}", std::process::id()));
    let build = Command::new(env!("CARGO_BIN_EXE_elysium"))
        .args(["build", "--target", "lib"])
        .arg(root.join("examples/shop/pricing.dn"))
        .arg("-o")
        .arg(&work)
        .output()
        .unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    std::fs::write(
        work.join("main.dart"),
        "import 'core_pricing.dart' as pricing;\n\
         void main() {\n\
           print(pricing.call('total', [[4.99, 9.98], 10]));\n\
           print(pricing.call('slug', ['Arion HUD Pro!']));\n\
           try { pricing.call('unused', []); } catch (e) { print('error: $e'); }\n\
         }\n",
    )
    .unwrap();
    let run = Command::new("dart").args(["run", "main.dart"]).current_dir(&work).output().unwrap();
    let out = String::from_utf8_lossy(&run.stdout).to_string();
    let _ = std::fs::remove_dir_all(&work);
    assert_eq!(out, "16.47\narion-hud-pro\nerror: this core module has no function `unused`\n", "{}", String::from_utf8_lossy(&run.stderr));
}

/// Only data crosses into a core module: a class in a signature is an error.
#[test]
fn core_module_signatures_carry_only_data() {
    let dir = std::env::temp_dir().join(format!("ely-core-bad-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("bad.dn");
    std::fs::write(&file, "class Cart {\n    let total: Float\n}\n\nfunc price(c: Cart) -> Float {\n    c.total\n}\n").unwrap();
    let build = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "lib"]).arg(&file).output().unwrap();
    let err = String::from_utf8_lossy(&build.stderr).to_string();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!build.status.success());
    assert!(err.contains("`price` is called from the app, so only data can cross") && err.contains("`Cart`"), "{}", err);
}

/// Decision 24: the same core module, as WebAssembly, called from JavaScript
/// (Node here; the browser loads it the same way). Skipped when the
/// wasm32 Rust target or Node isn't installed.
#[test]
fn core_module_runs_as_wasm() {
    let targets = Command::new("rustup").args(["target", "list", "--installed"]).output();
    let has_wasm = targets.map(|o| String::from_utf8_lossy(&o.stdout).contains("wasm32-unknown-unknown")).unwrap_or(false);
    if !has_wasm || Command::new("node").arg("--version").output().is_err() {
        eprintln!("wasm32-unknown-unknown or node isn't installed; skipping the wasm test");
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("ely-core-wasm-{}", std::process::id()));
    let build = Command::new(env!("CARGO_BIN_EXE_elysium"))
        .args(["build", "--target", "wasm32"])
        .arg(root.join("examples/shop/pricing.dn"))
        .arg("-o")
        .arg(&work)
        .output()
        .unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    std::fs::write(
        work.join("t.mjs"),
        "import { readFileSync } from 'node:fs';\n\
         import { load, total, slug, call } from './pricing.js';\n\
         await load(readFileSync(new URL('./pricing.wasm', import.meta.url)));\n\
         console.log(total([4.99, 9.98], 10));\n\
         console.log(slug('Arion HUD Pro!'));\n\
         try { call('unused', []); } catch (e) { console.log('error: ' + e.message); }\n",
    )
    .unwrap();
    let run = Command::new("node").arg("t.mjs").current_dir(&work).output().unwrap();
    let out = String::from_utf8_lossy(&run.stdout).to_string();
    let _ = std::fs::remove_dir_all(&work);
    assert_eq!(out, "16.47\narion-hud-pro\nerror: this core module has no function `unused`\n", "{}", String::from_utf8_lossy(&run.stderr));
}

/// Phase 10: a game built natively draws with the GPU. `ELYSIUM_GAME_CAPTURE`
/// runs 45 frames with no window and saves the last; the pixels must show the
/// ball where 0.75 s of flight puts it, the paddle, and the background.
/// Skipped (with a note) where there's no GPU.
#[test]
fn game_draws_on_the_gpu() {
    let Some(px) = capture("game/paddle", 45, 480, 640) else { return };
    assert_eq!(px(375, 380), (0xf5, 0xb0, 0x41), "the ball");
    assert_eq!(px(240, 597), (0xe8, 0xe6, 0xf0), "the paddle");
    assert_eq!(px(20, 300), (0x14, 0x16, 0x1f), "the background");
}

/// game.font: the title in a font of its own, centred by game.textWidth
/// (where this computer has Georgia, narrower than monospace would be).
#[test]
fn game_text_takes_a_font_and_measures_in_it() {
    let Some(px) = capture("game/fonts", 5, 480, 200) else { return };
    let xs: Vec<usize> = (40..95).flat_map(|y| (0..480).map(move |x| (x, y))).filter(|&(x, y)| {
        let (r, _, b) = px(x, y);
        r > 150 && b < 120
    }).map(|(x, _)| x).collect();
    let (lo, hi) = (*xs.iter().min().unwrap(), *xs.iter().max().unwrap());
    assert!(((lo + hi) as f32 / 2.0 - 240.0).abs() <= 3.0, "centred: {}..{}", lo, hi);
    if std::path::Path::new("/System/Library/Fonts/Supplemental/Georgia Bold.ttf").exists() {
        assert!(hi - lo < 9 * 24 - 8, "Georgia is narrower than 9 monospace letters: {}", hi - lo);
    }
    assert_eq!(px(14, 167), (0xe8, 0xe6, 0xf0), "the default font, after game.font(\"\")");
}

/// game.snapshot: the frame, once drawn, as a PNG the game saves (read
/// back here: the background in a corner, the circle in the middle).
#[test]
fn a_game_hands_over_a_picture_of_its_frame() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("ely-snapshot-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap();
    let exe = work.join(if cfg!(windows) { "game.exe" } else { "game" });
    let build = Command::new(env!("CARGO_BIN_EXE_elysium")).arg("build").arg(root.join("examples/game/snapshot.dn")).arg("-o").arg(&exe).output().unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let run = Command::new(&exe).current_dir(&work).env("ELYSIUM_GAME_CAPTURE", work.join("shot.bmp")).env("ELYSIUM_GAME_FRAMES", "3").output().unwrap();
    let err = String::from_utf8_lossy(&run.stderr).to_string();
    if err.contains("no GPU") || err.contains("no device") {
        eprintln!("no GPU here; skipping the snapshot test");
        let _ = std::fs::remove_dir_all(&work);
        return;
    }
    assert!(run.status.success(), "{}", err);
    let png = std::fs::read(work.join("snapshot.png")).unwrap();
    let _ = std::fs::remove_dir_all(&work);
    assert!(String::from_utf8_lossy(&run.stdout).starts_with(&format!("a PNG of {} bytes", png.len())));
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let (w, h) = (u32::from_be_bytes(png[16..20].try_into().unwrap()), u32::from_be_bytes(png[20..24].try_into().unwrap()));
    assert_eq!((w, h), (240, 160));
}

/// `theme { ... }` in a game: `game.ui` views take its roles (a Card the
/// surface, a Button the primary or its `variant`), its radius rounds their
/// corners, and the game's own drawing names roles.
#[test]
fn a_game_draws_with_its_theme() {
    let Some(px) = capture_with("game/themed_menu", 3, 400, 300, &[("ELYSIUM_APPEARANCE", "light")]) else { return };
    assert_eq!(px(360, 40), (0x1f, 0x3a, 0x5f), "game.rect with the primary role");
    assert_eq!(px(100, 80), (0x1f, 0x3a, 0x5f), "a Button in primary");
    assert_eq!(px(100, 124), (0xc8, 0x55, 0x3d), "a danger Button");
    assert_eq!(px(300, 140), (0xff, 0xff, 0xff), "the Card in surface");
    assert_eq!(px(21, 21), (0xf7, 0xf7, 0xf5), "the Card's corner, rounded");
}

/// A `game.ui` dialog centred by `justify` and `align`, its padding by side,
/// with a soft shadow written as text ("0 8 24 #000000/60").
#[test]
fn a_games_dialog_is_centred_over_its_shadow() {
    let Some(px) = capture("game/dialog", 3, 400, 300) else { return };
    assert_eq!(px(110, 150), (0xff, 0xff, 0xff), "the dialog");
    assert_eq!(px(20, 20), (0xff, 0xd1, 0x66), "the game away from it");
    let reds = [203, 211, 219].map(|y| px(200, y).0);
    assert!(reds[0] < reds[1] && reds[1] < reds[2] && reds[2] < 255, "the shadow fades out as it goes down: {reds:?}");
    assert_eq!(px(200, 230).0, 255, "past the shadow");
}

/// The puppy cursor showcase builds natively and draws its desktop: the
/// files, the ball and the tray with the current mood lit. (The puppy
/// itself is the system's cursor, so it isn't in the frame.)
#[test]
fn the_puppy_cursor_showcase_draws() {
    let Some(px) = capture("puppy/puppy", 4, 720, 480) else { return };
    assert_eq!(px(70, 110), (0xff, 0xff, 0xff), "bone.txt's page");
    assert_eq!(px(600, 110), (0x7f, 0xb2, 0xe5), "the treats folder");
    assert_eq!(px(470, 298), (0xc8, 0xe0, 0x3c), "the tennis ball");
    assert_eq!(px(10, 400), (0xff, 0xe9, 0xb8), "the lit mood in the tray");
}

/// `"surface/50"`: a theme role (or a colour) at half opacity, blended
/// over what's under it.
#[test]
fn a_game_draws_see_through_roles() {
    let Some(px) = capture("game/glass", 3, 300, 200) else { return };
    let near = |a: (u8, u8, u8), b: (u8, u8, u8)| (a.0 as i32 - b.0 as i32).abs() <= 2 && (a.1 as i32 - b.1 as i32).abs() <= 2 && (a.2 as i32 - b.2 as i32).abs() <= 2;
    assert!(near(px(100, 50), (137, 138, 143)), "surface/50 over the background: {:?}", px(100, 50));
    assert!(near(px(100, 130), (79, 17, 23)), "#ff0000/25: {:?}", px(100, 130));
    assert_eq!(px(220, 140), (0x1f, 0x3a, 0x5f), "the role, solid");
}

/// `game.image` draws a picture from the `assets` folder beside the
/// program (copied beside the build), scaled with crisp pixels and with
/// its clear pixels showing what's behind.
#[test]
fn game_draws_pictures() {
    let Some(px) = capture("game/rocket", 30, 360, 540) else { return };
    // The rocket is 16×16, drawn 64×64 at (148, 456).
    let at = |col: usize, row: usize| px(148 + col * 4 + 2, 456 + row * 4 + 2);
    assert_eq!(at(7, 5), (0x3a, 0x86, 0xff), "the window");
    assert_eq!(at(2, 11), (0xe5, 0x39, 0x35), "a fin");
    assert_eq!(at(0, 0), (0x0b, 0x0d, 0x17), "a clear corner");
    assert_eq!(px(50, 110), (0x8a, 0x87, 0x99), "a rock");
}

#[test]
fn game_plays_videos() {
    // examples/game/movie.dn: red for a second, then blue, at 80,60 160×120,
    // with a bar below that turns green when it ends. Frames are 1/60 s.
    let video = |frames| capture("game/movie", frames, 320, 240).map(|px| (px(160, 120), px(82, 194)));
    let Some((red, bar)) = video(30) else { return };
    // Decoders round differently by a step or two (0xfe here, 0xff on Windows).
    let near = |(r, g, b): (u8, u8, u8), (wr, wg, wb): (u8, u8, u8)| r.abs_diff(wr) <= 2 && g.abs_diff(wg) <= 2 && b.abs_diff(wb) <= 2;
    assert!(near(red, (0xfe, 0x00, 0x00)), "half a second in: {:?}", red);
    assert_eq!(bar, (0xff, 0xff, 0xff), "still playing");
    let (blue, _) = video(90).unwrap();
    assert!(near(blue, (0x00, 0x00, 0xff)), "a second and a half in: {:?}", blue);
    let (last, bar) = video(150).unwrap();
    assert!(near(last, (0x00, 0x00, 0xff)), "the last picture stays: {:?}", last);
    assert_eq!(bar, (0x43, 0xa0, 0x47), "done");
}

#[test]
fn star_miner_plays_its_intro_then_the_first_field() {
    // The Phase 12 game: the intro video, then field 1 once it ends (4 s).
    let Some(px) = capture("starminer/starminer", 60, 360, 510) else { return };
    let (r, g, b) = px(180, 270);
    assert!((r, g, b) != (0x0b, 0x0d, 0x17), "the intro video is drawn");
    let px = capture("starminer/starminer", 300, 360, 510).unwrap();
    assert_eq!(px(195, 285), (0xf5, 0xb0, 0x41), "the ship at the start");
    // Crystal 47 of field 1: column 11, row 3.
    assert_eq!(px(345, 165), (0x5c, 0xe1, 0xe6), "a crystal");
}

/// Decision 35: 3D shapes go through the camera with a depth buffer, lit,
/// and 2D drawing goes on top.
#[test]
fn a_3d_scene_draws_with_depth_and_a_hud() {
    if !have_cargo() {
        return;
    }
    let Some(px) = capture("game3d/cubes", 1, 640, 400) else { return };
    let (r, g, b) = px(20, 60);
    assert!(b > 200 && r < 180, "sky {:?}", (r, g, b));
    let (r, g, b) = px(320, 180);
    assert!(r > 120 && g < 70 && b < 70, "the cube {:?}", (r, g, b));
    let (r, g, b) = px(320, 250);
    assert!(g > 110 && r < 110 && b < 90, "the ground {:?}", (r, g, b));
    let (r, g, b) = px(392, 195);
    assert!(r > 150 && g > 130 && b < 90, "the ball {:?}", (r, g, b));
    // The pyramid, a model from assets/pyramid.obj, behind the ball.
    let (r, g, b) = px(412, 160);
    assert!(b > 120 && r > 60 && g < 100, "the pyramid {:?}", (r, g, b));
    let (r, g, b) = px(20, 10);
    assert!(r < 100 && g < 110 && b < 130, "the bar on top {:?}", (r, g, b));
    // The lit top of the cube is brighter than its side.
    assert!(px(320, 145).0 > px(320, 200).0, "{:?} {:?}", px(320, 145), px(320, 200));
    // The crate wears assets/crate.png: light wood inside a dark border.
    let (r, g, b) = px(228, 190);
    assert!(r > 130 && g > 95 && b < 100 && r > b + 50, "the crate's wood {:?}", (r, g, b));
    let (r, g, b) = px(258, 195);
    assert!(r < 90 && g < 70 && b < 60, "the crate's border {:?}", (r, g, b));
    // The ball is lit smoothly, corner by corner: bright towards the light,
    // dark below, with no step between neighbouring pixels down its middle.
    let column: Vec<i32> = (180..218).step_by(2).map(|y| px(392, y).0 as i32).collect();
    assert!(column[0] - column[column.len() - 1] > 80, "{:?}", column);
    assert!(column.windows(2).all(|w| (w[0] - w[1]).abs() < 25), "steps on the ball {:?}", column);
    // The tree is glTF (assets/tree.glb): bark and leaves in their own
    // colours, and a sign turned by its node, with the picture inside the file.
    let (r, g, b) = px(125, 150);
    assert!(g > 100 && r < 60 && b < 80, "the tree's leaves {:?}", (r, g, b));
    // The bark is brown, in the shade of the leaves (the sun's shadows fall
    // on every surface).
    let (r, g, b) = px(133, 200);
    assert!(r > 30 && r < 110 && g < r && b < g, "the tree's bark {:?}", (r, g, b));
    let (r, g, b) = px(150, 225);
    assert!(b > 130 && r < 60 && g < 100, "the sign's blue {:?}", (r, g, b));
    let (r, g, b) = px(140, 226);
    assert!(r > 150 && g > 150 && b > 150, "the sign's white {:?}", (r, g, b));
    // game.shadows(true): the cube's shadow on the ground, in the ground's
    // own green lit only by the ambient light; open ground stays lit.
    let (sr, sg, sb) = px(280, 220);
    let (gr, gg, gb) = px(450, 250);
    assert!(gg > 110 && sg > 35 && (sg as u32) < gg as u32 * 3 / 5 && sg > sr && sg > sb, "the shadow {:?}, the ground {:?}", (sr, sg, sb), (gr, gg, gb));
}

/// `game.line3d` (examples/game3d/lines.dn): a cube's edges in their own
/// colour, a line the cube hides where it's in front of it, and dashes.
#[test]
fn a_game_draws_lines_in_3d() {
    let Some(px) = capture("game3d/lines", 2, 480, 320) else { return };
    assert_eq!(px(240, 117), (0xff, 0xbe, 0x0b), "the cube's top edge");
    assert_eq!(px(100, 122), (0xff, 0, 0), "the line behind the cube, beside it");
    assert!(px(240, 122).2 > 120, "the cube hides it: {:?}", px(240, 122));
    assert_eq!(px(145, 256), (0x16, 0xa3, 0x4a), "a dash");
    assert!(px(173, 256).0 > 150, "the ground between two dashes: {:?}", px(173, 256));
}

/// game.rotate, game.translate, game.scaleBy, game.push/pop and game.mesh
/// (examples/game3d/roof.dn): a gable roof of two tilted boxes, triangles
/// for its gable ends, and a chimney a stretched cube.
#[test]
fn shapes_turn_and_meshes_draw() {
    if !have_cargo() {
        return;
    }
    let Some(px) = capture("game3d/roof", 2, 640, 400) else { return };
    let (r, g, b) = px(330, 160);
    assert!(r > 120 && g < 90 && b < 80, "the near slope {:?}", (r, g, b));
    let (r, g, b) = px(275, 185);
    assert!(r > 140 && g > 120 && b < 90, "the gable, a mesh {:?}", (r, g, b));
    let (r, g, b) = px(368, 140);
    assert!(r < 110 && g < 100 && b < 90, "the stretched chimney {:?}", (r, g, b));
    // Over the ridge, the sky: the slopes meet there, tilted.
    let (r, g, b) = px(320, 110);
    assert!(b > 200 && r < 190, "over the ridge {:?}", (r, g, b));
    // The lit front wall is brighter than the side turned from the light.
    assert!(px(290, 240).0 > px(380, 240).0 + 30, "{:?} {:?}", px(290, 240), px(380, 240));
}

/// game.preload and game.loaded (examples/game3d/loaded.dn): a model and a
/// picture of the assets are ready, a missing model isn't.
#[test]
fn models_and_pictures_say_when_they_have_loaded() {
    if !have_cargo() {
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("ely-loaded-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap();
    let exe = work.join(if cfg!(windows) { "loaded.exe" } else { "loaded" });
    let build = Command::new(env!("CARGO_BIN_EXE_elysium")).arg("build").arg(root.join("examples/game3d/loaded.dn")).arg("-o").arg(&exe).output().unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let run = Command::new(&exe).current_dir(&work).output().unwrap();
    let _ = std::fs::remove_dir_all(&work);
    assert_eq!(String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n").trim(), "true\ntrue\nfalse", "{}", String::from_utf8_lossy(&run.stderr));
}

/// game.addLight: more lights besides game.light's, in colours. The
/// sphere's right side faces away from the main light (from the upper
/// left), so only the added warm light from the right can light it; its underside faces
/// neither, and stays near the ambient light.
#[test]
fn added_lights_light_the_faces_they_reach() {
    if !have_cargo() {
        return;
    }
    let Some(px) = capture("game3d/lights", 1, 640, 400) else { return };
    // In the added light's colour, a warm orange (#ffb060).
    let (r, g, b) = px(370, 200);
    assert!(r > 150 && g > 110 && b < 130 && r > b + 60, "the sphere's right side {:?}", (r, g, b));
    let (r, _, _) = px(320, 240);
    assert!(r < 110, "the sphere's underside {:?}", px(320, 240));
    // The main (white) light still lights the upper left, and casts the shadow.
    let (r, g, b) = px(285, 170);
    assert!(r > 180 && g > 180 && b > 180, "{:?}", (r, g, b));
    let (sr, _, _) = px(400, 240);
    assert!(sr < 60, "the shadow {:?}", px(400, 240));
}

/// game.lamp: lights at a point. The ground is bright, in the lamp's
/// colour, near each lamp, and stays dark (the dim moon) away from both;
/// the cube's shadow from the warm lamp falls behind it.
#[test]
fn lamps_light_what_is_near_them() {
    if !have_cargo() {
        return;
    }
    let Some(px) = capture("game3d/lamp", 1, 640, 400) else { return };
    let (r, g, b) = px(250, 215);
    assert!(r > 90 && r > b + 15 && g > b, "under the warm lamp {:?}", (r, g, b));
    let (r, _, b) = px(430, 190);
    assert!(b > 110 && b > r + 50, "under the blue lamp {:?}", (r, b));
    let (r, g, b) = px(320, 340);
    assert!(r < 60 && g < 60 && b < 75, "away from both {:?}", (r, g, b));
    // With shadows on, the cube hides the ground behind it from the warm
    // lamp (69 without shadows), but not the ground as far on the other side.
    let (r, _, _) = px(205, 195);
    assert!(r < 45, "behind the cube {:?}", px(205, 195));
    assert!(px(295, 195).0 > 80, "the other side {:?}", px(295, 195));
}

/// Morph targets (assets/morph.gltf): the left box is posed by "Stretch",
/// at rest, then tall at 1 s, then leaning right near 2 s; the right one
/// keeps its own weights (tall) all along.
#[test]
fn morph_targets_reshape_a_model() {
    if !have_cargo() {
        return;
    }
    let orange = |(r, g, b): (u8, u8, u8)| r > 140 && g > 60 && g < 120 && b < 60;
    let Some(rest) = capture("game3d/morph", 1, 480, 360) else { return };
    assert!(!orange(rest(185, 150)) && orange(rest(168, 185)) && orange(rest(300, 150)), "{:?} {:?} {:?}", rest(185, 150), rest(168, 185), rest(300, 150));
    let tall = capture("game3d/morph", 61, 480, 360).unwrap();
    assert!(orange(tall(185, 150)) && orange(tall(300, 150)), "{:?}", tall(185, 150));
    let lean = capture("game3d/morph", 115, 480, 360).unwrap();
    assert!(orange(lean(230, 180)) && !orange(lean(168, 185)) && !orange(lean(185, 150)), "{:?} {:?}", lean(230, 180), lean(168, 185));
}

/// An animated glTF model (assets/arm.glb, on three bones): game.pose
/// bends it as the animation runs, and each arm follows its own.
#[test]
fn animated_models_follow_their_bones() {
    if !have_cargo() {
        return;
    }
    let Some(start) = capture("game3d/arm", 1, 480, 360) else { return };
    let orange = |(r, g, b): (u8, u8, u8)| r > 130 && g > 60 && g < 110 && b < 40;
    let sky = |(r, g, b): (u8, u8, u8)| b > 220 && r < 170 && g > 190;
    // At the start the left arm stands straight.
    assert!(orange(start(185, 120)) && sky(start(130, 150)), "{:?} {:?}", start(185, 120), start(130, 150));
    // Half a second into "Wave" it bends left at the elbow and the wrist.
    let wave = capture("game3d/arm", 30, 480, 360).unwrap();
    assert!(orange(wave(130, 150)) && sky(wave(185, 120)), "{:?} {:?}", wave(130, 150), wave(185, 120));
    // The right arm plays "Nod" a quarter second late: by frame 60 it has
    // stepped forward, its face turned from the light.
    let nod = capture("game3d/arm", 60, 480, 360).unwrap();
    assert!((nod(300, 130).2 as i32) < start(300, 130).2 as i32 - 40, "{:?} {:?}", nod(300, 130), start(300, 130));
    assert_eq!(wave(300, 130), start(300, 130), "it hasn't moved yet");
}

/// examples/game3d/viewport.dn: game.viewport puts the 3D in the left
/// 320 x 320: the ground, far bigger than the view, stops at its edge, the
/// cube is in its middle (not the game's), and the 2D panel is beside it.
#[test]
fn three_d_goes_in_its_viewport() {
    let Some(px) = capture("game3d/viewport", 1, 480, 320) else { return };
    let back = (20, 22, 31);
    let ground = px(100, 280);
    assert!(ground.1 > ground.0 + 20 && ground.1 > ground.2 + 20, "the ground in the viewport: {:?}", ground);
    assert_eq!(px(330, 280), back, "nothing of the 3D right of the viewport");
    assert_eq!(px(470, 200), back, "nor further right");
    let cube = px(160, 145);
    assert!(cube.0 > cube.1 + 60, "the cube in the viewport's middle: {:?}", cube);
    assert_eq!(px(340, 30), (38, 70, 83), "the 2D panel");
}

#[test]
fn materials_repeat_pictures_and_shine() {
    let Some(px) = capture("game3d/materials", 1, 640, 400) else { return };
    // The tiles (one metre each, a 6 m floor) go light, dark, light across.
    let (a, b, c) = (px(100, 330), px(130, 330), px(160, 330));
    assert!(b.0 > a.0 + 30 && b.0 > c.0 + 30, "the tiles repeat across the floor: {:?} {:?} {:?}", a, b, c);
    assert!(px(230, 175).0 > 240 && px(230, 175).2 > 240, "the sun shines on the chrome: {:?}", px(230, 175));
    // Gold, beside the sun's highlight (which is white-gold).
    let gold = px(305, 190);
    assert!(gold.0 as i32 > gold.2 as i32 + 100 && gold.1 as i32 > gold.2 as i32 + 60, "gold: {:?}", gold);
    let spot = px(320, 175);
    assert!(spot.0 > 240 && spot.1 > 240, "the sun's highlight on the gold: {:?}", spot);
    let red = px(415, 175);
    assert!(red.0 > red.1 + 90, "red plastic: {:?}", red);
    // The bulb glows: its top, which no light faces, is as bright as its middle.
    let (top, mid) = (px(535, 152), px(535, 168));
    assert!(top.0 > 240 && top.2 > 150 && top.0 as i32 - mid.0 as i32 > -10, "the bulb glows: {:?} {:?}", top, mid);
}

#[test]
fn a_normal_map_gives_relief() {
    let Some(px) = capture("game3d/relief", 1, 640, 400) else { return };
    // The flat tiles are one shade (and the grout); the bumpy ones' edges
    // facing the low sun on the left are bright, the others dark.
    let flat: Vec<u8> = (40..200).step_by(4).map(|x| px(x, 290).0).collect();
    let bumpy: Vec<u8> = (440..600).step_by(4).map(|x| px(x, 290).0).collect();
    assert!(flat.iter().max().unwrap() < &160, "flat tiles: {:?}", flat);
    assert!(bumpy.iter().max().unwrap() > &190 && bumpy.iter().min().unwrap() < &65, "bevelled tiles: {:?}", bumpy);
}

/// Build `examples/<name>.ely`, run `frames` frames offscreen, and
/// give the frame's pixels as (red, green, blue). None without a GPU.
fn capture(name: &str, frames: u32, w: usize, h: usize) -> Option<impl Fn(usize, usize) -> (u8, u8, u8)> {
    capture_with(name, frames, w, h, &[])
}

/// `capture`, with more variables in the game's environment.
fn capture_with(name: &str, frames: u32, w: usize, h: usize, vars: &[(&str, &str)]) -> Option<impl Fn(usize, usize) -> (u8, u8, u8)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    // A folder of its own: two tests can capture the same example at once.
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let work = std::env::temp_dir().join(format!("ely-game-{}-{}-{}", name.replace('/', "-"), std::process::id(), n));
    std::fs::create_dir_all(&work).unwrap();
    // Not in the temp folder itself, so the build copies the assets as a
    // kept build would.
    let exe = work.join(if cfg!(windows) { "game.exe" } else { "game" });
    let source = root.join(format!("examples/{}.dn", name));
    let source = if source.is_file() { source } else { source.with_extension("dnx") };
    let build = Command::new(env!("CARGO_BIN_EXE_elysium"))
        .arg("build")
        .arg(source)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let shot = work.join("shot.bmp");
    // In its folder: what a game saves (game.snapshot's example) goes there.
    let run = Command::new(&exe).current_dir(&work).env("ELYSIUM_GAME_CAPTURE", &shot).env("ELYSIUM_GAME_FRAMES", frames.to_string()).envs(vars.iter().copied()).output().unwrap();
    let err = String::from_utf8_lossy(&run.stderr).to_string();
    if err.contains("no GPU") || err.contains("no device") {
        eprintln!("no GPU here; skipping the game drawing test");
        let _ = std::fs::remove_dir_all(&work);
        return None;
    }
    assert!(run.status.success(), "{}", err);
    let bmp = std::fs::read(&shot).unwrap();
    let _ = std::fs::remove_dir_all(&work);
    assert_eq!(bmp.len(), 54 + w * h * 4);
    // Rows are stored bottom-up, blue-green-red.
    Some(move |x: usize, y: usize| {
        let i = 54 + ((h - 1 - y) * w + x) * 4;
        (bmp[i + 2], bmp[i + 1], bmp[i])
    })
}

/// Decision 27: a UI app on the desktop is a Flutter desktop app, built on
/// that desktop. Asking this computer for another desktop's app says so.
#[test]
fn ui_apps_build_for_this_desktop() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let other = if cfg!(target_os = "windows") { "linux" } else { "windows" };
    let out = Command::new(env!("CARGO_BIN_EXE_elysium"))
        .args(["build", "--target", other])
        .arg(root.join("examples/todo_app.dnx"))
        .output()
        .unwrap();
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains(&format!("a {} app is built on {}", other, other)), "{}", err);
}

#[test]
fn windows_programs_are_cross_built_and_need_only_windows() {
    // Needs MinGW (`brew install mingw-w64`) and the Rust target; skipped without them.
    let has = |p: &str| std::process::Command::new(p).arg("--version").output().is_ok_and(|o| o.status.success());
    if !has("x86_64-w64-mingw32-gcc") || !has("x86_64-w64-mingw32-objdump") {
        return;
    }
    let installed = std::process::Command::new("rustup").args(["target", "list", "--installed"]).output();
    if !installed.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("x86_64-pc-windows-gnu")) {
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("ely-windows-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap();
    let exe = work.join("starminer.exe");
    let out = Command::new(env!("CARGO_BIN_EXE_elysium"))
        .args(["build", "--target", "windows"])
        .arg(root.join("examples/starminer/starminer.dn"))
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(work.join("assets/intro.mp4").is_file(), "the assets go beside the program");
    let dump = Command::new("x86_64-w64-mingw32-objdump").arg("-p").arg(&exe).output().unwrap();
    let dlls: Vec<String> = String::from_utf8_lossy(&dump.stdout)
        .lines()
        .filter_map(|l| l.trim().strip_prefix("DLL Name: ").map(|d| d.to_lowercase()))
        .collect();
    assert!(dlls.iter().any(|d| d == "user32.dll"), "{:?}", dlls);
    // MinGW's own libraries aren't on a Windows PC: they're inside the program.
    assert!(!dlls.iter().any(|d| d.starts_with("libstdc++") || d.starts_with("libgcc") || d.starts_with("libwinpthread")), "{:?}", dlls);
    assert!(String::from_utf8_lossy(&dump.stdout).contains("(Windows CUI)"), "a program opens its console by default");
    let _ = std::fs::remove_dir_all(&work);
}

/// damn.json `"windows": {"console": false}`: the .exe is a Windows GUI
/// program, which opens no console window when it's double-clicked.
#[test]
fn windows_programs_can_open_no_console() {
    let has = |p: &str| std::process::Command::new(p).arg("--version").output().is_ok_and(|o| o.status.success());
    if !has("x86_64-w64-mingw32-gcc") || !has("x86_64-w64-mingw32-objdump") {
        return;
    }
    let installed = std::process::Command::new("rustup").args(["target", "list", "--installed"]).output();
    if !installed.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("x86_64-pc-windows-gnu")) {
        return;
    }
    let work = std::env::temp_dir().join(format!("ely-quiet-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("damn.json"), r#"{"name": "quiet", "version": "0.1.0", "windows": {"console": false}}"#).unwrap();
    std::fs::write(work.join("app.dn"), "func main() {\n    let r = process.run(\"cmd\", [\"/c\", \"echo hi\"])\n    print(r.out)\n}\n").unwrap();
    let exe = work.join("quiet.exe");
    let out = Command::new(env!("CARGO_BIN_EXE_elysium"))
        .args(["build", "--target", "windows"])
        .arg(work.join("app.dn"))
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let dump = Command::new("x86_64-w64-mingw32-objdump").arg("-p").arg(&exe).output().unwrap();
    assert!(String::from_utf8_lossy(&dump.stdout).contains("(Windows GUI)"), "no console window");
    let _ = std::fs::remove_dir_all(&work);
}

/// `--target webgpu` is for games: a page of components says to use `web`.
#[test]
fn webgpu_builds_games_only() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = Command::new(env!("CARGO_BIN_EXE_elysium"))
        .args(["build", "--target", "webgpu"])
        .arg(root.join("examples/hello.dn"))
        .output()
        .unwrap();
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("--target webgpu builds a game") && err.contains("--target web"), "{}", err);
}

/// The sun's shadows fall on every surface (a shadow map): a ball above a
/// box shades the box's top, which stays lit around it.
#[test]
fn shadows_fall_on_shapes() {
    let Some(px) = capture("game3d/shadows", 1, 640, 400) else { return };
    let (shade, lit) = (px(320, 177), px(275, 200));
    assert!(lit.0 > 200 && shade.0 < lit.0 / 2, "the ball's shadow on the box {:?}, the box's top {:?}", shade, lit);
}

/// game.bloom and game.tonemap: a bulb brighter than white is near white
/// at its middle, and spills a glow onto the dark around it.
#[test]
fn bright_light_blooms() {
    let Some(px) = capture("game3d/glow", 1, 640, 400) else { return };
    let (core, halo, dark) = (px(227, 165), px(250, 165), px(300, 120));
    assert!(core.0 > 230 && core.1 > 220, "the bulb {:?}", core);
    assert!(halo.0 as i32 > dark.0 as i32 + 15 && halo.0 > halo.2, "its glow {:?} against the dark {:?}", halo, dark);
}

/// No sunlight leaks under a ceiling slab sitting on the walls: the top of
/// the back wall is as shaded as its middle (the bias is centimetres).
#[test]
fn no_light_leaks_under_a_slab() {
    let Some(px) = capture("game3d/room", 1, 640, 400) else { return };
    let (top, middle) = (px(320, 104), px(320, 250));
    assert!((top.0 as i32 - middle.0 as i32).abs() < 12 && middle.0 < 120, "the wall's top {:?} and middle {:?}", top, middle);
}

/// game.fog: the near pillar keeps its colour, the far one has nearly
/// faded into the fog's.
#[test]
fn fog_thickens_with_distance() {
    let Some(px) = capture("game3d/fog", 1, 640, 400) else { return };
    let (near, far, fog) = (px(140, 250), px(282, 200), px(320, 60));
    assert!(near.0 < 110 && near.0 > near.2 + 20, "the near pillar {:?}", near);
    assert!((far.0 as i32 - fog.0 as i32).abs() < 45 && far.2 > 140, "the far pillar {:?} in the fog {:?}", far, fog);
}

/// game.occlusion: the crease where the wall meets the floor is darker
/// than the open floor, which keeps its colour.
#[test]
fn creases_darken_with_occlusion() {
    let Some(px) = capture("game3d/corners", 1, 640, 400) else { return };
    let (crease, ball_foot, open) = (px(150, 265), px(340, 290), px(330, 350));
    assert!(open.0 > 165, "the open floor {:?}", open);
    assert!((crease.0 as i32) < 135 && (ball_foot.0 as i32) < open.0 as i32 - 30, "the crease {:?} and the ball's foot {:?}", crease, ball_foot);
}

/// game.skyLight: in the shade, the ball's top takes the sky's blue and
/// its underside the ground's warmth.
#[test]
fn sky_light_comes_from_above_and_below() {
    let Some(px) = capture("game3d/skylight", 1, 640, 400) else { return };
    let (top, under) = (px(240, 150), px(240, 240));
    assert!(top.2 as i32 > top.0 as i32 + 15, "the top {:?}", top);
    assert!(under.0 as i32 > under.2 as i32 + 15, "the underside {:?}", under);
}

/// Shapes drawn the same way frame after frame are kept (their corners
/// made once): what's drawn is the same as drawing them the long way.
#[test]
fn kept_shapes_draw_the_same() {
    let Some(kept) = capture("game3d/corners", 6, 640, 400) else { return };
    let Some(long) = capture_with("game3d/corners", 6, 640, 400, &[("ELYSIUM_NO_KEEP", "1")]) else { return };
    for y in (0..400).step_by(3) {
        for x in (0..640).step_by(3) {
            assert_eq!(kept(x, y), long(x, y), "at {}, {}", x, y);
        }
    }
}

/// Bounced light: the sunlit red wall turns the white floor beside it
/// pink; the floor far from it stays white.
#[test]
fn light_bounces_off_a_red_wall() {
    let Some(px) = capture("game3d/bounce", 2, 640, 400) else { return };
    let (r, g, b) = px(250, 300);
    assert!(r as i32 > g as i32 + 15 && r as i32 > b as i32 + 15, "pink by the wall: {:?}", (r, g, b));
    let (r, g, b) = px(560, 360);
    assert!((r as i32 - g as i32).abs() < 4 && (r as i32 - b as i32).abs() < 4, "white away from it: {:?}", (r, g, b));
}

/// A spot lights a pool inside its cone and nothing outside it: a white
/// pool on the floor under the ball, a warm oval on the wall.
#[test]
fn a_spot_lights_only_its_cone() {
    let Some(px) = capture("game3d/spot", 2, 640, 400) else { return };
    let (pool, floor) = (px(275, 228), px(150, 330));
    assert!(pool.0 as i32 > floor.0 as i32 + 30, "the pool is brighter: {:?} {:?}", pool, floor);
    let (oval, wall) = (px(250, 135), px(420, 100));
    assert!(oval.0 as i32 > wall.0 as i32 + 30 && oval.0 > oval.2, "a warm oval on the wall: {:?} {:?}", oval, wall);
}

/// Far off, a fine repeated picture's squares are smaller than a pixel: its
/// smaller copies (mipmaps) blend them to an even grey instead of noise.
#[test]
fn a_far_floor_is_even_not_noise() {
    let Some(px) = capture("game3d/far", 2, 640, 400) else { return };
    let row: Vec<f64> = (220..420).map(|x| px(x, 240).0 as f64).collect();
    let mean = row.iter().sum::<f64>() / row.len() as f64;
    let spread = (row.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / row.len() as f64).sqrt();
    assert!(spread < 4.0 && mean > 90.0 && mean < 200.0, "an even grey far off: mean {} spread {}", mean, spread);
}

/// Smooth edges: along a box's slanted edges the pixels step from the
/// clear colour to the face through in-between shades (about 170 such
/// pixels without game.antialias, about 500 with it).
#[test]
fn antialias_softens_the_edges() {
    let Some(px) = capture("game3d/smooth", 2, 640, 400) else { return };
    let l = |x: usize, y: usize| {
        let (r, g, b) = px(x, y);
        (r as i32 * 299 + g as i32 * 587 + b as i32 * 114) / 1000
    };
    let bg = l(600, 380);
    let mut soft = 0;
    for y in 41..399 {
        for x in 101..559 {
            let v = l(x, y);
            let by_clear = [l(x - 1, y), l(x + 1, y), l(x, y - 1), l(x, y + 1)].iter().any(|&n| n <= bg + 3);
            if v > bg + 12 && v < 120 && by_clear {
                soft += 1;
            }
        }
    }
    assert!(soft > 350, "soft edge pixels: {}", soft);
}

/// game.focus and game.motionBlur: across the edge of something, how many
/// pixels are neither one side's colour nor the other's. The ball is in focus
/// and goes along with the camera: sharp. The posts beside it pass by, and
/// the ones behind are out of focus: soft.
#[test]
fn focus_and_motion_blur_what_they_should() {
    let Some(px) = capture("game3d/focus", 6, 640, 400) else { return };
    // The steepest step between two neighbours on a row: an edge that's sharp
    // has one big step, a soft one many small ones.
    let step = |y: usize, from: usize, to: usize| (from..to).map(|x| (px(x, y).0 as i32 - px(x + 1, y).0 as i32).abs()).max().unwrap();
    let ball = step(205, 405, 440);
    let post = step(230, 30, 110);
    let far = step(175, 90, 110);
    assert!(ball > 50, "the ball's edge is sharp: {}", ball);
    assert!(post < ball * 2 / 3, "a post going by is soft: {} (the ball {})", post, ball);
    assert!(far < ball * 2 / 3, "a far post is soft: {} (the ball {})", far, ball);
}

/// Pictures in 3D: a card is cut out (what's behind it shows beside it, and
/// it hides what it covers), a puff darkens what's behind it softly, and a
/// material can throw no shadow.
#[test]
fn cards_are_cut_out_and_puffs_are_soft() {
    let Some(px) = capture("game3d/cards", 4, 640, 400) else { return };
    let green = |c: (u8, u8, u8)| c.1 > c.0 + 30 && c.1 > c.2 + 20;
    let red = |c: (u8, u8, u8)| c.0 > c.1 + 50 && c.0 > c.2 + 50;
    assert!(green(px(205, 215)), "the tree in front of the box: {:?}", px(205, 215));
    assert!(red(px(270, 200)), "the box beside the tree's crown: {:?}", px(270, 200));
    // From the crown to the box in a step: no half-clear pixels between.
    let between = (200..286).filter(|&x| !green(px(x, 200)) && !red(px(x, 200))).count();
    assert!(between <= 1, "the crown's edge is hard: {}", between);
    assert!(green(px(560, 168)), "the far wood: {:?}", px(560, 168));
    // The dark smoke is dark in its middle and lets the box show at its rim.
    let (middle, rim, clear) = (px(374, 232).0, px(345, 260).0, px(480, 250).0);
    assert!(middle < 70 && rim > middle + 40 && rim < clear + 10, "smoke: {} {} (the box {})", middle, rim, clear);
    // The left box's shadow falls on the grass; the right one throws none.
    let (shaded, lit) = (px(322, 262).1, px(428, 262).1);
    assert!(lit > shaded + 50, "a shadow, and none: {} {}", shaded, lit);
}

/// A panorama sky behind the 3D, the right way round: the red band that's
/// at the middle of the picture straight ahead (towards -z), blue sky to the
/// sides, brown ground below the horizon.
#[test]
fn a_panorama_sky_is_drawn_behind() {
    let Some(px) = capture("game3d/sky", 2, 640, 400) else { return };
    let ahead = px(320, 150);
    assert!(ahead.0 > 180 && ahead.1 < 80, "the red band ahead: {:?}", ahead);
    let side = px(100, 150);
    assert!(side.2 > side.0 + 30, "blue sky to the side: {:?}", side);
    let ground = px(60, 260);
    assert!(ground.0 > ground.2 + 25 && ground.0 < 140, "brown ground below the horizon: {:?}", ground);
    // The mirror ball reflects the picture: sky blue in its top half, the
    // brown ground in its lower half.
    let top = px(225, 262);
    assert!(top.2 > top.0 + 60, "the mirror ball's top reflects the sky: {:?}", top);
    let low = px(240, 340);
    assert!(low.0 > low.2 + 25 && low.1 < 110, "its lower half reflects the ground: {:?}", low);
    // The grass's light from all around comes from the sky above it: bluer
    // than under an even white (blue at 0.75 of red there, 0.87 here).
    let grass = px(100, 380);
    assert!(grass.2 as f32 > grass.0 as f32 * 0.82, "the grass lit by the blue sky: {:?}", grass);
}

/// See-through surfaces don't hide what's behind them: the red box shows
/// through the glass one in front of it, and the glass ball inside the
/// glass box shows too.
#[test]
fn glass_shows_what_is_behind_it() {
    let Some(px) = capture("game3d/glass", 2, 640, 400) else { return };
    let red = px(305, 225);
    assert!(red.0 > red.1 + 30 && red.0 > red.2 + 30, "the red box through the glass: {:?}", red);
    let ball = px(345, 222);
    assert!(ball.2 > ball.0 + 25, "the glass ball inside the glass box: {:?}", ball);
}

/// Colour grading: a warm grade turns the white box and the grey floor
/// warm (red over blue), where ungraded they're neutral grey.
#[test]
fn a_warm_grade_warms_the_greys() {
    let Some(px) = capture("game3d/grade", 2, 640, 400) else { return };
    for (x, y) in [(200, 230), (320, 350)] {
        let c = px(x, y);
        assert!(c.0 as i32 > c.2 as i32 + 10, "warm at ({}, {}): {:?}", x, y, c);
    }
}

/// A sky painted by the engine for the light: the sun's disc where the
/// light points (low, straight ahead), dusky blue overhead, orange at the
/// horizon.
#[test]
fn a_painted_sky_follows_the_sun() {
    let Some(px) = capture("game3d/sunset", 2, 640, 400) else { return };
    let sun = px(320, 130);
    assert!(sun.0 > 230 && sun.1 > 120, "the sun's disc: {:?}", sun);
    let top = px(320, 5);
    assert!(top.2 > top.0 + 20, "dusky blue overhead: {:?}", top);
    let horizon = px(80, 205);
    assert!(horizon.0 > horizon.2 + 60, "orange at the horizon: {:?}", horizon);
}

/// Decals lie on the floor, on a box's face and over a ball: the ring is
/// red on each, and between the ring and the middle (see-through in the
/// picture) the surface shows.
#[test]
fn decals_lie_on_the_surfaces() {
    let Some(px) = capture("game3d/decal", 2, 640, 400) else { return };
    let red = |c: (u8, u8, u8)| c.0 as i32 > c.1 as i32 + 60 && c.0 as i32 > c.2 as i32 + 60;
    for (x, y) in [(280, 270), (195, 215), (398, 210)] {
        assert!(red(px(x, y)), "the ring at ({}, {}): {:?}", x, y, px(x, y));
    }
    let floor = px(300, 270);
    assert!(floor.0 > 170 && floor.1 > 170, "the floor through the ring: {:?}", floor);
    let side = px(208, 215);
    assert!(side.2 > side.0 + 20, "the box's blue through the ring: {:?}", side);
}

/// Smooth filtering keeps a floor seen at a low angle sharp along the view:
/// far down the striped floor (row 215) the stripes still go from light to
/// dark (without it they've gone an even grey there).
#[test]
fn smooth_filtering_keeps_far_stripes() {
    let Some(px) = capture("game3d/smooth_floor", 2, 640, 400) else { return };
    let row: Vec<i32> = (240..400).map(|x| { let c = px(x, 215); (c.0 as i32 + c.1 as i32 + c.2 as i32) / 3 }).collect();
    let spread = row.iter().max().unwrap() - row.iter().min().unwrap();
    assert!(spread > 100, "far stripes: {}", spread);
}

/// A lamp casts shadows on every surface: the ball's shadow falls on the
/// wall behind it (round, below the ball too), darker than the wall the
/// lamp lights beside it.
#[test]
fn a_lamp_casts_shadows_on_a_wall() {
    let Some(px) = capture("game3d/lamp_shadows", 2, 640, 400) else { return };
    let l = |c: (u8, u8, u8)| c.0 as i32 + c.1 as i32 + c.2 as i32;
    let shade = l(px(365, 205));
    let lit = l(px(450, 205));
    assert!(shade + 60 < lit, "the ball's shadow on the wall: {} against {}", shade, lit);
}

/// Cascades: in a wide world (posts over 80 m), a near post's shadow is a
/// crisp dark line (with one map over everything it's a wide pale smear:
/// no darker than 115, 42 pixels across).
#[test]
fn near_shadows_are_sharp_in_a_wide_world() {
    let Some(px) = capture("game3d/cascades", 2, 640, 400) else { return };
    let row: Vec<i32> = (160..226).map(|x| { let c = px(x, 238); (c.0 as i32 * 299 + c.1 as i32 * 587 + c.2 as i32 * 114) / 1000 }).collect();
    let darkest = *row.iter().min().unwrap();
    let wide = row.iter().filter(|&&v| v < 170).count();
    assert!(darkest < 95 && wide < 30, "the near shadow: darkest {}, {} pixels across", darkest, wide);
}

/// Volumetric fog: the air takes in the sun's light, so the far wall (turned
/// away from the sun, 34 bright without the haze) shows through a lit haze.
#[test]
fn volumetric_fog_lights_the_air() {
    let Some(px) = capture("game3d/volumetric", 2, 640, 400) else { return };
    let c = px(250, 150);
    let l = (c.0 as i32 + c.1 as i32 + c.2 as i32) / 3;
    assert!(l > 80, "the far wall through the lit haze: {:?}", c);
}

/// An added light casts shadows on every surface: the ball's shadow from
/// the warm light in front falls on the wall, darker than the warm-lit
/// wall beside it.
#[test]
fn an_added_light_casts_shadows_on_a_wall() {
    let Some(px) = capture("game3d/light_shadows", 2, 640, 400) else { return };
    let l = |c: (u8, u8, u8)| c.0 as i32 + c.1 as i32 + c.2 as i32;
    let shade = l(px(370, 195));
    let lit = l(px(450, 195));
    assert!(shade + 150 < lit, "the ball's shadow on the wall: {} against {}", shade, lit);
}

/// A light given {"shadows": false} casts none: where the warm light's
/// shadow of the ball fell on the wall (light_shadows.dn), the wall is lit
/// as it is beside it.
#[test]
fn a_fill_light_casts_no_shadow() {
    let Some(px) = capture("game3d/fill_light", 2, 640, 400) else { return };
    let l = |c: (u8, u8, u8)| c.0 as i32 + c.1 as i32 + c.2 as i32;
    let behind = l(px(370, 195));
    let beside = l(px(450, 195));
    assert!((behind - beside).abs() < 60, "the wall behind the ball and beside it: {} against {}", behind, beside);
}

/// Glass with transmission shows what's behind it, bent: the stripes show
/// through the ball (dark and light inside it), but not where they are on
/// the wall straight behind (more than a quarter of a row differs).
#[test]
fn glass_bends_what_is_behind_it() {
    let Some(px) = capture("game3d/refraction", 2, 640, 400) else { return };
    let l = |x: usize, y: usize| {
        let c = px(x, y);
        (c.0 as i32 + c.1 as i32 + c.2 as i32) / 3
    };
    let ball: Vec<i32> = (205..280).map(|x| l(x, 200)).collect();
    let wall: Vec<i32> = (205..280).map(|x| l(x, 110)).collect();
    assert!(ball.iter().any(|&v| v < 70) && ball.iter().any(|&v| v > 130), "the stripes through the glass: {:?}", ball);
    let moved = ball.iter().zip(&wall).filter(|(a, b)| (**a > 110) != (**b > 110)).count();
    assert!(moved > 18, "bent: {} of 75 differ", moved);
}

/// A reflection probe: the chrome ball shows the room around it, the red
/// wall on its left, the blue one on its right, and the green wall behind
/// the camera in its middle.
#[test]
fn a_reflection_probe_shows_the_room() {
    let Some(px) = capture("game3d/probe", 4, 640, 400) else { return };
    let (l, r, m) = (px(275, 190), px(365, 190), px(320, 200));
    assert!(l.0 as i32 > l.2 as i32 + 40, "the red wall on its left: {:?}", l);
    assert!(r.2 as i32 > r.0 as i32 + 40, "the blue wall on its right: {:?}", r);
    assert!(m.1 as i32 > m.0 as i32 + 30 && m.1 as i32 > m.2 as i32 + 20, "the green wall behind the camera: {:?}", m);
}

/// crypto: RSA keys, a root certificate that signs, and certificates for
/// this computer's key and for another device's public key (PKCS#1, as a
/// phone gives it), each checked by openssl against the root.
#[test]
fn certificates_are_made_and_chain_to_their_root() {
    if Command::new("openssl").arg("version").output().is_err() {
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = std::env::temp_dir().join(format!("ely-certs-{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    let run = Command::new(env!("CARGO_BIN_EXE_elysium"))
        .args(["run", "--target", "native"])
        .arg(root.join("examples/certificates.dn"))
        .env("OUT", &out)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&run.stdout), "root true\ndevice key true\nbad key true\n", "{}", String::from_utf8_lossy(&run.stderr));
    for cert in ["host.pem", "device.pem"] {
        let v = Command::new("openssl").arg("verify").arg("-CAfile").arg(out.join("root.pem")).arg(out.join(cert)).output().unwrap();
        assert!(v.status.success() && String::from_utf8_lossy(&v.stdout).contains(": OK"), "{}: {}{}", cert, String::from_utf8_lossy(&v.stdout), String::from_utf8_lossy(&v.stderr));
    }
    let subject = Command::new("openssl").args(["x509", "-noout", "-subject", "-in"]).arg(out.join("device.pem")).output().unwrap();
    assert!(String::from_utf8_lossy(&subject.stdout).contains("Device"), "{}", String::from_utf8_lossy(&subject.stdout));
    let _ = std::fs::remove_dir_all(&out);
}

/// RFC 0003 on a computer: nav.popup opens the browser at the provider's
/// address (printed here, ELYSIUM_BROWSER=print); this test plays the
/// provider, sending the browser back to the loopback return address with
/// the state it was given, and the app gets where it came back to.
#[test]
fn signs_in_through_the_computers_browser() {
    if have_cargo() {
        sign_in_on("native");
    }
    sign_in_on("js");
}

fn sign_in_on(target: &str) {
    use std::io::{BufRead, BufReader, Read, Write};
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut child = Command::new(env!("CARGO_BIN_EXE_elysium"))
        .args(["run", "--target", target])
        .arg(root.join("tests/signin/signin.dn"))
        .env("ELYSIUM_BROWSER", "print")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("run elysium");
    let mut err = BufReader::new(child.stderr.take().unwrap());
    let mut line = String::new();
    let address = loop {
        line.clear();
        if err.read_line(&mut line).unwrap_or(0) == 0 {
            panic!("the app never opened the browser");
        }
        if let Some(a) = line.trim().strip_prefix("open ") {
            break a.to_string();
        }
    };
    let query = address.split_once('?').map(|(_, q)| q).unwrap_or("");
    let field = |k: &str| query.split('&').find_map(|p| p.strip_prefix(&format!("{}=", k))).unwrap_or("").to_string();
    assert!(address.starts_with("https://accounts.example.com/authorize?"), "{}", address);
    assert_eq!(field("client_id"), "abc");
    let back = field("redirect_uri").replace("%3A", ":").replace("%2F", "/");
    let port = back.strip_prefix("http://127.0.0.1:").and_then(|r| r.split('/').next()).expect("a loopback return address");
    // The provider sends the browser back, with a code and the state.
    let mut c = std::net::TcpStream::connect(format!("127.0.0.1:{}", port)).expect("the app listens");
    write!(c, "GET /signed-in?code=a%20b%26c&state={} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n", field("state")).unwrap();
    let mut page = String::new();
    let _ = c.read_to_string(&mut page);
    assert!(page.starts_with("HTTP/1.1 200") && page.contains("go back to the app"), "{}", page);
    let out = child.wait_with_output().expect("the app ends");
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "ok /signed-in a b&c", "on {}", target);
}

/// A serial port, natively: a pseudo-terminal plays the device (Python's
/// pty), takes the program's hello and sends a CRSF frame in two pieces,
/// which the program reads as an RC receiver's channels.
#[cfg(unix)]
#[test]
fn reads_and_writes_a_serial_port() {
    if Command::new("python3").arg("--version").output().is_err() {
        eprintln!("skipped: python3 plays the device");
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let program = [env!("CARGO_BIN_EXE_elysium"), "run", "--target", "native", root.join("tests/serial/serial.dn").to_str().unwrap()].join("\u{1f}");
    // rc.crsfChannelsFrame([0.5, -0.25])
    let frame = "200,24,22,112,197,24,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,160";
    let out = Command::new("python3").arg("-I").arg(root.join("tests/serial/pty.py")).args([program.as_str(), frame, "115200"]).output().expect("run python3");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("device got b'hi\\n'"), "{}{}", text, String::from_utf8_lossy(&out.stderr));
    assert!(text.contains("sent true"), "{}", text);
    assert!(text.contains("frames 1, channel 1 0.5, channel 2 -0.25"), "{}", text);
    assert!(text.contains("after close 0"), "{}", text);
}

/// `process.run`: what env.set set reaches the program it runs, and its time
/// limit holds even when that program started another that keeps its output
/// open (on every target that runs programs).
#[cfg(unix)]
#[test]
fn process_run_passes_env_and_keeps_to_its_limit() {
    if !have_cargo() {
        return;
    }
    let work = std::env::temp_dir().join(format!("ely-procrun-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap();
    let file = work.join("main.dn");
    std::fs::write(
        &file,
        "func main() {\n    env.set(\"GREETING\", \"hello from env.set\")\n    let r = process.run(\"/bin/sh\", [\"-c\", \"echo $GREETING\"], nil, 10)\n    print(r.out.trim())\n    let began = datetime.nowMs()\n    let slow = process.run(\"/bin/sh\", [\"-c\", \"echo started; (sleep 30) & sleep 30\"], nil, 2)\n    print(slow.out.trim() + \", stopped in time: \" + (datetime.nowMs() - began < 8000))\n}\n",
    )
    .unwrap();
    let dart = Command::new("dart").arg("--version").output().is_ok_and(|o| o.status.success());
    let targets: &[&str] = if dart { &["native", "js", "dart"] } else { &["native", "js"] };
    for target in targets {
        let out = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["run", "--target", target]).arg(&file).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert_eq!(text.trim(), "hello from env.set\nstarted, stopped in time: true", "{}: {}", target, String::from_utf8_lossy(&out.stderr));
    }
    let _ = std::fs::remove_dir_all(&work);
}

/// `http` runs curl, whose command line anyone on the computer can list: a
/// token in a header or the address isn't on it, and still arrives as it is.
#[cfg(unix)]
#[test]
fn http_keeps_tokens_off_the_command_line() {
    use std::io::{Read, Write};
    use std::os::unix::fs::PermissionsExt;
    if !have_cargo() {
        return;
    }
    let work = std::env::temp_dir().join(format!("ely-httpargs-{}", std::process::id()));
    std::fs::create_dir_all(work.join("bin")).unwrap();
    // A curl that notes its arguments, then runs the real one.
    let real = Command::new("/bin/sh").args(["-c", "command -v curl"]).output().unwrap();
    let real = String::from_utf8_lossy(&real.stdout).trim().to_string();
    let seen = work.join("seen.txt");
    let fake = work.join("bin/curl");
    std::fs::write(&fake, format!("#!/bin/sh\necho \"$@\" >> '{}'\nexec '{}' \"$@\"\n", seen.display(), real)).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    // A server that replies with the request it got.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for s in listener.incoming() {
            let Ok(mut s) = s else { continue };
            let mut got = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                let n = s.read(&mut buf).unwrap_or(0);
                got.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&got).to_string();
                let whole = text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
                    let len = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length: ").map(|n| n.parse::<usize>().unwrap_or(0)));
                    body.len() >= len.unwrap_or(0)
                });
                if n == 0 || whole {
                    break;
                }
            }
            let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", got.len());
            let _ = s.write_all(&got);
        }
    });
    let file = work.join("main.dn");
    let saved = work.join("saved.txt");
    std::fs::write(
        &file,
        format!(
            r#"func show(reply: String) {{
    let ok = reply.contains("key=SECRET1") && reply.contains("x-token: SECRET2 \"quoted\" back\\slash")
    print("" + ok + " " + reply.endsWith("a \"body\"\nof two lines"))
}}

func main() {{
    let url = "http://127.0.0.1:{port}/a?key=SECRET1"
    let headers = {{"x-token": "SECRET2 \"quoted\" back\\slash"}}
    show(http.get(url, headers) ?? "")
    show(http.post(url, "a \"body\"\nof two lines", headers) ?? "")
    http.download(url, "{}", {{"headers": headers}})
    show(fs.readFile("{}") ?? "")
}}
"#,
            saved.display(),
            saved.display()
        ),
    )
    .unwrap();
    let path = format!("{}:{}", work.join("bin").display(), std::env::var("PATH").unwrap_or_default());
    let dart = Command::new("dart").arg("--version").output().is_ok_and(|o| o.status.success());
    let targets: &[&str] = if dart { &["native", "dart"] } else { &["native"] };
    for target in targets {
        let _ = std::fs::remove_file(&seen);
        let _ = std::fs::remove_file(&saved);
        let out = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["run", "--target", target]).arg(&file).env("PATH", &path).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "true false\ntrue true\ntrue false", "{}: {}", target, String::from_utf8_lossy(&out.stderr));
        let args = std::fs::read_to_string(&seen).unwrap();
        assert_eq!(args.lines().count(), 3, "{}: {}", target, args);
        assert!(!args.contains("SECRET"), "{}: {}", target, args);
    }
    let _ = std::fs::remove_dir_all(&work);
}

/// `image.drawText` with a Mac's own fonts: a weight, a family, wrapping and
/// alignment, colour in an emoji, marks on Vietnamese letters, characters
/// of other scripts, and nothing painted where there's no letter.
#[cfg(target_os = "macos")]
#[test]
fn text_is_drawn_with_the_macs_fonts() {
    let dir = std::env::temp_dir().join(format!("ely-draw-text-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("words.dn");
    std::fs::write(
        &file,
        r##"
func picture(words: String, style: Any) -> [Int] {
    let img = image.new(400, 120)
    image.drawText(img, words, 10, 10, style)
    img.data
}

func ink(words: String) -> Int {
    var sum = 0
    let data = picture(words, {"size": 60})
    for i in 0..(data.length / 4) { sum = sum + data[i * 4 + 3] }
    sum
}

// The first and last column with something in them.
func sides(data: [Int]) -> [Int] {
    var first = 400
    var last = -1
    for i in 0..(data.length / 4) {
        if data[i * 4 + 3] > 0 {
            first = first.min(i % 400)
            last = last.max(i % 400)
        }
    }
    [first, last]
}

func width(style: Any) -> Int { image.measureText("Subtitles", style).width }

func main() {
    print("weight " + (width({"size": 40, "weight": 800}) > width({"size": 40})))
    print("family " + (width({"size": 40, "font": "Courier New"}) != width({"size": 40})))
    print("unknown font " + (width({"size": 40, "font": "No Such Font"}) == width({"size": 40})))
    print("marks " + (ink("ế") > ink("ê") && ink("ê") > ink("e")))
    print("scripts " + (ink("字") != ink("幕") && ink("字") != ink("?") && ink("한") != ink("字")))
    let red = picture("Hi", {"size": 60, "color": "#ff0000"})
    var smooth = 0
    var other = 0
    for i in 0..(red.length / 4) {
        if red[i * 4 + 3] > 0 && red[i * 4 + 3] < 255 { smooth = smooth + 1 }
        if red[i * 4 + 1] > 2 || red[i * 4 + 2] > 2 { other = other + 1 }
    }
    print("smooth " + (smooth > 20) + ", only red " + (other == 0) + ", see-through " + (red[3] == 0))
    let film = picture("🎬", {"size": 60, "color": "#ff0000"})
    var blue = 0
    for i in 0..(film.length / 4) { if film[i * 4 + 2] > 60 { blue = blue + 1 } }
    print("emoji in its colours " + (blue > 100))
    let left = sides(picture("Hi", {"size": 40, "width": 380}))
    let right = sides(picture("Hi", {"size": 40, "width": 380, "align": "right"}))
    let middle = sides(picture("Hi", {"size": 40, "width": 380, "align": "center"}))
    print("aligned " + (left[0] < 20 && right[1] > 380 && math.abs(middle[0] + middle[1] - 400) < 8))
    let one = image.measureText("one two three four", {"size": 40})
    let many = image.measureText("one two three four", {"size": 40, "width": 150})
    print("wrapped " + (many.height >= one.height * 2 && many.width <= 150))
}
"##,
    )
    .unwrap();
    let run = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["run", "--target", "native"]).arg(&file).output().expect("run damn");
    let out = String::from_utf8_lossy(&run.stdout);
    assert!(run.status.success() && out.lines().count() == 9 && !out.contains("false"), "{}{}", out, String::from_utf8_lossy(&run.stderr));
    std::fs::remove_dir_all(&dir).unwrap();
}
