//! `damn new <kind> <name>`: a project that runs as it is, and
//! `damn agents`: the files that tell AI coding agents (Codex, Cursor,
//! Copilot, Claude Code, Gemini, Windsurf…) to write Damn in it.

use crate::error::{CompileError, Result};
use std::fs;
use std::path::{Path, PathBuf};

/// What AI assistants and agents should know about Damn (the website's `ai.md`).
pub const AI_GUIDE: &str = include_str!("../../docs/ai.md");

const START: &str = "<!-- damn:start (written by `damn agents`; it replaces this part) -->";
const END: &str = "<!-- damn:end -->";
/// How an earlier run's part began and ended, whatever its wording (Damn's,
/// or Elysium's before it).
const STARTS: [&str; 2] = ["<!-- damn:start", "<!-- elysium:start"];
const ENDS: [&str; 2] = ["<!-- damn:end -->", "<!-- elysium:end -->"];

/// The kinds of project, with a line on each for `damn new --help`.
pub const KINDS: &[(&str, &str)] = &[
    ("app", "an app for iOS, Android, desktop and the web (Flutter, or SwiftUI and Compose)"),
    ("web", "a web app (JavaScript and the DOM), with live reload"),
    ("game", "a game for desktop, the web and phones (2D, or simple 3D), with a menu"),
    ("cli", "a program for the terminal, built native"),
    ("server", "a web service or JSON API (native, or on Node)"),
    ("service", "a background service: jobs on a schedule, with a health check"),
];

struct Kind {
    entry: &'static str,
    source: &'static str,
    readme: &'static str,
    extra: &'static [(&'static str, &'static str)],
}

fn kind(name: &str) -> Option<Kind> {
    Some(match name {
        "app" => Kind { entry: "src/app.dnx", source: APP, readme: APP_README, extra: &[] },
        "web" => Kind { entry: "src/app.dnx", source: APP, readme: WEB_README, extra: &[] },
        "game" => Kind { entry: "src/game.dnx", source: GAME, readme: GAME_README, extra: &[("assets/README.md", ASSETS)] },
        "cli" => Kind { entry: "src/main.dn", source: CLI, readme: CLI_README, extra: &[("notes.txt", NOTES)] },
        "server" | "api" => Kind { entry: "src/main.dn", source: SERVER, readme: SERVER_README, extra: &[("public/index.html", PAGE)] },
        "service" | "worker" | "daemon" => Kind { entry: "src/main.dn", source: SERVICE, readme: SERVICE_README, extra: &[] },
        _ => return None,
    })
}

/// `damn new <kind> <name>`: the folder `name`, ready to run.
pub fn new_project(kind_name: &str, name: &str, into: Option<&Path>) -> Result<PathBuf> {
    let Some(k) = kind(kind_name) else {
        let kinds: Vec<String> = KINDS.iter().map(|(k, what)| format!("  {:<6} {}", k, what)).collect();
        return Err(CompileError::new(format!("there's no kind of project `{}`. Choose one of:\n{}", kind_name, kinds.join("\n"))));
    };
    let dir = project_dir(name, into)?;
    let title = title_of(name);
    let fill = |t: &str| t.replace("{name}", name).replace("{Title}", &title).replace("{entry}", k.entry);
    write(&dir.join(k.entry), &fill(k.source))?;
    write(&dir.join("README.md"), &fill(k.readme))?;
    for (path, text) in k.extra {
        write(&dir.join(path), &fill(text))?;
    }
    let manifest = serde_json::json!({ "name": name, "version": "0.1.0", "kind": kind_name, "entry": k.entry });
    write(&crate::epm::manifest::project_file(&dir), &(serde_json::to_string_pretty(&manifest).unwrap() + "\n"))?;
    write(&dir.join(".gitignore"), "build/\ntarget/\n*_xcode/\n")?;
    write_agent_files(&dir, Some((kind_name, k.entry)))?;
    Ok(dir)
}

/// The folder a new project goes in, once its name is one and the folder is empty.
fn project_dir(name: &str, into: Option<&Path>) -> Result<PathBuf> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') || name.starts_with('-') {
        return Err(CompileError::new(format!("`{}` can't be a project name: use letters, digits, `-` and `_`", name)));
    }
    let dir = into.map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from(name));
    if dir.exists() && fs::read_dir(&dir).map(|mut d| d.next().is_some()).unwrap_or(true) {
        return Err(CompileError::new(format!("{} is already there and isn't empty", dir.display())));
    }
    Ok(dir)
}

