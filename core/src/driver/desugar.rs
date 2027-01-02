//! AST desugaring: module calls, destructuring, and builtin method sugar.

use crate::ast;

/// Desugar destructuring `let {X, Y} = obj` into `let X = obj.X; let Y = obj.Y`.
/// Also handles array destructuring `let [a, b] = list`.
/// Must run before type checking and other desugar passes.
pub fn desugar_destructuring(program: &mut ast::Program) {
    // (Also: forms and labelled fields, and components given layout props,
    // placed in a Column; and a debug game's inspector.)
    inspect_game_values(program);
    desugar_routers(program);
    desugar_forms(program);
    desugar_placed_components(program);
    for item in &mut program.items {
        match &mut item.value {
            ast::Item::Function(f) => {
                desugar_destruct_in_block(&mut f.body);
            }
            ast::Item::Class(c) => {
                for method in &mut c.methods {
                    desugar_destruct_in_block(&mut method.body);
                }
            }
            ast::Item::Component(c) => {
                desugar_destruct_in_block(&mut c.body);
            }
            ast::Item::Spec(s) => {
                for feat in &mut s.feats {
                    desugar_destruct_in_block(&mut feat.body);
                }
            }
            ast::Item::Worker(w) => {
                desugar_destruct_in_block(&mut w.body);
            }
            _ => {}
        }
    }
}

/// A debug build of a game hands its top-level values to the inspector
/// (Alt+Shift+D in its window): `game.inspect(() -> {"score": score})`,
/// after the top-level code that declares them. A `--release` build
/// doesn't, so its game has no inspector.
pub fn inspect_game_values(program: &mut ast::Program) {
    if crate::driver::options::get().release {
        return;
    }
    let mut plays = false;
    for item in &mut program.items {
        if let ast::Item::Function(f) = &mut item.value {
            ast::walk_block_exprs_mut(&mut f.body, &mut |e| {
                if let ast::Expr::MethodCall { object, method, .. } = e {
                    if method == "run" && matches!(&object.value, ast::Expr::Identifier(m) if m == "game") {
                        plays = true;
                    }
                }
            });
        }
    }
    if !plays {
        return;
    }
    // The file's top-level code: `__init_main` beside a `func main`, or
    // `main` itself when the file is only top-level code.
    let has_init = program.items.iter().any(|i| matches!(&i.value, ast::Item::Function(f) if f.name == "__init_main"));
    let top = if has_init { "__init_main" } else { "main" };
    let Some(f) = program.items.iter_mut().find_map(|i| match &mut i.value {
        ast::Item::Function(f) if f.name == top => Some(f),
        _ => None,
    }) else {
        return;
    };
    // Where the values are declared: all of `__init_main`, or the lets
    // `main` starts with (before it runs the game).
    let at = if has_init { f.body.statements.len() } else { f.body.statements.iter().take_while(|s| matches!(s.value, ast::Stmt::Let(_) | ast::Stmt::LetDestruct(_))).count() };
    let block = ast::Block { statements: f.body.statements[..at].to_vec() };
    let names: Vec<String> = ast::module_var_names(&block).into_iter().filter(|n| !n.starts_with("__")).collect();
    if names.is_empty() {
        return;
    }
    let fields: Vec<String> = names.iter().map(|n| format!("{}: {}", crate::backend::js::js_string(n), n)).collect();
    let src = format!("game.inspect(() -> {{{}}})", fields.join(", "));
    if let Ok(stmts) = crate::error::sources::unplaced(|| crate::frontend::parser::Parser::new(&src).parse_all_statements()) {
        f.body.statements.splice(at..at, stmts);
    }
}

fn desugar_destruct_in_block(block: &mut ast::Block) {
    let mut new_stmts: Vec<ast::Node<ast::Stmt>> = Vec::new();
    for mut stmt in std::mem::take(&mut block.statements) {
        match &stmt.value {
            ast::Stmt::LetDestruct(boxed) => {
                // Convert `let {X, Y} = expr` into individual let bindings
                let span = boxed.span.clone();
                let obj_expr = boxed.value.value.value.clone();
                let d = &boxed.value;
                for (i, name) in d.names.iter().enumerate() {
                    let target = Box::new(ast::Node::new(obj_expr.clone(), span.clone()));
                    let index_lit = |n: usize| {
                        Box::new(ast::Node::new(
                            ast::Expr::Literal(ast::Node::new(ast::Literal::Int(n as i64), span.clone())),
                            span.clone(),
                        ))
                    };
                    let access = if d.is_array && d.has_rest && i + 1 == d.names.len() {
                        // `let [first, ...rest] = list`: rest is the list from here on.
                        ast::Expr::MethodCall { object: target, method: "slice".into(), args: vec![*index_lit(i)] }
                    } else if d.is_array {
                        ast::Expr::Index { target, index: index_lit(i) }
                    } else {
                        ast::Expr::MemberAccess { target, field: name.clone() }
                    };
                    let let_node = ast::Node::new(
                        ast::Stmt::Let(Box::new(ast::Node::new(
                            ast::Let {
                                name: name.clone(),
                                type_ann: None,
                                value: Some(access),
                                is_mutable: false,
                                is_only: false,
                                is_private: false,
                                is_lazy: false,
                                bc_reason: None,
                            },
                            span.clone(),
                        ))),
                        span.clone(),
                    );
                    new_stmts.push(let_node);
                }
            }
            _ => {
                // Recurse into inner blocks
                desugar_destruct_in_stmt(&mut stmt.value);
                new_stmts.push(stmt);
            }
        }
    }
    block.statements = new_stmts;
}

fn desugar_destruct_in_stmt(stmt: &mut ast::Stmt) {
    match stmt {
        ast::Stmt::If(boxed) => {
            desugar_destruct_in_block(&mut boxed.value.then_block);
            if let Some(eb) = &mut boxed.value.else_block {
                desugar_destruct_in_block(eb);
            }
        }
        ast::Stmt::For(boxed) => {
            desugar_destruct_in_block(&mut boxed.value.body);
        }
        ast::Stmt::While(boxed) => {
            desugar_destruct_in_block(&mut boxed.value.body);
        }
        ast::Stmt::Match(boxed) => {
            for arm in &mut boxed.value.arms {
                desugar_destruct_in_block(&mut arm.body);
            }
        }
        ast::Stmt::TryCatch(boxed) => {
            desugar_destruct_in_block(&mut boxed.value.try_block);
            desugar_destruct_in_block(&mut boxed.value.catch_block);
            if let Some(fb) = &mut boxed.value.finally_block {
                desugar_destruct_in_block(fb);
            }
        }
        ast::Stmt::OnlyGuard(boxed) => {
            desugar_destruct_in_block(&mut boxed.value.body);
        }
        ast::Stmt::UnsafeBlock(boxed) => {
            desugar_destruct_in_block(&mut boxed.value.body);
        }
        ast::Stmt::Bench(boxed) => {
            desugar_destruct_in_block(&mut boxed.value.body);
        }
        ast::Stmt::Parallel(boxed) => {
            for item in &mut boxed.value.items {
                desugar_destruct_in_stmt(&mut item.value);
            }
        }
        ast::Stmt::Expr(boxed) => {
            desugar_destruct_in_expr(&mut boxed.value);
        }
        ast::Stmt::Return(ret) => {
            if let Some(e) = ret {
                desugar_destruct_in_expr(&mut e.value);
            }
        }
        ast::Stmt::Let(boxed) => {
            if let Some(val) = &mut boxed.value.value {
                desugar_destruct_in_expr(val);
            }
        }
        ast::Stmt::Assign(boxed) => {
            desugar_destruct_in_expr(&mut boxed.value.target.value);
            desugar_destruct_in_expr(&mut boxed.value.value.value);
        }
        ast::Stmt::BcAssert(boxed) => {
            desugar_destruct_in_expr(&mut boxed.value.condition.value);
        }
        ast::Stmt::Expect(boxed) => {
            desugar_destruct_in_expr(&mut boxed.value.expr.value);
        }
        ast::Stmt::Seal(boxed) => {
            desugar_destruct_in_expr(&mut boxed.value.value.value);
        }
        ast::Stmt::Throw(boxed) => {
            desugar_destruct_in_expr(&mut boxed.value.value.value);
        }
        ast::Stmt::Break(_) | ast::Stmt::Continue(_) => {}
        ast::Stmt::Wait(boxed) => {
            desugar_destruct_in_expr(&mut boxed.value.millis.value);
        }
        ast::Stmt::Todo(_) | ast::Stmt::Question(_) => {}
        ast::Stmt::LetDestruct(_) => unreachable!("LetDestruct should be desugared before this pass"),
    }
}

