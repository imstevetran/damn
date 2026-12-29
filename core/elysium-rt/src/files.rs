//! `files.pick(options, done)`: the user chooses files, and `done` gets
//! each as `{name, type, size, bytes}` (nothing is called when they cancel).
//!
//! A program on a computer opens the system's own file dialog, through the
//! tool each system has for it (`osascript` on macOS, PowerShell's
//! OpenFileDialog on Windows, `zenity` or `kdialog` on Linux), so it needs
//! nothing installed. `ELYSIUM_PICK_FILES` (paths, separated as in PATH)
//! answers it without a dialog, for tests.

use crate::value::*;

/// Types by a name's ending.
const TYPES: &[(&str, &str)] = &[
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("bmp", "image/bmp"),
    ("heic", "image/heic"),
    ("svg", "image/svg+xml"),
    ("pdf", "application/pdf"),
    ("txt", "text/plain"),
    ("csv", "text/csv"),
    ("json", "application/json"),
    ("html", "text/html"),
    ("mp4", "video/mp4"),
    ("mov", "video/quicktime"),
    ("mp3", "audio/mpeg"),
    ("wav", "audio/wav"),
    ("zip", "application/zip"),
];

/// A file's type from its name.
pub fn type_of_name(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    TYPES.iter().find(|(e, _)| *e == ext).map(|(_, t)| *t).unwrap_or("application/octet-stream")
}

/// What `accept` ("image/*", ".pdf", "text/csv") lets through, as endings.
pub fn accept_exts(accept: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for a in accept {
        let t = a.trim().to_ascii_lowercase();
        let found: Vec<&str> = if let Some(e) = t.strip_prefix('.') {
            vec![e]
        } else if let Some(top) = t.strip_suffix('*') {
            TYPES.iter().filter(|(_, m)| m.starts_with(top)).map(|(e, _)| *e).collect()
        } else {
            TYPES.iter().filter(|(_, m)| *m == t).map(|(e, _)| *e).collect()
        };
        for e in found {
            if !out.iter().any(|x| x == e) {
                out.push(e.to_string());
            }
        }
    }
    out
}

fn field(v: &V, k: &str) -> V {
    match v {
        V::Rec(r) => r.borrow().iter().find(|(n, _)| &**n == k).map(|(_, x)| x.clone()).unwrap_or(V::Nil),
        _ => V::Nil,
    }
}

/// The files at these paths, each `{name, type, size, bytes}`.
pub fn files_of(paths: &[String]) -> V {
    let mut out = Vec::new();
    for p in paths {
        if let Ok(b) = std::fs::read(p) {
            let name = std::path::Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            out.push(rec(vec![
                ("name", V::Str(name.clone().into())),
                ("type", V::Str(type_of_name(&name).into())),
                ("size", V::Int(b.len() as i64)),
                ("bytes", list(b.into_iter().map(|x| V::Int(x as i64)).collect())),
            ]));
        }
    }
    list(out)
}

/// The system's file dialog: the chosen paths (none when cancelled).
fn system_pick(exts: &[String], multiple: bool) -> Vec<String> {
    let run = |cmd: &str, args: &[String]| -> Option<String> {
        let mut c = std::process::Command::new(cmd);
        c.args(args).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // No console window of its own; the dialog still shows.
            c.creation_flags(0x0800_0000);
        }
        match c.output() {
            Ok(o) if o.status.success() => Some(String::from_utf8_lossy(&o.stdout).into_owned()),
            _ => None,
        }
    };
    let out = if cfg!(target_os = "macos") {
        let types = if exts.is_empty() { String::new() } else { format!(" of type {{{}}}", exts.iter().map(|e| format!("\"{}\"", e)).collect::<Vec<_>>().join(", ")) };
        let first = format!("set fs to choose file{}{}", types, if multiple { " with multiple selections allowed" } else { "" });
        let lines = [first.as_str(), "if class of fs is not list then set fs to {fs}", "set out to \"\"", "repeat with f in fs", "set out to out & POSIX path of f & linefeed", "end repeat", "out"];
        let args: Vec<String> = lines.iter().flat_map(|l| ["-e".to_string(), l.to_string()]).collect();
        run("osascript", &args)
    } else if cfg!(windows) {
        let filter = if exts.is_empty() { "All files|*.*".to_string() } else { format!("Files|{}", exts.iter().map(|e| format!("*.{}", e)).collect::<Vec<_>>().join(";")) };
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Filter = '{}'; $d.Multiselect = ${}; if ($d.ShowDialog() -eq 'OK') {{ $d.FileNames -join [char]10 }}",
            filter,
            if multiple { "true" } else { "false" }
        );
        run("powershell", &["-NoProfile".into(), "-STA".into(), "-Command".into(), script])
    } else {
        let mut args = vec!["--file-selection".to_string()];
        if multiple {
            args.push("--multiple".into());
            args.push("--separator=\n".into());
        }
        if !exts.is_empty() {
            args.push(format!("--file-filter=Files | {}", exts.iter().map(|e| format!("*.{}", e)).collect::<Vec<_>>().join(" ")));
        }
        run("zenity", &args).or_else(|| {
            let mut k = vec!["--getopenfilename".to_string(), ".".into(), exts.iter().map(|e| format!("*.{}", e)).collect::<Vec<_>>().join(" ")];
            if multiple {
                k.push("--multiple".into());
                k.push("--separate-output".into());
            }
            run("kdialog", &k)
        })
    };
    out.unwrap_or_default().lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()
}

