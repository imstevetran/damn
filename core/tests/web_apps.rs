//! Phase 9: example apps built with `--target web` work in a real browser.
//! Each app is served from this test and driven by `tests/web/<app>.test.js`
//! in headless Chrome, through `tests/web/drive.mjs` (clicks, typing, time travel, and the shop's core
//! module as `.wasm`). Skipped (with a note) where Chrome isn't installed.

mod common;
use common::at_once;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;

fn chrome() -> Option<PathBuf> {
    let mac = PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome");
    if mac.exists() {
        return Some(mac);
    }
    ["google-chrome", "chromium", "chromium-browser", "/opt/pw-browsers/chromium"]
        .iter()
        .map(PathBuf::from)
        .find(|p| Command::new(p).arg("--version").output().map_or(false, |o| o.status.success()))
}

/// Serve `dir` on a free local port, on a thread, for the rest of the test.
fn serve(dir: PathBuf) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        // Each connection on its own thread: Chrome opens some ahead of time and
        // sends nothing on them, which would hold up every file after.
        for mut stream in listener.incoming().flatten() {
            let dir = dir.clone();
            std::thread::spawn(move || {
                let mut line = String::new();
                let mut from = None;
                let mut head = BufReader::new(&stream);
                if head.read_line(&mut line).is_err() {
                    return;
                }
                let mut h = String::new();
                while head.read_line(&mut h).is_ok_and(|n| n > 2) {
                    // (A video is asked for by its parts: "Range: bytes=5-".)
                    if let Some(r) = h.to_lowercase().strip_prefix("range: bytes=") {
                        from = r.split('-').next().and_then(|n| n.trim().parse::<usize>().ok());
                    }
                    h.clear();
                }
                // A file's address may end in its content's hash (`app.js?v=...`).
                let path = line.split_whitespace().nth(1).unwrap_or("/").split('?').next().unwrap_or("").trim_start_matches('/').to_string();
                let mut part = String::new();
                let (status, body) = match std::fs::read(dir.join(&path)) {
                    Ok(b) => match from.filter(|f| *f < b.len()) {
                        Some(f) => {
                            part = format!("Content-Range: bytes {}-{}/{}\r\n", f, b.len() - 1, b.len());
                            ("206 Partial Content", b[f..].to_vec())
                        }
                        None => ("200 OK", b),
                    },
                    Err(_) => ("404 Not Found", Vec::new()),
                };
                let kind = match Path::new(&path).extension().and_then(|e| e.to_str()) {
                    Some("html") => "text/html",
                    Some("js") => "text/javascript",
                    Some("wasm") => "application/wasm",
                    Some("css") => "text/css",
                    Some("mp4") => "video/mp4",
                    _ => "application/octet-stream",
                };
                let head = format!("HTTP/1.1 {}\r\nContent-Type: {}\r\n{}Content-Length: {}\r\nConnection: close\r\n\r\n", status, kind, part, body.len());
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&body);
            });
        }
    });
    port
}

