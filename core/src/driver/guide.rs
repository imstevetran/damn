//! `damn guide`: Damn in a few kilobytes, for a coding agent (or a
//! person) to read before writing code. With no topic it prints the
//! language on one screen, the mistakes models make most and the list of
//! topics. With a topic it prints that topic's short card from
//! `docs/guide/` and the functions the card names, with their signatures
//! taken from the compiler's own tables (so they're never out of date).
//! Any other word is looked up in the whole reference.

use super::new_project::AI_GUIDE;

/// Each card: its topic (the file's name) and its text.
pub const CARDS: &[(&str, &str)] = &[
    ("types", include_str!("../../docs/guide/types.md")),
    ("errors", include_str!("../../docs/guide/errors.md")),
    ("async", include_str!("../../docs/guide/async.md")),
    ("components", include_str!("../../docs/guide/components.md")),
    ("layout", include_str!("../../docs/guide/layout.md")),
    ("style", include_str!("../../docs/guide/style.md")),
    ("navigation", include_str!("../../docs/guide/navigation.md")),
    ("storage", include_str!("../../docs/guide/storage.md")),
    ("files", include_str!("../../docs/guide/files.md")),
    ("images", include_str!("../../docs/guide/images.md")),
    ("microphone", include_str!("../../docs/guide/microphone.md")),
    ("camera", include_str!("../../docs/guide/camera.md")),
    ("tracking", include_str!("../../docs/guide/tracking.md")),
    ("http", include_str!("../../docs/guide/http.md")),
    ("server", include_str!("../../docs/guide/server.md")),
    ("service", include_str!("../../docs/guide/service.md")),
    ("durable", include_str!("../../docs/guide/durable.md")),
    ("sql", include_str!("../../docs/guide/sql.md")),
    ("deploy", include_str!("../../docs/guide/deploy.md")),
    ("numbers", include_str!("../../docs/guide/numbers.md")),
    ("text", include_str!("../../docs/guide/text.md")),
    ("game", include_str!("../../docs/guide/game.md")),
    ("3d", include_str!("../../docs/guide/3d.md")),
    ("input", include_str!("../../docs/guide/input.md")),
    ("hardware", include_str!("../../docs/guide/hardware.md")),
    ("specs", include_str!("../../docs/guide/specs.md")),
    ("packages", include_str!("../../docs/guide/packages.md")),
    ("platforms", include_str!("../../docs/guide/platforms.md")),
];

/// Other words that mean a card's topic.
const ALSO: &[(&str, &str)] = &[
    ("type", "types"), ("enum", "types"), ("class", "types"), ("interface", "types"), ("record", "types"), ("optional", "types"), ("match", "types"),
    ("error", "errors"), ("result", "errors"), ("throws", "errors"), ("try", "errors"), ("catch", "errors"),
    ("await", "async"), ("spawn", "async"), ("wait", "async"), ("concurrency", "async"),
    ("component", "components"), ("ui", "components"), ("dnx", "components"), ("elyx", "components"), ("state", "components"), ("props", "components"), ("timer", "components"),
    ("row", "layout"), ("column", "layout"), ("grid", "layout"), ("stack", "layout"), ("sheet", "layout"), ("screen", "layout"), ("responsive", "layout"),
    ("theme", "style"), ("css", "style"), ("colors", "style"), ("colours", "style"), ("fonts", "style"), ("dark", "style"), ("svg", "style"),
    ("nav", "navigation"), ("router", "navigation"), ("routes", "navigation"), ("link", "navigation"), ("tabs", "navigation"), ("popup", "navigation"),
    ("cache", "storage"), ("memcache", "storage"), ("localstorage", "storage"),
    ("file", "files"), ("fs", "files"), ("upload", "http"), ("download", "http"), ("pick", "files"), ("clipboard", "files"), ("share", "files"),
    ("image", "images"), ("video", "images"), ("mic", "microphone"), ("webcam", "camera"), ("pose", "tracking"), ("hands", "tracking"), ("face", "tracking"), ("avatar", "tracking"), ("film", "camera"), ("record", "microphone"), ("recording", "microphone"), ("wav", "microphone"), ("movie", "images"), ("mp4", "images"), ("picture", "images"), ("png", "images"), ("jpeg", "images"), ("photo", "images"),
    ("fetch", "http"), ("request", "http"), ("multipart", "http"),
    ("api", "server"), ("web", "server"), ("routing", "server"),
    ("ratelimit", "server"), ("websocket", "durable"), ("cloudflare", "deploy"), ("worker", "deploy"), ("offline", "deploy"), ("pwa", "deploy"),
    ("schedule", "service"), ("cron", "service"), ("jobs", "service"),
    ("database", "sql"), ("sqlite", "sql"), ("postgres", "sql"), ("orm", "sql"),
    ("math", "numbers"), ("big", "numbers"), ("money", "numbers"), ("decimal", "numbers"), ("bits", "numbers"),
    ("string", "text"), ("json", "text"), ("regex", "text"), ("datetime", "text"),
    ("games", "game"), ("2d", "game"), ("canvas", "game"),
    ("3D", "3d"), ("lights", "3d"), ("shadows", "3d"), ("models", "3d"), ("camera3d", "3d"),
    ("controls", "input"), ("keys", "input"), ("gamepad", "input"), ("controller", "input"),
    ("gpio", "hardware"), ("boards", "hardware"), ("needs", "hardware"), ("esp32", "hardware"), ("pi", "hardware"),
    ("deploying", "deploy"), ("deployment", "deploy"), ("host", "deploy"), ("hosting", "deploy"), ("publish", "deploy"), ("docker", "deploy"), ("cloudflare", "deploy"), ("netlify", "deploy"), ("systemd", "deploy"),
    ("spec", "specs"), ("tests", "specs"), ("test", "specs"), ("testing", "specs"),
    ("add", "packages"), ("npm", "packages"), ("pypi", "packages"), ("import", "packages"), ("port", "packages"), ("libraries", "packages"),
    ("targets", "platforms"), ("build", "platforms"), ("expect", "platforms"), ("actual", "platforms"), ("release", "platforms"), ("compat", "platforms"),
];