/// `files.pick(options, done)`.
pub(crate) fn module(name: &str, a: &[V]) -> Option<R> {
    if name != "pick" {
        return None;
    }
    let opts = a.first().cloned().unwrap_or(V::Nil);
    let done = a.get(1).cloned().unwrap_or(V::Nil);
    let accept: Vec<String> = match field(&opts, "accept") {
        V::List(xs) => xs.borrow().iter().map(show).collect(),
        V::Nil => Vec::new(),
        other => vec![show(&other)],
    };
    let multiple = matches!(field(&opts, "multiple"), V::Bool(true));
    let camera = match field(&opts, "camera") {
        V::Nil => String::new(),
        v => show(&v),
    };
    // Under a phone's own UI the host shows its picker (Photos, Files, the
    // camera) and answers with the files, their bytes in base64.
    if crate::share::is_host() && crate::setting("ELYSIUM_PICK_FILES").is_err() {
        let asked = crate::screen::ask_host("pick", vec![("accept", list(accept.iter().map(|a| V::Str(a.as_str().into())).collect())), ("multiple", V::Bool(multiple)), ("camera", V::Str(camera.as_str().into()))]);
        let mut out = Vec::new();
        if let Some(V::List(xs)) = asked.as_ref().map(|v| field(v, "files")) {
            for f in xs.borrow().iter() {
                let bytes = crate::modules::from_b64(&field(f, "bytes")).unwrap_or_default();
                let name = show(&field(f, "name"));
                let ty = match field(f, "type") {
                    V::Str(t) if !t.is_empty() => t.to_string(),
                    _ => type_of_name(&name).to_string(),
                };
                out.push(rec(vec![
                    ("name", V::Str(name.into())),
                    ("type", V::Str(ty.into())),
                    ("size", V::Int(bytes.len() as i64)),
                    ("bytes", list(bytes.into_iter().map(|x| V::Int(x as i64)).collect())),
                ]));
            }
        }
        if out.is_empty() || matches!(done, V::Nil) {
            return Some(Ok(V::Nil));
        }
        return Some(call(&done, vec![list(out)]).map(|_| V::Nil));
    }
    let mut paths: Vec<String> = match crate::setting("ELYSIUM_PICK_FILES") {
        Ok(given) => std::env::split_paths(&given).map(|p| p.to_string_lossy().into_owned()).filter(|p| !p.is_empty()).collect(),
        Err(_) => system_pick(&accept_exts(&accept), multiple),
    };
    if !multiple {
        paths.truncate(1);
    }
    let got = files_of(&paths);
    let any = matches!(&got, V::List(xs) if !xs.borrow().is_empty());
    if any && !matches!(done, V::Nil) {
        if let Err(e) = call(&done, vec![got]) {
            return Some(Err(e));
        }
    }
    Some(Ok(V::Nil))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accept_becomes_endings() {
        assert_eq!(accept_exts(&[".pdf".into(), "text/csv".into()]), vec!["pdf", "csv"]);
        assert!(accept_exts(&["image/*".into()]).contains(&"png".to_string()));
        assert_eq!(type_of_name("Receipt.JPG"), "image/jpeg");
        assert_eq!(type_of_name("notes"), "application/octet-stream");
    }
}