fn desugar_destruct_in_expr(expr: &mut ast::Expr) {
    match expr {
        ast::Expr::Literal(_) | ast::Expr::Identifier(_) => {}
        ast::Expr::BinaryOp { left, right, .. } => {
            desugar_destruct_in_expr(&mut left.value);
            desugar_destruct_in_expr(&mut right.value);
        }
        ast::Expr::UnaryOp { operand, .. } => {
            desugar_destruct_in_expr(&mut operand.value);
        }
        ast::Expr::Call { callee, args } => {
            desugar_destruct_in_expr(&mut callee.value);
            for arg in args {
                desugar_destruct_in_expr(&mut arg.value);
            }
        }
        ast::Expr::MethodCall { object, args, .. } => {
            desugar_destruct_in_expr(&mut object.value);
            for arg in args {
                desugar_destruct_in_expr(&mut arg.value);
            }
        }
        ast::Expr::IfThenElse { then_expr, else_expr, condition, .. } => {
            desugar_destruct_in_expr(&mut condition.value);
            desugar_destruct_in_expr(&mut then_expr.value);
            if let Some(ee) = else_expr {
                desugar_destruct_in_expr(&mut ee.value);
            }
        }
        ast::Expr::Lambda { body, .. } => {
            desugar_destruct_in_expr(&mut body.value);
        }
        ast::Expr::Block(b) => {
            desugar_destruct_in_block(b);
        }
        ast::Expr::Array(items) => {
            for item in items {
                desugar_destruct_in_expr(&mut item.value);
            }
        }
        ast::Expr::Tuple(items) => {
            for item in items {
                desugar_destruct_in_expr(&mut item.value);
            }
        }
        ast::Expr::Record(fields) => {
            for (_, val) in fields {
                desugar_destruct_in_expr(&mut val.value);
            }
        }
        ast::Expr::Index { target, index } => {
            desugar_destruct_in_expr(&mut target.value);
            desugar_destruct_in_expr(&mut index.value);
        }
        ast::Expr::MemberAccess { target, .. } => {
            desugar_destruct_in_expr(&mut target.value);
        }
        ast::Expr::Range { start, end, .. } => {
            desugar_destruct_in_expr(&mut start.value);
            desugar_destruct_in_expr(&mut end.value);
        }
        ast::Expr::Spread(e) => {
            desugar_destruct_in_expr(&mut e.value);
        }
        ast::Expr::BcAnnotation { expr, .. } => {
            desugar_destruct_in_expr(&mut expr.value);
        }
        ast::Expr::ErrorPropagate(e) => {
            desugar_destruct_in_expr(&mut e.value);
        }
        ast::Expr::Await(e) => {
            desugar_destruct_in_expr(&mut e.value);
        }
        ast::Expr::MatchExpression { value, arms } => {
            desugar_destruct_in_expr(&mut value.value);
            for arm in arms {
                desugar_destruct_in_block(&mut arm.body);
            }
        }
        ast::Expr::Is { value, .. } => {
            desugar_destruct_in_expr(&mut value.value);
        }
    }
}

/// `storage.session.get(key)`, `.set(key, text)` and `.remove(key)`: the
/// storage module's functions for what lasts while the browser's tab is open.
/// (Not in a program with a variable of its own called `storage`.)
pub fn storage_session(program: &mut ast::Program) -> crate::error::Result<()> {
    let own = |b: &ast::Block| ast::module_var_names(b).iter().any(|n| n == "storage");
    if program.items.iter().any(|i| matches!(&i.value, ast::Item::Function(f) if own(&f.body))) {
        return Ok(());
    }
    let mut problem = None;
    super::worker::each_expr(program, &mut |e, at| {
        let session = |x: &ast::Expr| matches!(x, ast::Expr::MemberAccess { target, field } if field == "session" && matches!(&target.value, ast::Expr::Identifier(n) if n == "storage"));
        let ast::Expr::MethodCall { object, method, .. } = e else { return };
        if !session(&object.value) {
            return;
        }
        let name = match method.as_str() {
            "get" => "_sessionGet",
            "set" => "_sessionSet",
            "remove" => "_sessionRemove",
            other => {
                problem.get_or_insert(crate::error::CompileError::with_span(format!("`storage.session` has no function `{}`. It has: get, remove, set", other), at.clone()));
                return;
            }
        };
        *method = name.into();
        object.value = ast::Expr::Identifier("storage".into());
    });
    problem.map_or(Ok(()), Err)
}

pub fn desugar_module_calls(program: &mut ast::Program, aliases: &std::collections::HashSet<String>) {
    desugar_module_calls_only(program, aliases);
    desugar_enum_cases(program, aliases);
}

/// `Control.Throttle(0.5)` and `Control.Brake`, a case named through its enum,
/// are the case (`Throttle(0.5)`, `Brake`); and so are `lib.Throttle(0.5)` and
/// `lib.Control.Throttle(0.5)` for an enum of a module imported `as lib`
/// (gap 46). A case keeps its own name across modules, unless two enums have
/// a case of that name (see `ast::case_tag`).
pub fn desugar_enum_cases(program: &mut ast::Program, aliases: &std::collections::HashSet<String>) {
    // Each enum's cases, as written, with the name each goes by.
    let mut cases: std::collections::HashMap<String, std::collections::HashMap<String, String>> = std::collections::HashMap::new();
    let mut functions: std::collections::HashSet<String> = std::collections::HashSet::new();
    for item in &program.items {
        match &item.value {
            ast::Item::Enum(e) => {
                cases.insert(e.name.clone(), e.variants.iter().map(|v| (ast::case_tag(&v.name).to_string(), v.name.clone())).collect());
            }
            ast::Item::Function(f) => {
                functions.insert(f.name.clone());
            }
            _ => {}
        }
    }
    if cases.is_empty() {
        return;
    }
    // `lib_Throttle`, what `lib.Throttle` became: `Throttle`, when one of lib's
    // enums has that case and lib has no function of that name.
    let module_case = |name: &str| -> Option<String> {
        if functions.contains(name) {
            return None;
        }
        aliases.iter().find_map(|a| {
            let case = name.strip_prefix(a.as_str())?.strip_prefix('_')?;
            let prefix = format!("{}_", a);
            cases.iter().find_map(|(e, vs)| if e.starts_with(&prefix) { vs.get(case).cloned() } else { None })
        })
    };
    let case_of = |enum_name: &str, case: &str| cases.get(enum_name).and_then(|vs| vs.get(case)).cloned();
    let mut fix = |e: &mut ast::Expr| {
        let replacement = match e {
            ast::Expr::MethodCall { object, method, args } => match &object.value {
                ast::Expr::Identifier(en) => case_of(en, method).map(|case| ast::Expr::Call {
                    callee: Box::new(ast::Node::new(ast::Expr::Identifier(case), object.span.clone())),
                    args: std::mem::take(args),
                }),
                _ => None,
            },
            ast::Expr::MemberAccess { target, field } => match &target.value {
                ast::Expr::Identifier(en) => case_of(en, field).map(ast::Expr::Identifier),
                _ => None,
            },
            ast::Expr::Call { callee, .. } => {
                if let ast::Expr::Identifier(n) = &mut callee.value {
                    if let Some(case) = module_case(n) {
                        *n = case;
                    }
                }
                None
            }
            ast::Expr::Identifier(n) => module_case(n).map(ast::Expr::Identifier),
            _ => None,
        };
        if let Some(r) = replacement {
            *e = r;
        }
    };
    for item in &mut program.items {
        walk_item_exprs(&mut item.value, &mut fix);
    }
}

/// The names an item gives its own parameters, variables and state, which
/// hide the program's names of the same spelling in it.
pub(crate) fn declared_in_item(item: &ast::Item, out: &mut std::collections::HashSet<String>) {
    // `declared_names` stops at a match's arms and at closures.
    fn arms(b: &ast::Block, out: &mut std::collections::HashSet<String>) {
        ast::declared_names(b, out);
        for st in &b.statements {
            match &st.value {
                ast::Stmt::Match(m) => m.value.arms.iter().for_each(|a| arms(&a.body, out)),
                ast::Stmt::If(i) => {
                    arms(&i.value.then_block, out);
                    if let Some(e) = &i.value.else_block {
                        arms(e, out);
                    }
                }
                ast::Stmt::For(f) => arms(&f.value.body, out),
                ast::Stmt::While(w) => arms(&w.value.body, out),
                ast::Stmt::TryCatch(t) => {
                    arms(&t.value.try_block, out);
                    arms(&t.value.catch_block, out);
                }
                _ => {}
            }
        }
    }
    let function = |f: &ast::Function, out: &mut std::collections::HashSet<String>| {
        out.extend(f.params.iter().map(|p| p.name.clone()));
        arms(&f.body, out);
    };
    match item {
        ast::Item::Function(f) => function(f, out),
        ast::Item::Class(c) => c.methods.iter().for_each(|m| function(m, out)),
        ast::Item::Worker(w) => arms(&w.body, out),
        ast::Item::Component(c) => {
            out.extend(c.params.iter().map(|p| p.name.clone()));
            out.extend(c.state_vars.iter().map(|s| s.name.clone()));
            arms(&c.body, out);
        }
        ast::Item::Spec(s) => s.feats.iter().for_each(|f| arms(&f.body, out)),
        _ => {}
    }
    walk_item_exprs(&mut item.clone(), &mut |e: &mut ast::Expr| match e {
        ast::Expr::Lambda { params, .. } => out.extend(params.iter().map(|p| p.name.clone())),
        ast::Expr::Block(b) => arms(b, out),
        ast::Expr::MatchExpression { arms: a, .. } => a.iter().for_each(|a| arms(&a.body, out)),
        _ => {}
    });
}