#[test]
fn example_apps_work_in_the_browser() {
    let Some(chrome) = chrome() else {
        eprintln!("Chrome isn't installed; skipping the web app test");
        return;
    };
    // Node drives Chrome (tests/web/drive.mjs).
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("node isn't installed; skipping the web app test");
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("ely-web-test-{}", std::process::id()));
    let mut failures = Vec::new();
    let mut apps = vec![("counter", "counter.dnx"), ("todo_app", "todo_app.dnx"), ("keyed", "../tests/screens/keyed.dnx"), ("lazy", "../tests/screens/lazy_panel.dnx"), ("long_list", "../tests/screens/long_list.dnx"), ("responsive", "responsive.dnx"), ("foldable", "foldable.dnx"), ("kept_note", "kept_note.dnx"), ("fill", "game/fill.dn"), ("cursors", "game/cursors.dnx"), ("pointer", "pointer.dnx"), ("motion", "motion.dnx"), ("children", "../tests/screens/children.dnx"), ("cards", "cards.dnx"), ("theme", "theme.dnx"), ("game_view", "game_view.dnx"), ("layout", "layout.dnx"), ("type", "type.dnx"), ("access", "access.dnx"), ("vector", "vector.dnx"), ("screens", "screens.dnx"), ("look", "look.dnx"), ("buttons", "buttons.dnx"), ("props", "props.dnx"), ("sheet", "sheet.dnx"), ("centred", "centred.dnx"), ("titled", "titled.dnx"), ("links", "links.dnx"), ("sections", "sections.dnx"), ("share_notes", "share_notes.dnx"), ("house_picture", "house_picture.dnx"), ("focus", "focus.dnx"), ("game_fill", "../tests/screens/game_fill.dnx"), ("measured", "measured.dnx"), ("section_paths", "section_paths.dnx"), ("game_clear", "../tests/screens/game_clear.dnx"), ("spans", "spans.dnx"), ("signup", "signup.dnx"), ("grown_panel", "../tests/screens/grown_panel.dnx"), ("game_pinned", "../tests/screens/game_pinned.dnx"), ("keyed_again", "keyed_again.dnx"), ("form_parts", "../tests/screens/form_parts.dnx"), ("roof", "game3d/roof.dn"), ("mesh_light", "game3d/mesh_light.dn"), ("name_entry", "game/name_entry.dnx"), ("chips", "../tests/screens/chips.dnx"), ("game_inspector", "../tests/screens/game_inspector.dn"), ("card_controls", "../tests/screens/card_controls.dnx"), ("picker", "../tests/screens/picker.dnx"), ("nav_query", "../tests/screens/nav_query.dnx"), ("svg_stretch", "../tests/screens/svg_stretch.dnx"), ("await_redraw", "../tests/screens/await_redraw.dnx"), ("router", "../tests/screens/router.dnx"), ("printing", "../tests/screens/printing.dnx"), ("popup", "../tests/screens/popup.dnx"), ("slider_step", "../tests/screens/slider_step.dnx"), ("game_view_gpu", "../tests/screens/game_view_gpu.dnx"), ("component_funcs", "../tests/screens/component_funcs.dnx"), ("switch_look", "../tests/screens/switch_look.dnx"), ("windows", "../tests/screens/windows.dnx"), ("float", "../tests/screens/float.dnx"), ("game_queries", "../tests/screens/game_queries.dn"), ("pinned_layout", "../tests/screens/pinned_layout.dnx"), ("inspected", "../tests/screens/inspected.dnx"), ("made_once", "../tests/screens/made_once.dn"), ("pick_files", "../tests/screens/pick_files.dnx"), ("told_errors", "../tests/screens/told_errors.dnx"), ("captured", "../tests/screens/captured.dnx"), ("video", "video/player.dnx"), ("engine_sound", "game/engine_sound.dn"), ("dialog", "game/dialog.dnx"), ("teams", "sprites/teams.dnx"), ("pinch", "../tests/screens/pinch.dnx"), ("frame_fails", "../tests/screens/frame_fails.dnx"), ("lines3d", "game3d/lines.dn"), ("over_sheet", "../tests/screens/over_sheet.dnx")];
    // The shop's core module is built for wasm32 (decision 24).
    let targets = Command::new("rustup").args(["target", "list", "--installed"]).output();
    if targets.map(|o| String::from_utf8_lossy(&o.stdout).contains("wasm32-unknown-unknown")).unwrap_or(false) {
        apps.push(("shop", "shop/app.dnx"));
    } else {
        eprintln!("wasm32-unknown-unknown isn't installed; skipping the shop page");
    }
    // Each page twice: the debug build a developer sees, and the --release one that ships.
    let builds: Vec<(&str, &str, bool)> = apps.iter().flat_map(|&(a, s)| [(a, s, false), (a, s, true)]).collect();
    // Each build and its Chrome is a process of its own, with its own folder,
    // port and profile, so several run at once.
    // (Each try has a browser profile of its own.)
    let tries = std::sync::atomic::AtomicUsize::new(0);
    let try_one = |&(app, source, release): &(&str, &str, bool)| -> Option<String> {
        let app_name = if release { format!("{} (--release)", app) } else { app.to_string() };
        let dir = work.join(if release { format!("{}-release", app) } else { app.to_string() });
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_elysium"));
        cmd.args(["build", "--target", "web"]);
        if release {
            cmd.arg("--release");
        }
        let build = cmd
            .arg(root.join("examples").join(source))
            .arg("-o")
            .arg(&dir)
            .output()
            .unwrap();
        if !build.status.success() {
            return Some(format!("{}: build failed\n{}", app_name, String::from_utf8_lossy(&build.stderr)));
        }
        std::fs::copy(root.join("tests/web/harness.html"), dir.join("test.html")).unwrap();
        std::fs::copy(root.join(format!("tests/web/{}.test.js", app)), dir.join("app.test.js")).unwrap();
        let port = serve(dir.clone());
        let drive = |again: &str| {
            let out = Command::new("node")
                .arg(root.join("tests/web/drive.mjs"))
                .arg(&chrome)
                .arg(format!("http://127.0.0.1:{}/test.html", port))
                .arg(work.join(format!("{}-{}-profile{}-{}", app, release, again, tries.fetch_add(1, std::sync::atomic::Ordering::Relaxed))))
                .output()
                .unwrap();
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        let mut title = drive("");
        // On a busy machine the page sometimes gives no verdict in its time:
        // it gets one more try.
        if title == "(no page)" {
            eprintln!("{}: the page gave no verdict in time; trying again", app_name);
            title = drive("-again");
        }
        (title != "PASS").then(|| format!("{}: {}", app_name, title))
    };
    let first = at_once(&builds, 6, &try_one);
    // Several apps at once on a busy machine can miss a moment a test checks:
    // one that failed is tried once more by itself, and fails only if it
    // does again.
    for (build, why) in builds.iter().zip(first) {
        let Some(why) = why else { continue };
        match try_one(build) {
            Some(again) => failures.push(again),
            None => eprintln!("passed by itself, after failing beside others: {}", why),
        }
    }
    remove_soon(&work);
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// A font file in the program's assets (here one macOS has, so the test
/// carries no font): the theme's headingFont and a Text's font load it, by
/// its file name, in Chrome. Skipped without Chrome, Node or that font.
#[test]
fn a_font_file_loads_in_the_browser() {
    let font = Path::new("/System/Library/Fonts/Supplemental/Chalkduster.ttf");
    let Some(chrome) = chrome() else { return };
    if !font.is_file() || Command::new("node").arg("--version").output().is_err() {
        eprintln!("no Chalkduster.ttf or node here; skipping the font file test");
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("ely-font-file-{}", std::process::id()));
    let src = work.join("src");
    std::fs::create_dir_all(src.join("assets/fonts")).unwrap();
    std::fs::copy(font, src.join("assets/fonts/Chalkduster.ttf")).unwrap();
    // A variable font (every weight in one file), where macOS has one.
    let variable = Path::new("/System/Library/Fonts/NewYork.ttf");
    let has_variable = variable.is_file() && std::fs::copy(variable, src.join("assets/fonts/NewYork.ttf")).is_ok();
    std::fs::write(
        src.join("app.dnx"),
        if has_variable {
            "theme { headingFont: \"assets/fonts/Chalkduster.ttf\" }\n\ncomponent App {\n    render {\n        <Column>\n            <Text font=\"heading\">\"Heading\"</Text>\n            <Text font=\"assets/fonts/Chalkduster.ttf\">\"By file\"</Text>\n            <Text font=\"assets/fonts/NewYork.ttf\" weight={700}>\"Variable\"</Text>\n        </Column>\n    }\n}\n"
        } else {
            "theme { headingFont: \"assets/fonts/Chalkduster.ttf\" }\n\ncomponent App {\n    render {\n        <Column>\n            <Text font=\"heading\">\"Heading\"</Text>\n            <Text font=\"assets/fonts/Chalkduster.ttf\">\"By file\"</Text>\n        </Column>\n    }\n}\n"
        },
    )
    .unwrap();
    let dir = work.join("page");
    let build = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "web"]).arg(src.join("app.dnx")).arg("-o").arg(&dir).output().unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    std::fs::copy(root.join("tests/web/harness.html"), dir.join("test.html")).unwrap();
    std::fs::write(
        dir.join("app.test.js"),
        r#"export default async (t) => {
  // The files are fetched, then loaded.
  for (let i = 0; i < 50 && [...document.fonts].filter((f) => f.status === "loaded").length < document.querySelectorAll("p").length - 1; i++) await new Promise((r) => setTimeout(r, 50));
  await document.fonts.ready;
  const named = (n) => [...document.fonts].filter((f) => f.family === n || f.family === '"' + n + '"');
  const faces = named("Chalkduster");
  t.eq(faces.length, 1, "one face for the file, however many views use it");
  t.eq(faces[0] && faces[0].status, "loaded", "the font file loaded");
  t.eq(faces[0] && faces[0].weight, "normal", "a font of one weight is that weight (the browser makes it bolder)");
  for (const p of document.querySelectorAll("p")) if (p.textContent !== "Variable") t.eq(getComputedStyle(p).fontFamily.startsWith("Chalkduster"), true, p.textContent + " is in it");
  const vf = named("NewYork");
  if (document.querySelectorAll("p").length > 2) t.eq(vf[0] && vf[0].weight + " " + vf[0].status, "1 1000 loaded", "a variable font covers every weight");
};
"#,
    )
    .unwrap();
    let port = serve(dir.clone());
    let out = Command::new("node").arg(root.join("tests/web/drive.mjs")).arg(&chrome).arg(format!("http://127.0.0.1:{}/test.html", port)).arg(work.join("profile")).output().unwrap();
    remove_soon(&work);
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "PASS");
}

