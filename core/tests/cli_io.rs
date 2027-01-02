//! Terminal programs read their arguments (`env.args()`) and what's typed or
//! piped in (`console.readLine()`, `console.readAll()`), the same way on
//! every target: through `damn run file -- args`, and as a built program.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn have(tool: &str) -> bool {
    Command::new(tool).arg("--version").output().is_ok()
}

/// Run `cmd` with `input` piped in; what it printed.
fn piped(mut cmd: Command, input: &str) -> String {
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n")
}

fn run(target: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_elysium"));
    cmd.args(["run", "--target", target]).arg(root.join("examples/cli/tally.dn")).args(["--", "--title", "Groceries", "-v", "shop.txt"]);
    piped(cmd, "3 eggs\r\n2 milk\n\nignored\n")
}

const EXPECTED: &str = "Groceries (4 arguments)\nverbose, for: shop.txt\n2 lines, 5 in all\n";

#[test]
fn reads_arguments_and_lines_on_node() {
    if have("node") {
        assert_eq!(run("js"), EXPECTED);
    }
}

#[test]
fn reads_arguments_and_lines_natively() {
    if have("cargo") {
        assert_eq!(run("native"), EXPECTED);
    }
}

#[test]
fn reads_arguments_and_lines_on_dart() {
    if have("dart") {
        assert_eq!(run("dart"), EXPECTED);
    }
}