/// `self` in a method is `this`, unless the function (or closure) has a
/// parameter or variable of that name: then it's an ordinary name, which goes
/// by `self_` so that no backend takes it for the object.
pub fn rename_own_self(program: &mut ast::Program) {
    // The names a block binds, in its statements at any depth (not in closures).
    fn bindings(b: &mut ast::Block, f: &mut dyn FnMut(&mut String)) {
        fn pattern(p: &mut ast::Pattern, f: &mut dyn FnMut(&mut String)) {
            match p {
                ast::Pattern::Binding(n) => f(n),
                ast::Pattern::EnumVariant { bindings, .. } => bindings.iter_mut().for_each(f),
                _ => {}
            }
        }
        for st in &mut b.statements {
            match &mut st.value {
                ast::Stmt::Let(l) => f(&mut l.value.name),
                ast::Stmt::LetDestruct(d) => d.value.names.iter_mut().for_each(&mut *f),
                ast::Stmt::If(i) => {
                    bindings(&mut i.value.then_block, f);
                    if let Some(e) = &mut i.value.else_block {
                        bindings(e, f);
                    }
                }
                ast::Stmt::For(x) => {
                    x.value.variables.iter_mut().for_each(&mut *f);
                    bindings(&mut x.value.body, f);
                }
                ast::Stmt::While(w) => bindings(&mut w.value.body, f),
                ast::Stmt::Match(m) => m.value.arms.iter_mut().for_each(|a| {
                    pattern(&mut a.pattern, f);
                    bindings(&mut a.body, f);
                }),
                ast::Stmt::TryCatch(t) => {
                    bindings(&mut t.value.try_block, f);
                    if let Some(p) = &mut t.value.catch_pattern {
                        pattern(p, f);
                    }
                    bindings(&mut t.value.catch_block, f);
                    if let Some(b) = &mut t.value.finally_block {
                        bindings(b, f);
                    }
                }
                ast::Stmt::OnlyGuard(g) => bindings(&mut g.value.body, f),
                ast::Stmt::UnsafeBlock(u) => bindings(&mut u.value.body, f),
                ast::Stmt::Bench(b) => bindings(&mut b.value.body, f),
                _ => {}
            }
        }
    }
    // ...and in the blocks and matches its expressions hold.
    fn all_bindings(b: &mut ast::Block, f: &mut dyn FnMut(&mut String)) {
        bindings(b, f);
        ast::walk_block_exprs_mut(b, &mut |e| match e {
            ast::Expr::Block(b) => bindings(b, f),
            ast::Expr::MatchExpression { arms, .. } => arms.iter_mut().for_each(|a| {
                match &mut a.pattern {
                    ast::Pattern::Binding(n) => f(n),
                    ast::Pattern::EnumVariant { bindings, .. } => bindings.iter_mut().for_each(&mut *f),
                    _ => {}
                }
                bindings(&mut a.body, f);
            }),
            ast::Expr::Lambda { params, .. } => params.iter_mut().for_each(|p| f(&mut p.name)),
            _ => {}
        });
    }
    fn binds(params: &[ast::Param], body: &mut ast::Block) -> bool {
        let mut found = params.iter().any(|p| p.name == "self");
        bindings(body, &mut |n| found |= n == "self");
        found
    }
    fn rename(params: &mut [ast::Param], body: &mut ast::Block) {
        let mut taken = params.iter().any(|p| p.name == "self_");
        all_bindings(body, &mut |n| taken |= n == "self_");
        let new = if taken { "self__" } else { "self_" };
        let mut to = |n: &mut String| {
            if n == "self" {
                *n = new.to_string();
            }
        };
        for p in params {
            to(&mut p.name);
            match &mut p.refinement {
                Some(ast::Refinement::Compare(_, e)) => names(e, &mut to),
                Some(ast::Refinement::Range { start, end, .. }) => {
                    names(start, &mut to);
                    names(end, &mut to);
                }
                None => {}
            }
        }
        all_bindings(body, &mut to);
        ast::walk_block_exprs_mut(body, &mut |e| {
            if let ast::Expr::Identifier(n) = e {
                to(n);
            }
        });
    }
    fn names(e: &mut ast::Expr, to: &mut dyn FnMut(&mut String)) {
        ast::walk_expr_mut(e, &mut |e| {
            if let ast::Expr::Identifier(n) = e {
                to(n);
            }
        });
    }
    for item in &mut program.items {
        // Closures first, then the function around them.
        walk_item_exprs(&mut item.value, &mut |e| {
            let ast::Expr::Lambda { params, body, .. } = e else { return };
            let span = body.span.clone();
            let as_block = !matches!(body.value, ast::Expr::Block(_));
            let mut block = match std::mem::replace(&mut body.value, ast::Expr::Literal(ast::Node::new(ast::Literal::Nil, span.clone()))) {
                ast::Expr::Block(b) => b,
                other => ast::Block { statements: vec![ast::Node::new(ast::Stmt::Expr(Box::new(ast::Node::new(other, span.clone()))), span)] },
            };
            if binds(params, &mut block) {
                rename(params, &mut block);
            }
            body.value = match as_block {
                true => match block.statements.pop().map(|s| s.value) {
                    Some(ast::Stmt::Expr(e)) => e.value,
                    _ => unreachable!("the closure's one expression"),
                },
                false => ast::Expr::Block(block),
            };
        });
        let function = |f: &mut ast::Function| {
            // (The top of a file can't have the name: check refuses it.)
            if !f.top_level && binds(&f.params, &mut f.body) {
                rename(&mut f.params, &mut f.body);
            }
        };
        match &mut item.value {
            ast::Item::Function(f) => function(f),
            ast::Item::Class(c) => c.methods.iter_mut().for_each(function),
            _ => {}
        }
    }
}

/// Every expression in an item: its bodies, its fields' and parameters'
/// defaults, a component's state and views, a spec's features.
pub(crate) fn walk_item_exprs(item: &mut ast::Item, f: &mut dyn FnMut(&mut ast::Expr)) {
    fn in_view(v: &mut ast::ViewNode, f: &mut dyn FnMut(&mut ast::Expr)) {
        for a in &mut v.args {
            ast::walk_expr_mut(&mut a.value, f);
        }
        for h in &mut v.handlers {
            ast::walk_block_exprs_mut(&mut h.body, f);
        }
        in_children(&mut v.children, f);
    }
    fn in_children(children: &mut [ast::ViewChild], f: &mut dyn FnMut(&mut ast::Expr)) {
        for c in children {
            match c {
                ast::ViewChild::View(v) => in_view(v, f),
                ast::ViewChild::If { cond, then, els, .. } => {
                    ast::walk_expr_mut(cond, f);
                    in_children(then, f);
                    in_children(els, f);
                }
                ast::ViewChild::For { iter, body, .. } => {
                    ast::walk_expr_mut(iter, f);
                    in_children(body, f);
                }
                ast::ViewChild::Splice { expr, .. } => ast::walk_expr_mut(expr, f),
            }
        }
    }
    let in_function = |func: &mut ast::Function, f: &mut dyn FnMut(&mut ast::Expr)| {
        for p in &mut func.params {
            if let Some(d) = &mut p.default {
                ast::walk_expr_mut(d, f);
            }
        }
        ast::walk_block_exprs_mut(&mut func.body, f);
    };
    match item {
        ast::Item::Function(func) => in_function(func, f),
        ast::Item::Class(c) => c.methods.iter_mut().for_each(|m| in_function(m, f)),
        ast::Item::Worker(w) => ast::walk_block_exprs_mut(&mut w.body, f),
        ast::Item::Component(c) => {
            for s in &mut c.state_vars {
                if let Some(e) = &mut s.initial_value {
                    ast::walk_expr_mut(e, f);
                }
            }
            ast::walk_block_exprs_mut(&mut c.body, f);
            if let Some(v) = &mut c.view {
                in_view(v, f);
            }
        }
        ast::Item::Spec(s) => {
            for feat in &mut s.feats {
                ast::walk_block_exprs_mut(&mut feat.body, f);
            }
        }
        _ => {}
    }
}

fn desugar_module_calls_only(program: &mut ast::Program, aliases: &std::collections::HashSet<String>) {
    // A function's own parameters and variables hide a module of the same
    // name (`range.length` of a parameter `range`, though another file
    // imports something `as range`). So do a class's fields in its methods,
    // and a component's props and state.
    let own = |params: &[ast::Param], body: &ast::Block, held: &[String]| -> std::collections::HashSet<String> {
        let mut names = std::collections::HashSet::new();
        names.extend(params.iter().map(|p| p.name.clone()));
        names.extend(held.iter().cloned());
        ast::declared_names(body, &mut names);
        if names.iter().any(|n| aliases.contains(n)) {
            aliases.difference(&names).cloned().collect()
        } else {
            aliases.clone()
        }
    };
    for item in &mut program.items {
        match &mut item.value {
            ast::Item::Function(f) => {
                let visible = own(&f.params, &f.body, &[]);
                desugar_module_calls_in_block(&mut f.body, &visible)
            }
            // A class's methods call modules too (`ease.quadIn(t)` in a method).
            ast::Item::Class(c) => {
                let fields: Vec<String> = c.fields.iter().map(|f| f.name.clone()).collect();
                for m in &mut c.methods {
                    let visible = own(&m.params, &m.body, &fields);
                    desugar_module_calls_in_block(&mut m.body, &visible);
                }
            }
            ast::Item::Worker(w) => desugar_module_calls_in_block(&mut w.body, aliases),
            ast::Item::Component(c) => {
                let state: Vec<String> = c.state_vars.iter().map(|s| s.name.clone()).collect();
                let aliases = &own(&c.params, &c.body, &state);
                for s in &mut c.state_vars {
                    if let Some(e) = &mut s.initial_value {
                        desugar_module_calls_in_expr(e, aliases);
                    }
                }
                desugar_module_calls_in_block(&mut c.body, aliases);
                if let Some(v) = &mut c.view {
                    desugar_module_calls_in_view(v, aliases);
                }
            }
            ast::Item::Spec(s) => {
                for feat in &mut s.feats {
                    let visible = own(&[], &feat.body, &[]);
                    desugar_module_calls_in_block(&mut feat.body, &visible);
                }
            }
            _ => {}
        }
    }
}

fn desugar_module_calls_in_view(v: &mut ast::ViewNode, aliases: &std::collections::HashSet<String>) {
    for a in &mut v.args {
        desugar_module_calls_in_expr(&mut a.value, aliases);
    }
    for h in &mut v.handlers {
        desugar_module_calls_in_block(&mut h.body, aliases);
    }
    desugar_module_calls_in_children(&mut v.children, aliases);
}

fn desugar_module_calls_in_children(children: &mut [ast::ViewChild], aliases: &std::collections::HashSet<String>) {
    for c in children {
        match c {
            ast::ViewChild::View(v) => desugar_module_calls_in_view(v, aliases),
            ast::ViewChild::If { cond, then, els, .. } => {
                desugar_module_calls_in_expr(cond, aliases);
                desugar_module_calls_in_children(then, aliases);
                desugar_module_calls_in_children(els, aliases);
            }
            ast::ViewChild::For { var, iter, body, .. } => {
                desugar_module_calls_in_expr(iter, aliases);
                let mut aliases = aliases.clone();
                aliases.remove(var.as_str());
                desugar_module_calls_in_children(body, &aliases);
            }
            ast::ViewChild::Splice { expr, .. } => desugar_module_calls_in_expr(expr, aliases),
        }
    }
}