/// The web build puts the app's first draw in index.html, where it lays out
/// exactly as the app's own draw then does (a splash doesn't move), and
/// leaves it out when that draw read the window's size.
#[test]
fn a_rebuilt_page_names_its_files_by_their_content() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("ely-hashed-{}", std::process::id()));
    remove_soon(&work);
    std::fs::create_dir_all(work.join("assets")).unwrap();
    std::fs::copy(root.join("tests/screens/lazy_panel.dnx"), work.join("app.dnx")).unwrap();
    std::fs::write(work.join("assets/note.txt"), "one").unwrap();
    let build = || {
        let out = Command::new(env!("CARGO_BIN_EXE_elysium"))
            .args(["build", "--release", "--target", "web"])
            .arg(work.join("app.dnx"))
            .arg("-o")
            .arg(work.join("site"))
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let html = std::fs::read_to_string(work.join("site/index.html")).unwrap();
        let app = std::fs::read_to_string(work.join("site/app.js")).unwrap();
        let script = html.split("src=\"./app.js?v=").nth(1).expect("app.js is named with its hash").split('"').next().unwrap().to_string();
        let lazy = app.split("lazy-Settings.js?v=").nth(1).expect("the lazy file is named with its hash").split('"').next().unwrap().to_string();
        let note = app.split("\"assets/note.txt\":\"").nth(1).expect("the asset's hash").split('"').next().unwrap().to_string();
        (script, lazy, note)
    };
    let (script, lazy, note) = build();
    assert_eq!(build(), (script.clone(), lazy.clone(), note.clone()), "the same files give the same names");
    std::fs::write(work.join("assets/note.txt"), "two").unwrap();
    let (script2, lazy2, note2) = build();
    assert_ne!(note, note2, "a changed asset has a new name");
    assert_ne!(script, script2, "and so does the app that names it");
    assert_eq!(lazy, lazy2, "an unchanged file keeps its name");
    remove_soon(&work);
}

#[test]
fn the_first_draw_loads_the_fonts_it_uses() {
    let font = Path::new("/System/Library/Fonts/NewYork.ttf");
    if !font.exists() || Command::new("node").arg("--version").output().is_err() {
        return;
    }
    let work = std::env::temp_dir().join(format!("ely-fonts-{}", std::process::id()));
    remove_soon(&work);
    std::fs::create_dir_all(work.join("assets/fonts")).unwrap();
    std::fs::copy(font, work.join("assets/fonts/NewYork.ttf")).unwrap();
    std::fs::copy("/System/Library/Fonts/Supplemental/Chalkduster.ttf", work.join("assets/fonts/Chalkduster.ttf")).ok();
    std::fs::write(
        work.join("app.dnx"),
        "theme { font: \"assets/fonts/NewYork.ttf\" }\n\ncomponent App {\n    render {\n        <Text weight={650}>\"Acme\"</Text>\n    }\n}\n",
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "web"]).arg(work.join("app.dnx")).arg("-o").arg(work.join("site")).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let html = std::fs::read_to_string(work.join("site/index.html")).unwrap();
    assert!(html.contains("Acme"), "the first draw is in the page: {}", html);
    assert!(html.contains("<link rel=\"preload\" href=\"assets/fonts/NewYork.ttf?v="), "the theme's font is preloaded: {}", html);
    assert!(html.contains("font-family:\"NewYork\";src:url(\"assets/fonts/NewYork.ttf?v="), "and declared: {}", html);
    assert!(html.contains("font-weight:1 1000"), "a variable font for every weight: {}", html);
    assert!(!html.contains("Chalkduster.ttf"), "a font the draw doesn't use isn't loaded");
    remove_soon(&work);
}

