//! Import resolution and merged program loading.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::ast;
use crate::elyx;
use crate::error;
use crate::manifest;

use super::source::read_source;

/// Damn's own modules that are written in Damn. A program has them
/// with no import: using `input.` loads `input` (unless the program has a
/// name `input` of its own). `import "std/input" as input` works too.
pub const STD_MODULES: &[(&str, &str)] = &[
    ("input", include_str!("../std/input.dn")),
    ("ease", include_str!("../std/ease.dn")),
    ("image", include_str!("../std/image.dn")),
    ("py", include_str!("../std/py.dn")),
    ("big", include_str!("../std/big.dn")),
    ("compress", include_str!("../std/compress.dn")),
    ("memcache", include_str!("../std/memcache.dn")),
    ("sql", include_str!("../std/sql.dn")),
    ("hash", include_str!("../std/hash.dn")),
    ("postgres", include_str!("../std/postgres.dn")),
    ("form", include_str!("../std/form.dn")),
    ("url", include_str!("../std/url.dn")),
    ("plist", include_str!("../std/plist.dn")),
    ("rc", include_str!("../std/rc.dn")),
    ("multipart", include_str!("../std/multipart.dn")),
    ("unicode", include_str!("../std/unicode.dn")),
    ("upload", include_str!("../std/upload.dn")),
    ("locale", include_str!("../std/locale.dn")),
    ("cli", include_str!("../std/cli.dn")),
    ("websocket", include_str!("../std/websocket.dn")),
    ("passkey", include_str!("../std/passkey.dn")),
    ("microphone", include_str!("../std/microphone.dn")),
    ("camera", include_str!("../std/camera.dn")),
    ("tracking", include_str!("../std/tracking.dn")),
    ("ratelimit", include_str!("../std/ratelimit.dn")),
    ("durable", include_str!("../std/durable.dn")),
];

/// The project's messages, for the `locale` module: each
/// `messages/<language>.json` of the nearest `messages/` folder, from the
/// file's own folder up to the project's (where damn.json is), with
/// damn.json's `languages` (its default first; without it, "en" first
/// when there's one, then the rest by name).
pub fn messages_json(file: &Path) -> error::Result<String> {
    let from = file.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let from = from.canonicalize().unwrap_or_else(|_| from.to_path_buf());
    let root = find_project_root(&from).unwrap_or_else(|| from.clone());
    let mut dir = from.join("messages");
    let mut at = Some(from.as_path());
    while let Some(d) = at {
        if d.join("messages").is_dir() {
            dir = d.join("messages");
            break;
        }
        if d == root {
            break;
        }
        at = d.parent();
    }
    let mut books = serde_json::Map::new();
    let mut found: Vec<String> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("json") {
                continue;
            }
            let Some(lang) = path.file_stem().map(|s| s.to_string_lossy().to_string()) else { continue };
            let text = std::fs::read_to_string(&path).map_err(|err| error::CompileError::new(format!("couldn't read {}: {}", path.display(), err)))?;
            let value: serde_json::Value = serde_json::from_str(&text).map_err(|err| error::CompileError::new(format!("{} isn't JSON: {}", path.display(), err)))?;
            if !value.is_object() {
                return Err(error::CompileError::new(format!("{} must hold a record of messages (`{{\"title\": \"...\"}}`)", path.display())));
            }
            books.insert(lang.clone(), value);
            found.push(lang);
        }
    }
    found.sort();
    let declared: Vec<String> = std::fs::read_to_string(crate::epm::manifest::project_file(&root))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|m| m["languages"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()))
        .unwrap_or_default();
    let languages: Vec<String> = if declared.is_empty() {
        let mut l = found.clone();
        if let Some(i) = l.iter().position(|x| x == "en") {
            let en = l.remove(i);
            l.insert(0, en);
        }
        l
    } else {
        if let Some(missing) = declared.iter().find(|l| !books.contains_key(*l)) {
            return Err(error::CompileError::new(format!("damn.json's languages has {:?}, but there's no {}", missing, dir.join(format!("{}.json", missing)).display())));
        }
        declared
    };
    let all = serde_json::json!({
        "default": languages.first().cloned().unwrap_or_default(),
        "languages": languages,
        "messages": books,
    });
    Ok(serde_json::to_string(&all).unwrap_or_default())
}

/// The standard modules a file's source uses (`input.x`, not after a dot)
/// and doesn't name itself (`let input`, a parameter `input:`, `as input`).
pub(crate) fn std_modules_used(source: &str) -> Vec<&'static str> {
    // The source's words, each with the characters around it.
    let chars: Vec<char> = source.chars().collect();
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut words: Vec<(usize, usize)> = Vec::new();
    // Each word's place: how many braces it's in, and which top-level
    // function, class or component (a local hides a module only in its own).
    let mut places: Vec<(usize, usize)> = Vec::new();
    let (mut depth, mut item) = (0usize, 0usize);
    let mut i = 0;
    while i < chars.len() {
        // Text in quotes and comments isn't code: "postgres://..." names no module.
        if chars[i] == '"' {
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                i += if chars[i] == '\\' { 2 } else { 1 };
            }
            i += 1;
        } else if chars[i] == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if word(chars[i]) {
            let start = i;
            while i < chars.len() && word(chars[i]) {
                i += 1;
            }
            words.push((start, i));
            places.push((depth, item));
        } else {
            match chars[i] {
                '{' => depth += 1,
                '}' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        item += 1;
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
    let text = |(a, b): (usize, usize)| chars[a..b].iter().collect::<String>();
    STD_MODULES
        .iter()
        .map(|(n, _)| *n)
        .filter(|n| {
            let mut used = Vec::new();
            let mut hidden = Vec::new();
            for (k, &(a, b)) in words.iter().enumerate() {
                if text((a, b)) != *n {
                    continue;
                }
                let before = if k > 0 { text(words[k - 1]) } else { String::new() };
                if matches!(before.as_str(), "let" | "var" | "func" | "class" | "state" | "for" | "as") {
                    if places[k].0 == 0 {
                        return false;
                    }
                    hidden.push(places[k].1);
                }
                let next = chars[b..].iter().find(|c| **c != ' ' && **c != '\t');
                if next == Some(&':') {
                    hidden.push(places[k].1);
                }
                // (`durable class Room` uses it too.)
                let declares = *n == "durable" && words.get(k + 1).is_some_and(|w| text(*w) == "class");
                if declares || chars.get(b) == Some(&'.') && (a == 0 || chars[a - 1] != '.') {
                    used.push(places[k].1);
                }
            }
            used.iter().any(|u| !hidden.contains(u))
        })
        .collect()
}

/// A program given as text (the playground), with the standard modules it
/// uses put in front, as `load_with_imports` does for a file.
/// Also gives the aliases, whose calls are renamed as for a file.
pub fn with_std_modules(file: &PathBuf, source: &str, program: ast::Program) -> error::Result<(ast::Program, std::collections::HashSet<String>)> {
    let used = std_modules_used(source);
    if used.is_empty() {
        return Ok((program, std::collections::HashSet::new()));
    }
    let mut state = Loading { items: Vec::new(), aliases: std::collections::HashSet::new(), init_count: 0, loaded: std::collections::HashMap::new(), plain: std::collections::HashSet::new(), stack: Vec::new(), sheets: Vec::new(), names: std::collections::HashMap::new(), renamed: Vec::new(), files: Vec::new(), taken: std::collections::HashSet::new(), kept: std::collections::HashMap::new() };
    let span = program.items.first().map(|i| i.span.clone()).unwrap_or_else(|| crate::error::SourceSpan::new(0, 0));
    for name in used {
        let path = format!("std/{}", name);
        import_into(file, &path, &Some(name.to_string()), &mut state)?;
        state.items.push(ast::Node::new(ast::Item::Import(path, Some(name.to_string())), span.clone()));
    }
    let root_start = state.items.len();
    state.items.extend(program.items);
    state.files.push((root_start..state.items.len(), false));
    tell_cases_apart(&mut state.items, &state.files);
    Ok((ast::Program { items: state.items }, state.aliases))
}

/// The settings in the project's damn.json that a build of `file` reads:
/// "storagePrefix", what a page's storage keys start with ("" for keys an
/// older site already keeps in localStorage).
pub fn project_settings(file: &Path) {
    let prefix = std::fs::canonicalize(file)
        .ok()
        .and_then(|f| f.parent().and_then(find_project_root))
        .and_then(|root| std::fs::read_to_string(manifest::project_file(&root)).ok())
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|json| json.get("storagePrefix").and_then(|v| v.as_str()).map(str::to_string));
    *crate::backend::js::STORAGE_PREFIX.lock().unwrap() = prefix;
}