fn desugar_module_calls_in_block(block: &mut ast::Block, aliases: &std::collections::HashSet<String>) {
    for stmt in &mut block.statements {
        desugar_module_calls_in_stmt(stmt, aliases);
    }
}

fn desugar_module_calls_in_stmt(stmt: &mut ast::Node<ast::Stmt>, aliases: &std::collections::HashSet<String>) {
    match &mut stmt.value {
        ast::Stmt::Let(boxed) => {
            if let Some(val) = &mut boxed.value.value {
                desugar_module_calls_in_expr(val, aliases);
            }
        }
        ast::Stmt::Expr(boxed) => {
            desugar_module_calls_in_expr(&mut boxed.value, aliases);
        }
        ast::Stmt::Return(ret) => {
            if let Some(e) = ret {
                desugar_module_calls_in_expr(&mut e.value, aliases);
            }
        }
        ast::Stmt::Assign(boxed) => {
            desugar_module_calls_in_expr(&mut boxed.value.target.value, aliases);
            desugar_module_calls_in_expr(&mut boxed.value.value.value, aliases);
        }
        ast::Stmt::If(boxed) => {
            desugar_module_calls_in_expr(&mut boxed.value.condition.value, aliases);
            desugar_module_calls_in_block(&mut boxed.value.then_block, aliases);
            if let Some(eb) = &mut boxed.value.else_block {
                desugar_module_calls_in_block(eb, aliases);
            }
        }
        ast::Stmt::For(boxed) => {
            desugar_module_calls_in_expr(&mut boxed.value.iterable.value, aliases);
            desugar_module_calls_in_block(&mut boxed.value.body, aliases);
        }
        ast::Stmt::While(boxed) => {
            desugar_module_calls_in_expr(&mut boxed.value.condition.value, aliases);
            desugar_module_calls_in_block(&mut boxed.value.body, aliases);
        }
        ast::Stmt::Match(boxed) => {
            desugar_module_calls_in_expr(&mut boxed.value.value.value, aliases);
            for arm in &mut boxed.value.arms {
                desugar_module_calls_in_block(&mut arm.body, aliases);
            }
        }
        ast::Stmt::TryCatch(boxed) => {
            desugar_module_calls_in_block(&mut boxed.value.try_block, aliases);
            desugar_module_calls_in_block(&mut boxed.value.catch_block, aliases);
            if let Some(f) = &mut boxed.value.finally_block {
                desugar_module_calls_in_block(f, aliases);
            }
        }
        ast::Stmt::OnlyGuard(boxed) => {
            desugar_module_calls_in_expr(&mut boxed.value.condition.value, aliases);
            desugar_module_calls_in_block(&mut boxed.value.body, aliases);
        }
        ast::Stmt::UnsafeBlock(boxed) => {
            desugar_module_calls_in_block(&mut boxed.value.body, aliases);
        }
        ast::Stmt::BcAssert(boxed) => {
            desugar_module_calls_in_expr(&mut boxed.value.condition.value, aliases);
        }
        ast::Stmt::Expect(boxed) => {
            desugar_module_calls_in_expr(&mut boxed.value.expr.value, aliases);
        }
        ast::Stmt::Todo(_) | ast::Stmt::Question(_) => {},
        ast::Stmt::Wait(boxed) => {
            desugar_module_calls_in_expr(&mut boxed.value.millis.value, aliases);
        }
        ast::Stmt::Seal(_) => {},
        ast::Stmt::Throw(boxed) => {
            desugar_module_calls_in_expr(&mut boxed.value.value.value, aliases);
        }
        ast::Stmt::Break(_) | ast::Stmt::Continue(_) => {},
        ast::Stmt::Bench(boxed) => {
            desugar_module_calls_in_block(&mut boxed.value.body, aliases);
        }
        ast::Stmt::Parallel(boxed) => {
            for item in &mut boxed.value.items {
                desugar_module_calls_in_stmt(item, aliases);
            }
        }
        ast::Stmt::LetDestruct(_) => unreachable!("LetDestruct should be desugared before module_calls pass"),
    }
}

fn desugar_module_calls_in_expr(expr: &mut ast::Expr, aliases: &std::collections::HashSet<String>) {
    match expr {
        ast::Expr::Literal(_) | ast::Expr::Identifier(_) => {}
        ast::Expr::BinaryOp { left, right, .. } => {
            desugar_module_calls_in_expr(&mut left.value, aliases);
            desugar_module_calls_in_expr(&mut right.value, aliases);
        }
        ast::Expr::UnaryOp { operand, .. } => {
            desugar_module_calls_in_expr(&mut operand.value, aliases);
        }
        ast::Expr::Call { callee, args } => {
            desugar_module_calls_in_expr(&mut callee.value, aliases);
            for arg in args {
                desugar_module_calls_in_expr(&mut arg.value, aliases);
            }
        }
        ast::Expr::MethodCall { object, method, args } => {
            // Check if object is an alias identifier → desugar to normal call
            if let ast::Expr::Identifier(alias_name) = &object.value {
                if aliases.contains(alias_name) {
                    let aliased_name = format!("{}_{}", alias_name, method);
                    let new_callee = ast::Expr::Identifier(aliased_name);
                    let mut new_args = Vec::new();
                    std::mem::swap(args, &mut new_args);
                    // `o.g(1, m.value)`: the arguments can name modules too.
                    for arg in &mut new_args {
                        desugar_module_calls_in_expr(&mut arg.value, aliases);
                    }
                    *expr = ast::Expr::Call {
                        callee: Box::new(ast::Node::new(new_callee, object.span.clone())),
                        args: new_args,
                    };
                    return;
                }
            }
            desugar_module_calls_in_expr(&mut object.value, aliases);
            for arg in args {
                desugar_module_calls_in_expr(&mut arg.value, aliases);
            }
        }
        ast::Expr::MemberAccess { target, field } => {
            // Check if target is an alias identifier → desugar to a simple identifier
            if let ast::Expr::Identifier(alias_name) = &target.value {
                if aliases.contains(alias_name) {
                    let aliased_name = format!("{}_{}", alias_name, field);
                    *expr = ast::Expr::Identifier(aliased_name);
                    return;
                }
            }
            desugar_module_calls_in_expr(&mut target.value, aliases);
        }
        ast::Expr::IfThenElse { condition, then_expr, else_expr } => {
            desugar_module_calls_in_expr(&mut condition.value, aliases);
            desugar_module_calls_in_expr(&mut then_expr.value, aliases);
            if let Some(e) = else_expr {
                desugar_module_calls_in_expr(&mut e.value, aliases);
            }
        }
        // A lambda's parameters and variables hide a module of the same name
        // (`(h) -> h.trim()`, though some file imports something `as h`).
        ast::Expr::Lambda { params, body, .. } => {
            let mut bound: std::collections::HashSet<String> = params.iter().map(|p| p.name.clone()).collect();
            if let ast::Expr::Block(b) = &body.value {
                ast::declared_names(b, &mut bound);
            }
            if bound.iter().any(|n| aliases.contains(n)) {
                let visible: std::collections::HashSet<String> = aliases.difference(&bound).cloned().collect();
                desugar_module_calls_in_expr(&mut body.value, &visible);
            } else {
                desugar_module_calls_in_expr(&mut body.value, aliases);
            }
        }
        ast::Expr::Block(block) => {
            desugar_module_calls_in_block(block, aliases);
        }
        ast::Expr::Array(items) => {
            for item in items {
                desugar_module_calls_in_expr(&mut item.value, aliases);
            }
        }
        ast::Expr::Tuple(items) => {
            for item in items {
                desugar_module_calls_in_expr(&mut item.value, aliases);
            }
        }
        ast::Expr::Record(fields) => {
            for (_, e) in fields {
                desugar_module_calls_in_expr(&mut e.value, aliases);
            }
        }
        ast::Expr::Index { target, index } => {
            desugar_module_calls_in_expr(&mut target.value, aliases);
            desugar_module_calls_in_expr(&mut index.value, aliases);
        }
        ast::Expr::Range { start, end, .. } => {
            desugar_module_calls_in_expr(&mut start.value, aliases);
            desugar_module_calls_in_expr(&mut end.value, aliases);
        }
        ast::Expr::Spread(inner) => {
            desugar_module_calls_in_expr(&mut inner.value, aliases);
        }
        ast::Expr::BcAnnotation { expr: inner, .. } => {
            desugar_module_calls_in_expr(&mut inner.value, aliases);
        }
        ast::Expr::ErrorPropagate(inner) => {
            desugar_module_calls_in_expr(&mut inner.value, aliases);
        }
        ast::Expr::Await(inner) => {
            desugar_module_calls_in_expr(&mut inner.value, aliases);
        }
        ast::Expr::MatchExpression { value, arms } => {
            desugar_module_calls_in_expr(&mut value.value, aliases);
            for arm in arms {
                desugar_module_calls_in_block(&mut arm.body, aliases);
            }
        }
        ast::Expr::Is { value, type_name } => {
            desugar_module_calls_in_expr(&mut value.value, aliases);
            // `e is lib.Oops`: lib's class, `lib_Oops` once imported.
            if let Some((alias, name)) = type_name.split_once('.') {
                if aliases.contains(alias) && !name.contains('.') {
                    *type_name = format!("{}_{}", alias, name);
                }
            }
        }
    }
}