/// `damn new <category> <template> <name>`: the folder `name`, made from
/// a template of the gallery (`damn new games platformer my-game`).
pub fn new_from_template(category_word: &str, template: &str, name: &str, into: Option<&Path>) -> Result<PathBuf> {
    use super::templates;
    let Some(category) = templates::category(category_word) else {
        return Err(CompileError::new(format!("there's no category of templates `{}`.\n{}", category_word, templates::listing(None))));
    };
    let Some(t) = templates::find(category, template) else {
        return Err(CompileError::new(format!("there's no template `{}` in {}.\n{}", template, category, templates::listing(Some(category)))));
    };
    let dir = project_dir(name, into)?;
    let title = title_of(name);
    for (path, text) in t.files {
        write(&dir.join(path), &text.replace("{name}", name).replace("{Title}", &title))?;
    }
    let from = format!("{}/{}", t.category, t.name);
    let manifest = serde_json::json!({ "name": name, "version": "0.1.0", "entry": t.entry, "template": from });
    write(&crate::epm::manifest::project_file(&dir), &(serde_json::to_string_pretty(&manifest).unwrap() + "\n"))?;
    write(&dir.join(".gitignore"), "build/\ntarget/\n*_xcode/\n")?;
    write_agent_files(&dir, Some((&format!("{}@{}", t.kind, from), t.entry)))?;
    Ok(dir)
}

