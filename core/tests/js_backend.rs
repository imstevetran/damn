//! Phase 6: the JavaScript backend runs the examples with the output they
//! promise. Each `tests/js_expected/<name>.out` holds the expected stdout of
//! `examples/<name>.ely`; `<name>.exit` holds the exit code when it isn't 0.
//! Skipped (with a note) where Node.js isn't installed.

use std::path::Path;
use std::process::Command;

#[test]
fn examples_run_on_node_with_expected_output() {
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("node isn't installed; skipping the JavaScript backend test");
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let expected_dir = root.join("tests/js_expected");
    let work = std::env::temp_dir().join(format!("ely-js-test-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap();
    let mut files: Vec<_> = std::fs::read_dir(&expected_dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().map_or(false, |e| e == "out"))
        .collect();
    files.sort();
    assert!(!files.is_empty());
    let mut failures = Vec::new();
    for out_file in files {
        let name = out_file.file_stem().unwrap().to_string_lossy().to_string();
        // An app may be written with tags (`.elyx`).
        let example = root.join("examples").join(format!("{}.dn", name));
        let example = if example.exists() { example } else { example.with_extension("dnx") };
        let expected = std::fs::read_to_string(&out_file).unwrap();
        let expected_code: i32 = std::fs::read_to_string(expected_dir.join(format!("{}.exit", name)))
            .map(|s| s.trim().parse().unwrap())
            .unwrap_or(0);
        let run = Command::new(env!("CARGO_BIN_EXE_elysium"))
            .args(["run", "--target", "js"])
            .arg(&example)
            .current_dir(&work)
            .output()
            .expect("run elysium");
        check(&name, "", &run, &expected, expected_code, &mut failures);
        // The release build (minified) does the same: its optimizer may
        // not change what a program does (gap 114).
        let small = work.join(format!("{}.release.js", name));
        let built = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "js", "--release"]).arg(&example).arg("-o").arg(&small).current_dir(&work).output().expect("build elysium");
        if !built.status.success() {
            failures.push(format!("{} (--release): the build failed\n{}", name, String::from_utf8_lossy(&built.stderr)));
            continue;
        }
        let run = Command::new("node").arg(&small).current_dir(&work).output().expect("run node");
        check(&name, " (--release)", &run, &expected, expected_code, &mut failures);
    }
    let _ = std::fs::remove_dir_all(&work);
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// Whether a run printed `expected` and ended with `expected_code`.
fn check(name: &str, how: &str, run: &std::process::Output, expected: &str, expected_code: i32, failures: &mut Vec<String>) {
    let stdout = String::from_utf8_lossy(&run.stdout);
    let code = run.status.code().unwrap_or(-1);
    // Git on Windows may check the expected files out with CRLF.
    let same = stdout.replace("\r\n", "\n").trim_end() == expected.replace("\r\n", "\n").trim_end();
    if !same || code != expected_code {
        failures.push(format!(
            "{}{}: exit {} (expected {})\n--- got\n{}\n--- expected\n{}\n--- stderr\n{}",
            name,
            how,
            code,
            expected_code,
            stdout,
            expected,
            String::from_utf8_lossy(&run.stderr)
        ));
    }
}

/// Plan item 11: a crash names the Damn lines it went through, in the
/// file each function is in (through the source map Node reads).
#[test]
fn a_crash_names_the_elysium_lines() {
    if Command::new("node").arg("--version").output().is_err() {
        return;
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/source_maps");
    let run = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["run", "--target", "js", "main.dn"]).current_dir(&dir).output().unwrap();
    let err = String::from_utf8_lossy(&run.stderr);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "start\n");
    assert!(err.starts_with("error: position 4 is outside the list (it has 2 items)\n"), "{}", err);
    assert!(err.contains("  at lib_half (lib.dn:3)\n  at main (main.dn:5)\n"), "{}", err);
}