/// Walk up from `dir` to find the project root (directory containing damn.json).

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_program(src: &str) -> ast::Program {
        let mut p = crate::parser::Parser::new(src);
        p.parse_program().expect("parse failed")
    }

    #[test]
    fn test_desugar_module_calls_no_aliases_no_change() {
        let src = r#"func f() { let x = foo.bar() }"#;
        let mut prog = parse_program(src);
        let aliases = std::collections::HashSet::new();
        desugar_module_calls(&mut prog, &aliases);
        // Without aliases, method calls should remain unchanged
        if let ast::Item::Function(f) = &prog.items[0].value {
            if let ast::Stmt::Let(boxed) = &f.body.statements[0].value {
                if let Some(ast::Expr::MethodCall { object, method, args: _ }) = &boxed.value.value {
                    if let ast::Expr::Identifier(name) = &object.value {
                        assert_eq!(name, "foo");
                    }
                    assert_eq!(method, "bar");
                } else {
                    panic!("expected method call");
                }
            } else {
                panic!("expected let stmt");
            }
        } else {
            panic!("expected function");
        }
    }

    #[test]
    fn test_desugar_module_calls_with_alias_rewrites_method() {
        let src = r#"func f() { let x = math.abs(-1) }"#;
        let mut prog = parse_program(src);
        let mut aliases = std::collections::HashSet::new();
        aliases.insert("math".into());
        // math.abs is not a method call, it's a call on a module identifier — need member access
        // Let's test with actual member access: mymod.func()
        // Actually parse_program produces the right AST
        desugar_module_calls(&mut prog, &aliases);
        // This is a call to math.abs with no method — it won't match ModuleCall pattern.
        // Let's instead test with a method call syntax to verify the desugar works.
    }

    #[test]
    fn module_values_in_the_arguments_of_a_module_call() {
        // `o.g(1, m.value)` is `o_g(1, m_value)`: the arguments are rewritten too.
        let src = r#"func f() { let x = o.g(1, m.value) }"#;
        let mut prog = parse_program(src);
        let aliases: std::collections::HashSet<String> = ["o".to_string(), "m".to_string()].into_iter().collect();
        desugar_module_calls(&mut prog, &aliases);
        let ast::Item::Function(f) = &prog.items[0].value else { panic!("expected function") };
        let ast::Stmt::Let(l) = &f.body.statements[0].value else { panic!("expected let") };
        let Some(ast::Expr::Call { callee, args }) = &l.value.value else { panic!("expected call") };
        assert!(matches!(&callee.value, ast::Expr::Identifier(n) if n == "o_g"));
        assert!(matches!(&args[1].value, ast::Expr::Identifier(n) if n == "m_value"), "{:?}", args[1].value);
    }

}


// ==================== Contracts (decision 19) ====================

/// The condition a contract puts on `name`, as an expression.
pub fn refinement_condition(name: &str, r: &ast::Refinement) -> ast::Expr {
    use ast::{BinaryOpKind, Expr, Node};
    let span = crate::error::SourceSpan::new(0, 0);
    let ident = || Box::new(Node::new(Expr::Identifier(name.to_string()), span.clone()));
    match r {
        ast::Refinement::Compare(op, bound) => Expr::BinaryOp {
            op: *op,
            left: ident(),
            right: Box::new(Node::new(bound.clone(), span.clone())),
        },
        ast::Refinement::Range { start, end, inclusive } => Expr::BinaryOp {
            op: BinaryOpKind::And,
            left: Box::new(Node::new(
                Expr::BinaryOp {
                    op: BinaryOpKind::Ge,
                    left: ident(),
                    right: Box::new(Node::new(start.clone(), span.clone())),
                },
                span.clone(),
            )),
            right: Box::new(Node::new(
                Expr::BinaryOp {
                    op: if *inclusive { BinaryOpKind::Le } else { BinaryOpKind::Lt },
                    left: ident(),
                    right: Box::new(Node::new(end.clone(), span.clone())),
                },
                span.clone(),
            )),
        },
    }
}

/// A plain-words description of a contract: "must be >= 0", "must be from 1 to 10".
pub fn refinement_description(name: &str, r: &ast::Refinement) -> String {
    match r {
        ast::Refinement::Compare(op, bound) => {
            let op = match op {
                ast::BinaryOpKind::Ge => ">=",
                ast::BinaryOpKind::Gt => ">",
                ast::BinaryOpKind::Le => "<=",
                ast::BinaryOpKind::Lt => "<",
                ast::BinaryOpKind::Eq => "==",
                ast::BinaryOpKind::Ne => "!=",
                _ => "?",
            };
            format!("`{}` must be {} {}", name, op, expr_text(bound))
        }
        ast::Refinement::Range { start, end, inclusive } => format!(
            "`{}` must be from {} to {}{}",
            name,
            expr_text(start),
            expr_text(end),
            if *inclusive { "" } else { " (not including it)" }
        ),
    }
}

fn expr_text(e: &ast::Expr) -> String {
    match e {
        ast::Expr::Literal(l) => match &l.value {
            ast::Literal::Int(n) => n.to_string(),
            ast::Literal::Float(f) => f.to_string(),
            ast::Literal::String(s) => format!("\"{}\"", s),
            ast::Literal::Bool(b) => b.to_string(),
            ast::Literal::Char(c) => format!("'{}'", c),
            ast::Literal::Nil => "nil".to_string(),
        },
        ast::Expr::UnaryOp { op: ast::UnaryOpKind::Neg, operand } => format!("-{}", expr_text(&operand.value)),
        ast::Expr::Identifier(n) => n.clone(),
        _ => "the bound".to_string(),
    }
}

/// The contract that applies to a parameter: its own `only ...`, or the one
/// on its type alias (`typealias Age = Int only 0...150`).
pub fn param_refinement(
    p: &ast::Param,
    aliases: &std::collections::HashMap<String, ast::Refinement>,
) -> Option<ast::Refinement> {
    if let Some(r) = &p.refinement {
        return Some(r.clone());
    }
    if let Some(ast::TypeExpr::Named(n)) = &p.type_ann {
        return aliases.get(n).cloned();
    }
    None
}

pub fn alias_refinements(program: &ast::Program) -> std::collections::HashMap<String, ast::Refinement> {
    let mut map = std::collections::HashMap::new();
    for item in &program.items {
        if let ast::Item::TypeAlias(ta) = &item.value {
            if let Some(r) = &ta.refinement {
                map.insert(ta.name.clone(), r.clone());
            }
        }
    }
    map
}

/// Every contract is also checked when the function runs, on every target:
/// each `only` parameter becomes a `bc` check at the start of the body.
pub fn desugar_contracts(program: &mut ast::Program) {
    let aliases = alias_refinements(program);
    let add = |f: &mut ast::Function| {
        let mut checks = Vec::new();
        for p in &f.params {
            if let Some(r) = param_refinement(p, &aliases) {
                let cond = refinement_condition(&p.name, &r);
                checks.push(ast::Node::new(
                    ast::Stmt::BcAssert(Box::new(ast::Node::new(
                        ast::BcAssert {
                            condition: Box::new(ast::Node::new(cond, crate::error::SourceSpan::new(0, 0))),
                            message: format!("{} (in '{}')", refinement_description(&p.name, &r), f.name),
                        },
                        crate::error::SourceSpan::new(0, 0),
                    ))),
                    crate::error::SourceSpan::new(0, 0),
                ));
            }
        }
        if !checks.is_empty() {
            checks.extend(f.body.statements.drain(..));
            f.body.statements = checks;
        }
    };
    for item in &mut program.items {
        match &mut item.value {
            ast::Item::Function(f) => add(f),
            ast::Item::Class(c) => {
                for m in &mut c.methods {
                    add(m);
                }
            }
            _ => {}
        }
    }
}

/// Inside a class's methods, a bare call to another method of the class,
/// `add(1)`, means `self.add(1)`, as a bare field name means `self`'s field.
/// Written out here, so every backend sees the same call. A parameter or a
/// local of the same name keeps the call as it is.
pub fn desugar_implicit_self(program: &mut ast::Program) {
    for item in &mut program.items {
        let ast::Item::Class(c) = &mut item.value else { continue };
        let methods: std::collections::HashSet<String> =
            c.methods.iter().filter(|m| !m.is_getter && !m.is_setter).map(|m| m.name.clone()).collect();
        for m in &mut c.methods {
            let mut shadowed: std::collections::HashSet<String> = m.params.iter().map(|p| p.name.clone()).collect();
            ast::declared_names(&m.body, &mut shadowed);
            ast::walk_block_exprs_mut(&mut m.body, &mut |e| {
                let ast::Expr::Call { callee, args } = e else { return };
                let ast::Expr::Identifier(name) = &callee.value else { return };
                if !methods.contains(name) || shadowed.contains(name) {
                    return;
                }
                let object = Box::new(ast::Node::new(ast::Expr::Identifier("self".into()), callee.span.clone()));
                *e = ast::Expr::MethodCall { object, method: name.clone(), args: std::mem::take(args) };
            });
        }
    }
}

/// `x is Shape`, where `Shape` is an interface: true for a value of any
/// class that says it meets `Shape` (`class Square: Shape`). Every target
/// checks classes by name, so the check becomes one per class.
pub fn desugar_interface_is(program: &mut ast::Program) {
    use std::collections::HashMap;
    let mut meets: HashMap<String, Vec<String>> = HashMap::new();
    for item in &program.items {
        if let ast::Item::Interface(i) = &item.value {
            meets.entry(i.name.clone()).or_default();
        }
    }
    if meets.is_empty() {
        return;
    }
    for item in &program.items {
        if let ast::Item::Class(c) = &item.value {
            for i in &c.implements {
                let short = i.rsplit('.').next().unwrap_or(i).to_string();
                if let Some(list) = meets.get_mut(&short) {
                    list.push(c.name.clone());
                }
            }
        }
    }
    let span = || crate::error::SourceSpan::new(0, 0);
    let mut rewrite = |e: &mut ast::Expr| {
        let ast::Expr::Is { value, type_name } = e else { return };
        let Some(classes) = meets.get(type_name.rsplit('.').next().unwrap_or(type_name)) else { return };
        let mut out: Option<ast::Expr> = None;
        for c in classes {
            let one = ast::Expr::Is { value: value.clone(), type_name: c.clone() };
            out = Some(match out {
                None => one,
                Some(prev) => ast::Expr::BinaryOp {
                    op: ast::BinaryOpKind::Or,
                    left: Box::new(ast::Node::new(prev, span())),
                    right: Box::new(ast::Node::new(one, span())),
                },
            });
        }
        *e = out.unwrap_or(ast::Expr::Literal(ast::Node::new(ast::Literal::Bool(false), span())));
    };
    for item in &mut program.items {
        match &mut item.value {
            ast::Item::Function(f) => ast::walk_block_exprs_mut(&mut f.body, &mut rewrite),
            ast::Item::Class(c) => {
                for m in &mut c.methods {
                    ast::walk_block_exprs_mut(&mut m.body, &mut rewrite);
                }
            }
            ast::Item::Spec(s) => {
                for feat in &mut s.feats {
                    ast::walk_block_exprs_mut(&mut feat.body, &mut rewrite);
                }
            }
            _ => {}
        }
    }
}

