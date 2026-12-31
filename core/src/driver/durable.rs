//! `durable class Room { ... }`: an object that lives in one place and keeps
//! its data. Here it becomes a plain class (its state from std/durable) and a
//! function that finds or makes the object of a name; in a Worker the
//! runtime's Durable Object class stands in for it (js_runtime.js).

use super::worker::{each_expr, written};
use crate::ast::{self, Expr, Item, TypeExpr};
use crate::error::{CompileError, Result, SourceSpan};

/// The field that holds what `this.storage` and the rest are.
const STATE: &str = "durable_";

pub fn lower(program: &mut ast::Program, worker: bool) -> Result<()> {
    // Names that aren't plain data: an object's methods can't take or give them.
    let made: Vec<String> = program
        .items
        .iter()
        .filter_map(|i| match &i.value {
            Item::Class(c) => Some(c.name.clone()),
            Item::Enum(e) => Some(e.name.clone()),
            Item::Interface(i) => Some(i.name.clone()),
            _ => None,
        })
        .collect();
    let mut classes: Vec<Kind> = Vec::new();
    for item in &mut program.items {
        let at = item.span.clone();
        if let Item::Class(c) = &mut item.value {
            if c.durable.is_some() {
                classes.push(class(c, &made).map_err(|e| if e.span.is_none() { CompileError::with_span(e.message.clone(), at) } else { e })?);
            }
        }
    }
    let mut problem: Option<CompileError> = None;
    each_expr(program, &mut |e, at| {
        if let Err(why) = call(e, &classes) {
            problem.get_or_insert(CompileError::with_span(why, at.clone()));
        }
    });
    if let Some(p) = problem {
        return Err(p);
    }
    for k in &classes {
        let source = k.functions(worker);
        let more = crate::elyx::parse_file(std::path::Path::new("std/durable class.dn"), &source)?;
        program.items.extend(more.items);
    }
    Ok(())
}

/// A durable class: its name, the name it's written with, and which of
/// `alarm` and `socket` it has.
struct Kind {
    name: String,
    written: String,
    alarm: bool,
    socket: bool,
}

impl Kind {
    /// The function that finds or makes an object, and the one that hands it a socket.
    fn functions(&self, worker: bool) -> String {
        let n = &self.name;
        if worker {
            return format!(
                "func durable_at_{n}(name: String) -> {n} {{\n    durable_remote(\"{n}\", name)\n}}\n\nfunc durable_new_{n}() -> {n} {{\n    {n}()\n}}\n\nfunc durable_join_{n}(name: String, req: Any) -> Any {{\n    durable_join(durable_at_{n}(name), nil, req)\n}}\n"
            );
        }
        // (An async one runs on by itself, as nothing waits for it.)
        let mut hooks = String::new();
        if self.alarm {
            hooks.push_str("    state.onAlarm = () -> {\n        made.alarm()\n        nil\n    }\n");
        }
        if self.socket {
            hooks.push_str("    state.onSocket = (ws: durable_Socket, event: String, text: String) -> {\n        made.socket(ws, event, text)\n        nil\n    }\n");
        }
        format!(
            "func durable_at_{n}(name: String) -> {n} {{\n    let found = durable_found(\"{n}\", name)\n    if found != nil {{ return found }}\n    let state = durable_starting()\n    let made = {n}()\n{hooks}    durable_started(\"{n}\", name, made)\n    made\n}}\n\nfunc durable_join_{n}(name: String, req: Any) -> Any {{\n    let object = durable_at_{n}(name)\n    durable_join(object, object.{STATE}, req)\n}}\n"
        )
    }
}