/// A card's front matter field (`summary`, `modules`).
fn field<'a>(card: &'a str, name: &str) -> &'a str {
    let head = card.strip_prefix("---\n").and_then(|r| r.split("\n---\n").next()).unwrap_or("");
    head.lines().find_map(|l| l.strip_prefix(name).and_then(|r| r.strip_prefix(':'))).map(str::trim).unwrap_or("")
}

/// A card's text, without its front matter.
fn body(card: &str) -> &str {
    match card.strip_prefix("---\n").and_then(|r| r.split_once("\n---\n")) {
        Some((_, rest)) => rest.trim(),
        None => card.trim(),
    }
}

/// A section of ai.md: its text from the heading to the next `## `.
fn section<'a>(text: &'a str, heading: &str) -> &'a str {
    let Some(start) = text.find(heading) else { return "" };
    let rest = &text[start + heading.len()..];
    let end = rest.find("\n## ").unwrap_or(rest.len());
    rest[..end].trim()
}

/// The language on one screen, the common mistakes and the topics.
pub fn sheet() -> String {
    let screen = section(AI_GUIDE, "## The language in one screen");
    let first_block = screen.split("```damn\n").nth(1).and_then(|b| b.split("```").next()).unwrap_or("");
    let component = screen.split("```damn\n").find(|b| b.starts_with("component ")).and_then(|b| b.split("```").next()).unwrap_or("");
    let mistakes = section(AI_GUIDE, "## Things models often get wrong");
    let mut out = format!("# Damn in one screen\n\n{}\n\n", super::new_project::IDENTITY);
    out.push_str("One language for every platform: .dn files for logic, .dnx for UI. `damn check --format short <files or folder>` after every change; `damn guide <topic>` for one topic.\n\n```damn\n");
    out.push_str(first_block.trim_end());
    out.push_str("\n```\n\nA component (app.dnx):\n\n```damn\n");
    out.push_str(component.trim_end());
    out.push_str("\n```\n\n## Things models often get wrong\n\n");
    out.push_str(mistakes);
    out.push_str("\n\n## Topics: damn guide <topic>\n\n");
    for (name, card) in CARDS {
        out.push_str(&format!("- {:<11} {}\n", name, field(card, "description")));
    }
    out.push_str("\nAny other word (a module, a function, a view, a keyword) is looked up in the whole reference: `damn guide string.split`.\n");
    out
}

/// The card for a topic (or a word that means it).
pub fn card_name(topic: &str) -> Option<&'static str> {
    let t = topic.trim().to_lowercase();
    if let Some((name, _)) = CARDS.iter().find(|(n, _)| *n == t) {
        return Some(name);
    }
    ALSO.iter().find(|(w, _)| w.to_lowercase() == t).map(|(_, c)| *c)
}