pub fn load_with_imports(file: &PathBuf) -> error::Result<(String, ast::Program, std::collections::HashSet<String>)> {
    let source = read_source(file)?;
    project_settings(file);

    // Parse the root file
    let root_program = elyx::parse_file(file, &source)?;

    // Resolve imports by loading referenced files
    let mut state = Loading { items: Vec::new(), aliases: std::collections::HashSet::new(), init_count: 0, loaded: std::collections::HashMap::new(), plain: std::collections::HashSet::new(), stack: Vec::new(), sheets: Vec::new(), names: std::collections::HashMap::new(), renamed: Vec::new(), files: Vec::new(), taken: std::collections::HashSet::new(), kept: std::collections::HashMap::new() };
    state.taken.extend(top_names(&root_program));
    // The standard modules it uses come first, as an import would.
    for name in std_modules_used(&source) {
        let path = format!("std/{}", name);
        import_into(file, &path, &Some(name.to_string()), &mut state)?;
        // Kept, as an `import ... as input` is (see below).
        state.items.push(ast::Node::new(ast::Item::Import(path, Some(name.to_string())), root_program.items.first().map(|i| i.span.clone()).unwrap_or_else(|| ast::Node::new((), crate::error::SourceSpan::new(0, 0)).span)));
    }

    let mark = state.renamed.len();
    for item in &root_program.items {
        if let ast::Item::Import(import_path, alias) = &item.value {
            import_into(file, import_path, alias, &mut state).map_err(|e| at_import(e, &item.span))?;
        }
    }
    let renames = state.renamed.split_off(mark);
    let mut root_program = root_program;
    rename_aliases(&mut root_program, &renames);
    let root_start = state.items.len();
    for item in &root_program.items {
        match &item.value {
            // Kept (the backends skip it), so errors can say `lib.Box`; not
            // a second name for a file loaded under another.
            ast::Item::Import(import_path, alias) => {
                if alias.is_some() && !super::npm::is_npm(import_path) && !renames.iter().any(|(b, _)| Some(b) == alias.as_ref()) {
                    state.items.push(item.clone());
                }
            }
            _ => state.items.push(item.clone()),
        }
    }

    state.files.push((root_start..state.items.len(), false));
    tell_cases_apart(&mut state.items, &state.files);
    component_names(&mut state.items);

    // Style sheets become the views' props and the theme's roles.
    super::stylesheet::apply(&mut state.items, &state.sheets)?;

    Ok((source, ast::Program { items: state.items }, state.aliases))
}

/// An import error with no place of its own happened at the import line.
fn at_import(mut e: error::CompileError, span: &crate::error::SourceSpan) -> error::CompileError {
    if e.span.is_none() {
        e.span = Some(span.clone());
    }
    e
}

/// What loading a program's imports has gathered so far.
struct Loading {
    items: Vec<ast::Node<ast::Item>>,
    aliases: std::collections::HashSet<String>,
    init_count: usize,
    /// Each file loaded, by its alias: loaded once, however many import it.
    loaded: std::collections::HashMap<Option<String>, PathBuf>,
    /// Each file imported without an alias: loaded once too, however many
    /// paths reach it (A imports B and C, and both import D: one D, one copy
    /// of its variables).
    plain: std::collections::HashSet<PathBuf>,
    /// The files being loaded, each with the name it's imported as.
    stack: Vec<(PathBuf, Option<String>)>,
    /// The name each file was first imported as: the one it has, however
    /// many names its importers give it.
    names: std::collections::HashMap<PathBuf, String>,
    /// An importer's name for a file loaded under another (`second` for
    /// `first`): its uses are renamed, by the file that wrote it.
    renamed: Vec<(String, String)>,
    /// The style sheets imported (`import "styles.css"`), in order.
    sheets: Vec<super::stylesheet::Sheet>,
    /// Which of `items` each file wrote, and whether it was imported without a
    /// name (its cases are then its importers' too).
    files: Vec<(std::ops::Range<usize>, bool)>,
    /// The names at the top of the program's file (and of files imported
    /// without a name): another file's alias mustn't be one of them.
    taken: std::collections::HashSet<String>,
    /// Files with something only one copy should have (a variable, a class or
    /// an enum): importing one both with and without a name is refused.
    kept: std::collections::HashMap<PathBuf, String>,
}

/// The names a file gives to things at its top (functions, variables, types).
fn top_names(program: &ast::Program) -> Vec<String> {
    program.items.iter().flat_map(|item| item_names(&item.value)).collect()
}

/// The names one thing at the top of a file gives the program.
fn item_names(item: &ast::Item) -> Vec<String> {
    match item {
        ast::Item::Function(f) if f.top_level || f.name == "main" || f.name.starts_with("__init_") => f.body.statements.iter().filter_map(|s| if let ast::Stmt::Let(l) = &s.value { Some(l.value.name.clone()) } else { None }).collect(),
        ast::Item::Function(f) => vec![f.name.clone()],
        ast::Item::Class(c) => vec![c.name.clone()],
        ast::Item::Enum(e) => vec![e.name.clone()],
        ast::Item::Component(c) => vec![c.name.clone()],
        _ => vec![],
    }
}

/// Two enums may each have a case of the same name (two modules' `SlowDown`).
/// Such a case goes by a name of its own (`ast::case_name`), and a bare
/// `SlowDown` in a file is that file's, or else that of a file imported
/// without a name. One that could be either is left for the checker to refuse.
/// So does a case named like a class, a function, a component or a variable:
/// there the bare name is the other thing's, unless only the case is the file's.
pub(super) fn tell_cases_apart(items: &mut [ast::Node<ast::Item>], files: &[(std::ops::Range<usize>, bool)]) {
    let mut owners: HashMap<String, Vec<(usize, String)>> = HashMap::new();
    for (i, item) in items.iter().enumerate() {
        if let ast::Item::Enum(e) = &item.value {
            for v in &e.variants {
                owners.entry(v.name.clone()).or_default().push((i, e.name.clone()));
            }
        }
    }
    // Where the other things of those names are.
    let mut others: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, item) in items.iter().enumerate() {
        if !matches!(item.value, ast::Item::Enum(_)) {
            for name in item_names(&item.value).into_iter().filter(|n| owners.contains_key(n)) {
                others.entry(name).or_default().push(i);
            }
        }
    }
    owners.retain(|case, enums| enums.len() > 1 || others.contains_key(case));
    if owners.is_empty() {
        return;
    }
    for item in items.iter_mut() {
        if let ast::Item::Enum(e) = &mut item.value {
            for v in &mut e.variants {
                if owners.contains_key(&v.name) {
                    v.name = ast::case_name(&v.name, &e.name);
                }
            }
        }
    }
    for (range, _) in files {
        let bare: HashMap<&String, String> = owners
            .iter()
            .filter_map(|(case, enums)| {
                let only = |found: Vec<&(usize, String)>| if found.len() == 1 { Some(ast::case_name(case, &found[0].1)) } else { None };
                let other = |seen: &dyn Fn(&usize) -> bool| others.get(case).is_some_and(|at| at.iter().any(seen));
                if other(&|i| range.contains(i)) {
                    return None;
                }
                let own: Vec<_> = enums.iter().filter(|(i, _)| range.contains(i)).collect();
                if !own.is_empty() {
                    return only(own).map(|name| (case, name));
                }
                let in_plain = |i: &usize| files.iter().any(|(r, plain)| *plain && r.contains(i));
                if other(&in_plain) {
                    return None;
                }
                let plain = enums.iter().filter(|(i, _)| in_plain(i)).collect();
                only(plain).map(|name| (case, name))
            })
            .collect();
        for item in &mut items[range.clone()] {
            let mut hidden = std::collections::HashSet::new();
            super::desugar::declared_in_item(&item.value, &mut hidden);
            super::desugar::walk_item_exprs(&mut item.value, &mut |e: &mut ast::Expr| {
                if let ast::Expr::Identifier(n) = e {
                    if let Some(name) = bare.get(n).filter(|_| !hidden.contains(n.as_str())) {
                        *n = name.clone();
                    }
                }
            });
        }
    }
}

