//! Phase 13: a JavaScript package ported with `damn port` passes its own
//! tests, with no edits by hand, on every target. `tests/porter/<name>` holds
//! the package as published (with its tests and license).

use std::path::Path;
use std::process::Command;

fn has(tool: &str) -> bool {
    Command::new(tool).arg("--version").output().is_ok_and(|o| o.status.success())
}

/// Port `tests/porter/<name>` and run its tests on each target that's
/// installed: each ported test file with how many tests it has.
fn port_and_test(name: &str, files: &[(&str, usize)]) {
    port_folder_and_test("tests/porter", name, files)
}

/// A key for one package's port and test run: the elysium binary itself
/// (so any change to the compiler, the porter or the runtimes), the
/// package's files, the tests expected, and the targets installed.
fn run_key(dir: &Path, files: &[(&str, usize)], targets: &[&str]) -> u64 {
    use std::hash::{Hash, Hasher};
    static BINARY: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    let binary = *BINARY.get_or_init(|| {
        let mut h = std::hash::DefaultHasher::new();
        std::fs::read(env!("CARGO_BIN_EXE_elysium")).unwrap_or_default().hash(&mut h);
        h.finish()
    });
    fn walk(dir: &Path, h: &mut std::hash::DefaultHasher) {
        let mut entries: Vec<_> = std::fs::read_dir(dir).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
        entries.sort();
        for p in entries {
            p.file_name().hash(h);
            if p.is_dir() {
                walk(&p, h);
            } else {
                std::fs::read(&p).unwrap_or_default().hash(h);
            }
        }
    }
    let mut h = std::hash::DefaultHasher::new();
    binary.hash(&mut h);
    walk(dir, &mut h);
    files.hash(&mut h);
    targets.hash(&mut h);
    h.finish()
}