/// A switch the program lists is that switch, though it starts with "no-"
/// (`--no-open`); one it doesn't list turns its name off (`--no-color`).
#[test]
fn a_listed_switch_may_start_with_no() {
    let work = std::env::temp_dir().join(format!("ely-cli-no-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap();
    let file = work.join("flags.dn");
    std::fs::write(&file, "func main() {\n    print(json.stringify(env.flags([\"no-open\"])))\n}\n").unwrap();
    for (target, tool) in [("js", "node"), ("native", "cargo"), ("dart", "dart")] {
        if have(tool) {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_elysium"));
            cmd.args(["run", "--target", target]).arg(&file).args(["--", "--no-open", "--no-color", "a"]);
            assert_eq!(piped(cmd, ""), "{\"_\":[\"a\"],\"no-open\":true,\"color\":false}\n", "{}", target);
        }
    }
    let _ = std::fs::remove_dir_all(&work);
}

/// A built program gets its own arguments, and `readAll` takes the rest of
/// the input after `readLine`.
#[test]
fn a_built_program_reads_its_own_arguments() {
    if !have("cargo") {
        return;
    }
    let work = std::env::temp_dir().join(format!("ely-cli-io-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap();
    let src = work.join("echo.dn");
    std::fs::write(&src, "func main() {\n    print(env.args())\n    print(console.readLine() ?? \"none\")\n    print(string.trim(console.readAll()))\n    print(console.readLine() ?? \"end\")\n}\n").unwrap();
    let exe = work.join(if cfg!(windows) { "echo.exe" } else { "echo" });
    let build = Command::new(env!("CARGO_BIN_EXE_elysium")).arg("build").arg(&src).arg("-o").arg(&exe).output().unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let mut cmd = Command::new(&exe);
    cmd.args(["one", "two words"]).env_remove("ELYSIUM_ARGS");
    assert_eq!(piped(cmd, "first\nsecond\nthird\n"), "[\"one\", \"two words\"]\nfirst\nsecond\nthird\nend\n");
    std::fs::remove_dir_all(&work).unwrap();
}

/// files.pick from a program on a computer: ELYSIUM_PICK_FILES answers it
/// in place of the system's dialog, the same way on every target, and each
/// file comes with its name, type, size and bytes.
fn pick(target: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = std::env::temp_dir().join(format!("ely-pick-{}-{}", target, std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let a = dir.join("receipt.png");
    let b = dir.join("note.pdf");
    std::fs::write(&a, [137u8, 80, 78, 71, 0, 255]).unwrap();
    std::fs::write(&b, b"%PDF-1").unwrap();
    let given = std::env::join_paths([&a, &b]).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_elysium"));
    cmd.args(["run", "--target", target]).arg(root.join("examples/cli/pick.dn")).env("ELYSIUM_PICK_FILES", given).env("ELYSIUM_BROWSER", "print");
    let out = piped(cmd, "");
    let _ = std::fs::remove_dir_all(&dir);
    out
}

const PICKED: &str = "receipt.png image/png 6 bytes, first 137\nnote.pdf application/pdf 6 bytes, first 37\none at a time: 1\nreceipt.png, 6 bytes, 0 of them read, there: true\nnote.pdf, 6 bytes, 0 of them read, there: true\ntrue false\n";

#[test]
fn picks_files_on_node() {
    if have("node") {
        assert_eq!(pick("js"), PICKED);
    }
}

#[test]
fn picks_files_natively() {
    if have("cargo") {
        assert_eq!(pick("native"), PICKED);
    }
}

#[test]
fn picks_files_on_dart() {
    if have("dart") {
        assert_eq!(pick("dart"), PICKED);
    }
}

/// A project of the language's new names (damn.json, .dn and .dnx files, the
/// `damn` command, DAMN_ settings): an import that names the old extension
/// finds the new file, and the old names keep working beside them.
#[test]
fn a_damn_project_runs_with_the_new_names() {
    let dir = std::env::temp_dir().join(format!("damn-names-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("damn.json"), "{\"name\": \"names\", \"entry\": \"src/main.dn\"}\n").unwrap();
    std::fs::write(dir.join("src/shapes.dn"), "/// Summary: A square's area.\nfunc area(n: Int) -> Int {\n    n * n\n}\n").unwrap();
    std::fs::write(dir.join("src/old.ely"), "/// Summary: Twice n.\nfunc twice(n: Int) -> Int {\n    n * 2\n}\n").unwrap();
    std::fs::write(
        dir.join("src/main.dn"),
        "import \"./shapes.ely\" as shapes\nimport \"./old\" as old\n\nfunc main() {\n    print(\"area \" + shapes.area(3) + \", twice \" + old.twice(4) + \", \" + (env.get(\"ELYSIUM_GREETING\") ?? \"none\"))\n}\n",
    )
    .unwrap();
    let mut targets = vec!["native"];
    if have("node") {
        targets.push("js");
    }
    for target in targets {
        let out = Command::new(env!("CARGO_BIN_EXE_damn")).args(["run", "--target", target, "src/main.dn"]).env("DAMN_GREETING", "hi").current_dir(&dir).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "area 9, twice 8, hi", "on {}", target);
    }
    std::fs::write(dir.join("src/app.dnx"), "component App {\n    render {\n        <Text>\"Hi\"</Text>\n    }\n}\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_damn")).args(["check", "src/app.dnx"]).current_dir(&dir).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

/// An app's damn.json needs no version, and one that can't be read is said:
/// its settings were left out without a word.
#[test]
fn a_damn_json_is_read_or_a_warning_says_why() {
    let dir = std::env::temp_dir().join(format!("damn-json-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("app.dnx"), "component App {\n    render {\n        <Text>\"Hi\"</Text>\n    }\n}\n").unwrap();
    let build = |json: &str| {
        std::fs::write(dir.join("damn.json"), json).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_damn")).args(["build", "--target", "web", "app.dnx", "-o", "out"]).current_dir(&dir).output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr).to_string();
        assert!(out.status.success(), "{said}");
        said
    };
    let fine = build("{\"name\": \"x\"}\n");
    assert!(!fine.contains("settings are left out"), "{fine}");
    for broken in ["{\"name\": \"x\",}\n", "{\"version\": \"0.1.0\"}\n"] {
        let said = build(broken);
        assert_eq!(said.matches("settings are left out").count(), 1, "{broken}: {said}");
        assert!(said.contains("damn.json"), "{said}");
        // A check finds it, and a release build doesn't go out without its settings.
        for args in [&["check", "app.dnx"][..], &["check", "."], &["check", "--format", "json", "."], &["build", "--release", "--target", "web", "app.dnx", "-o", "out"]] {
            let out = Command::new(env!("CARGO_BIN_EXE_damn")).args(args).current_dir(&dir).output().unwrap();
            let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
            assert!(!out.status.success() && said.contains("damn.json") && said.contains("settings can't be read"), "{args:?}: {said}");
        }
    }
    // An orientation a web page can't follow is said.
    assert!(build("{\"name\": \"x\", \"orientation\": \"landscape\"}\n").contains("does nothing on this web page"));
    assert!(!build("{\"name\": \"x\", \"orientation\": \"any\"}\n").contains("does nothing"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Specs run in a file that takes a picture of the screen: it gives nil under test.
#[test]
fn a_file_that_captures_the_screen_can_be_tested() {
    if !have("node") {
        return;
    }
    let file = std::env::temp_dir().join(format!("damn-capture-{}.dnx", std::process::id()));
    std::fs::write(&file, "func grab(f: (Any) -> Nil) {\n    screen.capture((b) -> { f(b) })\n}\nspec \"page\" {\n    it \"gives nothing\" {\n        var got: Any = 5\n        grab((b) -> { got = b })\n        expect got == nil\n    }\n}\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_damn")).arg("test").arg(&file).output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    let _ = std::fs::remove_file(&file);
    assert!(out.status.success() && said.contains("1 passed"), "{said}");
}

/// `damn run` and `damn build` without a file take the project's entry, from
/// any folder in it, and a folder is its project; elsewhere they ask which.
#[test]
fn the_projects_entry_is_the_default_file() {
    let dir = std::env::temp_dir().join(format!("ely-entry-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("shop/src")).unwrap();
    std::fs::write(dir.join("shop/damn.json"), "{\"name\": \"shop\", \"entry\": \"src/main.dn\"}").unwrap();
    std::fs::write(dir.join("shop/src/main.dn"), "func main() {\n    print(\"open \" + env.args().length)\n}\n").unwrap();
    let damn = |at: &str, args: &[&str]| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_damn")).args(args).current_dir(dir.join(at)).output().unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string())
    };
    for (at, args) in [("shop", vec!["run", "--target", "js"]), ("shop/src", vec!["run", "--target", "js"]), (".", vec!["run", "--target", "js", "shop"])] {
        let (ok, out, err) = damn(at, &args);
        assert!(ok && out == "open 0\n", "{} {:?}: {}{}", at, args, out, err);
    }
    let (_, out, err) = damn("shop", &["run", "--target", "js", "--", "a", "b"]);
    assert_eq!(out, "open 2\n", "{}", err);
    let (ok, _, err) = damn("shop", &["build", "--target", "js", "-o", "out.js"]);
    assert!(ok && dir.join("shop/out.js").is_file(), "{}", err);
    let (ok, _, err) = damn(".", &["run", "--target", "js"]);
    assert!(!ok && err.contains("which file? `damn run app.dn`"), "{}", err);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every standard library in one program, in both orders: none of them takes
/// another's name for its own (websocket has a field `url`; issue 64).
#[test]
fn the_standard_libraries_go_together() {
    let std = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/std");
    let mut names: Vec<String> = std::fs::read_dir(std).unwrap().flatten().filter_map(|e| e.file_name().to_str()?.strip_suffix(".dn").map(String::from)).collect();
    names.sort();
    assert!(names.len() > 20, "{:?}", names);
    let dir = std::env::temp_dir().join(format!("damn-std-together-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for order in ["forward", "back"] {
        let file = dir.join(format!("{}.dn", order));
        let imports: String = names.iter().map(|n| format!("import \"std/{n}\" as {n}\n")).collect();
        std::fs::write(&file, imports + "func main() {\n    print(url.make(\"a\", {\"q\": \"b c\"}))\n}\n").unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_elysium")).arg("check").arg(&file).output().unwrap();
        assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        names.reverse();
    }
    let _ = std::fs::remove_dir_all(&dir);
}