/// On Dart too: the runtime reads the line table the compiler adds.
#[test]
fn a_dart_crash_names_the_elysium_lines() {
    if Command::new("dart").arg("--version").output().is_err() {
        return;
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/source_maps");
    let run = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["run", "--target", "dart", "main.dn"]).current_dir(&dir).output().unwrap();
    let err = String::from_utf8_lossy(&run.stderr);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "start\n");
    assert!(err.starts_with("error: position 4 is outside the list (it has 2 items)\n"), "{}", err);
    assert!(err.contains("  at lib_half (lib.dn:3)\n  at main (main.dn:5)\n"), "{}", err);
}

/// And natively: each function notes the line it's on, and an error leaving
/// it adds that place (the same lines as on Node and Dart).
#[test]
fn a_native_crash_names_the_elysium_lines() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/source_maps");
    let run = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["run", "--target", "native", "main.dn"]).current_dir(&dir).output().unwrap();
    let err = String::from_utf8_lossy(&run.stderr).replace("\r\n", "\n");
    assert_eq!(String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n"), "start\n");
    assert!(err.starts_with("error: position 4 is outside the list (it has 2 items)\n"), "{}", err);
    assert!(err.contains("  at lib_half (lib.dn:3)\n  at main (main.dn:5)\n"), "{}", err);
}