/// The same for a package in `tests/<folder>/<name>` (Python's are in `tests/porter_py`).
/// A run that passed is remembered (in the test build's own temporary
/// folder) and not done again until the binary or the package changes:
/// `ELY_PORT_CACHE=0` does it every time.
fn port_folder_and_test(folder: &str, name: &str, files: &[(&str, usize)]) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut installed = vec!["native"];
    if has("node") {
        installed.push("js");
    }
    if has("dart") {
        installed.push("dart");
    }
    let cache = std::env::var("ELY_PORT_CACHE").map_or(true, |v| v != "0");
    let passed = Path::new(env!("CARGO_TARGET_TMPDIR")).join("port-passed").join(format!("{}-{}-{:016x}", folder.replace('/', "_"), name, run_key(&root.join(folder).join(name), files, &installed)));
    if cache && passed.is_file() {
        return;
    }
    let work = std::env::temp_dir().join(format!("ely-port-{}-{}", name, std::process::id()));
    let elysium = env!("CARGO_BIN_EXE_elysium");
    let out = Command::new(elysium).arg("port").arg(root.join(folder).join(name)).arg("-o").arg(&work).output().unwrap();
    assert!(out.status.success(), "the port failed:\n{}", String::from_utf8_lossy(&out.stderr));
    for (file, _) in files {
        assert!(work.join(file).is_file(), "{} was ported", file);
    }

    for target in installed {
        for (file, tests) in files {
            let run = Command::new(elysium).args(["test", "--target", target]).arg(work.join(file)).output().unwrap();
            let text = String::from_utf8_lossy(&run.stdout).to_string() + &String::from_utf8_lossy(&run.stderr);
            assert!(run.status.success(), "{} failed on {}:\n{}", file, target, text);
            assert!(text.contains(&format!("{} passed, 0 failed", tests)), "{} on {}:\n{}", file, target, text);
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    if cache {
        let _ = std::fs::create_dir_all(passed.parent().unwrap());
        let _ = std::fs::write(&passed, "");
    }
}

/// A Python package (two modules, a class with a base and a property, its
/// own exception, `re`, comprehensions, f-strings, keyword arguments) and its
/// pytest tests, parametrized ones too.
#[test]
fn a_python_package_passes_its_own_tests() {
    port_folder_and_test("tests/porter_py", "textkit", &[("textkit_test.dn", 10)]);
}

#[test]
fn ms_passes_its_own_tests() {
    port_and_test("ms", &[("ms_test.dn", 49)]);
}

#[test]
fn bytes_passes_its_own_tests() {
    port_and_test("bytes", &[("bytes_byteFormat_test.dn", 14), ("bytes_byteParse_test.dn", 11), ("bytes_bytes_test.dn", 5)]);
}

#[test]
fn escape_html_passes_its_own_tests() {
    port_and_test("escape-html", &[("escapeHtml_test.dn", 30)]);
}

#[test]
fn negotiator_passes_its_own_tests() {
    port_and_test(
        "negotiator",
        &[
            ("negotiator_charset_test.dn", 48),
            ("negotiator_encoding_test.dn", 65),
            ("negotiator_language_test.dn", 61),
            ("negotiator_mediaType_test.dn", 71),
        ],
    );
}

#[test]
fn negotiator_1_passes_its_own_tests() {
    // 1.0.0 passes a function chosen at run time as a callback
    // (`.sort(comparator)`, `cond ? function ... : compareSpecs`).
    port_and_test(
        "negotiator-1",
        &[
            ("negotiator_charset_test.dn", 48),
            ("negotiator_encoding_test.dn", 69),
            ("negotiator_language_test.dn", 61),
            ("negotiator_mediaType_test.dn", 71),
        ],
    );
}

#[test]
fn media_typer_passes_its_own_tests() {
    // Named exports only, a constructor without methods, `lastIndexOf`,
    // `assert.throws(f.bind(null, x), /re/)` and `it`s made in a `forEach`.
    port_and_test("media-typer", &[("mediaTyper_test.dn", 39)]);
}

#[test]
fn content_type_passes_its_own_tests() {
    // A global regular expression driven by `lastIndex` (and `match.index`),
    // `res.getHeader(...)` on an object, and `deep-equal` in the tests.
    port_and_test("content-type", &[("contentType_contentTypeFormat_test.dn", 13), ("contentType_contentTypeParse_test.dn", 30)]);
}

#[test]
fn type_is_and_its_dependencies_pass_its_tests() {
    // type-is 2.0.1 requires content-type, media-typer and mime-types from
    // node_modules; mime-types requires mime-db, which is a JSON file. All
    // of it is ported, each file its own module.
    port_and_test("type-is", &[("typeIs_test.dn", 52)]);
}

#[test]
fn template_strings() {
    // A small package of our own: `${...}` in a library, nested, in an
    // error message, and how values read in text (null, undefined, lists).
    port_and_test("template-strings", &[("describeSize_test.dn", 5)]);
}

/// An ES module package (`import`, `export`, `export default`, arrows,
/// functions held in variables, an `exports` entry), tests written as an ES
/// module too.
/// A module whose export is a variable holding a function, picked when it
/// loads (semver's `internal/debug.js` is one).
/// A class whose constructor and methods take `...rest`, called with spreads.
#[test]
fn rest_methods_pass_their_tests() {
    port_and_test("rest-methods", &[("restMethods_test.dn", 2)]);
}

#[test]
fn prototypes_array_fields_and_left_out_async_pass_their_tests() {
    port_and_test("proto-parts", &[("protoParts_test.dn", 6)]);
}

/// A package reached through a symlink (as on Windows, where a file's full
/// path is written another way): its main file is ported once, not again as
/// what its tests require.
#[cfg(unix)]
#[test]
fn a_package_through_a_symlink_is_ported_once() {
    let work = std::env::temp_dir().join(format!("ely-port-symlink-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap();
    let link = work.join("package");
    std::os::unix::fs::symlink(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/porter/proto-parts"), &link).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_elysium")).arg("port").arg(&link).arg("-o").arg(work.join("out")).output().unwrap();
    let mut files: Vec<String> = std::fs::read_dir(work.join("out")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    files.sort();
    let _ = std::fs::remove_dir_all(&work);
    assert!(out.status.success(), "the port failed:\n{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(files, ["protoParts.dn", "protoParts_libScanner.dn", "protoParts_test.dn"]);
}

#[test]
fn a_held_function_export_passes_its_tests() {
    port_and_test("held-export", &[("heldExport_test.dn", 1)]);
}

#[test]
fn an_es_module_package_passes_its_own_tests() {
    port_and_test("esm-words", &[("esmWords_test.dn", 2)]);
}

/// A class with a setter (set, and changed with `+=`), private fields and
/// a private method.
#[test]
fn setters_pass_their_tests() {
    port_and_test("class-setters", &[("classSetters_test.dn", 3)]);
}

/// A subclass that has its parent's statics (methods and values), read in
/// the module and by the tests, with its own kept over the parent's.
#[test]
fn passed_down_statics_pass_their_tests() {
    port_and_test("static-inherit", &[("staticInherit_test.dn", 3)]);
}

/// Methods that call their parent's (`super.m()`): one the parent has, one
/// it has from its own parent, and a static one.
#[test]
fn super_methods_pass_their_tests() {
    port_and_test("super-methods", &[("superMethods_test.dn", 3)]);
}

/// An index that passes on another module's names: `export * from` (every
/// name) and `export { a as b } from` (some, renamed).
#[test]
fn passed_on_names_pass_their_tests() {
    port_and_test("esm-reexports", &[("esmReexports_test.dn", 3)]);
}

/// How packages are shipped and written: a UMD wrapper with an object of
/// functions, `for ... of` and `for ... in`, an options object with
/// defaults, regular expressions kept in a list or built with `new RegExp`,
/// a replacement function, `in`, `**`, `~` and text's built-in methods.
/// Tests written as tables of cases (`for (var i = 0; i < CASES.length; i++)
/// generateTest(CASES[i])`, `(test.disabled ? it.skip : it)`), chai's
/// `assert`, a test file's top for a browser or Node (papaparse's), the
/// sample files it reads, and mocha's `done` (called after a timer too).
#[test]
fn tests_written_as_tables_pass() {
    port_and_test("js-tables", &[("jsTables_test.dn", 10)]);
}

/// A TypeScript package that ships only its compiled bundle: its sources come
/// from the source map, lose their types, and port (re-exports, `??=`, `?.`
/// after a call, `#private`, WeakMap, fromCodePoint, encodeURI, startsWith at
/// a place, `matchAll`, `||` and `&&` that change what they test, a `for` whose
/// test sets a name, `[a, b] = f()`, `Object.hasOwn`, `.call` of a record's
/// function); the tests require the bundle.
#[test]
fn typescript_from_its_source_map_passes() {
    port_and_test("ts-bundle", &[("tsBundle_test.dn", 14)]);
}

#[test]
fn package_shapes_and_loops_pass_their_tests() {
    port_and_test("js-shapes", &[("jsShapes_test.dn", 13)]);
}

/// ES classes across files (fields, getters, statics, a method chosen as it
/// runs, `toString`), files that require each other, a label, do-while and
/// fall-through, and tap's tests (subtests, `forEach` over a fixture file).
#[test]
fn classes_and_tap_tests_pass() {
    port_and_test("js-classes", &[("jsClasses_counter_test.dn", 4), ("jsClasses_tally_test.dn", 1), ("jsClasses_index_test.dn", 1), ("jsClasses_words_test.dn", 1)]);
}

// Real npm packages with their own upstream tests (camelcase and decamelize from
// their GitHub tags, minimist's from its npm package): what the porter can't read
// yet is left out test by test; the rest must pass on every target.
#[test]
fn camelcase_passes_its_own_tests() {
    port_and_test("camelcase", &[("camelcase_test.dn", 25)]);
}

#[test]
fn decamelize_passes_its_own_tests() {
    port_and_test("decamelize", &[("decamelize_test.dn", 26)]);
}

#[test]
fn minimist_passes_its_own_tests() {
    port_and_test(
        "minimist",
        &[
            ("minimist_allBool_test.dn", 2),
            ("minimist_bool_test.dn", 10),
            ("minimist_dash_test.dn", 4),
            ("minimist_defaultBool_test.dn", 3),
            ("minimist_dotted_test.dn", 3),
            ("minimist_kvShort_test.dn", 4),
            ("minimist_long_test.dn", 1),
            ("minimist_num_test.dn", 2),
            ("minimist_parseModified_test.dn", 1),
            ("minimist_parse_test.dn", 13),
            ("minimist_proto_test.dn", 6),
            ("minimist_short_test.dn", 4),
            ("minimist_stopEarly_test.dn", 1),
            ("minimist_whitespace_test.dn", 1),
        ],
    );
}

#[test]
fn leven_passes_its_own_tests() {
    // A `new Set()`, `Array.from`, Number's constants and `a[i] = ++i`.
    port_and_test("leven", &[("leven_test.dn", 3)]);
}

#[test]
fn base64_js_passes_its_own_tests() {
    // Typed arrays (`new Uint8Array(n)`) and `String.fromCharCode`.
    port_and_test(
        "base64-js",
        &[("base64Js_bigData_test.dn", 1), ("base64Js_convert_test.dn", 3), ("base64Js_corrupt_test.dn", 1), ("base64Js_urlSafe_test.dn", 1)],
    );
}

#[test]
fn hex_rgb_passes_its_own_tests() {
    // `Number.parseInt`.
    port_and_test("hex-rgb", &[("hexRgb_test.dn", 3)]);
}

#[test]
fn strip_ansi_passes_its_own_tests_with_its_dependency() {
    // ansi-regex, which it requires, from node_modules: ported beside it.
    // String.raw and a regular expression as a value.
    port_and_test("strip-ansi", &[("stripAnsi_test.dn", 11)]);
}

#[test]
fn classnames_passes_its_own_tests() {
    // A function reading `arguments` called with `apply`, `o.toString !==
    // Object.prototype.toString`, an object's own toString. dedupe.js: a
    // module wrapped in two functions, `{}.hasOwnProperty` named inside them,
    // `new` of an empty constructor whose prototype is `Object.create(null)`,
    // and keys that are numbers listed first, as JavaScript lists them.
    port_and_test("classnames", &[("classnames_index_test.dn", 16), ("classnames_dedupe_test.dn", 16)]);
}

#[test]
fn built_in_classes_and_object_assign_port() {
    // `instanceof Array` (and RegExp, Error, Map, Set), `Object.assign`.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("ely-port-kinds-{}", std::process::id()));
    let pkg = work.join("kinds");
    std::fs::create_dir_all(&pkg).unwrap();
    std::fs::write(pkg.join("package.json"), r#"{"name":"kinds","version":"1.0.0","main":"index.js","license":"MIT"}"#).unwrap();
    std::fs::write(
        pkg.join("index.js"),
        "function kind(v) {\n  if (v instanceof Array) return 'array';\n  if (v instanceof RegExp) return 'regexp';\n  if (v instanceof Error) return 'error';\n  if (v instanceof Map) return 'map';\n  if (v instanceof Set) return 'set';\n  return typeof v;\n}\nfunction merge(a, b) { return Object.assign({}, a, b); }\nmodule.exports = { kind: kind, merge: merge };\n",
    )
    .unwrap();
    let elysium = env!("CARGO_BIN_EXE_elysium");
    let out = Command::new(elysium).arg("port").arg(&pkg).arg("-o").arg(work.join("out")).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    std::fs::write(
        work.join("main.dn"),
        "import \"out/kinds\" as kinds\n\nfunc main() {\n    print(kinds.kind([1]) + \" \" + kinds.kind(js.regex(\"a\", \"\")) + \" \" + kinds.kind(exception.create(\"x\")) + \" \" + kinds.kind(js.collection(\"map\", nil)) + \" \" + kinds.kind(js.collection(\"set\", nil)) + \" \" + kinds.kind(\"s\") + \" \" + kinds.kind({\"a\": 1}))\n    print(kinds.merge({\"a\": 1, \"b\": 2}, {\"b\": 3, \"c\": 4}))\n}\n",
    )
    .unwrap();
    let mut targets = vec!["native"];
    if has("node") {
        targets.push("js");
    }
    if has("dart") {
        targets.push("dart");
    }
    for target in targets {
        let run = Command::new(elysium).args(["run", "--target", target]).arg(work.join("main.dn")).output().unwrap();
        let text = String::from_utf8_lossy(&run.stdout).to_string();
        assert_eq!(text.trim(), "array regexp error map set string object\n{\"a\": 1, \"b\": 3, \"c\": 4}", "{}: {}", target, String::from_utf8_lossy(&run.stderr));
    }
    let _ = std::fs::remove_dir_all(&work);
    let _ = root;
}

#[test]
fn dates_pass_their_tests() {
    port_and_test("js-dates", &[("jsDates_test.dn", 3)]);
}

/// A function with functions and classes set on it, as marked is written
/// (two names for one, another module's, one with `...rest`), Math.floor and
/// ceil of NaN and Infinity, Math.random, a test's helper that throws, and an
/// async test, which is left out while the others run.
#[test]
fn functions_set_on_a_function_pass_their_tests() {
    port_and_test("function-fields", &[("functionFields_test.dn", 6)]);
}

#[test]
fn compiled_typescript_passes_its_tests() {
    port_and_test("js-compiled", &[("jsCompiled_test.dn", 2)]);
}

#[test]
fn classes_that_extend_classes_pass_their_tests() {
    port_and_test("js-inherit", &[("jsInherit_test.dn", 1)]);
}

/// Functions that read the `this` they're called with (a record's
/// function, hooks that wrap each other, `.call` and `.apply`).
#[test]
fn functions_that_read_their_this_pass_their_tests() {
    port_and_test("js-this", &[("jsThis_test.dn", 3)]);
}

/// Classes with statics (a static and an instance method of one name, a
/// static value), used in their own module and from another.
#[test]
fn functions_and_objects_live_as_in_javascript() {
    port_and_test("live-objects", &[("liveObjects_test.dn", 7)]);
}

#[test]
fn everyday_javascript_gives_what_node_gives() {
    port_and_test("everyday", &[("everyday_test.dn", 12)]);
}

#[test]
fn class_statics_pass_their_tests() {
    port_and_test("js-statics", &[("jsStatics_test.dn", 1)]);
}

#[test]
fn constructors_written_as_functions_pass_their_tests() {
    port_and_test("js-oldstyle", &[("jsOldstyle_test.dn", 1)]);
}

/// A sloppy-mode library in csg.js's shape: a global set without `var`,
/// classes kept on it with `prototype = {...}` objects, statics on a plain
/// function (qrcode.stringToBytes), a `switch` on constants, `Math.PI` and
/// `Array(n)`.
#[test]
fn a_library_written_before_classes_ports() {
    port_and_test("js-solids", &[("jsSolids_test.dn", 1)]);
}

/// A UMD bundle whose main file exports no function plainly: its ES module
/// build (`module` in package.json) is ported instead.
#[test]
fn a_umd_bundle_ports_from_its_es_module_build() {
    port_and_test("umd-module", &[("umdModule_test.dn", 1)]);
}