/// Check a durable class, and give it its state.
fn class(c: &mut ast::Class, made: &[String]) -> Result<Kind> {
    let written = c.durable.clone().unwrap_or_default();
    let wrong = |what: String| CompileError::new(format!("`durable class {}`: {}", written, what));
    for name in ["storage", "sql", "sockets"] {
        if c.fields.iter().any(|f| f.name == name) || c.methods.iter().any(|m| m.name == name) {
            return Err(wrong(format!("`this.{}` is every durable object's own; give yours another name", name)));
        }
    }
    let init = c.methods.iter().find(|m| m.name == "init");
    let bare = match init {
        Some(i) => i.params.iter().find(|p| p.default.is_none()).map(|p| p.name.clone()),
        None => c.fields.first().map(|f| f.name.clone()),
    };
    if let Some(name) = bare {
        return Err(wrong(format!("nothing gives it `{}`, because `durable.get` makes the object by itself. Start each field with a value (`var {}: Int = 0`), and give `init` no parameters", name, name)));
    }
    let hook = |name: &str| c.methods.iter().find(|m| m.name == name);
    if hook("alarm").is_some_and(|m| !m.params.is_empty()) {
        return Err(wrong("`func alarm()` takes nothing: it runs when the time `this.alarm(ms)` set has come".into()));
    }
    if hook("socket").is_some_and(|m| m.params.len() != 3) {
        return Err(wrong("`func socket(ws: durable.Socket, event: String, text: String)` takes the socket, what happened (\"open\", \"message\" or \"close\") and the message's text".into()));
    }
    for m in &c.methods {
        let types = m.params.iter().filter_map(|p| p.type_ann.as_ref()).chain(m.return_type.as_ref());
        if m.is_private || m.name == "socket" || m.name == "init" {
            continue;
        }
        if let Some(what) = types.filter_map(|t| not_plain(t, made)).next() {
            return Err(wrong(format!("`{}` takes or gives {}, and only plain data (numbers, text, lists, records) goes to and from an object that runs elsewhere. Pass a record (or, for an error, use `throws`), or make the method `private`", m.name, what)));
        }
    }
    let kind = Kind { name: c.name.clone(), written: written.clone(), alarm: hook("alarm").is_some(), socket: hook("socket").is_some() };

    // `this.storage` is `this.durable_.storage`, and so on.
    let own = |e: &Expr| matches!(e, Expr::Identifier(n) if n == "this" || n == "self");
    let node = |e: Expr| Box::new(ast::Node::new(e, SourceSpan::new(0, 0)));
    let state = |e: &Expr| Expr::MemberAccess { target: node(e.clone()), field: STATE.into() };
    let mut alarms = false;
    for m in &mut c.methods {
        ast::walk_block_exprs_mut(&mut m.body, &mut |e| match e {
            Expr::MemberAccess { target, field } if field == "storage" && own(&target.value) => target.value = state(&target.value),
            Expr::MemberAccess { target, field } if field == "sql" && own(&target.value) => {
                *e = Expr::MethodCall { object: node(state(&target.value)), method: "sql".into(), args: vec![] };
            }
            Expr::MethodCall { object, method, args } if own(&object.value) && (method == "sockets" || method == "alarm" && args.len() == 1) => {
                alarms |= method == "alarm";
                object.value = state(&object.value);
            }
            // `this.storage.list()`: every key.
            Expr::MethodCall { object, method, args } if method == "list" && args.is_empty() => {
                if matches!(&object.value, Expr::MemberAccess { target, field } if field == "storage" && matches!(&target.value, Expr::MemberAccess { field, .. } if field == STATE)) {
                    args.push(*node(Expr::Literal(ast::Node::new(ast::Literal::String(String::new()), SourceSpan::new(0, 0)))));
                }
            }
            _ => {}
        });
    }
    if alarms && !kind.alarm {
        return Err(wrong("`this.alarm(ms)` sets when its `func alarm()` runs, and it has none".into()));
    }
    // Its data is its own: from outside, only its methods.
    for f in &mut c.fields {
        f.is_private = true;
    }
    c.fields.push(ast::ClassField { name: STATE.into(), is_mutable: true, is_private: false, type_ann: Some(TypeExpr::Named("durable_State".into())) });
    let start = crate::frontend::parser::Parser::new(&format!("func init() {{ this.{} = durable_current() }}", STATE)).parse_program()?;
    let Some(Item::Function(start)) = start.items.into_iter().next().map(|i| i.value) else { unreachable!() };
    match c.methods.iter_mut().find(|m| m.name == "init") {
        Some(init) => init.body.statements.splice(0..0, start.body.statements).for_each(drop),
        None => c.methods.push(start),
    }
    Ok(kind)
}

/// What a type has that can't be sent as plain data.
fn not_plain(t: &TypeExpr, made: &[String]) -> Option<String> {
    match t {
        TypeExpr::Named(n) => made.contains(n).then(|| format!("a `{}`", n)),
        TypeExpr::Generic(n, _) if n == "Result" => Some("a Result".into()),
        TypeExpr::Generic(_, ts) | TypeExpr::Union(ts) | TypeExpr::Tuple(ts) => ts.iter().find_map(|t| not_plain(t, made)),
        TypeExpr::Array(t) | TypeExpr::Option(t) => not_plain(t, made),
        TypeExpr::Record(fields) => fields.iter().find_map(|(_, t)| not_plain(t, made)),
        TypeExpr::Result(..) => Some("a Result".into()),
        TypeExpr::Function(..) => Some("a function".into()),
        TypeExpr::Infer => None,
    }
}

/// `durable.get("Room", name)` and `durable.connect("Room", name, req)`, as
/// calls of the class's own functions; and no other way to an object.
fn call(e: &mut Expr, classes: &[Kind]) -> std::result::Result<(), String> {
    let (name, args) = match e {
        Expr::Call { callee, args } => match &mut callee.value {
            Expr::Identifier(n) => (n, args),
            _ => return Ok(()),
        },
        Expr::MethodCall { object, method, .. } if method == "new" => match &object.value {
            Expr::Identifier(n) if classes.iter().any(|k| k.name == *n) => return Err(made_by(n, classes)),
            _ => return Ok(()),
        },
        _ => return Ok(()),
    };
    if classes.iter().any(|k| k.name == *name) {
        return Err(made_by(name, classes));
    }
    let (to, form, count) = match name.as_str() {
        "durable_get" => ("durable_at", "durable.get(\"Room\", name)", 2),
        "durable_connect" => ("durable_join", "durable.connect(\"Room\", name, req)", 3),
        _ => return Ok(()),
    };
    if args.len() != count {
        return Err(format!("`{}` takes {} values", form, count));
    }
    let Some(kind) = written(&args[0].value) else {
        return Err(format!("the class is written out: `{}`", form));
    };
    let Some(k) = classes.iter().find(|k| k.name == kind).or_else(|| classes.iter().find(|k| k.written == kind)) else {
        let have: Vec<&str> = classes.iter().map(|k| k.written.as_str()).collect();
        return Err(format!("there's no `durable class {}`{}", kind, if have.is_empty() { String::new() } else { format!(". The program has: {}", have.join(", ")) }));
    };
    if to == "durable_join" && !k.socket {
        return Err(format!("`durable class {}` has no `func socket(ws: durable.Socket, event: String, text: String)` to take a WebSocket", kind));
    }
    *name = format!("{}_{}", to, k.name);
    args.remove(0);
    Ok(())
}

fn made_by(name: &str, classes: &[Kind]) -> String {
    let written = classes.iter().find(|k| k.name == name).map(|k| k.written.as_str()).unwrap_or(name);
    format!("a durable object isn't made with `{}(...)`: `durable.get(\"{}\", name)` gives the one of that name, and makes it the first time", written, written)
}