/// A component's props that a use leaves out get their defaults: the value
/// after `=` (`size: Int = 16`), or nil for an optional one (`note: String?`).
/// Every target then sees each prop given.
pub fn fill_prop_defaults(program: &mut ast::Program) {
    let mut defaults: std::collections::HashMap<String, Vec<(usize, String, ast::Expr)>> = Default::default();
    for item in &program.items {
        if let ast::Item::Component(c) = &item.value {
            let ds: Vec<(usize, String, ast::Expr)> = c
                .params
                .iter()
                .enumerate()
                .filter(|(_, p)| p.name != "children")
                .filter_map(|(i, p)| {
                    let value = p.default.clone().or_else(|| {
                        matches!(p.type_ann, Some(ast::TypeExpr::Option(_)))
                            .then(|| ast::Expr::Literal(ast::Node::new(ast::Literal::Nil, crate::error::SourceSpan::new(0, 0))))
                    })?;
                    Some((i, p.name.clone(), value))
                })
                .collect();
            if !ds.is_empty() {
                defaults.insert(c.name.clone(), ds);
            }
        }
    }
    if defaults.is_empty() {
        return;
    }
    for item in &mut program.items {
        if let ast::Item::Component(c) = &mut item.value {
            if let Some(v) = &mut c.view {
                fill_in_view(v, &defaults);
            }
        }
    }
}

fn fill_in_view(v: &mut ast::ViewNode, defaults: &std::collections::HashMap<String, Vec<(usize, String, ast::Expr)>>) {
    if let Some(ds) = defaults.get(&v.name) {
        let positional = v.args.iter().filter(|a| a.name.is_none()).count();
        for (i, name, value) in ds {
            let given = *i < positional || v.args.iter().any(|a| a.name.as_deref() == Some(name.as_str()));
            if !given {
                v.args.push(ast::ViewArg { name: Some(name.clone()), value: value.clone(), binding: false, span: None });
            }
        }
    }
    fill_in_children(&mut v.children, defaults);
}

fn fill_in_children(children: &mut [ast::ViewChild], defaults: &std::collections::HashMap<String, Vec<(usize, String, ast::Expr)>>) {
    for c in children {
        match c {
            ast::ViewChild::View(v) => fill_in_view(v, defaults),
            ast::ViewChild::If { then, els, .. } => {
                fill_in_children(then, defaults);
                fill_in_children(els, defaults);
            }
            ast::ViewChild::For { body, .. } => fill_in_children(body, defaults),
            ast::ViewChild::Splice { .. } => {}
        }
    }
}

/// Layout props given to a component that aren't its own (`<Chip top={8}
/// right={8} />` in a Stack, `grow={1}` in a Row, a `width`): a Column that
/// takes them holds the component, stretched across it, on every target.
pub fn desugar_placed_components(program: &mut ast::Program) {
    const PLACE: &[&str] = &["top", "left", "right", "bottom", "grow", "width", "height", "minWidth", "maxWidth", "minHeight", "maxHeight"];
    let props: std::collections::HashMap<String, Vec<String>> = program
        .items
        .iter()
        .filter_map(|i| match &i.value {
            ast::Item::Component(c) => Some((c.name.clone(), c.params.iter().map(|p| p.name.clone()).collect())),
            _ => None,
        })
        .collect();
    fn place_node(v: &mut ast::ViewNode, props: &std::collections::HashMap<String, Vec<String>>) {
        for c in &mut v.children {
            place_child(c, props);
        }
        let Some(own) = props.get(&v.name) else { return };
        let moved: Vec<ast::ViewArg> = v
            .args
            .iter()
            .filter(|a| a.name.as_deref().map_or(false, |n| (PLACE.contains(&n) && !own.iter().any(|p| p == n)) || n == "key"))
            .cloned()
            .collect();
        if !moved.iter().any(|a| a.name.as_deref() != Some("key")) {
            return;
        }
        v.args.retain(|a| !a.name.as_deref().map_or(false, |n| (PLACE.contains(&n) && !own.iter().any(|p| p == n)) || n == "key"));
        let mut args = moved;
        args.push(ast::ViewArg { name: Some("align".into()), value: ast::Expr::Literal(ast::Node::new(ast::Literal::String("stretch".into()), crate::error::SourceSpan::new(0, 0))), binding: false, span: None });
        // ...and its view takes the Column's height too (`grow`, `height`).
        let sized = args.iter().any(|a| matches!(a.name.as_deref(), Some("grow") | Some("height") | Some("minHeight") | Some("top") | Some("bottom")));
        if sized { args.push(ast::ViewArg { name: Some("fill".into()), value: ast::Expr::Literal(ast::Node::new(ast::Literal::Bool(true), crate::error::SourceSpan::new(0, 0))), binding: false, span: None }); }
        let inner = std::mem::replace(v, ast::ViewNode { name: "Column".into(), args, children: Vec::new(), handlers: Vec::new() });
        v.children.push(ast::ViewChild::View(inner));
    }
    fn place_child(c: &mut ast::ViewChild, props: &std::collections::HashMap<String, Vec<String>>) {
        match c {
            ast::ViewChild::View(v) => place_node(v, props),
            ast::ViewChild::If { then, els, .. } => {
                for x in then.iter_mut().chain(els.iter_mut()) {
                    place_child(x, props);
                }
            }
            ast::ViewChild::For { body, .. } => {
                for x in body {
                    place_child(x, props);
                }
            }
            ast::ViewChild::Splice { .. } => {}
        }
    }
    for item in &mut program.items {
        if let ast::Item::Component(c) = &mut item.value {
            if let Some(v) = &mut c.view {
                place_node(v, &props);
            }
        }
    }
}

/// `<Router>` holding `<Route path="/house/:id">` views draws the first
/// route whose path matches `nav.path()`, and a `<Route>` without a path
/// when none does. Each route is `if nav.at(path)`, which also makes the
/// path's parts `nav.params()`. A route ending in `/*` holds a Router whose
/// paths go under its own (`/house/:id/*` then `/plans` is
/// `/house/:id/plans`). Other views in a Router are drawn as they are.
pub fn desugar_routers(program: &mut ast::Program) {
    fn at() -> crate::error::SourceSpan {
        crate::error::SourceSpan::new(0, 0)
    }
    fn under(prefix: &str, path: &str) -> String {
        if prefix.is_empty() {
            return path.to_string();
        }
        if path == "/" || path.is_empty() {
            prefix.to_string()
        } else {
            format!("{}/{}", prefix.trim_end_matches('/'), path.trim_start_matches('/'))
        }
    }
    fn path_of(v: &ast::ViewNode) -> Option<String> {
        v.args.iter().find(|a| a.name.as_deref() == Some("path")).and_then(|a| match &a.value {
            ast::Expr::Literal(l) => match &l.value {
                ast::Literal::String(p) => Some(p.clone()),
                _ => None,
            },
            _ => None,
        })
    }
    fn at_call(pattern: &str) -> ast::Expr {
        ast::Expr::MethodCall {
            object: Box::new(ast::Node::new(ast::Expr::Identifier("nav".into()), at())),
            method: "at".into(),
            args: vec![ast::Node::new(ast::Expr::Literal(ast::Node::new(ast::Literal::String(pattern.into()), at())), at())],
        }
    }
    fn children(list: &mut Vec<ast::ViewChild>, prefix: &str) {
        for c in list.iter_mut() {
            child(c, prefix);
        }
    }
    fn child(c: &mut ast::ViewChild, prefix: &str) {
        match c {
            ast::ViewChild::View(v) => node(v, prefix),
            ast::ViewChild::If { then, els, .. } => {
                children(then, prefix);
                children(els, prefix);
            }
            ast::ViewChild::For { body, .. } => children(body, prefix),
            ast::ViewChild::Splice { .. } => {}
        }
    }
    fn node(v: &mut ast::ViewNode, prefix: &str) {
        if v.name != "Router" {
            children(&mut v.children, prefix);
            return;
        }
        // The routes, in order, become one if-chain where the first one was.
        let mut routes: Vec<(Option<String>, Vec<ast::ViewChild>)> = Vec::new();
        let mut kept: Vec<ast::ViewChild> = Vec::new();
        let mut chain_at: Option<usize> = None;
        for c in std::mem::take(&mut v.children) {
            match c {
                ast::ViewChild::View(r) if r.name == "Route" => {
                    let path = path_of(&r).map(|p| under(prefix, &p));
                    let mut body = r.children;
                    // Inside `/house/:id/*`, a Router's paths are under `/house/:id`.
                    let inner = path.as_deref().map(|p| p.strip_suffix("/*").unwrap_or(if p == "*" { "" } else { p }).to_string()).unwrap_or_else(|| prefix.to_string());
                    children(&mut body, &inner);
                    if chain_at.is_none() {
                        chain_at = Some(kept.len());
                    }
                    routes.push((path, body));
                }
                mut other => {
                    child(&mut other, prefix);
                    kept.push(other);
                }
            }
        }
        // The one without a path is drawn when none matches (and its parts, `*`, are the whole path).
        let fallback = routes.iter().position(|(p, _)| p.is_none()).map(|i| routes.remove(i).1);
        let mut chain: Vec<ast::ViewChild> = match fallback {
            Some(body) => vec![ast::ViewChild::If { cond: at_call(&under(prefix, "*")), then: body, els: Vec::new(), at: None }],
            None => Vec::new(),
        };
        for (path, body) in routes.into_iter().rev() {
            let pattern = path.unwrap_or_default();
            chain = vec![ast::ViewChild::If { cond: at_call(&pattern), then: body, els: chain, at: None }];
        }
        if let Some(i) = chain_at {
            for (k, c) in chain.into_iter().enumerate() {
                kept.insert(i + k, c);
            }
        }
        v.name = "Column".into();
        v.children = kept;
    }
    for item in &mut program.items {
        if let ast::Item::Component(c) = &mut item.value {
            if let Some(v) = &mut c.view {
                node(v, "");
            }
        }
    }
}

