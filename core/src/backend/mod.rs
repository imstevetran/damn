pub mod js;
pub mod sourcemap;
pub mod lazy;
pub mod shake;
pub mod minify;
pub mod dart;
pub mod native_ui;
pub mod rust;
pub mod arduino;
pub mod rust_fast;
pub mod bindings;
pub mod codegen_tools;

/// Which themes the program declares (`theme { ... }`, `theme dark { ... }`):
/// the private functions `theme_light` and `theme_dark` the parser made.
pub fn themes(program: &crate::frontend::ast::Program) -> (bool, bool) {
    let has = |n: &str| program.items.iter().any(|i| matches!(&i.value, crate::frontend::ast::Item::Function(f) if f.name == n && f.params.is_empty()));
    (has("theme_light"), has("theme_dark"))
}

/// The top-level values a background task (`spawn work()`) sets up in its own
/// copy of a program whose top level is its `main` (one with no `func main`):
/// those the spawned functions read, whatever they reach through. The rest of
/// the top level is the program's own run, which a task doesn't repeat.
pub fn task_values<'a>(program: &crate::frontend::ast::Program, main: &'a crate::frontend::ast::Function) -> Vec<&'a crate::frontend::ast::Node<crate::frontend::ast::Stmt>> {
    use crate::frontend::ast::{walk_block_exprs_mut, walk_expr_mut, Expr, Item, Stmt};
    use std::collections::{HashMap, HashSet};
    // What each name reads: the program's functions, classes and values.
    let mut reads: HashMap<String, Vec<String>> = HashMap::new();
    let mut spawned: Vec<String> = Vec::new();
    let mut note = |e: &mut Expr, names: &mut Vec<String>| match e {
        Expr::Identifier(n) => names.push(n.clone()),
        Expr::Call { callee, args } if matches!(&callee.value, Expr::Identifier(n) if n == "__spawn") => {
            if let Some(Expr::Identifier(f)) = args.first().map(|a| &a.value) {
                spawned.push(f.clone());
            }
        }
        _ => {}
    };
    for item in &program.items {
        let mut names = Vec::new();
        match &item.value {
            Item::Function(f) => {
                walk_block_exprs_mut(&mut f.body.clone(), &mut |e| note(e, &mut names));
                if f.name != main.name {
                    reads.insert(f.name.clone(), names);
                }
            }
            Item::Class(c) => {
                for m in &c.methods {
                    walk_block_exprs_mut(&mut m.body.clone(), &mut |e| note(e, &mut names));
                }
                reads.insert(c.name.clone(), names);
            }
            _ => {}
        }
    }
    let mut waits: HashSet<String> = HashSet::new();
    for s in &main.body.statements {
        if let Stmt::Let(l) = &s.value {
            let mut names = Vec::new();
            if let Some(v) = &l.value.value {
                walk_expr_mut(&mut v.clone(), &mut |e| {
                    if matches!(e, Expr::Await(_)) {
                        waits.insert(l.value.name.clone());
                    }
                    note(e, &mut names);
                });
            }
            reads.entry(l.value.name.clone()).or_default().extend(names);
        }
    }
    let mut seen: HashSet<String> = HashSet::new();
    while let Some(n) = spawned.pop() {
        if seen.insert(n.clone()) {
            spawned.extend(reads.get(&n).cloned().unwrap_or_default());
        }
    }
    main.body.statements.iter().filter(|s| matches!(&s.value, Stmt::Let(l) if seen.contains(&l.value.name) && !waits.contains(&l.value.name))).collect()
}