#[test]
fn a_page_shows_its_first_draw_before_its_code() {
    let Some(chrome) = chrome() else { return };
    if Command::new("node").arg("--version").output().is_err() {
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("ely-first-draw-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap();
    let build = |src: &Path, dir: &Path| {
        let out = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "web"]).arg(src).arg("-o").arg(dir).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        std::fs::read_to_string(dir.join("index.html")).unwrap()
    };
    // A draw that depends on the window: the launch screen, not a guess.
    let sized = work.join("sized.dnx");
    std::fs::write(&sized, "component App {\n    render {\n        <Text>{\"Width \" + screen.width()}</Text>\n    }\n}\n").unwrap();
    let html = build(&sized, &work.join("sized"));
    assert!(html.contains("<div id=\"app\"></div>") && html.contains("<div id=\"ely-launch\""), "{}", html);
    // A draw that shows today's date: the visitor's day and time zone, not
    // the build machine's, so the launch screen too.
    let dated = work.join("dated.dnx");
    std::fs::write(&dated, "component App {\n    render {\n        <Text>{\"Today \" + datetime.day(datetime.now())}</Text>\n    }\n}\n").unwrap();
    let html = build(&dated, &work.join("dated"));
    assert!(html.contains("<div id=\"app\"></div>") && html.contains("<div id=\"ely-launch\""), "{}", html);
    // A debug build keeps its top-level variables through a reload (from
    // sessionStorage): that's the runtime's, not a read of the app's, so the
    // first draw stays (gap 106).
    let kept = work.join("kept.dnx");
    std::fs::write(&kept, "var visits = 0\n\ncomponent App {\n    render {\n        <Text>\"Welcome back\"</Text>\n    }\n}\n").unwrap();
    let html = build(&kept, &work.join("kept"));
    assert!(html.contains("Welcome back") && !html.contains("<div id=\"ely-launch\""), "{}", html);
    // A first draw past the pipe's 64 KB (a landing page): all of it, not
    // the launch screen (gap 48).
    let big = work.join("big.dnx");
    let rows: String = (0..1200).map(|i| format!("            <Text>\"Row {} of a long page that has to reach the crawlers\"</Text>\n", i)).collect();
    std::fs::write(&big, format!("component App {{\n    render {{\n        <Column>\n{}        </Column>\n    }}\n}}\n", rows)).unwrap();
    let html = build(&big, &work.join("big"));
    assert!(html.contains("Row 1199 of") && !html.contains("<div id=\"ely-launch\""), "the big first draw was cut short");
    // The splash: in the page, and where the app draws it.
    let dir = work.join("page");
    let html = build(&root.join("examples/splash.dnx"), &dir);
    assert!(html.contains("Acme") && !html.contains("<div id=\"ely-launch\""), "{}", html);
    std::fs::copy(root.join("tests/web/harness.html"), dir.join("test.html")).unwrap();
    std::fs::write(
        dir.join("app.test.js"),
        r##"const rects = (doc) => [...doc.querySelectorAll("#app *")].map((e) => {
  const r = e.getBoundingClientRect();
  return e.tagName + " " + [r.x, r.y, r.width, r.height].map((n) => Math.round(n * 10) / 10).join(",");
});
export default async (t) => {
  await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
  const live = rects(document);
  const html = (await (await fetch("index.html")).text()).replace(/<script[\s\S]*?<\/script>/g, "");
  const f = document.createElement("iframe");
  f.style.cssText = `position:fixed;left:0;top:0;width:${innerWidth}px;height:${innerHeight}px;border:0;opacity:0`;
  f.srcdoc = html;
  document.body.appendChild(f);
  await new Promise((r) => (f.onload = r));
  await new Promise((r) => setTimeout(r, 50));
  const pre = rects(f.contentDocument);
  f.remove();
  t.eq(pre.length, live.length, "the page holds the whole first draw");
  t.eq(pre.join(" | "), live.join(" | "), "each view is where the app draws it");
  t.eq(document.querySelectorAll("style[data-ely-pre]").length, 0, "the page's copy of the style goes");
};
"##,
    )
    .unwrap();
    let port = serve(dir.clone());
    let out = Command::new("node").arg(root.join("tests/web/drive.mjs")).arg(&chrome).arg(format!("http://127.0.0.1:{}/test.html", port)).arg(work.join("profile")).output().unwrap();
    remove_soon(&work);
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "PASS", "{}", String::from_utf8_lossy(&out.stderr));
}