/// The public top-level functions of a standard module written in Damn:
/// (name, signature, first sentence of its summary).
fn ely_functions(source: &str) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let mut summary = String::new();
    // The public class whose methods these are (`Database.query`), while in one.
    let mut class: Option<String> = None;
    for line in source.lines() {
        if line.starts_with("class ") {
            class = line[6..].split(|c: char| !c.is_alphanumeric() && c != '_').next().map(String::from);
        } else if line.starts_with('}') || (!line.starts_with(' ') && !line.is_empty() && !line.starts_with("//")) {
            class = None;
        }
        let (lead, text) = match &class {
            Some(c) if line.starts_with("    ") && !line.starts_with("     ") => (Some(c.clone()), &line[4..]),
            _ => (None, line),
        };
        if lead.is_none() && line.starts_with(' ') {
            continue;
        }
        if let Some(s) = text.strip_prefix("/// Summary:") {
            summary = s.trim().to_string();
            continue;
        }
        let text = text.strip_prefix("expect ").unwrap_or(text);
        if let Some((rest, is_async)) = text.strip_prefix("func ").map(|r| (r, false)).or_else(|| text.strip_prefix("async func ").map(|r| (r, true))) {
            let sig = rest.trim_end().trim_end_matches('{').trim_end();
            let sig_shown = if is_async { format!("{}   (async: await it)", sig) } else { sig.to_string() };
            let sig = sig_shown.as_str();
            let name: String = sig.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            let first = summary.split(". ").next().unwrap_or("").trim_end_matches('.').to_string();
            let name = match &lead {
                Some(c) => format!("{}.{}", c, name),
                None => name,
            };
            out.push((name, sig[sig.find('(').unwrap_or(0)..].to_string(), first));
        }
        if !text.starts_with("///") {
            summary.clear();
        }
    }
    out
}

/// The functions a card names (`game.run`, or a whole module: `storage`),
/// one per line with its signature.
fn functions(card: &str) -> String {
    let wanted: Vec<&str> = field(card, "modules").split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
    let mut lines: Vec<String> = Vec::new();
    for w in wanted {
        let (module, only) = match w.split_once('.') {
            Some((m, f)) => (m, Some(f)),
            None => (w, None),
        };
        for (m, f, sig) in crate::middle::stdlib::all() {
            if m == module && !f.starts_with('_') && only.map_or(true, |o| o == f) {
                let line = format!("  {}.{}{}", m, f, sig);
                if !lines.contains(&line) {
                    lines.push(line);
                }
            }
        }
        if let Some((_, src)) = super::imports::STD_MODULES.iter().find(|(m, _)| *m == module) {
            for (name, sig, summary) in ely_functions(src) {
                let class_of = name.split_once('.').map(|(c, _)| c.to_string());
                if only.map_or(true, |o| o == name || class_of.as_deref() == Some(o)) {
                    let line = if summary.is_empty() { format!("  {}.{}{}", module, name, sig) } else { format!("  {}.{}{}   // {}", module, name, sig, summary) };
                    if !lines.contains(&line) {
                        lines.push(line);
                    }
                }
            }
        }
    }
    if lines.is_empty() {
        return String::new();
    }
    format!("\n\n## Functions\n\n{}\n", lines.join("\n"))
}

/// What `damn guide` prints for these words: the sheet, a card, the
/// list of topics, or what the reference says about them.
pub fn guide(words: &[String]) -> String {
    let query = words.join(" ");
    if query.trim().is_empty() {
        return sheet();
    }
    if words.len() == 1 {
        if let Some(name) = card_name(&words[0]) {
            let card = CARDS.iter().find(|(n, _)| *n == name).map(|(_, c)| *c).unwrap_or("");
            return format!("{}{}", body(card), functions(card));
        }
    }
    super::mcp::docs(&query)
}

/// `damn guide [topic]`.
pub fn command(words: &[String], list: bool) -> crate::error::Result<()> {
    if list {
        for (name, card) in CARDS {
            println!("{:<11} {}", name, field(card, "description"));
        }
        return Ok(());
    }
    println!("{}", guide(words).trim_end());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sheet_is_short_and_has_the_language_and_the_topics() {
        let s = sheet();
        assert!(s.len() < 9000, "the sheet is {} bytes", s.len());
        assert!(s.contains("enum Shape") && s.contains("component Counter") && s.contains("no `?:` ternary"), "{}", s);
        for (name, _) in CARDS {
            assert!(s.contains(&format!("- {}", name)), "{} isn't listed", name);
        }
    }

    #[test]
    fn every_card_is_small_has_a_summary_and_its_functions_exist() {
        for (name, card) in CARDS {
            assert!(!field(card, "description").is_empty(), "{} has no description", name);
            assert!(body(card).len() < 5000, "{} is {} bytes", name, body(card).len());
            for w in field(card, "modules").split(',').map(str::trim).filter(|s| !s.is_empty()) {
                let lines = functions(&format!("---\nmodules: {}\n---\n", w));
                assert!(!lines.is_empty(), "card {} names `{}`, which isn't a function or a module", name, w);
            }
        }
    }

    #[test]
    fn a_topic_a_word_for_it_and_any_other_word() {
        assert!(guide(&["sql".into()]).contains("db.table"));
        assert!(guide(&["database".into()]).contains("db.table"));
        assert!(guide(&["images".into()]).contains("image.decode("), "the image functions are listed");
        assert!(guide(&["game".into()]).contains("game.run("));
        assert!(!guide(&["game".into()]).contains("game.camera("), "the 2D card lists only what it names");
        assert!(guide(&["string.split".into()]).contains("string.split"));
        for (w, c) in ALSO {
            assert!(CARDS.iter().any(|(n, _)| n == c), "{} points to no card {}", w, c);
        }
    }
}