/// The component names written in a `game.ui("Score", ...)` or
/// `game.uiLayout("Score", ...)`, for `f` to change.
fn game_ui_names(e: &mut ast::Expr, f: &mut dyn FnMut(&mut String)) {
    let ast::Expr::MethodCall { object, method, args } = e else { return };
    if (method == "ui" || method == "uiLayout") && matches!(&object.value, ast::Expr::Identifier(m) if m == "game") {
        if let Some(name) = args.first_mut() {
            // (`if big { "Large" } else { "Small" }` has two.)
            ast::walk_expr_mut(&mut name.value, &mut |e| {
                if let ast::Expr::Literal(l) = e {
                    if let ast::Literal::String(s) = &mut l.value {
                        f(s);
                    }
                }
            });
        }
    }
}

/// `<hud.Score />` and `game.ui("hud.Score", ...)`, a component of a file
/// imported `as hud`: the name it goes by here, `hud_Score`.
fn component_names(items: &mut [ast::Node<ast::Item>]) {
    let components: std::collections::HashSet<String> = items.iter().filter_map(|i| if let ast::Item::Component(c) = &i.value { Some(c.name.clone()) } else { None }).collect();
    let known = |n: &mut String| {
        let name = n.replace('.', "_");
        if components.contains(&name) {
            *n = name;
        }
    };
    let mut fix = |e: &mut ast::Expr| game_ui_names(e, &mut |n| known(n));
    for item in items {
        match &mut item.value {
            ast::Item::Function(f) => ast::walk_block_exprs_mut(&mut f.body, &mut fix),
            ast::Item::Class(c) => c.methods.iter_mut().for_each(|m| ast::walk_block_exprs_mut(&mut m.body, &mut fix)),
            ast::Item::Spec(s) => s.feats.iter_mut().for_each(|f| ast::walk_block_exprs_mut(&mut f.body, &mut fix)),
            ast::Item::Component(c) => {
                ast::walk_block_exprs_mut(&mut c.body, &mut fix);
                if let Some(v) = &mut c.view {
                    each_view(v, &mut |v| {
                        known(&mut v.name);
                        v.args.iter_mut().for_each(|a| ast::walk_expr_mut(&mut a.value, &mut fix));
                        v.handlers.iter_mut().for_each(|h| ast::walk_block_exprs_mut(&mut h.body, &mut fix));
                    });
                }
            }
            _ => {}
        }
    }
}

/// `v` and every view in it.
fn each_view(v: &mut ast::ViewNode, f: &mut dyn FnMut(&mut ast::ViewNode)) {
    fn children(cs: &mut [ast::ViewChild], f: &mut dyn FnMut(&mut ast::ViewNode)) {
        for c in cs {
            match c {
                ast::ViewChild::View(v) => each_view(v, f),
                ast::ViewChild::If { then, els, .. } => {
                    children(then, f);
                    children(els, f);
                }
                ast::ViewChild::For { body, .. } => children(body, f),
                ast::ViewChild::Splice { .. } => {}
            }
        }
    }
    f(v);
    children(&mut v.children, f);
}

/// The names a component's views bind (a `for`'s).
fn names_in_views(cs: &[ast::ViewChild], out: &mut Vec<String>) {
    for c in cs {
        match c {
            ast::ViewChild::View(v) => names_in_views(&v.children, out),
            ast::ViewChild::If { then, els, .. } => {
                names_in_views(then, out);
                names_in_views(els, out);
            }
            ast::ViewChild::For { var, body, .. } => {
                out.push(var.clone());
                names_in_views(body, out);
            }
            ast::ViewChild::Splice { .. } => {}
        }
    }
}

/// `second.token` where `second` names a file loaded as `first`: `first.token`,
/// in every part of the file that wrote it (functions, classes, components,
/// specs), and in its types, `is` checks and views (`second.Box`, `<second.Icon>`,
/// which the parser has made `second_Box`).
fn rename_aliases(program: &mut ast::Program, renames: &[(String, String)]) {
    if renames.is_empty() {
        return;
    }
    let qualified = |n: &mut String| {
        if let Some(r) = renames.iter().find_map(|(from, to)| n.strip_prefix(from.as_str()).and_then(|rest| rest.strip_prefix(['_', '.'])).map(|rest| format!("{}_{}", to, rest))) {
            *n = r;
        }
    };
    // `hidden`: the names a function's own parameters and variables take.
    let rename = |e: &mut ast::Expr, hidden: &std::collections::HashSet<String>| {
        game_ui_names(e, &mut |n| qualified(n));
        match e {
            ast::Expr::MemberAccess { target, .. } | ast::Expr::MethodCall { object: target, .. } => {
                if let ast::Expr::Identifier(n) = &mut target.value {
                    if let Some((_, to)) = renames.iter().find(|(from, _)| from == n && !hidden.contains(n)) {
                        *n = to.clone();
                    }
                }
            }
            ast::Expr::Is { type_name, .. } => qualified(type_name),
            ast::Expr::Lambda { params, .. } => {
                for p in params.iter_mut() {
                    if let Some(t) = &mut p.type_ann {
                        type_names(t, &mut |n| qualified(n));
                    }
                }
            }
            ast::Expr::Block(b) => let_types(b, &mut |n| qualified(n)),
            ast::Expr::MatchExpression { arms, .. } => arms.iter_mut().for_each(|a| {
                a.of.iter_mut().for_each(&qualified);
                let_types(&mut a.body, &mut |n| qualified(n));
            }),
            _ => {}
        }
    };
    fn type_names(t: &mut ast::TypeExpr, f: &mut dyn FnMut(&mut String)) {
        match t {
            ast::TypeExpr::Named(n) => f(n),
            ast::TypeExpr::Generic(n, ts) => {
                f(n);
                ts.iter_mut().for_each(|x| type_names(x, f));
            }
            ast::TypeExpr::Union(ts) | ast::TypeExpr::Tuple(ts) => ts.iter_mut().for_each(|x| type_names(x, f)),
            ast::TypeExpr::Array(x) | ast::TypeExpr::Option(x) => type_names(x, f),
            ast::TypeExpr::Result(a, b) => {
                type_names(a, f);
                type_names(b, f);
            }
            ast::TypeExpr::Function(ps, r, _) => {
                ps.iter_mut().for_each(|x| type_names(x, f));
                type_names(r, f);
            }
            ast::TypeExpr::Record(fs) => fs.iter_mut().for_each(|(_, x)| type_names(x, f)),
            _ => {}
        }
    }
    // The `let` annotations of a block and the blocks inside it, and the
    // enums its `match` cases are written with.
    fn let_types(b: &mut ast::Block, f: &mut dyn FnMut(&mut String)) {
        for st in &mut b.statements {
            match &mut st.value {
                ast::Stmt::Let(l) => {
                    if let Some(t) = &mut l.value.type_ann {
                        type_names(t, f);
                    }
                }
                ast::Stmt::If(i) => {
                    let_types(&mut i.value.then_block, f);
                    if let Some(e) = &mut i.value.else_block {
                        let_types(e, f);
                    }
                }
                ast::Stmt::For(x) => let_types(&mut x.value.body, f),
                ast::Stmt::While(w) => let_types(&mut w.value.body, f),
                ast::Stmt::Match(m) => m.value.arms.iter_mut().for_each(|a| {
                    a.of.iter_mut().for_each(&mut *f);
                    let_types(&mut a.body, f);
                }),
                ast::Stmt::TryCatch(t) => {
                    let_types(&mut t.value.try_block, f);
                    let_types(&mut t.value.catch_block, f);
                    if let Some(b) = &mut t.value.finally_block {
                        let_types(b, f);
                    }
                }
                ast::Stmt::OnlyGuard(g) => let_types(&mut g.value.body, f),
                ast::Stmt::UnsafeBlock(u) => let_types(&mut u.value.body, f),
                ast::Stmt::Bench(b) => let_types(&mut b.value.body, f),
                _ => {}
            }
        }
    }
    fn view(v: &mut ast::ViewNode, e: &mut dyn FnMut(&mut ast::Expr), n: &mut dyn FnMut(&mut String)) {
        n(&mut v.name);
        for a in &mut v.args {
            ast::walk_expr_mut(&mut a.value, e);
        }
        for h in &mut v.handlers {
            ast::walk_block_exprs_mut(&mut h.body, e);
        }
        children(&mut v.children, e, n);
    }
    fn children(cs: &mut [ast::ViewChild], e: &mut dyn FnMut(&mut ast::Expr), n: &mut dyn FnMut(&mut String)) {
        for c in cs {
            match c {
                ast::ViewChild::View(v) => view(v, e, n),
                ast::ViewChild::If { cond, then, els, .. } => {
                    ast::walk_expr_mut(cond, e);
                    children(then, e, n);
                    children(els, e, n);
                }
                ast::ViewChild::For { iter, body, .. } => {
                    ast::walk_expr_mut(iter, e);
                    children(body, e, n);
                }
                ast::ViewChild::Splice { expr, .. } => ast::walk_expr_mut(expr, e),
            }
        }
    }
    let mut names = |n: &mut String| qualified(n);
    let none = std::collections::HashSet::new();
    let params = |ps: &mut Vec<ast::Param>| {
        for p in ps {
            if let Some(t) = &mut p.type_ann {
                type_names(t, &mut |n| qualified(n));
            }
            if let Some(d) = &mut p.default {
                ast::walk_expr_mut(d, &mut |e| rename(e, &none));
            }
        }
    };
    // `own`: what the function's class has of its own (its fields).
    let sig = |f: &mut ast::Function, own: &[String]| {
        params(&mut f.params);
        if let Some(t) = &mut f.return_type {
            type_names(t, &mut |n| qualified(n));
        }
        let mut hidden: std::collections::HashSet<String> = f.params.iter().map(|p| p.name.clone()).chain(own.iter().cloned()).collect();
        ast::declared_names(&f.body, &mut hidden);
        let_types(&mut f.body, &mut |n| qualified(n));
        ast::walk_block_exprs_mut(&mut f.body, &mut |e| rename(e, &hidden));
    };
    for item in &mut program.items {
        match &mut item.value {
            ast::Item::Function(f) => sig(f, &[]),
            ast::Item::Class(c) => {
                c.implements.iter_mut().for_each(&qualified);
                for field in &mut c.fields {
                    if let Some(t) = &mut field.type_ann {
                        type_names(t, &mut names);
                    }
                }
                let own: Vec<String> = c.fields.iter().map(|f| f.name.clone()).collect();
                c.methods.iter_mut().for_each(|m| sig(m, &own));
            }
            ast::Item::Interface(i) => i.methods.iter_mut().for_each(|m| sig(m, &[])),
            ast::Item::Enum(en) => {
                for field in en.variants.iter_mut().flat_map(|v| &mut v.fields) {
                    if let Some(t) = &mut field.type_ann {
                        type_names(t, &mut names);
                    }
                }
            }
            ast::Item::TypeAlias(t) => type_names(&mut t.type_expr, &mut names),
            ast::Item::Component(c) => {
                params(&mut c.params);
                let mut hidden: std::collections::HashSet<String> = c.params.iter().map(|p| p.name.clone()).chain(c.state_vars.iter().map(|s| s.name.clone())).collect();
                ast::declared_names(&c.body, &mut hidden);
                let mut rename = |e: &mut ast::Expr| rename(e, &hidden);
                for s in &mut c.state_vars {
                    if let Some(t) = &mut s.type_ann {
                        type_names(t, &mut names);
                    }
                    if let Some(e) = &mut s.initial_value {
                        ast::walk_expr_mut(e, &mut rename);
                    }
                }
                let_types(&mut c.body, &mut names);
                ast::walk_block_exprs_mut(&mut c.body, &mut rename);
                if let Some(v) = &mut c.view {
                    view(v, &mut rename, &mut names);
                }
            }
            ast::Item::Spec(s) => {
                for feat in &mut s.feats {
                    let_types(&mut feat.body, &mut names);
                    ast::walk_block_exprs_mut(&mut feat.body, &mut |e| rename(e, &none));
                }
            }
            _ => {}
        }
    }
}