/// `--target webgpu`: a game built with the native game runtime in
/// WebAssembly draws with WebGPU in Chrome: shapes, a picture from its
/// assets (with its transparent pixels), and a background task's answer
/// (a Web Worker). Skipped where Chrome, Node, the wasm32 target or
/// wasm-bindgen's tool isn't installed, or Chrome has no WebGPU adapter.
#[test]
fn games_draw_with_webgpu_in_the_browser() {
    let Some(chrome) = chrome() else {
        eprintln!("Chrome isn't installed; skipping the WebGPU test");
        return;
    };
    let targets = Command::new("rustup").args(["target", "list", "--installed"]).output();
    let has_wasm = targets.map(|o| String::from_utf8_lossy(&o.stdout).contains("wasm32-unknown-unknown")).unwrap_or(false);
    let has = |p: &str| Command::new(p).arg("--version").output().is_ok_and(|o| o.status.success());
    if !has_wasm || !has("node") || !has("wasm-bindgen") {
        eprintln!("wasm32-unknown-unknown, node or wasm-bindgen isn't installed; skipping the WebGPU test");
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("ely-webgpu-test-{}", std::process::id()));
    let dir = work.join("game");
    let build = Command::new(env!("CARGO_BIN_EXE_elysium"))
        .args(["build", "--target", "webgpu"])
        .arg(root.join("tests/webgpu/game.dn"))
        .arg("-o")
        .arg(&dir)
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&build.stderr).to_string();
    if err.contains("needs wasm-bindgen") {
        eprintln!("{}; skipping the WebGPU test", err.trim());
        return;
    }
    assert!(build.status.success(), "{}", err);
    // Its name shows from the start, until its first frame is done.
    assert!(std::fs::read_to_string(dir.join("index.html")).unwrap().contains("<div id=\"ely-launch\" aria-hidden=\"true\"><div>game</div></div>"));
    for file in ["index.html", "game.js", "game_bg.wasm", "task.js", "assets/walker.png"] {
        assert!(dir.join(file).exists(), "the build has no {}", file);
    }
    let port = serve(dir);
    let out = Command::new("node")
        .arg(root.join("tests/web/webgpu.mjs"))
        .arg(&chrome)
        .arg(format!("http://127.0.0.1:{}/index.html", port))
        .arg(work.join("profile"))
        // The square, the picture's middle and its transparent corner, the background.
        .arg("[[25,25],[134,26],[106,6],[280,90]]")
        .output()
        .unwrap();
    remove_soon(&work);
    let report = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if report.contains("\"adapter\":false") {
        eprintln!("Chrome has no WebGPU adapter here; skipping the WebGPU test ({})", report);
        return;
    }
    assert!(report.contains("\"errors\":[]"), "{}", report);
    assert!(report.contains("\"pixels\":[[0,255,0],[231,76,60],[16,32,48],[16,32,48]]"), "{}", report);
}

/// What a page of tests/webgpu shows in Chrome, as webgpu.mjs reports it;
/// None where it can't run (see above).
fn view_report(page: &str, points: &str) -> Option<String> {
    let watch = r#"{ const on = [...document.querySelectorAll("canvas")].filter((c) => { const s = getComputedStyle(c); return s.display !== "none" && s.opacity !== "0"; }); return on.length ? on.map((c) => c.$elyOver ? "WebGPU" : "2D").join("+") : null; }"#;
    view_watched(page, points, watch)
}

/// The same, with what `watch` (the body of a JavaScript function) said as
/// the page went on, each answer once, in "states".
fn view_watched(page: &str, points: &str, watch: &str) -> Option<String> {
    let chrome = chrome()?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("damn-view-{}-{}", page, std::process::id()));
    let dir = work.join("site");
    let build = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "web"]).arg(root.join("tests/webgpu").join(page)).arg("-o").arg(&dir).output().unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    if !dir.join("gpu/view.js").exists() {
        eprintln!("no WebGPU renderer built here; skipping ({})", String::from_utf8_lossy(&build.stderr).trim());
        remove_soon(&work);
        return None;
    }
    let port = serve(dir);
    let out = Command::new("node")
        .arg(root.join("tests/web/webgpu.mjs"))
        .arg(&chrome)
        .arg(format!("http://127.0.0.1:{}/index.html", port))
        .arg(work.join("profile"))
        .arg(points)
        .env("STATES", if page == "gives_back.dnx" { "3" } else { "2" })
        .env("WATCH", watch)
        .output()
        .unwrap();
    remove_soon(&work);
    let report = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if report.contains("\"adapter\":false") {
        eprintln!("Chrome has no WebGPU adapter here; skipping ({})", report);
        return None;
    }
    Some(report)
}

/// A <Game> view drawn with WebGPU reads JPEG and WebP pictures, and a
/// picture that can't be read is named and left out.
#[test]
fn a_view_draws_jpegs_and_goes_on_without_a_broken_picture() {
    // The JPEG, the WebP, what comes after the broken one, and where it would be.
    let Some(report) = view_report("pictures.dnx", "[[40,40],[140,40],[240,40],[240,130]]") else { return };
    assert!(report.contains("\"pixels\":[[40,91,200],[200,60,40],[0,255,0],[16,32,48]]"), "{}", report);
    assert!(report.contains("\"states\":[\"2D\",\"WebGPU\"]"), "{}", report);
    // (Once from the canvas, once from the renderer.)
    assert!(report.matches("can't load the image").count() == 2, "{}", report);
}

/// A <Game> view fetches only the files it draws: one from the start, one
/// that only the WebGPU renderer draws, and none of the others in assets/.
#[test]
fn a_view_fetches_only_what_it_draws() {
    let watch = r#"{ return performance.getEntriesByType("resource").map((e) => e.name.match(/assets\/([^?]*)/)?.[1]).filter(Boolean).join("+") || null; }"#;
    let Some(report) = view_watched("asks.dnx", "[[40,40],[140,40]]", watch) else { return };
    assert!(report.contains("\"pixels\":[[40,91,200],[200,60,40]]"), "{}", report);
    assert!(report.contains("+red.webp") && !report.contains("broken") && !report.contains("walker") && !report.contains("still"), "{}", report);
}

/// An error of the WebGPU renderer's own sends the view back to its 2D canvas.
#[test]
fn a_view_goes_back_to_its_canvas_when_the_renderer_fails() {
    let Some(report) = view_report("gives_back.dnx", "[[40,40]]") else { return };
    assert!(report.contains("\"pixels\":[[0,255,0]]"), "{}", report);
    assert!(report.contains("\"states\":[\"2D\",\"WebGPU\",\"2D\"]"), "{}", report);
}