/// A page (minified) carries app.js.map, naming the source files from the program's
/// folder (with their text), so the browser's tools show the .elyx lines.
#[test]
fn a_page_has_a_source_map() {
    if Command::new("node").arg("--version").output().is_err() {
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = std::env::temp_dir().join(format!("ely-js-map-{}", std::process::id()));
    let build = Command::new(env!("CARGO_BIN_EXE_elysium"))
        .args(["build", "--release", "--target", "web", "--source-maps"])
        .arg(root.join("examples/todo_app.dnx"))
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let js = std::fs::read_to_string(out.join("app.js")).unwrap();
    assert!(js.ends_with("//# sourceMappingURL=app.js.map\n"));
    assert!(!js.contains('\u{1}'));
    // Node's own reader: where do two lines of `summary` come from?
    let check = r#"
        const { SourceMap } = require("module"); const fs = require("fs"); const d = process.argv[1];
        const m = new SourceMap(JSON.parse(fs.readFileSync(d + "/app.js.map", "utf8")));
        const lines = fs.readFileSync(d + "/app.js", "utf8").split("\n");
        // The page is minified: find each piece's place within its line.
        const find = (re) => { for (const [i, l] of lines.entries()) { const c = l.search(re); if (c >= 0) return m.findEntry(i, c); } return {}; };
        const at = (re) => { const e = find(re); return e.originalSource + ":" + (e.originalLine + 1); };
        console.log(m.payload.sources.join(","), at(/"All done!"/), at(/" left"/), m.payload.sourcesContent[0].length > 0, find(/this\.todos=\w+\.add\(/).originalLine + 1);
    "#;
    let node = Command::new("node").args(["-e", check]).arg(&out).output().unwrap();
    let _ = std::fs::remove_dir_all(&out);
    assert_eq!(String::from_utf8_lossy(&node.stdout).trim(), "todo_app.dnx todo_app.dnx:28 todo_app.dnx:30 true 54", "{}", String::from_utf8_lossy(&node.stderr));
}

/// A page built to put online doesn't carry its source: no source map in
/// the folder or named by the page, and none of the program's comments
/// or names left in the code. The map (with the source) is kept in
/// Damn's cache for reading crash reports.
#[test]
fn a_page_does_not_ship_its_source() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = std::env::temp_dir().join(format!("ely-js-private-{}", std::process::id()));
    let build = Command::new(env!("CARGO_BIN_EXE_elysium"))
        .args(["build", "--release", "--target", "web"])
        .arg(root.join("examples/todo_app.dnx"))
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let said = String::from_utf8_lossy(&build.stdout).to_string();
    let files: Vec<String> = std::fs::read_dir(&out).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    let js = std::fs::read_to_string(out.join("app.js")).unwrap();
    let _ = std::fs::remove_dir_all(&out);
    assert!(!files.iter().any(|f| f.ends_with(".map")), "{:?}", files);
    assert!(!js.contains("sourceMappingURL"));
    for secret in ["One thing to do", "openCount", "How many todos are still open"] {
        assert!(!js.contains(secret), "the page still has {:?}", secret);
    }
    let kept = said.lines().find_map(|l| l.strip_prefix("The source maps (they hold your source) are kept in ")).and_then(|l| l.strip_suffix(", not in the page"));
    let kept = Path::new(kept.expect(&said));
    assert!(std::fs::read_to_string(kept.join("app.js.map")).unwrap().contains("One thing to do"));
}

/// damn.json `ui.browser.domains`: the page checks where it is first.
#[test]
fn a_page_can_be_kept_to_its_own_site() {
    let dir = std::env::temp_dir().join(format!("ely-js-domains-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/counter.dnx"), dir.join("src/app.dnx")).unwrap();
    std::fs::write(
        dir.join("damn.json"),
        r#"{"name": "locked", "version": "0.1.0", "entry": "src/app.dnx", "ui": {"browser": {"domains": ["shop.example.com", "*.example.org"]}}}"#,
    )
    .unwrap();
    let build = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--release", "--target", "web", "src/app.dnx", "-o", "out"]).current_dir(&dir).output().unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let js = std::fs::read_to_string(dir.join("out/app.js")).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(js.starts_with("{const h=location.hostname.toLowerCase();if(![\"shop.example.com\",\"*.example.org\"]"), "{}", &js[..200.min(js.len())]);
    if Command::new("node").arg("--version").output().is_err() {
        return;
    }
    // The check alone, on a few sites: which start?
    let check = js.lines().next().unwrap().replace("document.body.textContent=", "void ");
    let script = format!(
        "for (const h of ['shop.example.com','a.example.org','example.org','evil.com','localhost','shop.example.com.evil.com']) {{ globalThis.location = {{hostname: h}}; try {{ {check} console.log(h, 'runs'); }} catch (e) {{ console.log(h, 'stops'); }} }}"
    );
    let out = Command::new("node").args(["-e", &script]).output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "shop.example.com runs\na.example.org runs\nexample.org runs\nevil.com stops\nlocalhost runs\nshop.example.com.evil.com stops\n",
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// damn.json `ui.browser.head` and `ui.browser.public`: what search
/// engines, link previews and analytics read, and files at the site's root.
/// A page whose first draw is a splash keeps it, and the screen the
/// splash moves on to (its timer run ahead) is in <noscript>, for crawlers
/// that don't run the page's code.
#[test]
fn a_splash_page_tells_crawlers_its_next_screen() {
    let dir = std::env::temp_dir().join(format!("ely-js-splash-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("app.dnx"),
        "component App {\n    state ready = false\n\n    render {\n        if ready {\n            <Column>\n                <Text heading={1}>\"Fresh bread every morning\"</Text>\n                <Game width={40} height={40} onFrame={(dt) -> { game.clear(\"#eee\") }} />\n            </Column>\n        } else {\n            <Column onAppear={timer.after(1500, () -> { ready = true })}>\n                <Text>\"Corner Shop\"</Text>\n            </Column>\n        }\n    }\n}\n",
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "web", "app.dnx", "-o", "out"]).current_dir(&dir).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let html = std::fs::read_to_string(dir.join("out/index.html")).unwrap();
    // (Without Node there's no first draw to keep.)
    if html.contains("class=\"ely-text\"") {
        let app = html.split("<noscript>").next().unwrap();
        assert!(app.contains("Corner Shop") && !app.contains("Fresh bread"), "{}", html);
        let crawlers = html.split("<noscript>").nth(1).unwrap_or_default();
        // (A game on that screen runs there too; its canvas, which a crawler
        // can't read, is left out.)
        assert!(crawlers.contains("<h1 class=\"ely-text\">Fresh bread every morning</h1>") && !crawlers.contains("<canvas"), "{}", html);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A site in several languages: a page for each (the first at the root,
/// the others in their folders), drawn in its language, with its title,
/// description and address, and links to the others for search engines.
#[test]
fn a_site_has_a_page_for_each_language() {
    let dir = std::env::temp_dir().join(format!("ely-js-langs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("messages")).unwrap();
    std::fs::write(dir.join("messages/en.json"), r#"{"page": {"title": "Corner Shop", "description": "Fresh bread"}, "hello": "Hello"}"#).unwrap();
    std::fs::write(dir.join("messages/es.json"), r#"{"page": {"title": "La tienda", "description": "Pan fresco"}, "hello": "Hola"}"#).unwrap();
    std::fs::write(dir.join("app.dnx"), "component App {\n    render {\n        <Text>{locale.t(\"hello\") + \" \" + locale.number(1234.5)}</Text>\n    }\n}\n").unwrap();
    std::fs::write(
        dir.join("damn.json"),
        r#"{"name": "Shop", "version": "0.1.0", "entry": "app.dnx", "languages": ["en", "es"], "ui": {"browser": {"paths": true, "head": {"description": "A shop", "canonical": "https://shop.example.com"}}}}"#,
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "web", "app.dnx", "-o", "out"]).current_dir(&dir).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let links = [
        r#"<link rel="alternate" hreflang="en" href="https://shop.example.com/">"#,
        r#"<link rel="alternate" hreflang="es" href="https://shop.example.com/es/">"#,
        r#"<link rel="alternate" hreflang="x-default" href="https://shop.example.com/">"#,
        r#"<meta name="ely-languages" content="es">"#,
    ];
    let page = |path: &str, tags: &[&str], drawn: &str| {
        let html = std::fs::read_to_string(dir.join(path)).unwrap();
        for tag in tags.iter().chain(links.iter()) {
            assert!(html.contains(tag), "{} isn't in {}:\n{}", tag, path, html);
        }
        // Drawn in its language (where Node is, to draw it).
        if html.contains("class=\"ely-text\"") {
            assert!(html.contains(drawn), "{} isn't drawn in {}:\n{}", drawn, path, html);
        }
    };
    page(
        "out/index.html",
        &[r#"<html lang="en">"#, "<title>Corner Shop</title>", r#"<meta name="description" content="Fresh bread">"#, r#"<link rel="canonical" href="https://shop.example.com">"#, r#"<meta property="og:locale" content="en">"#],
        "Hello 1,234.5",
    );
    page(
        "out/es/index.html",
        &[r#"<html lang="es">"#, "<title>La tienda</title>", r#"<meta name="description" content="Pan fresco">"#, r#"<link rel="canonical" href="https://shop.example.com/es/">"#, r#"<meta property="og:locale" content="es">"#, r#"<base href="/">"#],
        "Hola 1234,5",
    );
    assert_eq!(std::fs::read_to_string(dir.join("out/_redirects")).unwrap(), "/es/*  /lang-es/  200\n/*  /index.html  200\n");
    // In a build to put online, each language's text is in its own file, which
    // its page loads before the app; app.js has the default language's only.
    let out = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--release", "--target", "web", "app.dnx", "-o", "out"]).current_dir(&dir).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    page("out/es/index.html", &[r#"<html lang="es">"#], "Hola 1234,5");
    let read = |path: &str| std::fs::read_to_string(dir.join(path)).unwrap();
    assert!(read("out/text-es.js").contains("Hola") && !read("out/app.js").contains("Hola") && read("out/app.js").contains("Hello"));
    assert!(!dir.join("out/text-en.js").exists());
    let es = read("out/es/index.html");
    let (text, app) = (es.find("<script src=\"./text-es.js?v=").unwrap(), es.find("src=\"./app.js").unwrap());
    assert!(text < app && !read("out/index.html").contains("text-es.js"));
    // Each language's page at /lang-es/ too, for its rule to serve.
    assert!(std::fs::read_to_string(dir.join("out/lang-es/index.html")).unwrap().contains(r#"<html lang="es">"#));
    assert!(dir.join("out/404.html").exists());
    // On Cloudflare: only the languages' rules (it applies them before its
    // files, and its single-page fallback serves the rest), and no 404.html.
    std::fs::write(
        dir.join("damn.json"),
        r#"{"name": "Shop", "version": "0.1.0", "entry": "app.dnx", "languages": ["en", "es"], "ui": {"browser": {"paths": true, "host": "cloudflare"}}}"#,
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "web", "app.dnx", "-o", "out"]).current_dir(&dir).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("out/_redirects")).unwrap(), "/es/*  /lang-es/  200\n");
    assert!(!dir.join("out/404.html").exists());
    // A language that can't be a folder is refused.
    std::fs::write(dir.join("messages/app.js.json"), "{}").unwrap();
    std::fs::write(dir.join("damn.json"), r#"{"name": "Shop", "version": "0.1.0", "entry": "app.dnx", "languages": ["en", "app.js"]}"#).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "web", "app.dnx", "-o", "out"]).current_dir(&dir).output().unwrap();
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("can't be a folder of the site"), "{}", String::from_utf8_lossy(&out.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_page_has_its_head_tags_and_root_files() {
    let dir = std::env::temp_dir().join(format!("ely-js-head-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("public/.well-known")).unwrap();
    std::fs::write(dir.join("public/robots.txt"), "User-agent: *\nAllow: /\n").unwrap();
    std::fs::write(dir.join("public/.well-known/security.txt"), "Contact: mailto:a@example.com\n").unwrap();
    std::fs::write(dir.join("public/.DS_Store"), "").unwrap();
    std::fs::write(dir.join("card.png"), [0x89, b'P', b'N', b'G']).unwrap();
    std::fs::write(dir.join("site.jsonld"), r#"{"@context": "https://schema.org", "@type": "WebSite", "name": "Oak </script> Lane"}"#).unwrap();
    std::fs::write(dir.join("app.dnx"), "component App {\n    render {\n        <Text>{\"Width \" + screen.width()}</Text>\n    }\n}\n").unwrap();
    let manifest = |head: &str| {
        format!(r#"{{"name": "Oak Lane", "version": "0.1.0", "entry": "app.dnx", "ui": {{"browser": {{"public": "public", "head": {}}}}}}}"#, head)
    };
    std::fs::write(
        dir.join("damn.json"),
        manifest(r#"{"description": "Homes \"on\" Oak & Elm", "canonical": "https://oak.example.com/", "image": "card.png", "jsonld": "site.jsonld", "twitter": "@oak", "analytics": {"google": "G-ABC123", "clarity": "xyz789"}}"#),
    )
    .unwrap();
    let build = || Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "web", "app.dnx", "-o", "out"]).current_dir(&dir).output().unwrap();
    let out = build();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let html = std::fs::read_to_string(dir.join("out/index.html")).unwrap();
    for tag in [
        r#"<meta name="description" content="Homes &quot;on&quot; Oak &amp; Elm">"#,
        r#"<link rel="canonical" href="https://oak.example.com/">"#,
        r#"<meta property="og:title" content="Oak Lane">"#,
        r#"<meta property="og:url" content="https://oak.example.com/">"#,
        r#"<meta property="og:image" content="https://oak.example.com/card.png">"#,
        r#"<meta name="twitter:card" content="summary_large_image">"#,
        r#"<meta name="twitter:site" content="@oak">"#,
        r#"<script type="application/ld+json">{"@context":"https://schema.org","@type":"WebSite","name":"Oak <\/script> Lane"}</script>"#,
        r#"<script async src="https://www.googletagmanager.com/gtag/js?id=G-ABC123"></script>"#,
        r#"gtag("config","G-ABC123")"#,
        r#""https://www.clarity.ms/tag/"+i"#,
        r#""clarity","script","xyz789")"#,
    ] {
        assert!(html.contains(tag), "{} isn't in\n{}", tag, html);
    }
    // The files of `public/` at the root (`.well-known/` too, not .DS_Store),
    // and the picture beside the page.
    assert_eq!(std::fs::read_to_string(dir.join("out/robots.txt")).unwrap(), "User-agent: *\nAllow: /\n");
    assert!(dir.join("out/.well-known/security.txt").is_file() && !dir.join("out/.DS_Store").exists() && dir.join("out/card.png").is_file());
    // A first draw that reads the window's size: shown only once the code
    // runs, but its text is in <noscript> for crawlers that don't run it.
    if Command::new("node").arg("--version").output().is_ok() {
        assert!(html.contains("<div id=\"app\"></div>\n<noscript>") && html.contains("Width "), "{}", html);
    }
    // An id that isn't one, and a file the build writes itself: refused.
    std::fs::write(dir.join("damn.json"), manifest(r#"{"analytics": {"google": "G-1\"><script>"}}"#)).unwrap();
    let out = build();
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("analytics.google"), "{}", String::from_utf8_lossy(&out.stderr));
    std::fs::write(dir.join("public/index.html"), "<p>mine</p>").unwrap();
    std::fs::write(dir.join("damn.json"), manifest("{}")).unwrap();
    let out = build();
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("a file the build writes itself"), "{}", String::from_utf8_lossy(&out.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A --release page is always JavaScript the browser reads: a function the
/// minifier inlines and calls at the start of a loop's body stays in
/// brackets (a statement starting with `function` doesn't parse).
#[test]
fn a_release_page_always_parses() {
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("node isn't installed; skipping");
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = std::env::temp_dir().join(format!("ely-js-release-parse-{}", std::process::id()));
    let build = Command::new(env!("CARGO_BIN_EXE_elysium"))
        .args(["build", "--release", "--target", "web"])
        .arg(root.join("tests/screens/release_trees.dn"))
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let check = Command::new("node").arg("--check").arg(out.join("app.js")).output().unwrap();
    let _ = std::fs::remove_dir_all(&out);
    assert!(check.status.success(), "{}", String::from_utf8_lossy(&check.stderr));
}

/// A test's code is typed like a function's: `1.0 / 60.0` in a spec is a
/// Float division on Node and Dart, as natively.
#[test]
fn specs_pass_on_node_and_dart() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut targets = vec!["native"];
    if Command::new("node").arg("--version").output().is_ok() {
        targets.push("js");
    }
    if Command::new("dart").arg("--version").output().is_ok() {
        targets.push("dart");
    }
    for target in targets {
        for name in ["spec_simple", "spec_example", "spec_main"] {
            let run = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["test", "--target", target]).arg(root.join("examples").join(format!("{}.dn", name))).output().unwrap();
            let out = String::from_utf8_lossy(&run.stdout);
            assert!(run.status.success() && out.contains("ALL TESTS PASSED"), "{} on {}:\n{}\n{}", name, target, out, String::from_utf8_lossy(&run.stderr));
        }
    }
}

/// A web page's `func main` sets its variables where it says, once: a page
/// used to work them out before it ran, ahead of the lines above them.
#[test]
fn a_pages_main_sets_its_variables_in_order() {
    let work = std::env::temp_dir().join(format!("ely-pagemain-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap();
    let src = work.join("m.dn");
    std::fs::write(
        &src,
        "let xs: [Int] = []\n\nfunc main() {\n    xs.push(7)\n    let first = xs[0]\n    game.run(\"G\", 200, 100, (dt) -> {\n        game.text(\"\" + first, 20.0, 20.0, 20.0, \"red\")\n    })\n}\n",
    )
    .unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "web"]).arg(&src).arg("-o").arg(work.join("page")).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let app = std::fs::read_to_string(work.join("page/app.js")).unwrap();
    assert_eq!(app.matches("first = __ely.ati(xs, 0)").count(), 1, "set once, in main");
    let _ = std::fs::remove_dir_all(&work);
}