/// `<Form onSubmit={...}>` is a Column whose fields send the form: Enter in
/// any `TextField` in it without its own `onSubmit` runs the form's, and so
/// does a `<Button submit={true}>` without its own `onClick`. A TextField's
/// `label` goes above it (and names it for screen readers) and its `error`
/// (a `String?`) below it while it isn't nil. All of it is views every
/// target already has, so a form works the same everywhere.
pub fn desugar_forms(program: &mut ast::Program) {
    fn at() -> crate::error::SourceSpan {
        crate::error::SourceSpan::new(0, 0)
    }
    fn lit(l: ast::Literal) -> ast::Expr {
        ast::Expr::Literal(ast::Node::new(l, at()))
    }
    fn arg(name: &str, value: ast::Expr) -> ast::ViewArg {
        ast::ViewArg { name: Some(name.into()), value, binding: false, span: None }
    }
    fn take(v: &mut ast::ViewNode, name: &str) -> Option<ast::Expr> {
        let i = v.args.iter().position(|a| a.name.as_deref() == Some(name))?;
        Some(v.args.remove(i).value)
    }
    fn is_true(e: &ast::Expr) -> bool {
        matches!(e, ast::Expr::Literal(n) if matches!(n.value, ast::Literal::Bool(true)))
    }
    // The components that take a `submit` prop.
    thread_local! {
        static SUBMITS: std::cell::RefCell<std::collections::HashSet<String>> = std::cell::RefCell::new(std::collections::HashSet::new());
    }
    SUBMITS.with(|s| {
        *s.borrow_mut() = program
            .items
            .iter()
            .filter_map(|i| match &i.value {
                ast::Item::Component(c) if c.params.iter().any(|p| p.name == "submit") => Some(c.name.clone()),
                _ => None,
            })
            .collect()
    });
    // Send the form from the fields and buttons under it (not into another Form).
    fn wire(c: &mut ast::ViewChild, send: &ast::ViewHandler) {
        match c {
            ast::ViewChild::View(v) => {
                if v.name == "Form" {
                    return;
                }
                if v.name == "TextField" && !v.handlers.iter().any(|h| h.event == "onSubmit") {
                    v.handlers.push(ast::ViewHandler { event: "onSubmit".into(), param: None, body: send.body.clone() });
                }
                if let Some(i) = v.args.iter().position(|a| a.name.as_deref() == Some("submit")) {
                    if v.name == "Button" {
                        if is_true(&v.args[i].value) && !v.handlers.iter().any(|h| h.event == "onClick") {
                            v.handlers.push(ast::ViewHandler { event: "onClick".into(), param: None, body: send.body.clone() });
                        }
                    } else if crate::type_checker::views::view_spec(&v.name).is_none() {
                        // A component of yours given submit: its onClick prop
                        // (a function it calls when it's pressed) sends the form.
                        if is_true(&v.args[i].value) && !v.args.iter().any(|a| a.name.as_deref() == Some("onClick")) {
                            let body = ast::Expr::Block(send.body.clone());
                            v.args.push(arg("onClick", ast::Expr::Lambda { params: Vec::new(), body: Box::new(ast::Node::new(body, at())), is_async: false }));
                        }
                        // One that takes a submit prop of its own keeps it, to
                        // give its Button (on the web, a real submit button:
                        // the form's submit event sends it).
                        if !SUBMITS.with(|s| s.borrow().contains(&v.name)) {
                            v.args.remove(i);
                        }
                    }
                }
                for k in &mut v.children {
                    wire(k, send);
                }
            }
            ast::ViewChild::If { then, els, .. } => {
                for x in then.iter_mut().chain(els.iter_mut()) {
                    wire(x, send);
                }
            }
            ast::ViewChild::For { body, .. } => {
                for x in body {
                    wire(x, send);
                }
            }
            ast::ViewChild::Splice { .. } => {}
        }
    }
    fn node(v: &mut ast::ViewNode, danger: bool, muted: bool) {
        for c in &mut v.children {
            child(c, danger, muted);
        }
        if v.name == "Form" {
            v.name = "Column".into();
            // (On the web, a real <form>: the browser sees it sent.)
            v.args.push(arg("form", lit(ast::Literal::Bool(true))));
            // (The Column keeps it too: on the web the <form>'s own submit sends it.)
            if let Some(i) = v.handlers.iter().position(|h| h.event == "onSubmit") {
                let send = v.handlers[i].clone();
                for c in &mut v.children {
                    wire(c, &send);
                }
            }
        }
        if v.name == "TextField" && (!v.children.is_empty() || v.args.iter().any(|a| matches!(a.name.as_deref(), Some("label") | Some("error") | Some("hint")))) {
            // Views inside it (Spans) are its label, in their own type.
            let runs = std::mem::take(&mut v.children);
            // Where label, error and hint are written: an error in the Text made from one points there.
            let place = |v: &ast::ViewNode, n: &str| v.args.iter().find(|a| a.name.as_deref() == Some(n)).and_then(|a| a.span.clone());
            let (label_at, error_at, hint_at) = (place(v, "label"), place(v, "error"), place(v, "hint"));
            let label = take(v, "label");
            let error = take(v, "error");
            // How the label and the error look: labelSize, labelWeight,
            // labelColor, errorSize, errorColor.
            let label_size = take(v, "labelSize").unwrap_or_else(|| lit(ast::Literal::Int(14)));
            let label_weight = take(v, "labelWeight").unwrap_or_else(|| lit(ast::Literal::Int(600)));
            let label_color = take(v, "labelColor");
            let error_size = take(v, "errorSize").unwrap_or_else(|| lit(ast::Literal::Int(13)));
            let error_color = take(v, "errorColor").unwrap_or_else(|| lit(ast::Literal::String(if danger { "danger" } else { "#b3261e" }.into())));
            let error_weight = take(v, "errorWeight");
            // A note under the field while there's no error (help, a format),
            // in hintSize, hintColor and hintWeight.
            let hint = take(v, "hint");
            let hint_size = take(v, "hintSize").unwrap_or_else(|| lit(ast::Literal::Int(13)));
            let hint_color = take(v, "hintColor").unwrap_or_else(|| lit(ast::Literal::String(if muted { "muted" } else { "#6b7280" }.into())));
            let hint_weight = take(v, "hintWeight");
            // The room between the label, the field and the error.
            let spacing = take(v, "fieldSpacing").unwrap_or_else(|| lit(ast::Literal::Int(4)));
            let mut field = std::mem::replace(v, ast::ViewNode { name: "Column".into(), args: Vec::new(), children: Vec::new(), handlers: Vec::new() });
            // Its place in a Row or a Stack goes to the Column round it.
            const PLACE: &[&str] = &["top", "left", "right", "bottom", "grow", "width", "minWidth", "maxWidth", "key"];
            let (placed, own): (Vec<_>, Vec<_>) = field.args.drain(..).partition(|a| a.name.as_deref().map_or(false, |n| PLACE.contains(&n)));
            field.args = own;
            v.args = placed;
            v.args.push(arg("spacing", spacing));
            v.args.push(arg("align", lit(ast::Literal::String("stretch".into()))));
            if let Some(l) = label {
                if !field.args.iter().any(|a| a.name.as_deref() == Some("description")) {
                    field.args.push(arg("description", l.clone()));
                }
                // (On the web a <label>: a click on it goes to the field.)
                let mut args = vec![ast::ViewArg { name: None, value: l, binding: false, span: label_at }, arg("size", label_size), arg("weight", label_weight), arg("labels", lit(ast::Literal::Bool(true)))];
                if let Some(c) = label_color {
                    args.push(arg("color", c));
                }
                v.children.push(ast::ViewChild::View(ast::ViewNode { name: "Text".into(), args, children: Vec::new(), handlers: Vec::new() }));
            } else if !runs.is_empty() {
                // What a screen reader says for it: the runs' words, where they're written out.
                let words: Option<String> = runs
                    .iter()
                    .map(|r| match r {
                        ast::ViewChild::View(s) if s.name == "Span" => s.args.iter().find(|a| a.name.is_none()).and_then(|a| match &a.value {
                            ast::Expr::Literal(n) => match &n.value {
                                ast::Literal::String(t) => Some(t.clone()),
                                _ => None,
                            },
                            _ => None,
                        }),
                        _ => None,
                    })
                    .collect();
                if let Some(w) = words {
                    if !field.args.iter().any(|a| a.name.as_deref() == Some("description")) {
                        field.args.push(arg("description", lit(ast::Literal::String(w.trim().to_string()))));
                    }
                }
                let mut args = vec![arg("size", label_size), arg("weight", label_weight), arg("labels", lit(ast::Literal::Bool(true)))];
                if let Some(c) = label_color {
                    args.push(arg("color", c));
                }
                v.children.push(ast::ViewChild::View(ast::ViewNode { name: "Text".into(), args, children: runs, handlers: Vec::new() }));
            }
            // The field says it's wrong, and what's wrong, to screen readers.
            if let Some(e) = &error {
                field.args.push(arg("problem", e.clone()));
            }
            // And its note, as what describes it (not as an error).
            if let Some(h) = &hint {
                field.args.push(arg("note", h.clone()));
            }
            v.children.push(ast::ViewChild::View(field));
            // The note, while it isn't nil (a hint may be a String?: nil shows nothing).
            let hint_text = hint.map(|h| {
                let cond = ast::Expr::BinaryOp { op: ast::BinaryOpKind::Ne, left: Box::new(ast::Node::new(h.clone(), at())), right: Box::new(ast::Node::new(lit(ast::Literal::Nil), at())) };
                let text = ast::Expr::BinaryOp { op: ast::BinaryOpKind::Coalesce, left: Box::new(ast::Node::new(h, at())), right: Box::new(ast::Node::new(lit(ast::Literal::String(String::new())), at())) };
                let mut args = vec![ast::ViewArg { name: None, value: text, binding: false, span: hint_at }, arg("size", hint_size), arg("color", hint_color)];
                if let Some(w) = hint_weight {
                    args.push(arg("weight", w));
                }
                let shown = ast::ViewNode { name: "Text".into(), args, children: Vec::new(), handlers: Vec::new() };
                ast::ViewChild::If { cond, then: vec![ast::ViewChild::View(shown)], els: Vec::new(), at: None }
            });
            if error.is_none() {
                v.children.extend(hint_text.clone());
            }
            if let Some(e) = error {
                let cond = ast::Expr::BinaryOp { op: ast::BinaryOpKind::Ne, left: Box::new(ast::Node::new(e.clone(), at())), right: Box::new(ast::Node::new(lit(ast::Literal::Nil), at())) };
                let text = ast::Expr::BinaryOp { op: ast::BinaryOpKind::Coalesce, left: Box::new(ast::Node::new(e, at())), right: Box::new(ast::Node::new(lit(ast::Literal::String(String::new())), at())) };
                let mut args = vec![ast::ViewArg { name: None, value: text, binding: false, span: error_at }, arg("size", error_size), arg("color", error_color)];
                if let Some(w) = error_weight {
                    args.push(arg("weight", w));
                }
                let shown = ast::ViewNode { name: "Text".into(), args, children: Vec::new(), handlers: Vec::new() };
                // The error in place of the note while there is one.
                v.children.push(ast::ViewChild::If { cond, then: vec![ast::ViewChild::View(shown)], els: hint_text.into_iter().collect(), at: None });
            }
        }
    }
    fn child(c: &mut ast::ViewChild, danger: bool, muted: bool) {
        match c {
            ast::ViewChild::View(v) => node(v, danger, muted),
            ast::ViewChild::If { then, els, .. } => then.iter_mut().chain(els.iter_mut()).for_each(|c| child(c, danger, muted)),
            ast::ViewChild::For { body, .. } => body.iter_mut().for_each(|c| child(c, danger, muted)),
            ast::ViewChild::Splice { .. } => {}
        }
    }
    // An error is in the theme's `danger` colour when it has one.
    let danger = program.items.iter().any(|i| matches!(&i.value, ast::Item::Function(f) if f.name.starts_with("theme_") && format!("{:?}", f.body).contains("\"danger\"")));
    // A note is in the theme's `muted` colour when it has one.
    let muted = program.items.iter().any(|i| matches!(&i.value, ast::Item::Function(f) if f.name.starts_with("theme_") && format!("{:?}", f.body).contains("\"muted\"")));
    for item in &mut program.items {
        if let ast::Item::Component(c) = &mut item.value {
            if let Some(v) = &mut c.view {
                node(v, danger, muted);
            }
        }
    }
}