/// A file's `private let`s get `suffix` on their names, in the file's top-level
/// code and wherever its functions, methods and components use them (except
/// where a parameter or local of the same name hides them).
fn hide_private_lets(program: &mut ast::Program, setup_name: &str, suffix: &str) {
    let private: std::collections::HashSet<String> = program
        .items
        .iter()
        .find_map(|it| match &it.value {
            ast::Item::Function(f) if f.name == setup_name => Some(
                f.body
                    .statements
                    .iter()
                    .filter_map(|s| match &s.value {
                        ast::Stmt::Let(l) if l.value.is_private => Some(l.value.name.clone()),
                        _ => None,
                    })
                    .collect(),
            ),
            _ => None,
        })
        .unwrap_or_default();
    if private.is_empty() {
        return;
    }
    let rename_body = |body: &mut ast::Block, params: &[ast::Param], is_setup: bool| {
        let params: Vec<String> = params.iter().map(|p| p.name.clone()).collect();
        ast::mark_bound(body, &params, &private, is_setup);
        ast::walk_block_exprs_mut(body, &mut |e: &mut ast::Expr| {
            if let ast::Expr::Identifier(n) = e {
                if private.contains(n) {
                    *n = format!("{}{}", n, suffix);
                }
            }
        });
        ast::unmark_bound(body);
        if is_setup {
            for s in &mut body.statements {
                if let ast::Stmt::Let(l) = &mut s.value {
                    if private.contains(&l.value.name) {
                        l.value.name = format!("{}{}", l.value.name, suffix);
                    }
                }
            }
        }
    };
    let rename_expr = |e: &mut ast::Expr| {
        ast::walk_expr_mut(e, &mut |x: &mut ast::Expr| {
            if let ast::Expr::Identifier(n) = x {
                if private.contains(n) {
                    *n = format!("{}{}", n, suffix);
                }
            }
        });
    };
    fn view_exprs(v: &mut ast::ViewNode, f: &dyn Fn(&mut ast::Expr), b: &dyn Fn(&mut ast::Block)) {
        for a in &mut v.args {
            f(&mut a.value);
        }
        for h in &mut v.handlers {
            b(&mut h.body);
        }
        for c in &mut v.children {
            child_exprs(c, f, b);
        }
    }
    fn child_exprs(c: &mut ast::ViewChild, f: &dyn Fn(&mut ast::Expr), b: &dyn Fn(&mut ast::Block)) {
        match c {
            ast::ViewChild::View(v) => view_exprs(v, f, b),
            ast::ViewChild::If { cond, then, els, .. } => {
                f(cond);
                then.iter_mut().chain(els.iter_mut()).for_each(|c| child_exprs(c, f, b));
            }
            ast::ViewChild::For { iter, body, .. } => {
                f(iter);
                body.iter_mut().for_each(|c| child_exprs(c, f, b));
            }
            ast::ViewChild::Splice { expr, .. } => f(expr),
        }
    }
    for item in &mut program.items {
        match &mut item.value {
            ast::Item::Function(f) => {
                let params = f.params.clone();
                let is_setup = f.name == setup_name;
                rename_body(&mut f.body, &params, is_setup);
            }
            ast::Item::Class(c) => {
                for m in &mut c.methods {
                    let params = m.params.clone();
                    rename_body(&mut m.body, &params, false);
                }
            }
            ast::Item::Component(c) => {
                let params = c.params.clone();
                for s in &mut c.state_vars {
                    if let Some(e) = &mut s.initial_value {
                        rename_expr(e);
                    }
                }
                rename_body(&mut c.body, &params, false);
                if let Some(v) = &mut c.view {
                    let blocks = |b: &mut ast::Block| rename_body(b, &params, false);
                    view_exprs(v, &rename_expr, &blocks);
                }
            }
            _ => {}
        }
    }
}