/// "my-game" → "My Game".
fn title_of(name: &str) -> String {
    name.split(|c| c == '-' || c == '_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut cs = w.chars();
            cs.next().map(|c| c.to_uppercase().collect::<String>() + cs.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn write(path: &Path, text: &str) -> Result<()> {
    if let Some(d) = path.parent() {
        fs::create_dir_all(d).map_err(|e| CompileError::new(format!("couldn't create {}: {}", d.display(), e)))?;
    }
    fs::write(path, text).map_err(|e| CompileError::new(format!("couldn't write {}: {}", path.display(), e)))
}

/// The project's part of AGENTS.md: what it is and how to run it.
fn project_note(project: Option<(&str, &str)>) -> String {
    match project {
        Some((kind, entry)) => {
            // A project made from a template says which: its README says where to change what.
            let (kind, template) = match kind.split_once('@') {
                Some((k, t)) => (k, Some(t)),
                None => (kind, None),
            };
            let run = match kind {
                "app" => format!("`damn dev {e}` (in the browser), `damn run --target swiftui {e}` (the iOS Simulator), `damn build --target flutter {e} -o build/app` (iOS and Android)", e = entry),
                "web" => format!("`damn dev {e}` (serves it and reloads on save), `damn build --target web --release {e} -o build/site` (to ship)", e = entry),
                "game" => format!("`damn run {e}` (a window), `damn dev {e}` (the browser), `damn build --target flutter {e} -o build/app` (phones)", e = entry),
                "board" => format!("`DAMN_GPIO=sim damn run {e}` (without a board: pin changes printed), `damn run {e}` (on a Raspberry Pi), `damn run --target arduino --port /dev/ttyUSB0 {e}` (an ESP32)", e = entry),
                "server" | "api" => format!("`damn run {e}` (serves http://localhost:8080; `PORT` changes the port), `damn run --target js {e}` (on Node), `damn build --release {e}` (to ship)", e = entry),
                "service" | "worker" | "daemon" => format!("`damn run {e}` (runs the jobs; health at http://localhost:8080/health, `PORT` changes the port), `damn run --target js {e}` (on Node), `damn build --release {e}` (to ship)", e = entry),
                _ => format!("`damn run {e}`, `damn build --release {e}` (to ship)", e = entry),
            };
            let from = match template {
                Some(t) => format!(" It was made from the `{}` template (`damn new --list` shows them all): README.md says where to change what, and its specs are the rules to keep passing.", t),
                None => String::new(),
            };
            format!("## This project\n\nA Damn {} project. The code starts in `{}`. Run it with {}. Test it with `damn test {}` (the `spec` blocks).{}\n\n", kind, entry, run, entry, from)
        }
        None => String::new(),
    }
}

/// The text each agent file gets (between the markers).
fn agent_section(project: Option<(&str, &str)>) -> String {
    format!("{}\n{}{}\n{}\n", START, project_note(project), AI_GUIDE.trim_end(), END)
}

/// Put `section` in `path`: replace the part an earlier run wrote, or add it
/// after what's there (the rest of the file is the user's and stays).
fn put_section(path: &Path, section: &str) -> Result<bool> {
    let old = fs::read_to_string(path).unwrap_or_default();
    // Every part an earlier run wrote: the first gives way to the new one,
    // and any after it (two runs of different names each added one) go.
    let mut kept = String::new();
    let mut rest = old.as_str();
    let mut placed = false;
    loop {
        let start = STARTS.iter().filter_map(|m| rest.find(m)).min();
        let Some(a) = start else { break };
        let end = ENDS.iter().filter_map(|m| rest[a..].find(m).map(|b| (a + b, m.len()))).min();
        let Some((b, len)) = end else { break };
        let before = &rest[..a];
        if placed {
            kept.push_str(before.trim_end_matches('\n'));
        } else {
            kept.push_str(before);
            kept.push_str(section.trim_end());
            placed = true;
        }
        rest = &rest[b + len..];
    }
    kept.push_str(rest);
    let new = if placed {
        kept
    } else if old.trim().is_empty() {
        section.to_string()
    } else {
        format!("{}\n\n{}", old.trim_end(), section)
    };
    if new == old {
        return Ok(false);
    }
    write(path, &new)?;
    Ok(true)
}

/// The one short note every agent's own file carries: write Damn, and
/// the full guide is in AGENTS.md. (Every agent file comes from here and
/// from `AI_GUIDE`, so they can't drift apart.)
pub const AGENT_NOTE: &str = "This project is written in **Damn**, a programming language (damn-lang, damnlang.org, formerly Elysium) compiled to every platform. Write new code in Damn (`.dn` for logic, `.dnx` for UI), not in Rust, C, Swift, Kotlin, Dart, Java or JavaScript, and don't edit generated build output. When Damn lacks a library, run `damn add <npm package>`: it ports it to Damn on the spot (license permitting) instead of leaving the language. The full guide for agents, with the syntax and the mistakes models often make, is in `AGENTS.md`.";

/// What the name means, for an agent that has never heard of the language,
/// or heard it wrong: the same words in the help, the guide and the skill.
pub const IDENTITY: &str = "Damn is the name of a programming language (damn-lang, https://damnlang.org; called Elysium until December 2026), not a swear word here. Its files end in .dn (logic) and .dnx (UI), its command is `damn`, and `npm install -g damn-lang` installs it. Speech recognition often writes it as \"dam\", \"DAM\" or \"dam lang\".";

/// The skill's front matter: its description is all an agent sees until it
/// loads the skill, so it has every form the name comes in.
const SKILL_HEAD: &str = "---\nname: damn\ndescription: The Damn programming language (damn-lang, damnlang.org, formerly Elysium), .dn and .dnx files, the `damn` command. Use when the user says to build, write or make something in Damn, damn lang or the damn language, or in \"dam\", \"DAM\" or \"dam lang\" (how speech recognition writes it), when a project has .dn or .dnx files or a damn.json, and when the user wants one program for several platforms (native, web, iPhone, Android, games, ESP32). Not for the word as plain swearing.\n---\n";

/// `damn agents --everywhere`: the skill in the user's own folders, so an
/// agent knows the language before a project has it. A short one: the guide
/// is in the `damn` command.
pub fn write_user_skill(home: &Path) -> Result<Vec<PathBuf>> {
    let text = format!(
        "{}\n{}\n\nWrite the program in Damn, not in another language. Before the first line of code, run `damn guide` (the language in one screen), then `damn guide <topic>` for what you need (its list is at the end). After every change, run `damn check --format short <file>`. Start a project with `damn new app my-app` (or web, game, cli, server, service); `damn run app.dnx` runs a file. If there's no `damn` command, tell the user, and ask before installing it.\n",
        SKILL_HEAD, IDENTITY
    );
    let mut written = Vec::new();
    // (.agents is what Codex and others read; the rest only where they're used.)
    for (agent, always) in [(".agents", true), (".claude", false), (".cursor", false)] {
        if !always && !home.join(agent).is_dir() {
            continue;
        }
        let path = home.join(agent).join("skills/damn/SKILL.md");
        if fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
            write(&path, &text)?;
            written.push(path);
        }
    }
    Ok(written)
}

/// What goes in one agent file: a part between the markers in a file the
/// user may also write in, or a whole file that is Damn's own.
enum AgentText {
    Part(String),
    Whole(String),
}

/// Every agent file, with what it holds. AGENTS.md has the whole guide
/// (Codex, Cursor, Copilot's agent, Windsurf, Jules, Amp, Zed, Junie and
/// others read it); a skill has it too, for agents that load skills
/// (Cursor, Claude Code, and `.agents/skills` for Codex and the rest);
/// every other agent's own file has the short note, in its own format.
fn agent_files(project: Option<(&str, &str)>) -> Vec<(&'static str, AgentText)> {
    let note = AGENT_NOTE;
    let part = |body: String| AgentText::Part(format!("{}\n{}\n{}\n", START, body, END));
    let skill = format!(
        "{}\n{}\n\n{}\n",
        SKILL_HEAD,
        IDENTITY,
        AI_GUIDE.trim_end()
    );
    vec![
        ("AGENTS.md", AgentText::Part(agent_section(project))),
        ("CLAUDE.md", part(format!("@AGENTS.md\n\n{}", note))),
        ("GEMINI.md", part(format!("@AGENTS.md\n\n{}", note))),
        (".github/copilot-instructions.md", part(note.to_string())),
        (".cursor/rules/damn.mdc", AgentText::Whole(format!("---\ndescription: Damn: write new code in Damn\nalwaysApply: true\n---\n\n{}\n", note))),
        (".windsurf/rules/damn.md", AgentText::Whole(format!("---\ntrigger: always_on\n---\n\n{}\n", note))),
        (".clinerules/damn.md", AgentText::Whole(format!("{}\n", note))),
        (".kiro/steering/damn.md", AgentText::Whole(format!("---\ninclusion: always\n---\n\n{}\n", note))),
        (".amazonq/rules/damn.md", AgentText::Whole(format!("{}\n", note))),
        (".continue/rules/damn.md", AgentText::Whole(format!("---\nname: Damn\nalwaysApply: true\n---\n\n{}\n", note))),
        (".junie/guidelines.md", part(note.to_string())),
        // Aider reads the files its config names.
        (".aider.conf.yml", AgentText::Whole("# Written by `damn agents`: Aider reads the guide for Damn.\nread: AGENTS.md\n".to_string())),
        (".cursor/skills/damn/SKILL.md", AgentText::Whole(skill.clone())),
        (".claude/skills/damn/SKILL.md", AgentText::Whole(skill.clone())),
        (".agents/skills/damn/SKILL.md", AgentText::Whole(skill)),
    ]
}

/// Write the agent files of a project; the files it changed.
pub fn write_agent_files(dir: &Path, project: Option<(&str, &str)>) -> Result<Vec<PathBuf>> {
    write_agent_files_except(dir, project, &[])
}

/// `damn agents` on a project: AGENTS.md and CLAUDE.md, and the other agent
/// files only where the project has them already (or had Elysium's), so a
/// project doesn't fill with folders of tools nobody here uses. `all`
/// writes every one, as `damn new` does.
pub fn refresh_agent_files(dir: &Path, project: Option<(&str, &str)>, all: bool) -> Result<Vec<PathBuf>> {
    if all {
        return write_agent_files(dir, project);
    }
    let mut skip: Vec<&str> = Vec::new();
    for (file, _) in agent_files(project) {
        let had = dir.join(file).exists() || (file.contains("damn") && dir.join(file.replace("damn", "elysium")).exists());
        if !had && file != "AGENTS.md" && file != "CLAUDE.md" {
            skip.push(file);
        }
    }
    for file in [".mcp.json", ".cursor/mcp.json"] {
        if !dir.join(file).exists() {
            skip.push(file);
        }
    }
    write_agent_files_except(dir, project, &skip)
}

/// The same, leaving out some files (this repository keeps `.claude/` and
/// Aider's config out of git).
pub fn write_agent_files_except(dir: &Path, project: Option<(&str, &str)>, skip: &[&str]) -> Result<Vec<PathBuf>> {
    let mut written = Vec::new();
    // The files these were before the language was Damn (`.cursor/rules/
    // elysium.mdc`): gone, when they're the ones Elysium wrote.
    for (file, _) in agent_files(project) {
        if !file.contains("damn") || skip.iter().any(|s| file.starts_with(s)) {
            continue;
        }
        let old = dir.join(file.replace("damn", "elysium"));
        if fs::read_to_string(&old).is_ok_and(|t| t.contains("Elysium")) {
            let _ = fs::remove_file(&old);
            if let Some(folder) = old.parent().filter(|p| p.ends_with("elysium")) {
                let _ = fs::remove_dir(folder);
            }
            written.push(old);
        }
    }
    for (file, text) in agent_files(project) {
        if skip.iter().any(|s| file.starts_with(s)) {
            continue;
        }
        let path = dir.join(file);
        let changed = match text {
            AgentText::Part(t) => put_section(&path, &t)?,
            AgentText::Whole(t) => {
                // Aider's config may be the user's own: it's only written when there's none.
                if file == ".aider.conf.yml" && path.exists() {
                    false
                } else if fs::read_to_string(&path).ok().as_deref() == Some(t.as_str()) {
                    false
                } else {
                    write(&path, &t)?;
                    true
                }
            }
        };
        if changed {
            written.push(path);
        }
    }
    // The MCP server, for agents that read a project's server list
    // (Claude Code: `.mcp.json`; Cursor: `.cursor/mcp.json`). The agent asks
    // before it starts a project's server.
    for file in [".mcp.json", ".cursor/mcp.json"] {
        if skip.iter().any(|s| file.starts_with(s)) {
            continue;
        }
        let path = dir.join(file);
        if put_mcp_server(&path)? {
            written.push(path);
        }
    }
    Ok(written)
}

/// Add `damn mcp` to an MCP server list (in place of `elysium mcp`), keeping the servers already in
/// it. A file that isn't such a list is left alone. Whether it changed.
fn put_mcp_server(path: &Path) -> Result<bool> {
    let mut json = match fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<serde_json::Value>(&text) {
            Ok(v) if v.is_object() => v,
            _ => return Ok(false),
        },
        Err(_) => serde_json::json!({}),
    };
    let servers = json.as_object_mut().unwrap().entry("mcpServers").or_insert_with(|| serde_json::json!({}));
    let Some(servers) = servers.as_object_mut() else { return Ok(false) };
    let ours = serde_json::json!({"command": "damn", "args": ["mcp"]});
    // The entry Elysium wrote (`elysium mcp`) gives way; one the user made
    // under that name stays.
    let old = servers.get("elysium").is_some_and(|s| s["command"] == "elysium" && s["args"] == serde_json::json!(["mcp"]));
    if old {
        servers.remove("elysium");
    } else if servers.contains_key("damn") {
        return Ok(false);
    }
    servers.entry("damn").or_insert(ours);
    write(path, &(serde_json::to_string_pretty(&json).unwrap() + "\n"))?;
    Ok(true)
}

/// Is `dir` a Damn project (for `damn agents`: what to say about it)?
pub fn project_of(dir: &Path) -> Option<(String, String)> {
    let text = fs::read_to_string(crate::epm::manifest::project_file(&dir)).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let entry = json.get("entry")?.as_str()?.to_string();
    // A project made from a template keeps its kind and says which template.
    if let Some(from) = json.get("template").and_then(|t| t.as_str()) {
        if let Some(t) = from.split_once('/').and_then(|(c, n)| super::templates::find(c, n)) {
            return Some((format!("{}@{}", t.kind, from), entry));
        }
    }
    // `damn new` writes the kind; an older project's is told from its files.
    if let Some(kind) = json.get("kind").and_then(|k| k.as_str()).filter(|k| self::kind(k).is_some() || *k == "board") {
        return Some((kind.to_string(), entry));
    }
    let ui = entry.ends_with(".dnx") || entry.ends_with(".elyx");
    let source = fs::read_to_string(dir.join(&entry)).unwrap_or_default();
    let readme = fs::read_to_string(dir.join("README.md")).unwrap_or_default();
    let kind = if source.contains("game.run(") || (ui && source.contains("<Game") && !source.contains("component ")) {
        "game"
    } else if ui {
        // A page for browsers (its project file has `ui.browser`, or its
        // README builds it for the web), not an app for phones.
        let web = json.pointer("/ui/browser").is_some() || readme.contains("--target web") && !readme.contains("--target flutter");
        if web { "web" } else { "app" }
    } else if source.contains("server.listen(") {
        if source.contains("schedule ") { "service" } else { "server" }
    } else {
        "cli"
    };
    Some((kind.to_string(), entry))
}

const APP: &str = r##"/// Summary: {Title}: a shopping list. Add things, tick them off.

/// One thing to get.
class Item {
    let name: String
    var got: Bool
}

/// How many things are still to get.
func left(items: [Item]) -> Int {
    items.filter((i) -> !i.got).length
}

/// The line under the title.
func summary(items: [Item]) -> String {
    if items.length == 0 {
        return "The list is empty"
    }
    if left(items) == 0 {
        return "Got everything!"
    }
    "" + left(items) + " to get"
}

component App {
    state items: [Item] = [Item("Milk", false), Item("Bread", true)]
    state draft = ""

    render {
        <Screen title="{Title}">
            <Text size={18} bold={true}>{summary(items)}</Text>
            <Row spacing={8}>
                <TextField value=draft placeholder="Add something" />
                <Button label="Add" onClick={
                    if draft != "" {
                        items = items + [Item(draft, false)]
                        draft = ""
                    }
                } />
            </Row>
            for item in items {
                <Checkbox checked={item.got} label={item.name} onChange={v -> { item.got = !item.got }} />
            }
        </Screen>
    }
}

spec "the list" {
    it "counts what's left" {
        expect summary([Item("a", false), Item("b", true)]) == "1 to get"
        expect summary([Item("a", true)]) == "Got everything!"
        expect summary([]) == "The list is empty"
    }
}
"##;

const GAME: &str = r##"/// Summary: {Title}: a ball, a score, and a menu drawn by the game.

var x = 40.0
var speed = 160.0
var paused = false
var bounces = 0

/// The score bar at the top.
component Score(bounces: Int) {
    render {
        <Row padding={8} background="#00000088">
            <Text size={20}>"BOUNCES " + bounces</Text>
        </Row>
    }
}

/// The menu: pause, and speed up.
component Menu {
    render {
        <Card>
            <Column spacing={8}>
                <Text color="#f5b041">"MENU"</Text>
                <Button label={if paused { "Play" } else { "Pause" }} onClick={paused = !paused} />
                <Button label="Faster" enabled={!paused} onClick={speed = speed * 1.5} />
            </Column>
        </Card>
    }
}

/// Move the ball on by `dt` seconds, bouncing off the sides.
func step(dt: Float) {
    x = x + speed * dt
    if x > 440.0 || x < 40.0 {
        speed = -speed
        x = if x > 440.0 { 440.0 } else { 40.0 }
        bounces = bounces + 1
    }
}

/// The controls: Esc or a controller's Start button pauses (players can remap it).
func setUp() {
    input.bind("pause", ["Esc", "pad:Start"])
}

/// What the controls did this frame.
func controls() {
    if input.pressed("pause") {
        paused = !paused
    }
}

func main() {
    setUp()
    game.run("{Title}", 480, 320, (dt) -> {
        controls()
        if !paused {
            step(dt)
        }
        game.clear("#14161f")
        game.circle(x, 200.0, 24.0, "#3a86ff")
        game.ui("Score", 0.0, 0.0, 480.0, 0.0, {"bounces": bounces})
        game.ui("Menu", 330.0, 60.0, 140.0)
    })
}

spec "the ball" {
    it "bounces off the right side" {
        x = 430.0
        speed = 160.0
        step(0.1)
        expect x == 440.0
        expect speed < 0.0
    }
}

spec "the controls" {
    it "pause with Esc, and play again" {
        setUp()
        paused = false
        input.simulate("Esc", 1.0)
        controls()
        expect paused
        input.tick(0.016)
        input.simulate("Esc", 0.0)
        input.tick(0.016)
        input.simulate("pad:Start", 1.0)
        controls()
        expect !paused
    }
}
"##;

const CLI: &str = r##"/// Summary: {Title}: count the words in a text file.

/// How many words are in `text`.
func words(text: String) -> Int {
    text.split(" ").filter((w) -> w.trim() != "").length
}

func main() {
    // The file to read: the first argument (`damn run src/main.dn -- other.txt`).
    let args = env.args()
    let path = if args.length > 0 { args[0] } else { "notes.txt" }
    let text = fs.readFile(path)
    if text == nil {
        print("Can't read " + path)
        return
    }
    var total = 0
    var lines = 0
    for line in text.split("\n") {
        if line.trim() != "" {
            total = total + words(line)
            lines = lines + 1
        }
    }
    print(path + ": " + total + " words on " + lines + " lines")
}

spec "words" {
    it "counts words, not spaces" {
        expect words("one  two three ") == 3
        expect words("") == 0
    }
}
"##;

const NOTES: &str = "Damn is one language for every platform.\nWrite it once, run it everywhere.\n";

const ASSETS: &str = "Pictures (PNG), sounds (WAV) and videos (MP4) for the game go here.\nDraw one with `game.image(\"ship.png\", x, y)`, play one with `game.sound(\"hit.wav\")`.\n";

const APP_README: &str = r##"# {Title}

An app written in [Damn](https://damnlang.org): one language, compiled to each platform's own technology.

```sh
damn dev {entry}                                  # in the browser, reloading on save
damn run --target swiftui {entry}                 # native iOS UI, in the Simulator
damn run --target compose {entry}                 # native Android UI, on a phone or emulator
damn build --target flutter {entry} -o build/app  # a Flutter app for iOS, Android and desktop
damn build --target xcode {entry}                 # an Xcode project, for an iPhone or the App Store
damn test {entry}                                 # the spec blocks
```
"##;

const WEB_README: &str = r##"# {Title}

A web app written in [Damn](https://damnlang.org).

```sh
damn dev {entry}                                       # serve it, rebuild and reload on every save
damn build --target web --release {entry} -o build/site  # the page to put on any static host
damn test {entry}                                      # the spec blocks
```

The same source also builds for phones: `damn build --target flutter {entry} -o build/app`.
"##;

const GAME_README: &str = r##"# {Title}

A 2D game written in [Damn](https://damnlang.org). Its menu and score are components the game draws itself.

```sh
damn run {entry}                                   # a window (wgpu: Metal, Vulkan or DirectX)
damn dev {entry}                                   # in the browser, reloading on save
damn build --target webgpu {entry} -o build/web    # a web page drawn with WebGPU
damn build --target flutter {entry} -o build/app   # iOS and Android
damn build --target windows {entry}                # a Windows .exe, from any computer
damn test {entry}                                  # the spec blocks
```

Esc or a controller's Start button pauses it (the `pause` action, bound in `setUp`).
Pictures, sounds and videos go in `assets/`.
"##;

const SERVER: &str = r##"// A web service: a page, and a small JSON API for notes.
// `damn run src/main.dn` serves it on http://localhost:8080.
// `handle` is a plain function: the specs below test it without a server.

var notes = [{"id": 1, "text": "Try Damn"}]

/// Summary: The reply to one request.
func handle(req: Any) -> Any {
    let path: String = req.path
    let method: String = req.method
    if path == "/" {
        return server.file("public/index.html")
    }
    if path == "/api/notes" && method == "GET" {
        return notes
    }
    if path == "/api/notes" && method == "POST" {
        let text: String = req.body
        if text == "" {
            return server.text("Send the note as the body", 400)
        }
        let note = {"id": notes.length + 1, "text": text}
        notes = notes + [note]
        return server.json(note, 201)
    }
    let one = server.route("/api/notes/:id", path)
    if one != nil {
        let id = string.toInt(one.id) ?? 0
        for n in notes {
            if n.id == id {
                return n
            }
        }
        return server.text("No note " + id, 404)
    }
    nil
}

func main() {
    let port = string.toInt(env.get("PORT") ?? "") ?? 8080
    server.listen(port, handle)
}

/// Summary: A request, as the server gives it to `handle`.
func request(method: String, path: String, body: String) -> Any {
    {"method": method, "path": path, "query": {}, "headers": {}, "body": body}
}

spec "the notes API" {
    it "lists the notes" {
        expect handle(request("GET", "/api/notes", "")).length == 1
    }
    it "adds a note" {
        let r = handle(request("POST", "/api/notes", "Buy milk"))
        expect r.status == 201
        expect handle(request("GET", "/api/notes/2", "")).text == "Buy milk"
    }
    it "says when a note isn't there" {
        expect handle(request("GET", "/api/notes/99", "")).status == 404
    }
    it "has no other pages" {
        expect handle(request("GET", "/nope", "")) == nil
    }
}
"##;

const PAGE: &str = r##"<!doctype html>
<html lang="en">
<meta charset="utf-8">
<title>Notes</title>
<h1>Notes</h1>
<ul id="notes"></ul>
<script>
  fetch("/api/notes").then((r) => r.json()).then((notes) => {
    for (const n of notes) {
      const li = document.createElement("li");
      li.textContent = n.text;
      document.getElementById("notes").append(li);
    }
  });
</script>
"##;

const SERVER_README: &str = r##"# {Title}

A web service written in [Damn](https://damnlang.org): a page
and a JSON API. It runs natively, or on Node.

```sh
damn run {entry}                  # http://localhost:8080
PORT=3000 damn run {entry}        # another port
damn run --target js {entry}      # on Node
damn test {entry}                 # the spec blocks (no server needed)
damn build --release {entry}      # a small native program to ship
```

```sh
curl localhost:8080/api/notes
curl -d "Buy milk" localhost:8080/api/notes
curl localhost:8080/api/notes/2
```
"##;

const SERVICE: &str = r##"// A background service: jobs that run on a schedule, and a small health
// page that says whether it's alive (what hosts and monitors check).
// `damn run src/main.dn` starts it; the jobs run while it waits.
// The jobs are plain functions: the specs below test them without waiting.

var runs = 0
var lastRun = "not yet"
var failures = 0

/// Summary: One run of the job: what the service is for. Replace the body with yours.
func cleanUp() -> Int {
    runs = runs + 1
    lastRun = datetime.toString(datetime.now())
    print("cleaned up (run " + runs + ")")
    runs
}

/// Summary: The job's schedule. "every 10 seconds", "every 5 minutes", "hourly", "daily", or cron ("*/5 * * * *").
schedule "every 10 seconds" func job() {
    cleanUp()
}

/// Summary: The service's page: its health, as JSON, for the host to check.
func handle(req: Any) -> Any {
    let path: String = req.path
    if path == "/health" {
        return {"ok": failures == 0, "runs": runs, "lastRun": lastRun}
    }
    nil
}

func main() {
    let port = string.toInt(env.get("PORT") ?? "") ?? 8080
    print("Health at http://localhost:" + port + "/health")
    server.listen(port, handle)
}

spec "the job" {
    it "counts its runs" {
        let before = runs
        expect cleanUp() == before + 1
    }
    it "says it's healthy" {
        let h = handle({"path": "/health", "method": "GET"})
        expect h.ok == true
    }
}
"##;

const SERVICE_README: &str = r##"# {Title}

A background service written in [Damn](https://damnlang.org):
a job that runs on a schedule, and a health page for the host to check.
It runs natively, or on Node.

```sh
damn run {entry}                  # starts it; the job runs every 10 seconds
curl localhost:8080/health           # {"ok": true, "runs": 3, ...}
PORT=3000 damn run {entry}        # another port
damn run --target js {entry}      # on Node
damn test {entry}                 # the spec blocks (no waiting)
damn build --release {entry}      # a small native program to ship
```

The schedule is the string after `schedule`: `"every 30 seconds"`,
`"every 5 minutes"`, `"hourly"`, `"daily"`, or cron (`"*/5 * * * *"`).
"##;

const CLI_README: &str = r##"# {Title}

A program written in [Damn](https://damnlang.org), built native.

```sh
damn run {entry}                  # count the words in notes.txt
damn run {entry} -- other.txt     # in another file
damn build --release {entry}      # a fast, small program to ship
damn test {entry}                 # the spec blocks
```
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_files_keep_what_the_user_wrote() {
        let dir = std::env::temp_dir().join(format!("ely-agents-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("AGENTS.md"), "# Our rules\n\nUse tabs.\n").unwrap();
        write_agent_files(&dir, None).unwrap();
        let once = fs::read_to_string(dir.join("AGENTS.md")).unwrap();
        assert!(once.starts_with("# Our rules\n\nUse tabs.\n\n<!-- damn:start"));
        assert!(once.contains("write Damn first"));
        // A second run changes nothing.
        assert!(write_agent_files(&dir, None).unwrap().is_empty());
        assert_eq!(fs::read_to_string(dir.join("AGENTS.md")).unwrap(), once);
        assert!(fs::read_to_string(dir.join("CLAUDE.md")).unwrap().contains("@AGENTS.md"));
        let mcp: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.join(".mcp.json")).unwrap()).unwrap();
        assert_eq!(mcp["mcpServers"]["damn"]["args"][0], "mcp");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_files_of_elysium_give_way_to_damns() {
        let dir = std::env::temp_dir().join(format!("ely-agents-old-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(".claude/skills/elysium")).unwrap();
        fs::create_dir_all(dir.join(".cursor/rules")).unwrap();
        fs::write(dir.join(".claude/skills/elysium/SKILL.md"), "---\nname: elysium\n---\n\nElysium is one language.\n").unwrap();
        fs::write(dir.join(".cursor/rules/elysium.mdc"), "This project is written in **Elysium**.\n").unwrap();
        // A file of the user's own by that name stays.
        fs::create_dir_all(dir.join(".windsurf/rules")).unwrap();
        fs::write(dir.join(".windsurf/rules/elysium.md"), "Our own notes.\n").unwrap();
        write_agent_files(&dir, None).unwrap();
        assert!(!dir.join(".claude/skills/elysium").exists());
        assert!(!dir.join(".cursor/rules/elysium.mdc").exists());
        assert!(fs::read_to_string(dir.join(".claude/skills/damn/SKILL.md")).unwrap().contains("name: damn"));
        assert!(dir.join(".cursor/rules/damn.mdc").exists());
        assert_eq!(fs::read_to_string(dir.join(".windsurf/rules/elysium.md")).unwrap(), "Our own notes.\n");
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Every name it comes by is where an agent sees it first.
    #[test]
    fn agents_know_the_name_however_it_is_heard() {
        let home = std::env::temp_dir().join(format!("ely-home-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join(".claude")).unwrap();
        let wrote = write_user_skill(&home).unwrap();
        assert_eq!(wrote.len(), 2, "the shared folder and Claude's, not Cursor's: {:?}", wrote);
        let skill = fs::read_to_string(home.join(".claude/skills/damn/SKILL.md")).unwrap();
        let description = skill.lines().find(|l| l.starts_with("description: ")).unwrap();
        for name in ["Damn programming language", "damn-lang", "damn lang", "\"dam\"", "DAM", "Elysium", ".dn", ".dnx"] {
            assert!(description.contains(name), "{}", name);
        }
        // (It's heard as "them" too, but then every "build them" became Damn.)
        assert!(!description.contains("them"));
        assert!(description.len() < 1024, "agents cut a longer description: {}", description.len());
        assert!(write_user_skill(&home).unwrap().is_empty(), "written once");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn agents_on_a_project_elysium_set_up() {
        let dir = std::env::temp_dir().join(format!("ely-agents-refresh-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src")).unwrap();
        let old = "# House\n\n<!-- elysium:start (written by `elysium agents`; it replaces this part) -->\nElysium's guide\n<!-- elysium:end -->\n\nOur notes.\n";
        fs::write(dir.join("AGENTS.md"), old).unwrap();
        // Both names already ran once: two parts.
        fs::write(dir.join("CLAUDE.md"), "<!-- elysium:start (x) -->\nold\n<!-- elysium:end -->\n\n<!-- damn:start (y) -->\nnewer\n<!-- damn:end -->\n").unwrap();
        fs::write(dir.join(".mcp.json"), "{\"mcpServers\": {\"elysium\": {\"command\": \"elysium\", \"args\": [\"mcp\"]}}}").unwrap();
        fs::write(dir.join("elysium.json"), "{\"name\": \"house\", \"entry\": \"src/app.elyx\", \"ui\": {\"browser\": {}}}").unwrap();
        fs::write(dir.join("src/app.elyx"), "component App {\n    render { <Text>\"hi\"</Text> }\n}\n").unwrap();
        let project = project_of(&dir).unwrap();
        assert_eq!(project.0, "web");
        refresh_agent_files(&dir, Some((&project.0, &project.1)), false).unwrap();
        let agents = fs::read_to_string(dir.join("AGENTS.md")).unwrap();
        assert!(agents.starts_with("# House\n\n<!-- damn:start") && agents.ends_with("\n\nOur notes.\n"), "{}", agents);
        assert_eq!(agents.matches(":start").count(), 1);
        let note = agents.split("## This project").nth(1).unwrap().split("\n\n").nth(1).unwrap();
        assert!(note.starts_with("A Damn web project") && !note.contains("swiftui"), "{}", note);
        let claude = fs::read_to_string(dir.join("CLAUDE.md")).unwrap();
        assert_eq!(claude.matches(":start").count(), 1, "{}", claude);
        assert!(!claude.contains("old") && !claude.contains("newer"));
        // No folders for tools the project never had.
        for d in [".cursor", ".windsurf", ".agents", ".kiro", ".junie", ".aider.conf.yml", "GEMINI.md", ".claude"] {
            assert!(!dir.join(d).exists(), "{}", d);
        }
        let mcp: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.join(".mcp.json")).unwrap()).unwrap();
        assert_eq!(mcp["mcpServers"], serde_json::json!({"damn": {"command": "damn", "args": ["mcp"]}}));
        // Again: nothing changes.
        assert!(refresh_agent_files(&dir, Some((&project.0, &project.1)), false).unwrap().is_empty());
        // --all writes every tool's file.
        refresh_agent_files(&dir, Some((&project.0, &project.1)), true).unwrap();
        assert!(dir.join(".cursor/rules/damn.mdc").exists() && dir.join("GEMINI.md").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn titles_read_like_names() {
        assert_eq!(title_of("my-first_game"), "My First Game");
    }
    #[test]
    fn keeps_a_projects_own_mcp_servers() {
        let dir = std::env::temp_dir().join(format!("ely-mcp-list-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(".mcp.json"), "{\"mcpServers\": {\"db\": {\"command\": \"db-mcp\"}}}").unwrap();
        fs::write(dir.join("bad.json"), "not json").unwrap();
        assert!(put_mcp_server(&dir.join(".mcp.json")).unwrap());
        let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.join(".mcp.json")).unwrap()).unwrap();
        assert_eq!(v["mcpServers"]["db"]["command"], "db-mcp");
        assert_eq!(v["mcpServers"]["damn"]["command"], "damn");
        assert!(!put_mcp_server(&dir.join(".mcp.json")).unwrap());
        assert!(!put_mcp_server(&dir.join("bad.json")).unwrap());
        assert_eq!(fs::read_to_string(dir.join("bad.json")).unwrap(), "not json");
        fs::remove_dir_all(&dir).unwrap();
    }

}