/// A page's <Game> view keeps its 2D canvas until WebGPU has drawn a whole
/// frame of it, so it's never blank between the two. Skipped as above.
#[test]
fn a_view_shows_a_whole_frame_from_the_start() {
    let Some(chrome) = chrome() else { return };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("damn-view-gpu-{}", std::process::id()));
    let dir = work.join("site");
    let build = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "web"]).arg(root.join("tests/screens/game_view_gpu.dnx")).arg("-o").arg(&dir).output().unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    if !dir.join("gpu/view.js").exists() {
        eprintln!("no WebGPU renderer built here; skipping ({})", String::from_utf8_lossy(&build.stderr).trim());
        remove_soon(&work);
        return;
    }
    let port = serve(dir);
    // Which canvases show, and whether the renderer's has a frame to show.
    let watch = r#"{ const all = [...document.querySelectorAll("canvas")]; if (!all.length) return null; const on = all.filter((c) => { const s = getComputedStyle(c); return s.display !== "none" && s.opacity !== "0"; }); return on.map((c) => c.$elyOver ? "WebGPU" : "2D").join("+"); }"#;
    let out = Command::new("node")
        .arg(root.join("tests/web/webgpu.mjs"))
        .arg(&chrome)
        .arg(format!("http://127.0.0.1:{}/index.html", port))
        .arg(work.join("profile"))
        .arg("[[5,5]]")
        .env("WATCH", watch)
        .output()
        .unwrap();
    remove_soon(&work);
    let report = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if report.contains("\"adapter\":false") {
        eprintln!("Chrome has no WebGPU adapter here; skipping ({})", report);
        return;
    }
    assert!(report.contains("\"errors\":[]"), "{}", report);
    assert!(report.contains("\"states\":[\"2D\",\"WebGPU\"]"), "{}", report);
}

/// damn.json's ui.browser.paths: screens at real paths (/house/3) through
/// the history API, a section in the address's hash (/#plans), Links with
/// those hrefs, and the files a static host needs to serve any path.
#[test]
fn screens_at_real_paths() {
    let Some(chrome) = chrome() else { return };
    if Command::new("node").arg("--version").output().is_err() {
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("ely-paths-{}", std::process::id()));
    remove_soon(&work);
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("damn.json"), "{\"name\": \"paths\", \"version\": \"0.1.0\", \"ui\": {\"browser\": {\"paths\": true}}}\n").unwrap();
    std::fs::write(
        work.join("app.dnx"),
        r##"component App {
    render {
        <Column spacing={24}>
            <Link to="/house/3">"Oak Lane"</Link>
            <Link to="/#plans">"Plans"</Link>
            <Text>{"At " + nav.path() + " " + (nav.section() ?? "-")}</Text>
            <Column anchor="plans" minHeight={900}>
                <Text>"Plans"</Text>
            </Column>
            <Column minHeight={900}>
                <Text>"End"</Text>
            </Column>
        </Column>
    }
}
"##,
    )
    .unwrap();
    let dir = work.join("site");
    let build = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "web"]).arg(work.join("app.dnx")).arg("-o").arg(&dir).output().unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let index = std::fs::read_to_string(dir.join("index.html")).unwrap();
    assert!(index.contains("<base href=\"/\">") && index.contains("name=\"ely-paths\""), "{}", index);
    assert_eq!(std::fs::read_to_string(dir.join("404.html")).unwrap(), index, "404.html is the page");
    assert!(std::fs::read_to_string(dir.join("_redirects")).unwrap().contains("/index.html  200"));
    // The harness, opened at /house/3 as the page would be.
    let harness = std::fs::read_to_string(root.join("tests/web/harness.html")).unwrap();
    let harness = harness.replacen("<head>", "<head><base href=\"/\"><meta name=\"ely-paths\" content=\"1\">", 1);
    std::fs::write(dir.join("test.html"), harness).unwrap();
    std::fs::write(
        dir.join("app.test.js"),
        r##"export const address = "/house/3";
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
// Up to 5 seconds: a busy computer can take longer than a smooth scroll.
const until = async (ok) => { for (let i = 0; i < 100 && !ok(); i++) await wait(50); };
export default async (t) => {
  const at = () => t.texts().find((s) => s.startsWith("At "));
  const top = () => Math.round(document.querySelector('[data-ely-anchor="plans"]').getBoundingClientRect().top);
  t.eq(at(), "At /house/3 -", "the path is the address's own");
  const links = [...document.querySelectorAll("a.ely-link")];
  t.eq(links.map((a) => a.getAttribute("href")), ["/house/3", "/#plans"], "real hrefs");
  links[1].click();
  await until(() => location.hash === "#plans" && top() === 0);
  t.eq([location.pathname, location.hash], ["/", "#plans"], "a section is the hash");
  t.eq(at(), "At / plans", "nav.section()");
  t.eq(top(), 0, "scrolled to it");
  history.back();
  await until(() => at() === "At /house/3 -");
  t.eq(at(), "At /house/3 -", "Back");
};
"##,
    )
    .unwrap();
    let port = serve(dir.clone());
    let out = Command::new("node").arg(root.join("tests/web/drive.mjs")).arg(&chrome).arg(format!("http://127.0.0.1:{}/test.html", port)).arg(work.join("profile")).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "PASS");

    // `--hash` builds the same project with screens in the hash instead.
    let hashed = work.join("hashed");
    let build = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "web", "--hash"]).arg(work.join("app.dnx")).arg("-o").arg(&hashed).output().unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    assert!(!std::fs::read_to_string(hashed.join("index.html")).unwrap().contains("ely-paths") && !hashed.join("404.html").exists(), "--hash: no real paths");

    // `--base /docs/`: served from a folder, its screens' paths under it.
    let sub = work.join("sub");
    let build = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "web", "--paths", "--base", "/docs/"]).arg(work.join("app.dnx")).arg("-o").arg(&sub).output().unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let index = std::fs::read_to_string(sub.join("index.html")).unwrap();
    assert!(index.contains("<base href=\"/docs/\">") && index.contains("content=\"/docs/\""), "{}", index);
    assert_eq!(std::fs::read_to_string(sub.join("_redirects")).unwrap(), "/docs/*  /docs/index.html  200\n");
    let site = work.join("site2");
    std::fs::create_dir_all(&site).unwrap();
    std::fs::rename(&sub, site.join("docs")).unwrap();
    let harness = std::fs::read_to_string(root.join("tests/web/harness.html")).unwrap();
    let harness = harness.replacen("<head>", "<head><base href=\"/docs/\"><meta name=\"ely-paths\" content=\"/docs/\">", 1);
    std::fs::write(site.join("docs/test.html"), harness).unwrap();
    std::fs::write(
        site.join("docs/app.test.js"),
        r##"export const address = "/docs/house/3";
export default async (t) => {
  t.eq(t.texts().find((s) => s.startsWith("At ")), "At /house/3 -", "the path under the folder");
  t.eq([...document.querySelectorAll("a.ely-link")].map((a) => a.getAttribute("href")), ["/docs/house/3", "/docs/#plans"], "hrefs in the folder");
};
"##,
    )
    .unwrap();
    let port = serve(site.clone());
    let out = Command::new("node").arg(root.join("tests/web/drive.mjs")).arg(&chrome).arg(format!("http://127.0.0.1:{}/docs/test.html", port)).arg(work.join("profile2")).output().unwrap();
    remove_soon(&work);
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "PASS", "{}", String::from_utf8_lossy(&out.stderr));
}