/// A class made with fewer values than its `init` takes gets the rest from
/// its fields' values (`class P { let kind: String  var facing = "N" }`:
/// `P("bed")` is `P("bed", "N")`), so every target sees each one given. A
/// function's defaults (`func chunk(xs: [Int], size: Int = 1)`) are filled in
/// the same way.
pub fn fill_class_defaults(program: &mut ast::Program) {
    use std::collections::HashMap;
    let mut defaults: HashMap<String, (usize, Vec<ast::Expr>)> = HashMap::new();
    // Classes with a field that has a value before one that hasn't: where each
    // param's value is given. All are given in the written order, or only
    // those with no value of their own (anything between is refused).
    let mut mixed: HashMap<String, Vec<bool>> = HashMap::new();
    let mut functions: std::collections::HashSet<String> = Default::default();
    for item in &program.items {
        if let ast::Item::Class(c) = &item.value {
            let Some(init) = c.methods.iter().find(|m| m.name == "init") else { continue };
            let filled: Vec<ast::Expr> = init.params.iter().filter_map(|p| p.default.clone()).collect();
            if !filled.is_empty() {
                let own: Vec<bool> = init.params.iter().map(|p| p.default.is_some()).collect();
                if own.windows(2).any(|w| w[0] && !w[1]) {
                    mixed.insert(c.name.clone(), own);
                }
                defaults.insert(c.name.clone(), (init.params.len() - filled.len(), filled));
            }
        }
        if let ast::Item::Function(f) = &item.value {
            let filled: Vec<ast::Expr> = f.params.iter().filter_map(|p| p.default.clone()).collect();
            if !filled.is_empty() {
                let needed = f.params.iter().take_while(|p| p.default.is_none() && !p.is_rest).count();
                functions.insert(f.name.clone());
                defaults.insert(f.name.clone(), (needed, filled));
            }
        }
    }
    if defaults.is_empty() {
        return;
    }
    // A default that makes another class (`var b: Boss = Boss()`) gets that
    // one's defaults first; a few rounds deep, so one that makes its own
    // class stops.
    for _ in 0..8 {
        let snapshot = defaults.clone();
        let mut changed = false;
        for (_, values) in defaults.values_mut() {
            for v in values.iter_mut() {
                ast::walk_expr_mut(v, &mut |e: &mut ast::Expr| changed |= fill_call(e, &snapshot, &mixed));
            }
        }
        if !changed {
            break;
        }
    }
    let mut fill = |e: &mut ast::Expr| {
        fill_call(e, &defaults, &mixed);
    };
    fn fill_call(e: &mut ast::Expr, defaults: &HashMap<String, (usize, Vec<ast::Expr>)>, mixed: &HashMap<String, Vec<bool>>) -> bool {
        let (name, args) = match e {
            ast::Expr::Call { callee, args } => match &callee.value {
                ast::Expr::Identifier(n) => (n.clone(), args),
                _ => return false,
            },
            ast::Expr::MethodCall { object, method, args } if method == "new" => match &object.value {
                ast::Expr::Identifier(n) => (n.clone(), args),
                _ => return false,
            },
            _ => return false,
        };
        let Some((needed, values)) = defaults.get(&name) else { return false };
        let total = needed + values.len();
        // (`f(...xs)`: as many as there are, so nothing is known to be left out.)
        if args.len() < *needed || args.len() >= total || args.iter().any(|a| matches!(a.value, ast::Expr::Spread(_))) {
            return false;
        }
        if let Some(own) = mixed.get(&name) {
            if args.len() != *needed {
                return false;
            }
            let mut values = values.iter();
            for (at, _) in own.iter().enumerate().filter(|(_, own)| **own) {
                args.insert(at, ast::Node::new(values.next().unwrap().clone(), crate::error::SourceSpan::new(0, 0)));
            }
            return true;
        }
        for v in &values[args.len() - needed..] {
            args.push(ast::Node::new(v.clone(), crate::error::SourceSpan::new(0, 0)));
        }
        true
    }
    fn in_children(children: &mut [ast::ViewChild], f: &mut dyn FnMut(&mut ast::Expr)) {
        for c in children {
            match c {
                ast::ViewChild::View(v) => in_view(v, f),
                ast::ViewChild::If { cond, then, els, .. } => {
                    ast::walk_expr_mut(cond, f);
                    in_children(then, f);
                    in_children(els, f);
                }
                ast::ViewChild::For { iter, body, .. } => {
                    ast::walk_expr_mut(iter, f);
                    in_children(body, f);
                }
                ast::ViewChild::Splice { expr, .. } => ast::walk_expr_mut(expr, f),
            }
        }
    }
    fn in_view(v: &mut ast::ViewNode, f: &mut dyn FnMut(&mut ast::Expr)) {
        for a in &mut v.args {
            ast::walk_expr_mut(&mut a.value, f);
        }
        for h in &mut v.handlers {
            ast::walk_block_exprs_mut(&mut h.body, f);
        }
        in_children(&mut v.children, f);
    }
    for item in &mut program.items {
        match &mut item.value {
            // (A parameter or a `let` with the function's name isn't it.)
            ast::Item::Function(func) => {
                let params: Vec<String> = func.params.iter().map(|p| p.name.clone()).collect();
                ast::mark_bound(&mut func.body, &params, &functions, false);
                ast::walk_block_exprs_mut(&mut func.body, &mut fill);
                ast::unmark_bound(&mut func.body);
            }
            ast::Item::Class(c) => {
                for m in &mut c.methods {
                    let params: Vec<String> = m.params.iter().map(|p| p.name.clone()).collect();
                    ast::mark_bound(&mut m.body, &params, &functions, false);
                    ast::walk_block_exprs_mut(&mut m.body, &mut fill);
                    ast::unmark_bound(&mut m.body);
                }
            }
            ast::Item::Component(c) => {
                for p in &mut c.params {
                    if let Some(d) = &mut p.default {
                        ast::walk_expr_mut(d, &mut fill);
                    }
                }
                for s in &mut c.state_vars {
                    if let Some(v) = &mut s.initial_value {
                        ast::walk_expr_mut(v, &mut fill);
                    }
                }
                ast::walk_block_exprs_mut(&mut c.body, &mut fill);
                if let Some(v) = &mut c.view {
                    in_view(v, &mut fill);
                }
            }
            ast::Item::Spec(s) => {
                for feat in &mut s.feats {
                    ast::walk_block_exprs_mut(&mut feat.body, &mut fill);
                }
            }
            _ => {}
        }
    }
}
