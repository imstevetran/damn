//! Source file I/O and quick scans.

use std::fs;
use std::path::PathBuf;

use crate::error;

pub fn is_elyx_file(file: &PathBuf) -> bool {
    file.extension().is_some_and(is_markup_ext)
}

/// The extensions of source files: Damn's (`.dn`, `.dnx` for UI), and
/// Damn's before it (`.ely`, `.elyx`), which still work.
pub const CODE_EXTS: [&str; 4] = ["dn", "dnx", "ely", "elyx"];

/// Whether an extension is a source file's.
pub fn is_code_ext(e: &std::ffi::OsStr) -> bool {
    CODE_EXTS.iter().any(|x| e == *x)
}

/// Whether an extension is a UI file's (`.dnx`, or `.elyx`).
pub fn is_markup_ext(e: &std::ffi::OsStr) -> bool {
    e == "dnx" || e == "elyx"
}

/// Whether an extension is a logic file's (`.dn`, or `.ely`).
pub fn is_logic_ext(e: &std::ffi::OsStr) -> bool {
    e == "dn" || e == "ely"
}

/// A file name without its source extension (`a.dn`, `a.elyx`: `a`).
pub fn without_code_ext(name: &str) -> &str {
    for x in [".dnx", ".dn", ".elyx", ".ely"] {
        if let Some(base) = name.strip_suffix(x) {
            return base;
        }
    }
    name
}

/// The file an import names, when it leaves out the extension or gives
/// the other name's (`./shapes`, `./shapes.ely` for shapes.dn): each
/// source extension in turn, Damn's first.
pub fn with_code_ext(name: &str, exists: impl Fn(&str) -> bool) -> Option<String> {
    let base = without_code_ext(name);
    ["dn", "dnx", "ely", "elyx"].iter().map(|x| format!("{}.{}", base, x)).find(|n| exists(n))
}

pub fn read_source(file: &PathBuf) -> error::Result<String> {
    if let Some(text) = OPEN.with(|o| o.borrow().get(&key(file)).cloned()) {
        return Ok(text);
    }
    fs::read_to_string(file)
        .map_err(|e| error::CompileError::new(format!("couldn't read {}: {}", file.display(), e)))
}

thread_local! {
    /// Files open in an editor (the language server): their text as it is
    /// there, read in place of what's saved.
    static OPEN: std::cell::RefCell<std::collections::HashMap<PathBuf, String>> = Default::default();
}

fn key(file: &std::path::Path) -> PathBuf {
    file.canonicalize().unwrap_or_else(|_| file.to_path_buf())
}

/// Read `file` as `text` from now on (an editor's unsaved text), or as it
/// is on disk again with None.
pub fn set_open(file: &std::path::Path, text: Option<String>) {
    OPEN.with(|o| {
        let mut o = o.borrow_mut();
        match text {
            Some(t) => o.insert(key(file), t),
            None => o.remove(&key(file)),
        };
    });
}

/// Quick check whether a file contains any `import` statements.
pub fn has_imports(file: &PathBuf) -> error::Result<bool> {
    let source = read_source(file)?;
    // (Every build asks this first: the project's settings are read here
    // for a file with no imports too.)
    super::imports::project_settings(file);
    // A standard module it uses (`input.`) is an import too.
    Ok(source.contains("import \"") || !super::imports::std_modules_used(&source).is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn test_is_elyx_file_returns_true_for_elyx() {
        let p = PathBuf::from("foo.elyx");
        assert!(is_elyx_file(&p));
    }

    #[test]
    fn test_is_elyx_file_returns_false_for_ely() {
        let p = PathBuf::from("foo.ely");
        assert!(!is_elyx_file(&p));
    }

    #[test]
    fn test_is_elyx_file_returns_false_for_other() {
        let p = PathBuf::from("foo.js");
        assert!(!is_elyx_file(&p));
    }

    #[test]
    fn test_read_source_returns_error_for_missing_file() {
        let p = PathBuf::from("/nonexistent/file.ely");
        let result = read_source(&p);
        assert!(result.is_err());
    }

    #[test]
    fn test_read_source_reads_existing_file() {
        let mut tmp = std::env::temp_dir();
        tmp.push("_ely_test_read.ely");
        let mut f = std::fs::File::create(&tmp).unwrap();
        writeln!(f, "let x = 1").unwrap();
        let result = read_source(&tmp);
        assert!(result.is_ok());
        assert!(result.unwrap().contains("let x = 1"));
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn test_has_imports_returns_true_when_import_found() {
        let mut tmp = std::env::temp_dir();
        tmp.push("_ely_test_has_imports.ely");
        let mut f = std::fs::File::create(&tmp).unwrap();
        writeln!(f, r#"import "./foo.ely" as foo"#).unwrap();
        let result = has_imports(&tmp);
        assert!(result.unwrap());
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn test_has_imports_returns_false_when_no_import() {
        let mut tmp = std::env::temp_dir();
        tmp.push("_ely_test_no_imports.ely");
        let mut f = std::fs::File::create(&tmp).unwrap();
        writeln!(f, "let x = 1").unwrap();
        let result = has_imports(&tmp);
        assert!(!result.unwrap());
        let _ = std::fs::remove_file(&tmp);
    }
}