/// Load `import_path` (imported by `file`) and, first, what it imports.
fn import_into(file: &Path, import_path: &str, alias: &Option<String>, state: &mut Loading) -> error::Result<()> {
    // An npm package used as it is (a React component library): the web
    // build installs and bundles it, from the import kept in the program.
    if super::npm::is_npm(import_path) {
        super::npm::check_spec(import_path, alias).map_err(error::CompileError::new)?;
        let span = crate::error::SourceSpan::new(0, 0);
        let item = ast::Item::Import(import_path.trim().trim_matches('"').to_string(), alias.clone());
        if !state.items.iter().any(|i| matches!((&i.value, &item), (ast::Item::Import(a, x), ast::Item::Import(b, y)) if a == b && x == y)) {
            state.items.push(ast::Node::new(item, span));
        }
        return Ok(());
    }
    if super::stylesheet::is_style_sheet(import_path) {
        let from_dir = file.parent().unwrap_or(Path::new("."));
        let resolved = find_import_file(from_dir, import_path).map_err(error::CompileError::new)?;
        let resolved = resolved.canonicalize().unwrap_or(resolved);
        if state.plain.insert(resolved.clone()) {
            state.sheets.push(super::stylesheet::load(&resolved)?);
        }
        return Ok(());
    }
    {
        {
            {
                // A standard module comes from the compiler itself (so the
                // playground, with no files, has it too).
                let std_text = import_path.trim().trim_matches('"').strip_prefix("std/").map(|n| {
                    STD_MODULES.iter().find(|(m, _)| *m == n).map(|(_, t)| *t).ok_or_else(|| error::CompileError::new(format!("there's no standard module `{}` (there are: {})", n, STD_MODULES.iter().map(|(m, _)| *m).collect::<Vec<_>>().join(", "))))
                });
                let std_text = match std_text {
                    Some(t) => Some(t?),
                    None => None,
                };
                let resolved = if std_text.is_some() {
                    PathBuf::from(format!("std/{}.dn", import_path.trim().trim_matches('"').trim_start_matches("std/")))
                } else {
                    // Resolve relative to the importing file's directory
                    let from_dir = file.parent().unwrap_or(Path::new("."));
                    let resolved = find_import_file(from_dir, import_path)
                        .map_err(|e| error::CompileError::new(e))?;
                    resolved.canonicalize().unwrap_or(resolved)
                };
                // With a name here and without one there would be two copies.
                if let Some(what) = state.kept.get(&resolved) {
                    let first = state.names.get(&resolved);
                    let clash = match alias {
                        Some(a) if state.plain.contains(&resolved) => Some((format!("as {}", a), "without a name".to_string())),
                        None => first.map(|f| ("without a name".to_string(), format!("as {}", f))),
                        _ => None,
                    };
                    if let Some((here, there)) = clash {
                        return Err(error::CompileError::new(format!(
                            "this imports {} {}, and another import of it is {}: it would be two copies, each with its own {}. Import it the same way in every file",
                            import_path.trim(), here, there, what
                        )));
                    }
                }
                // Loaded (or loading) under another name: that's its name here too.
                if let Some(a) = alias {
                    if let Some(first) = state.names.get(&resolved) {
                        if first != a {
                            state.renamed.push((a.clone(), first.clone()));
                            return Ok(());
                        }
                    }
                }
                // A name another file already has, in some other file's import
                // (each file's `icons` for its own icons.dn): the alias belongs to
                // the file that writes it, so this file gets a name of its own
                // (`icons_2`), and the importer's uses follow.
                let mut alias = alias.clone();
                if let Some(a) = alias.clone() {
                    match state.loaded.get(&alias) {
                        Some(earlier) if *earlier == resolved => return Ok(()),
                        // (Or a name of the program's own, in a file it imports:
                        // `battle` is that file's alias and the program's variable.)
                        found if found.is_some() || (!state.stack.is_empty() && state.taken.contains(&a)) => {
                            let mut n = 2;
                            let fresh = loop {
                                let name = format!("{}_{}", a, n);
                                if !state.loaded.contains_key(&Some(name.clone())) && !state.names.values().any(|v| *v == name) {
                                    break name;
                                }
                                n += 1;
                            };
                            state.renamed.push((a, fresh.clone()));
                            alias = Some(fresh);
                        }
                        _ => {}
                    }
                }
                let alias = &alias;
                if alias.is_none() && state.plain.contains(&resolved) {
                    return Ok(());
                }
                // Files that import each other (a parser and its nodes): the one
                // still loading under this name is there when it's done, so a
                // call into it from here finds it.
                if state.stack.iter().any(|(f, a)| *f == resolved && a == alias) {
                    return Ok(());
                }

                // Read and parse the imported file
                let imported_source = match std_text {
                    // `locale` holds the project's messages.
                    Some(t) if import_path.trim().trim_matches('"') == "std/locale" => {
                        let messages = messages_json(file)?;
                        let quoted = messages.replace('\\', "\\\\").replace('"', "\\\"");
                        t.replace("__ELYSIUM_MESSAGES__", &quoted)
                    }
                    // `ratelimit` holds the project's limits.
                    Some(t) if import_path.trim().trim_matches('"') == "std/ratelimit" => {
                        let limits = super::worker::ratelimits_json(file)?;
                        t.replace("__DAMN_RATELIMITS__", &limits.replace('\\', "\\\\").replace('"', "\\\""))
                    }
                    Some(t) => t.to_string(),
                    None => read_source(&resolved)?,
                };
                let mut imported_program = elyx::parse_file(&resolved, &imported_source)?;
                {
                    // A standard module may use another (postgres uses hash), but not itself.
                    let own = import_path.trim().trim_matches('"').strip_prefix("std/");
                    let span = imported_program.items.first().map(|i| i.span.clone()).unwrap_or_else(|| crate::error::SourceSpan::new(0, 0));
                    for name in std_modules_used(&imported_source).into_iter().filter(|n| Some(*n) != own) {
                        imported_program.items.insert(0, ast::Node::new(ast::Item::Import(format!("std/{}", name), Some(name.to_string())), span.clone()));
                    }
                }

                if alias.is_none() {
                    state.taken.extend(top_names(&imported_program));
                }
                // (The program's own files: a package's or a standard module's
                // are its author's business.)
                if std_text.is_none() && !resolved.components().any(|c| matches!(c.as_os_str().to_str(), Some("damn_modules" | "elysium_modules" | "packages"))) {
                    let what = imported_program.items.iter().find_map(|it| match &it.value {
                        ast::Item::Class(c) => Some(format!("`{}`", c.name)),
                        ast::Item::Enum(e) => Some(format!("`{}`", e.name)),
                        ast::Item::Function(f) if f.top_level || f.name == "main" => f.body.statements.iter().find_map(|s| match &s.value {
                            ast::Stmt::Let(l) if l.value.is_mutable => Some(format!("`{}`", l.value.name)),
                            _ => None,
                        }),
                        _ => None,
                    });
                    if let Some(what) = what {
                        state.kept.insert(resolved.clone(), what);
                    }
                }

                // What it imports comes first (the standard modules it uses too).
                if let Some(a) = alias {
                    state.names.entry(resolved.clone()).or_insert_with(|| a.clone());
                }
                state.stack.push((resolved.clone(), alias.clone()));
                let mark = state.renamed.len();
                for it in &imported_program.items {
                    if let ast::Item::Import(inner, inner_alias) = &it.value {
                        import_into(&resolved, inner, inner_alias, state).map_err(|e| at_import(e, &it.span))?;
                    }
                }
                state.stack.pop();
                let renames = state.renamed.split_off(mark);
                rename_aliases(&mut imported_program, &renames);
                // The names this file's imports go by now (one may have become
                // another file's alias for the same module): `num.plain` stays
                // the module's, though the file has a private `num` of its own.
                let file_aliases: std::collections::HashSet<String> = imported_program
                    .items
                    .iter()
                    .filter_map(|it| match &it.value {
                        ast::Item::Import(_, Some(a)) => Some(renames.iter().find(|(from, _)| from == a).map(|(_, to)| to.clone()).unwrap_or_else(|| a.clone())),
                        _ => None,
                    })
                    .collect();
                if alias.is_some() {
                    state.loaded.insert(alias.clone(), resolved.clone());
                } else {
                    state.plain.insert(resolved.clone());
                }
                let module_aliases = &mut state.aliases;
                let all_items = &mut state.items;

                // The module's own top-level names, which get the alias prefix.
                let own_names: std::collections::HashSet<String> = imported_program
                    .items
                    .iter()
                    .filter_map(|it| match &it.value {
                        ast::Item::Function(f) => Some(f.name.clone()),
                        ast::Item::Class(c) => Some(c.name.clone()),
                        _ => None,
                    })
                    .collect();
                // Its components, which its views and its `game.ui` name.
                let own_components: std::collections::HashSet<String> =
                    imported_program.items.iter().filter_map(|it| if let ast::Item::Component(c) = &it.value { Some(c.name.clone()) } else { None }).collect();
                // Its own functions, which a body can also use as values (`let f = twice`).
                let own_functions: std::collections::HashSet<String> = imported_program
                    .items
                    .iter()
                    .filter_map(|it| match &it.value {
                        ast::Item::Function(f) => Some(f.name.clone()),
                        _ => None,
                    })
                    .collect();
                let own_enums: std::collections::HashSet<String> = imported_program.items.iter().filter_map(|it| if let ast::Item::Enum(e) = &it.value { Some(e.name.clone()) } else { None }).collect();
                // Its own type names (typealiases, classes, enums), which get the
                // prefix in its signatures too.
                let own_types: std::collections::HashSet<String> = imported_program
                    .items
                    .iter()
                    .filter_map(|it| match &it.value {
                        ast::Item::TypeAlias(t) => Some(t.name.clone()),
                        ast::Item::Class(c) => Some(c.name.clone()),
                        ast::Item::Interface(i) => Some(i.name.clone()),
                        ast::Item::Enum(e) => Some(e.name.clone()),
                        _ => None,
                    })
                    .collect();
                // The file's setup: its top-level code (`__init_main` when it also
                // has a `func main()`). A `func main()` is for running the file
                // itself: an import leaves it out, so a tool can be a library too.
                let has_setup = imported_program
                    .items
                    .iter()
                    .any(|it| matches!(&it.value, ast::Item::Function(f) if f.name == "__init_main"));
                let own_main = imported_program
                    .items
                    .iter()
                    .any(|it| matches!(&it.value, ast::Item::Function(f) if f.name == "main" && !f.top_level));
                let setup_name = if has_setup || own_main { "__init_main" } else { "main" };
                let is_setup = |it: &ast::Item| matches!(it, ast::Item::Function(f) if f.name == setup_name);
                // The module's top-level variables, which also get the prefix.
                let module_vars: std::collections::HashSet<String> = imported_program
                    .items
                    .iter()
                    .find_map(|it| match &it.value {
                        ast::Item::Function(f) if f.name == setup_name => Some(ast::module_var_names(&f.body)),
                        _ => None,
                    })
                    .unwrap_or_default()
                    .into_iter()
                    .collect();
                // Every value name a local one can hide.
                let own_values: std::collections::HashSet<String> = module_vars.iter().chain(&own_functions).chain(&own_names).chain(&own_enums).cloned().collect();
                let init_name = format!("__init_{}", state.init_count);
                state.init_count += 1;
                // A file imported without a name keeps its names, except its
                // private ones: they're its own, so they get a name no other
                // file has (two files' `private let EMPTY` are two values).
                if alias.is_none() {
                    hide_private_lets(&mut imported_program, setup_name, &format!("__f{}", state.init_count));
                }
                let first_item = all_items.len();
                // Add all items from the imported file (skip its own imports for now)
                for imported_item in &imported_program.items {
                    let skipped_main = matches!(&imported_item.value, ast::Item::Function(f) if f.name == "main" && !f.top_level);
                    // An imported file's tests stay with it: `damn test` on that file runs them.
                    let is_spec = matches!(imported_item.value, ast::Item::Spec(..));
                    if !matches!(imported_item.value, ast::Item::Import(..)) && !skipped_main && !is_spec {
                        let mut renamed = imported_item.clone();
                        // If alias is present, prefix all item names with `{alias}_`
                        if let Some(alias_name) = alias {
                            module_aliases.insert(alias_name.clone());
                            match &mut renamed.value {
                                ast::Item::Function(f) => {
                                    f.name = format!("{}_{}", alias_name, f.name);
                                }
                                ast::Item::Class(c) => {
                                    c.name = format!("{}_{}", alias_name, c.name);
                                }
                                ast::Item::Interface(i) => {
                                    i.name = format!("{}_{}", alias_name, i.name);
                                }
                                ast::Item::Enum(e) => {
                                    e.name = format!("{}_{}", alias_name, e.name);
                                }
                                ast::Item::TypeAlias(ta) => {
                                    ta.name = format!("{}_{}", alias_name, ta.name);
                                }
                                ast::Item::Component(c) => {
                                    c.name = format!("{}_{}", alias_name, c.name);
                                }
                                // A kind keeps its name (`needs gps` anywhere); its probe
                                // is one of the module's functions, renamed above.
                                ast::Item::Hardware(h) => {
                                    if let Some(p) = &mut h.probe {
                                        *p = format!("{}_{}", alias_name, p);
                                    }
                                }
                                _ => {}
                            }
                        }
                        // Calls inside the module to its own functions follow the
                        // rename, and so do uses of its top-level variables (except
                        // in a function with a local of the same name).
                        if let Some(alias_name) = alias {
                            let rename_in = |body: &mut ast::Block, params: &[ast::Param], is_main: bool| {
                                // A name bound inside (a parameter, a `let`, an inner
                                // function's) hides the module's where it's in scope.
                                let params: Vec<String> = params.iter().map(|p| p.name.clone()).collect();
                                ast::mark_bound(body, &params, &own_values, is_main);
                                let mut rename = |e: &mut ast::Expr| match e {
                                    ast::Expr::MethodCall { object, .. } if matches!(&object.value, ast::Expr::Identifier(m) if m == "game") => game_ui_names(e, &mut |n| {
                                        if own_components.contains(n.as_str()) {
                                            *n = format!("{}_{}", alias_name, n);
                                        }
                                    }),
                                    ast::Expr::Call { callee, .. } => {
                                        if let ast::Expr::Identifier(n) = &mut callee.value {
                                            if own_names.contains(n.as_str()) {
                                                *n = format!("{}_{}", alias_name, n);
                                            }
                                        }
                                    }
                                    ast::Expr::Identifier(n) => {
                                        if module_vars.contains(n.as_str()) || own_functions.contains(n.as_str()) {
                                            *n = format!("{}_{}", alias_name, n);
                                        }
                                    }
                                    // (Children are renamed first: an import's name in front
                                    // of a dot goes back to being the import's.)
                                    ast::Expr::MemberAccess { target, .. } | ast::Expr::MethodCall { object: target, .. } => {
                                        if let ast::Expr::Identifier(n) = &mut target.value {
                                            if let Some(a) = n.strip_prefix(&format!("{}_", alias_name)).filter(|a| file_aliases.contains(*a)) {
                                                *n = a.to_string();
                                            } else if own_enums.contains(n.as_str()) {
                                                // `CarGoal.SlowDown`, a case through its enum's name.
                                                *n = format!("{}_{}", alias_name, n);
                                            }
                                        }
                                    }
                                    _ => {}
                                };
                                ast::walk_block_exprs_mut(body, &mut rename);
                                ast::unmark_bound(body);
                                // Its own type names inside bodies too: `var pieces: [Piece] = []`,
                                // `(p: Piece) -> ...`, `x is Piece` (else they'd name a type that
                                // isn't there any more: "expected Piece, got house.Piece").
                                body_types(body, &own_types, alias_name);
                                if is_main {
                                    for s in &mut body.statements {
                                        if let ast::Stmt::Let(l) = &mut s.value {
                                            if module_vars.contains(&l.value.name) {
                                                l.value.name = format!("{}_{}", alias_name, l.value.name);
                                            }
                                        }
                                    }
                                }
                            };
                            // `-> Calibration` in the module is `-> bme280_Calibration` now.
                            fn rename_type(t: &mut ast::TypeExpr, own: &std::collections::HashSet<String>, alias: &str) {
                                match t {
                                    ast::TypeExpr::Named(n) | ast::TypeExpr::Generic(n, _) if own.contains(n.as_str()) => {
                                        *n = format!("{}_{}", alias, n);
                                    }
                                    _ => {}
                                }
                                match t {
                                    ast::TypeExpr::Generic(_, ts) | ast::TypeExpr::Union(ts) | ast::TypeExpr::Tuple(ts) => {
                                        ts.iter_mut().for_each(|x| rename_type(x, own, alias))
                                    }
                                    ast::TypeExpr::Array(x) | ast::TypeExpr::Option(x) => rename_type(x, own, alias),
                                    ast::TypeExpr::Result(a, b) => {
                                        rename_type(a, own, alias);
                                        rename_type(b, own, alias);
                                    }
                                    ast::TypeExpr::Function(ps, r, _) => {
                                        ps.iter_mut().for_each(|x| rename_type(x, own, alias));
                                        rename_type(r, own, alias);
                                    }
                                    ast::TypeExpr::Record(fs) => fs.iter_mut().for_each(|(_, x)| rename_type(x, own, alias)),
                                    _ => {}
                                }
                            }
                            fn body_types(body: &mut ast::Block, own: &std::collections::HashSet<String>, alias: &str) {
                                for st in &mut body.statements {
                                    stmt_types(&mut st.value, own, alias);
                                }
                                ast::walk_block_exprs_mut(body, &mut |e: &mut ast::Expr| match e {
                                    ast::Expr::Lambda { params, .. } => {
                                        for p in params.iter_mut() {
                                            if let Some(t) = &mut p.type_ann {
                                                rename_type(t, own, alias);
                                            }
                                        }
                                    }
                                    ast::Expr::Block(b) => {
                                        for st in &mut b.statements {
                                            stmt_types(&mut st.value, own, alias);
                                        }
                                    }
                                    ast::Expr::Is { type_name, .. } if own.contains(type_name.as_str()) => {
                                        *type_name = format!("{}_{}", alias, type_name);
                                    }
                                    _ => {}
                                });
                            }
                            // The `let` annotations in a statement and the blocks inside it.
                            fn stmt_types(st: &mut ast::Stmt, own: &std::collections::HashSet<String>, alias: &str) {
                                let blocks = |b: &mut ast::Block| {
                                    for s in &mut b.statements {
                                        stmt_types(&mut s.value, own, alias);
                                    }
                                };
                                match st {
                                    ast::Stmt::Let(l) => {
                                        if let Some(t) = &mut l.value.type_ann {
                                            rename_type(t, own, alias);
                                        }
                                    }
                                    ast::Stmt::If(i) => {
                                        blocks(&mut i.value.then_block);
                                        if let Some(b) = &mut i.value.else_block {
                                            blocks(b);
                                        }
                                    }
                                    ast::Stmt::For(x) => blocks(&mut x.value.body),
                                    ast::Stmt::While(w) => blocks(&mut w.value.body),
                                    ast::Stmt::Match(m) => m.value.arms.iter_mut().for_each(|a| blocks(&mut a.body)),
                                    ast::Stmt::TryCatch(t) => {
                                        blocks(&mut t.value.try_block);
                                        blocks(&mut t.value.catch_block);
                                        if let Some(b) = &mut t.value.finally_block {
                                            blocks(b);
                                        }
                                    }
                                    ast::Stmt::OnlyGuard(g) => blocks(&mut g.value.body),
                                    ast::Stmt::UnsafeBlock(u) => blocks(&mut u.value.body),
                                    ast::Stmt::Bench(b) => blocks(&mut b.value.body),
                                    ast::Stmt::Parallel(p) => p.value.items.iter_mut().for_each(|s| stmt_types(&mut s.value, own, alias)),
                                    _ => {}
                                }
                            }
                            let sig = |f: &mut ast::Function| {
                                for p in &mut f.params {
                                    if let Some(t) = &mut p.type_ann {
                                        rename_type(t, &own_types, alias_name);
                                    }
                                }
                                if let Some(t) = &mut f.return_type {
                                    rename_type(t, &own_types, alias_name);
                                }
                            };
                            match &mut renamed.value {
                                ast::Item::Function(f) => sig(f),
                                ast::Item::Class(c) => {
                                    for field in &mut c.fields {
                                        if let Some(t) = &mut field.type_ann {
                                            rename_type(t, &own_types, alias_name);
                                        }
                                    }
                                    c.methods.iter_mut().for_each(sig);
                                    for i in &mut c.implements {
                                        if own_types.contains(i.as_str()) {
                                            *i = format!("{}_{}", alias_name, i);
                                        }
                                    }
                                }
                                ast::Item::Interface(i) => i.methods.iter_mut().for_each(sig),
                                ast::Item::TypeAlias(ta) => rename_type(&mut ta.type_expr, &own_types, alias_name),
                                _ => {}
                            }
                            match &mut renamed.value {
                                ast::Item::Function(f) => {
                                    let is_main = is_setup(&imported_item.value);
                                    let params = f.params.clone();
                                    rename_in(&mut f.body, &params, is_main);
                                }
                                ast::Item::Class(c) => {
                                    for m in &mut c.methods {
                                        let params = m.params.clone();
                                        rename_in(&mut m.body, &params, false);
                                        // A field's default (`var b: Boss = Boss()`) is a
                                        // parameter's, written in where the class is made:
                                        // its names are renamed as a body's are.
                                        for p in &mut m.params {
                                            if let Some(d) = p.default.take() {
                                                let span = crate::error::SourceSpan::new(0, 0);
                                                let mut b = ast::Block { statements: vec![ast::Node::new(ast::Stmt::Expr(Box::new(ast::Node::new(d, span.clone()))), span)] };
                                                rename_in(&mut b, &[], false);
                                                if let Some(ast::Stmt::Expr(e)) = b.statements.pop().map(|s| s.value) {
                                                    p.default = Some(e.value);
                                                }
                                            }
                                        }
                                    }
                                }
                                // A component's own names (its props, its state, what its
                                // body and views bind) hide the module's, as a function's do.
                                ast::Item::Component(c) => {
                                    let mut names: Vec<String> = c.params.iter().map(|p| p.name.clone()).chain(c.state_vars.iter().map(|s| s.name.clone())).collect();
                                    let mut declared = std::collections::HashSet::new();
                                    ast::declared_names(&c.body, &mut declared);
                                    names.extend(declared);
                                    if let Some(v) = &c.view {
                                        names_in_views(&[ast::ViewChild::View(v.clone())], &mut names);
                                    }
                                    let named = |name: String| ast::Param { name, type_ann: None, is_rest: false, refinement: None, default: None };
                                    let own: Vec<ast::Param> = names.into_iter().map(named).collect();
                                    let in_expr = |e: &mut ast::Expr| {
                                        let span = crate::error::SourceSpan::new(0, 0);
                                        let taken = std::mem::replace(e, ast::Expr::Literal(ast::Node::new(ast::Literal::Nil, span.clone())));
                                        let mut b = ast::Block { statements: vec![ast::Node::new(ast::Stmt::Expr(Box::new(ast::Node::new(taken, span.clone()))), span)] };
                                        rename_in(&mut b, &own, false);
                                        if let Some(ast::Stmt::Expr(new)) = b.statements.pop().map(|s| s.value) {
                                            *e = new.value;
                                        }
                                    };
                                    for p in &mut c.params {
                                        if let Some(t) = &mut p.type_ann {
                                            rename_type(t, &own_types, alias_name);
                                        }
                                        p.default.iter_mut().for_each(in_expr);
                                    }
                                    for s in &mut c.state_vars {
                                        if let Some(t) = &mut s.type_ann {
                                            rename_type(t, &own_types, alias_name);
                                        }
                                        s.initial_value.iter_mut().for_each(in_expr);
                                    }
                                    rename_in(&mut c.body, &own, false);
                                    fn conditions(cs: &mut [ast::ViewChild], f: &dyn Fn(&mut ast::Expr)) {
                                        for c in cs {
                                            match c {
                                                ast::ViewChild::View(_) => {}
                                                ast::ViewChild::If { cond, then, els, .. } => {
                                                    f(cond);
                                                    conditions(then, f);
                                                    conditions(els, f);
                                                }
                                                ast::ViewChild::For { iter, body, .. } => {
                                                    f(iter);
                                                    conditions(body, f);
                                                }
                                                ast::ViewChild::Splice { expr, .. } => f(expr),
                                            }
                                        }
                                    }
                                    if let Some(v) = &mut c.view {
                                        each_view(v, &mut |v| {
                                            if own_components.contains(&v.name) {
                                                v.name = format!("{}_{}", alias_name, v.name);
                                            }
                                            v.args.iter_mut().for_each(|a| in_expr(&mut a.value));
                                            for h in &mut v.handlers {
                                                // (A handler's value hides one only in its body.)
                                                let own: Vec<ast::Param> = own.iter().cloned().chain(h.param.clone().map(named)).collect();
                                                rename_in(&mut h.body, &own, false);
                                            }
                                            conditions(&mut v.children, &in_expr);
                                        });
                                    }
                                }
                                _ => {}
                            }
                        }
                        // An imported file's top-level code is its initializer.
                        if let ast::Item::Function(f) = &mut renamed.value {
                            if is_setup(&imported_item.value) {
                                f.name = init_name.clone();
                            }
                        }
                        all_items.push(renamed);
                    }
                }
                state.files.push((first_item..state.items.len(), alias.is_none()));
            }
        }
    }
    Ok(())
}