/// Remove a test's folder, trying again for a moment while Chrome, just
/// stopped, finishes writing its profile there.
fn remove_soon(dir: &Path) {
    for _ in 0..20 {
        if std::fs::remove_dir_all(dir).is_ok() || !dir.exists() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

/// React components from an npm package as tags (RFC 0005): the build adds
/// React to the project's package.json, installs with npm and bundles with
/// esbuild; tests/npm/rate.test.js checks props, callbacks, React's own
/// state, the package's style sheet and Damn views inside, debug and
/// release. The package is tests/npm/stars, a local one; React and esbuild
/// come from npm's cache when it has them. `damn add` adds the package
/// unported, and other targets refuse the import.
/// Skipped without Chrome, Node or npm.
#[test]
fn react_components_from_npm_draw_in_the_page() {
    let Some(chrome) = chrome() else { return };
    let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
    if Command::new("node").arg("--version").output().is_err() || Command::new(npm).arg("--version").output().is_err() {
        eprintln!("no node or npm here; skipping the React test");
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("ely-react-{}", std::process::id()));
    let proj = work.join("proj");
    std::fs::create_dir_all(proj.join("stars")).unwrap();
    for f in ["package.json", "index.js", "style.css"] {
        std::fs::copy(root.join("tests/npm/stars").join(f), proj.join("stars").join(f)).unwrap();
    }
    std::fs::copy(root.join("tests/npm/rate.dnx"), proj.join("rate.dnx")).unwrap();
    // `damn add` of a React package adds it to package.json, unported.
    let add = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["add", "./stars"]).current_dir(&proj).env("npm_config_prefer_offline", "true").output().unwrap();
    let said = String::from_utf8_lossy(&add.stdout).to_string();
    assert!(add.status.success() && said.contains("is a React package") && said.contains("import \"npm:elysium-test-stars\""), "{}{}", said, String::from_utf8_lossy(&add.stderr));
    assert!(!proj.join("damn_modules").exists() && !proj.join("elysium_modules").exists(), "not ported");
    let harness = std::fs::read_to_string(root.join("tests/web/harness.html")).unwrap().replacen("<div id=\"app\"></div>", "<link rel=\"stylesheet\" href=\"./npm.css\">\n<div id=\"app\"></div>\n<script src=\"./npm.js\"></script>", 1);
    for release in [false, true] {
        let dir = work.join(if release { "release" } else { "debug" });
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_elysium"));
        cmd.args(["build", "--target", "web"]).env("npm_config_prefer_offline", "true");
        if release {
            cmd.arg("--release");
        }
        let build = cmd.arg(proj.join("rate.dnx")).arg("-o").arg(&dir).output().unwrap();
        assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
        let pkg = std::fs::read_to_string(proj.join("package.json")).unwrap();
        assert!(pkg.contains("\"react\": \"^19") && pkg.contains("\"esbuild\""), "React and esbuild are added: {}", pkg);
        assert!(std::fs::read_to_string(dir.join("licenses.txt")).unwrap().contains("react "), "the licenses are listed");
        std::fs::write(dir.join("test.html"), &harness).unwrap();
        std::fs::copy(root.join("tests/npm/rate.test.js"), dir.join("app.test.js")).unwrap();
        let port = serve(dir.clone());
        let out = Command::new("node").arg(root.join("tests/web/drive.mjs")).arg(&chrome).arg(format!("http://127.0.0.1:{}/test.html", port)).arg(work.join(format!("profile-{}", release))).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "PASS", "release: {}", release);
    }
    let other = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "flutter"]).arg(proj.join("rate.dnx")).arg("-o").arg(work.join("flutter")).output().unwrap();
    assert!(!other.status.success() && String::from_utf8_lossy(&other.stderr).contains("it runs on the web (--target web)"), "{}", String::from_utf8_lossy(&other.stderr));
    remove_soon(&work);
}