/// Walk up from `dir` to find the project root (directory containing damn.json).
pub fn find_project_root(dir: &std::path::Path) -> Option<PathBuf> {
    manifest::find_project_root(dir)
}

/// Map pre-scope package names to the official `@elysium/*` registry names.
fn legacy_package_alias(name: &str) -> &str {
    match name {
        "langchain" => "@elysium/langchain",
        "langgraph" => "@elysium/langgraph",
        "auth" => "@elysium/auth",
        "ble" => "@elysium/ble",
        "zigbee" => "@elysium/zigbee",
        other => other,
    }
}

/// `dir` joined with `rel`, with its `.` and `..` worked out. Windows'
/// canonical paths (`\\?\C:\...`) take each part literally, so
/// `\\?\C:\app\.\shapes.dn` would name no file.
fn join_clean(dir: &std::path::Path, rel: &str) -> PathBuf {
    let mut out = dir.to_path_buf();
    for part in std::path::Path::new(rel).components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Try to resolve an import path relative to the source directory.
/// Supports:
///   import "./foo.dn"       — relative to importing file
///   import "@/foo"             — relative to project root
///   import "@/sub/bar"
///   import "#/package"        — package in the project's packages/ directory
pub fn find_import_file(from_dir: &std::path::Path, import_path: &str) -> std::result::Result<PathBuf, String> {
    let clean = import_path.trim().trim_matches('"');
    // Walk up from the real folder, even when the file was named relatively
    // (`examples/a.dn` has the parent `examples`, which has no parent of its own).
    let absolute = if from_dir.as_os_str().is_empty() { std::path::PathBuf::from(".") } else { from_dir.to_path_buf() };
    let absolute = absolute.canonicalize().unwrap_or(absolute);
    let from_dir = absolute.as_path();


    // Resolve @/ prefix: relative to project root
    if let Some(rest) = clean.strip_prefix("@/") {
        let root = find_project_root(from_dir)
            .ok_or_else(|| format!("cannot find project root (damn.json) from `{}`", from_dir.display()))?;
        let candidate = join_clean(&root, rest);
        // Try exact path
        if candidate.exists() {
            return Ok(candidate);
        }
        // With a source extension (`@/lib/shapes` is lib/shapes.dn).
        if let Some(found) = crate::driver::source::with_code_ext(rest, |n| join_clean(&root, n).exists()) {
            return Ok(join_clean(&root, &found));
        }
        return Err(format!(
            "there's no file `{}` to import (looked for {} and {}.dn, .dnx, .ely and .elyx from the project's folder, where damn.json is)",
            clean,
            rest,
            crate::driver::source::without_code_ext(rest)
        ));
    }

    // Resolve #/ prefix: package installed from the registry (into elysium_modules/)
    if let Some(pkg_name) = clean.strip_prefix("#/") {
        let root = find_project_root(from_dir)
            .ok_or_else(|| format!("cannot find project root (damn.json) from `{}`", from_dir.display()))?;
        // Legacy short names → official @elysium/* scope
        let pkg_name = legacy_package_alias(pkg_name);
        let mods_dir = crate::epm::manifest::modules_dir(&root);
        let pkg_dir = mods_dir.join(pkg_name);

        // Try elysium_modules/<name>/<entry> from manifest
        let manifest_path = crate::epm::manifest::project_file(&pkg_dir);
        if manifest_path.exists() {
            // Read manifest to find entry file
            if let Ok(content) = std::fs::read_to_string(&manifest_path) {
                if let Ok(manifest) = serde_json::from_str::<HashMap<String, serde_json::Value>>(&content) {
                    let entry = manifest.get("entry")
                        .and_then(|v| v.as_str())
                        .unwrap_or("main.dn");
                    let entry_path = pkg_dir.join(entry);
                    if entry_path.exists() {
                        return Ok(entry_path);
                    }
                }
            }
        }
        // Fallback: try <modules>/<name>/main.dn (or main.dn)
        let main_path = if pkg_dir.join("main.dn").exists() { pkg_dir.join("main.dn") } else { pkg_dir.join("main.dn") };
        if main_path.exists() {
            return Ok(main_path);
        }
        // Fallback: try elysium_modules/<name>.ely
        let single_path = crate::driver::source::with_code_ext(pkg_name, |n| mods_dir.join(n).exists()).map(|n| mods_dir.join(n)).unwrap_or_else(|| mods_dir.join(format!("{}.dn", pkg_name)));
        if single_path.exists() {
            return Ok(single_path);
        }
        // Fallback: try packages/<name>/damn.json → reads entry field (directory package)
        let pkg_local_dir = root.join("packages").join(pkg_name);
        let pkg_local_manifest = crate::epm::manifest::project_file(&pkg_local_dir);
        if pkg_local_manifest.exists() {
            if let Ok(content) = std::fs::read_to_string(&pkg_local_manifest) {
                if let Ok(manifest) = serde_json::from_str::<HashMap<String, serde_json::Value>>(&content) {
                    let entry = manifest.get("entry")
                        .and_then(|v| v.as_str())
                        .unwrap_or("main.dn");
                    let entry_path = pkg_local_dir.join(entry);
                    if entry_path.exists() {
                        return Ok(entry_path);
                    }
                }
            }
        }
        // Fallback: try packages/<name>.ely (development: legacy single file)
        let pkg_path = crate::driver::source::with_code_ext(pkg_name, |n| root.join("packages").join(n).exists()).map(|n| root.join("packages").join(n)).unwrap_or_else(|| root.join("packages").join(format!("{}.dn", pkg_name)));
        if pkg_path.exists() {
            return Ok(pkg_path);
        }
        // Fallback: try packages/<name>/main.dn (development: legacy directory)
        let pkg_dir_path = if pkg_local_dir.join("main.dn").exists() { pkg_local_dir.join("main.dn") } else { pkg_local_dir.join("main.dn") };
        if pkg_dir_path.exists() {
            return Ok(pkg_dir_path);
        }
        return Err(format!(
            "there's no package `{}` in this project. Run `damn add {}`: it brings it from the Damn registry, or ports the npm package `{}` to Damn if its license allows. (Looked in: {}, {}, {}, {}, {}, {})",
            pkg_name,
            pkg_name,
            pkg_name,
            pkg_dir.display(),
            main_path.display(),
            single_path.display(),
            pkg_local_manifest.display(),
            pkg_path.display(),
            pkg_dir_path.display()
        ));
    }

    // Regular relative path
    let candidate = join_clean(from_dir, clean);

    // Try exact path
    if candidate.exists() {
        return Ok(candidate);
    }

    // With a source extension (`./shapes` is shapes.dn next to this file).
    if let Some(found) = crate::driver::source::with_code_ext(clean, |n| join_clean(from_dir, n).exists()) {
        return Ok(join_clean(from_dir, &found));
    }
    Err(format!(
        "there's no file `{}` to import (looked for {} and {}.dn, .dnx, .ely and .elyx next to this file)",
        clean,
        clean,
        crate::driver::source::without_code_ext(clean)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn dot_parts_are_worked_out() {
        let dir = Path::new("/app/src");
        assert_eq!(join_clean(dir, "./shapes.dn"), PathBuf::from("/app/src/shapes.dn"));
        assert_eq!(join_clean(dir, "../lib/a.dn"), PathBuf::from("/app/lib/a.dn"));
        assert_eq!(join_clean(dir, "b.dn"), PathBuf::from("/app/src/b.dn"));
    }

    #[test]
    fn test_find_import_file_relative_exact() {
        // Use project root for a known path
        let project_root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let dir = project_root.join("core").join("examples");
        let result = find_import_file(&dir, "discount.dn");
        assert!(result.is_ok(), "should find discount.dn: {:?}", result);
    }

    #[test]
    fn test_find_import_file_relative_adds_ely_extension() {
        let project_root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let dir = project_root.join("core").join("examples");
        let result = find_import_file(&dir, "discount");
        assert!(result.is_ok(), "should find discount.dn by adding extension: {:?}", result);
    }

    #[test]
    fn test_find_import_file_nonexistent_returns_err() {
        let dir = Path::new("/tmp");
        let result = find_import_file(dir, "nonexistent_file_abc123.dn");
        assert!(result.is_err(), "should error for nonexistent file");
    }

    #[test]
    fn test_legacy_package_alias_maps_known() {
        assert_eq!(legacy_package_alias("langchain"), "@elysium/langchain");
        assert_eq!(legacy_package_alias("auth"), "@elysium/auth");
    }

    #[test]
    fn test_legacy_package_alias_passthrough_unknown() {
        assert_eq!(legacy_package_alias("unknown"), "unknown");
        assert_eq!(legacy_package_alias("react"), "react");
    }

    #[test]
    fn test_load_with_imports_root_program_only() {
        // A file with no imports should still parse and return empty module_aliases
        let mut tmp = std::env::temp_dir();
        tmp.push("_ely_test_noimports.dn");
        std::fs::write(&tmp, "func f() {}").unwrap();
        let result = load_with_imports(&tmp);
        assert!(result.is_ok(), "should parse file without imports: {:?}", result);
        let (_, program, aliases) = result.unwrap();
        assert!(aliases.is_empty(), "no module aliases expected");
        assert!(!program.items.is_empty(), "should have at least one item");
        let _ = std::fs::remove_file(&tmp);
    }
}