/// damn.json's "storagePrefix": a page's storage keys start with it ("" for
/// the keys an older site already keeps in localStorage); without it, with
/// the runtime's own prefix.
#[test]
fn storage_prefix_from_damn_json() {
    let work = std::env::temp_dir().join(format!("ely-prefix-{}", std::process::id()));
    remove_soon(&work);
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("app.dnx"), "component App {\n    render {\n        <Text>{storage.get(\"mcwh:lang\") ?? \"none\"}</Text>\n    }\n}\n").unwrap();
    let build = |out: &str| {
        let dir = work.join(out);
        let b = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "web"]).arg(work.join("app.dnx")).arg("-o").arg(&dir).output().unwrap();
        assert!(b.status.success(), "{}", String::from_utf8_lossy(&b.stderr));
        std::fs::read_to_string(dir.join("app.js")).unwrap()
    };
    assert!(!build("plain").contains("globalThis.__elyStoragePrefix = \""));
    std::fs::write(work.join("damn.json"), "{\"name\": \"prefix\", \"version\": \"0.1.0\", \"storagePrefix\": \"\"}\n").unwrap();
    assert!(build("site").contains("globalThis.__elyStoragePrefix = \"\";"));
}

/// Open the page `dir` serves in Chrome and run `script` in it (tests/web);
/// what it says: PASS, or what went wrong.
fn drive(chrome: &Path, dir: &Path, script: &str, profile: &Path) -> String {
    let port = serve(dir.to_path_buf());
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = Command::new("node")
        .arg(root.join("tests/web/drive.mjs"))
        .arg(chrome)
        .arg(format!("http://127.0.0.1:{}/index.html", port))
        .arg(profile)
        .env("DRIVE_SCRIPT", root.join("tests/web").join(script))
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// `storage.session` is the tab's own storage, and `screen.hidden()` and
/// `screen.onShow` follow the tab to the background and back.
#[test]
fn a_page_knows_when_it_is_away() {
    let Some(chrome) = chrome() else { return };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("ely-away-{}", std::process::id()));
    for release in [false, true] {
        let dir = work.join(if release { "release" } else { "debug" });
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_elysium"));
        cmd.args(["build", "--target", "web"]);
        if release {
            cmd.arg("--release");
        }
        let b = cmd.arg(root.join("tests/screens/away.dnx")).arg("-o").arg(&dir).output().unwrap();
        assert!(b.status.success(), "{}", String::from_utf8_lossy(&b.stderr));
        assert_eq!(drive(&chrome, &dir, "away.drive.js", &work.join(format!("profile-{}", release))), "PASS", "release: {}", release);
    }
    remove_soon(&work);
}

/// damn.json's `ui.browser.offline`: the page opens with no network after
/// its first visit (a screen's own address too), a new version shows at the
/// next load and replaces the kept one, a slow network gets the kept page,
/// and `false` takes it all away again. Over three builds of one app.
#[test]
fn a_page_opens_with_no_network() {
    let Some(chrome) = chrome() else { return };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("ely-offline-{}", std::process::id()));
    let src = work.join("src");
    for d in ["assets", "public", "messages"] {
        std::fs::create_dir_all(src.join(d)).unwrap();
    }
    for f in ["app.dnx", "damn.json", "assets/dot.svg", "public/manifest.webmanifest"] {
        std::fs::copy(root.join("tests/web/offline").join(f), src.join(f)).unwrap();
    }
    std::fs::write(src.join("public/robots.txt"), "User-agent: *\n").unwrap();
    let build = |out: &str| {
        let b = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "web", "--release"]).arg(src.join("app.dnx")).arg("-o").arg(work.join(out)).output().unwrap();
        assert!(b.status.success(), "{}", String::from_utf8_lossy(&b.stderr));
        std::fs::read_to_string(work.join(out).join("sw.js")).unwrap_or_default()
    };
    let edit = |file: &str, from: &str, to: &str| {
        let text = std::fs::read_to_string(src.join(file)).unwrap();
        assert!(text.contains(from));
        std::fs::write(src.join(file), text.replace(from, to)).unwrap();
    };
    let sw = build("one");
    assert!(sw.contains("[\"assets/dot.svg?v=") && sw.contains("[\"\",\"\"]") && !sw.contains("robots.txt"), "{}", sw);
    assert!(std::fs::read_to_string(work.join("one/index.html")).unwrap().contains("<link rel=\"manifest\" href=\"./manifest.webmanifest\">"));
    edit("app.dnx", "Version one", "Version two");
    build("two");
    edit("damn.json", "\"offline\": true", "\"offline\": false");
    assert!(build("gone").contains("unregister()"));
    let out = Command::new("node").arg(root.join("tests/web/offline.mjs")).arg(&chrome).arg(work.join("profile")).args(["one", "two", "gone"].map(|b| work.join(b))).output().unwrap();
    let expected = "\
first visit: Version one at /
offline: Version one at /
offline, a screen: Version one at /house/3
offline, the API: no network
a new version: Version two at /
the API: from the server
kept versions: 2
a slow network: Version two at /
within its time: true
offline again: Version two at /
given up: Version two at /
left: 0
";
    assert_eq!(String::from_utf8_lossy(&out.stdout), expected, "{}", String::from_utf8_lossy(&out.stderr));
    // Each language's page and its text are kept, not the copies for hosts.
    edit("damn.json", "\"offline\": false", "\"offline\": true");
    edit("damn.json", "\"version\"", "\"languages\": [\"en\", \"es\"], \"version\"");
    for (l, t) in [("en", "Hello"), ("es", "Hola")] {
        std::fs::write(src.join(format!("messages/{}.json", l)), format!("{{\"hi\": \"{}\"}}", t)).unwrap();
    }
    edit("app.dnx", "\"Version two at \"", "locale.t(\"hi\")");
    let sw = build("two");
    assert!(sw.contains("[\"es/\",\"\"]") && sw.contains("[\"text-es.js?v=") && sw.contains("PAGES = new Set([\"\",\"es/\"])") && !sw.contains("lang-es"), "{}", sw);
    // Without the setting, no service worker (an earlier build's goes).
    edit("damn.json", ", \"offline\": true", "");
    assert_eq!(build("two"), "");
    remove_soon(&work);
}
