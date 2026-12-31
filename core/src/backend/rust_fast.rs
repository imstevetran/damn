//! Typed fast paths for the native backend: a top-level function whose
//! parameters and result are declared `Int`, `Float` or `Bool`, and whose
//! body only does arithmetic, comparisons, local variables, `if`, `while` and
//! calls to other such functions, also gets a plain Rust version on `i64`,
//! `f64` and `bool` (`x_<name>`). Its usual function (`f_<name>`) unwraps the
//! values and calls it, so the rest of the program doesn't change; fast
//! functions call each other directly. The checks stay the same: a whole
//! number that overflows and a division by zero stop the program with the
//! same message.
//!
//! Lists of them (`[Float]`, `[Int]`, `[Bool]`) may be parameters, locals
//! and the result: read, set, asked for their length, walked and pushed to
//! where they are, so a change made through one name shows through every
//! other. A list from the rest of the program may hold something else (a
//! whole number among decimals), so such a function keeps its usual version
//! too (`s_<name>`), and its usual name takes the fast one when the lists fit.
//!
//! A list of such lists (`[[Float]]`) may be a local or the result, not a
//! parameter: each of its rows would have to be looked at on every call.
//!
//! A function that uses anything else is left as it is.

use crate::frontend::ast::*;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum S {
    Int,
    Float,
    Bool,
}

impl S {
    pub fn rust(self) -> &'static str {
        match self {
            S::Int => "i64",
            S::Float => "f64",
            S::Bool => "bool",
        }
    }
    pub fn wrap(self) -> &'static str {
        match self {
            S::Int => "V::Int",
            S::Float => "V::Float",
            S::Bool => "V::Bool",
        }
    }
    fn arg(self) -> &'static str {
        match self {
            S::Int => "arg_int",
            S::Float => "arg_float",
            S::Bool => "arg_bool",
        }
    }
}

pub fn scalar(t: Option<&TypeExpr>) -> Option<S> {
    match t? {
        TypeExpr::Named(n) => match n.as_str() {
            "Int" => Some(S::Int),
            "Float" => Some(S::Float),
            "Bool" => Some(S::Bool),
            _ => None,
        },
        _ => None,
    }
}

/// What a value is in number code.
#[derive(Clone, Copy, PartialEq, Debug)]
enum T {
    N(S),
    /// A list, held by its place in memory (`L`).
    List(S),
    /// A list parameter only read, set and measured, in a function that adds
    /// to no list: its items' place (`At`).
    At(S),
    /// A list of lists made here, each row a `List`.
    Rows(S),
    /// Nothing (a function without a result).
    Nil,
}

impl T {
    fn rust(self) -> String {
        match self {
            T::N(s) => s.rust().into(),
            T::List(_) | T::Rows(_) => "damn_rt::fast::L".into(),
            T::At(s) => format!("damn_rt::fast::At<{}>", s.rust()),
            T::Nil => "()".into(),
        }
    }
    fn is_list(self) -> bool {
        matches!(self, T::List(_) | T::At(_) | T::Rows(_))
    }
}

fn kind(t: Option<&TypeExpr>) -> Option<T> {
    match t? {
        TypeExpr::Array(of) => match &**of {
            TypeExpr::Array(of) => scalar(Some(of)).map(T::Rows),
            of => scalar(Some(of)).map(T::List),
        },
        t => scalar(Some(t)).map(T::N),
    }
}

#[derive(Clone)]
struct Sig {
    params: Vec<T>,
    ret: T,
    /// Neither it nor what it calls adds to a list, so each list it was
    /// given keeps its place while it runs.
    still: bool,
}

type Sigs = HashMap<String, Sig>;

/// A fast function's code, and whether the usual version stays as `s_<name>`.
#[derive(Clone)]
pub struct Fast {
    pub code: String,
    pub keeps_usual: bool,
}

fn ident(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect()
}

fn rust_str(s: &str) -> String {
    format!("{:?}", s)
}

pub fn float_text(f: f64) -> String {
    if f.is_nan() {
        "f64::NAN".into()
    } else if f.is_infinite() {
        if f > 0.0 { "f64::INFINITY".into() } else { "f64::NEG_INFINITY".into() }
    } else {
        format!("{:?}_f64", f)
    }
}

/// The signature of a function that could have a fast path.
fn candidate(f: &Function) -> Option<Sig> {
    if f.is_async
        || f.is_getter
        || f.is_setter
        || f.is_lazy
        || !f.type_params.is_empty()
        || f.schedule_expr.is_some()
        || f.stub_envs.is_some()
        || f.platform != Platform::Common
        || f.name == "main"
        || is_module_main(&f.name)
    {
        return None;
    }
    let mut ps = Vec::new();
    for p in &f.params {
        if p.is_rest || p.refinement.is_some() {
            return None;
        }
        // (Each list a place until a use shows it can't be.)
        ps.push(match kind(p.type_ann.as_ref())? {
            T::List(s) => T::At(s),
            T::Rows(_) => return None,
            t => t,
        });
    }
    let ret = match &f.return_type {
        Some(t) => kind(Some(t))?,
        None if ps.iter().any(|p| p.is_list()) => T::Nil,
        None => return None,
    };
    Some(Sig { params: ps, ret, still: true })
}

/// The fast functions of a program, each with its Rust code (the fast
/// function and its usual function, which replaces the plain one).
pub fn plan(program: &Program) -> HashMap<String, Fast> {
    let mut count: HashMap<&str, usize> = HashMap::new();
    for item in &program.items {
        if let Item::Function(f) = &item.value {
            *count.entry(&f.name).or_default() += 1;
        }
    }
    let mut sigs: Sigs = HashMap::new();
    let mut fns: HashMap<String, &Function> = HashMap::new();
    for item in &program.items {
        if let Item::Function(f) = &item.value {
            if count[f.name.as_str()] != 1 {
                continue;
            }
            if let Some(sig) = candidate(f) {
                sigs.insert(f.name.clone(), sig);
                fns.insert(f.name.clone(), f);
            }
        }
    }
    // A function that calls one which can't be fast can't be either; one that
    // calls one which adds to a list may change its own lists' places; and a
    // list given to one that keeps it is kept: until nothing changes.
    let standard = |module: &str| {
        !program.items.iter().any(|i| match &i.value {
            Item::Import(_, Some(a)) => a == module,
            Item::Function(f) => is_module_main(&f.name) && f.body.statements.iter().any(|s| matches!(&s.value, Stmt::Let(l) if l.value.name == module)),
            _ => false,
        })
    };
    let (math, bits) = (standard("math"), standard("bits"));
    loop {
        let mut code = HashMap::new();
        let mut changed = false;
        let names: Vec<String> = fns.keys().cloned().collect();
        for name in names {
            match emit(fns[&name], &sigs, math, bits) {
                Some((c, sig)) => {
                    if sig.params != sigs[&name].params || sig.still != sigs[&name].still {
                        sigs.insert(name.clone(), sig);
                        changed = true;
                    }
                    code.insert(name, c);
                }
                None => {
                    sigs.remove(&name);
                    fns.remove(&name);
                    changed = true;
                }
            }
        }
        if !changed {
            return code;
        }
    }
}

struct E<'a> {
    sigs: &'a Sigs,
    ret: T,
    scopes: Vec<HashMap<String, (String, T)>>,
    out: String,
    indent: usize,
    loops: usize,
    n: usize,
    /// Whether statements note their line (`__at`).
    lines: bool,
    /// Whether `math` and `bits` are the standard modules here.
    math: bool,
    bits: bool,
    /// List parameters used in a way their place alone doesn't do.
    kept: Vec<String>,
    /// Pushes and calls of functions that push, so far; writes to an item
    /// and other calls, so far.
    adds: usize,
    writes: usize,
}

type Fx<T> = Option<T>;

fn emit(f: &Function, sigs: &Sigs, math: bool, bits: bool) -> Option<(Fast, Sig)> {
    let sig = sigs.get(&f.name)?.clone();
    let (ps, ret) = (&sig.params, sig.ret);
    let mut e = E { sigs, ret, scopes: vec![HashMap::new()], out: String::new(), indent: 1, loops: 0, n: 0, lines: false, math, bits, kept: vec![], adds: 0, writes: 0 };
    let mut params = Vec::new();
    let mut given = Vec::new();
    for (p, t) in f.params.iter().zip(ps) {
        let r = e.declare(&p.name, *t);
        params.push(format!("mut {}: {}", r, t.rust()));
        given.push(r);
    }
    e.line("use damn_rt::fast::*;");
    // An error leaving it notes the line it was on, as in other functions.
    let file = f.body.statements.first().and_then(|s| crate::error::sources::locate(&s.span)).map(|(p, _, _)| super::rust::shown_path(&p));
    e.lines = file.is_some();
    if e.lines {
        e.line("let mut __at: u32 = 0;");
        e.line(&format!("let __r = (|| -> damn_rt::fast::F<{}> {{", ret.rust()));
        e.indent += 1;
    }
    e.tail_block(&f.body)?;
    if let Some(file) = &file {
        e.indent -= 1;
        e.line("})();");
        e.line(&format!("damn_rt::value::traced(__r, {}, {}, __at)", rust_str(&f.name), rust_str(file)));
    }
    let next = Sig {
        params: ps
            .iter()
            .zip(&f.params)
            .map(|(t, p)| match t {
                T::At(s) if e.adds > 0 || e.kept.contains(&p.name) => T::List(*s),
                t => *t,
            })
            .collect(),
        ret,
        still: sig.still && e.adds == 0,
    };
    let n = ident(&f.name);
    let lists = ret == T::Nil || ret.is_list() || ps.iter().any(|t| t.is_list());
    let fast = format!(
        "/// `{name}` on plain {ret} values (a typed fast path).\n#[allow(unused_mut, unused_parens, unused_assignments, unreachable_code)]\nfn x_{n}({params}) -> damn_rt::fast::F<{ret}> {{\n{body}}}\n\n",
        name = f.name,
        params = params.join(", "),
        ret = ret.rust(),
        body = e.out,
    );
    let wrapper_params: Vec<String> = f.params.iter().map(|p| format!("l_{}: V", ident(&p.name))).collect();
    let wrapper_params = wrapper_params.join(", ");
    if !lists {
        let args: Vec<String> = f
            .params
            .iter()
            .zip(ps)
            .map(|(p, t)| {
                let T::N(s) = t else { unreachable!() };
                format!("{}(l_{}, {}, {})?", s.arg(), ident(&p.name), rust_str(&f.name), rust_str(&p.name))
            })
            .collect();
        let T::N(r) = ret else { unreachable!() };
        let code = format!("{fast}fn f_{n}({wrapper_params}) -> R {{\n    use damn_rt::fast::*;\n    Ok({}(x_{n}({})?))\n}}\n\n", r.wrap(), args.join(", "));
        return Some((Fast { code, keeps_usual: false }, next));
    }
    // Lists: the fast one when each argument is what it says, else the usual one.
    let (mut takes, mut names, mut still, mut args) = (vec![], vec![], vec![], vec![]);
    for (i, (p, t)) in f.params.iter().zip(ps).enumerate() {
        let l = format!("l_{}", ident(&p.name));
        names.push(format!("Some(a{})", i));
        match t {
            T::N(s) => {
                takes.push(format!("{}(&{})", s.arg().replace("arg_", "try_"), l));
                args.push(format!("a{}", i));
            }
            T::List(s) | T::At(s) => {
                takes.push(format!("take::<{}>(&{})", s.rust(), l));
                still.push(format!("still::<{}>(&a{})", s.rust(), i));
                args.push(if matches!(t, T::At(_)) { format!("at::<{}>(&a{})", s.rust(), i) } else { format!("a{}", i) });
            }
            T::Rows(_) | T::Nil => return None,
        }
    }
    let call = format!("x_{}({})?", n, args.join(", "));
    let gives = match ret {
        T::N(s) => format!("Ok({}({}))", s.wrap(), call),
        T::List(_) | T::Rows(_) => format!("Ok(V::List({}))", call),
        T::Nil => format!("{{ {}; Ok(V::Nil) }}", call),
        T::At(_) => return None,
    };
    let still = if still.is_empty() { "true".to_string() } else { still.join(" && ") };
    let comma = if names.len() == 1 { "," } else { "" };
    let usual_args: Vec<String> = f.params.iter().map(|p| format!("l_{}", ident(&p.name))).collect();
    let code = format!(
        "{fast}fn f_{n}({wrapper_params}) -> R {{\n    {{\n        use damn_rt::fast::*;\n        if let ({names}{comma}) = ({takes}{comma}) {{\n            if {still} {{\n                return {gives};\n            }}\n        }}\n    }}\n    s_{n}({usual})\n}}\n\n",
        names = names.join(", "),
        takes = takes.join(", "),
        usual = usual_args.join(", "),
    );
    Some((Fast { code, keeps_usual: true }, next))
}

impl<'a> E<'a> {
    fn line(&mut self, t: &str) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
        self.out.push_str(t);
        self.out.push('\n');
    }

    fn declare(&mut self, name: &str, s: T) -> String {
        self.n += 1;
        let r = format!("l_{}_{}", ident(name), self.n);
        self.scopes.last_mut().unwrap().insert(name.to_string(), (r.clone(), s));
        r
    }

    fn local(&self, name: &str) -> Option<(String, T)> {
        self.scopes.iter().rev().find_map(|s| s.get(name).cloned())
    }

    /// `__at = N;` before a statement, for an error's places.
    fn at(&mut self, s: &Node<Stmt>) {
        if self.lines {
            if let Some((_, line, _)) = crate::error::sources::locate(&s.span) {
                self.line(&format!("__at = {};", line));
            }
        }
    }

    fn block(&mut self, b: &Block) -> Fx<()> {
        self.scopes.push(HashMap::new());
        for s in &b.statements {
            self.at(s);
            self.stmt(&s.value)?;
        }
        self.scopes.pop();
        Some(())
    }

    /// A block whose every path gives the function's result.
    fn tail_block(&mut self, b: &Block) -> Fx<()> {
        // A function without a result: its statements, and nothing.
        if self.ret == T::Nil {
            for s in &b.statements {
                if !gives_nothing(&s.value) {
                    return None;
                }
            }
            self.block(b)?;
            self.line("Ok(())");
            return Some(());
        }
        let (last, rest) = b.statements.split_last()?;
        self.scopes.push(HashMap::new());
        for s in rest {
            self.at(s);
            self.stmt(&s.value)?;
        }
        self.at(last);
        match &last.value {
            Stmt::Expr(e) => {
                let v = self.value(&e.value, self.ret)?;
                self.line(&format!("return Ok({});", v));
            }
            Stmt::Return(Some(_)) => self.stmt(&last.value)?,
            Stmt::If(i) => {
                let i = &i.value;
                let else_block = i.else_block.as_ref()?;
                let c = self.value(&i.condition.value, T::N(S::Bool))?;
                self.line(&format!("if {} {{", c));
                self.indent += 1;
                self.tail_block(&i.then_block)?;
                self.indent -= 1;
                self.line("} else {");
                self.indent += 1;
                self.tail_block(else_block)?;
                self.indent -= 1;
                self.line("}");
            }
            _ => return None,
        }
        self.scopes.pop();
        Some(())
    }

    fn stmt(&mut self, s: &Stmt) -> Fx<()> {
        match s {
            Stmt::Let(l) => {
                let l = &l.value;
                let v = l.value.as_ref()?;
                let (t, code) = match &l.type_ann {
                    Some(ann) => {
                        let t = kind(Some(ann))?;
                        (t, self.value(v, t)?)
                    }
                    None => self.expr(v)?,
                };
                if t == T::Nil {
                    return None;
                }
                let r = self.declare(&l.name, t);
                self.line(&format!("let mut {}: {} = {};", r, t.rust(), code));
            }
            Stmt::Assign(a) => {
                let a = &a.value;
                match &a.target.value {
                    Expr::Identifier(name) => {
                        let (r, t) = self.local(name)?;
                        let v = self.value(&a.value.value, t)?;
                        // (Another list under the name: a loop over it goes on with the first.)
                        self.writes += t.is_list() as usize;
                        self.line(&format!("{} = {};", r, v));
                    }
                    // The value, then the position, then the list, as elsewhere.
                    Expr::Index { target, index } => {
                        let (r, t) = match &target.value {
                            Expr::Identifier(name) => self.local(name)?,
                            // `rows[i][k] = x`: the row last, as it's read elsewhere.
                            _ => {
                                let (Expr::Index { .. }, Some(of)) = (&target.value, self.rows_in(&target.value)) else { return None };
                                let v = self.value(&a.value.value, T::N(of))?;
                                let i = self.value(&index.value, T::N(S::Int))?;
                                let (_, row) = self.expr(&target.value)?;
                                self.writes += 1;
                                self.line(&format!("{{ let __v = {}; let __i = {}; let __r = {}; lset::<{}>(&__r, __i, __v)?; }}", v, i, row, of.rust()));
                                return Some(());
                            }
                        };
                        if let T::Rows(of) = t {
                            let v = self.value(&a.value.value, T::List(of))?;
                            let i = self.value(&index.value, T::N(S::Int))?;
                            self.writes += 1;
                            self.line(&format!("{{ let __v = {}; let __i = {}; set_row(&{}, __i, __v)?; }}", v, i, r));
                            return Some(());
                        }
                        let (T::List(of) | T::At(of)) = t else { return None };
                        let v = self.value(&a.value.value, T::N(of))?;
                        let i = self.value(&index.value, T::N(S::Int))?;
                        self.writes += 1;
                        self.line(&match t {
                            T::At(_) => format!("{{ let __v = {}; let __i = {}; {}.set(__i, __v)?; }}", v, i, r),
                            _ => format!("{{ let __v = {}; let __i = {}; lset::<{}>(&{}, __i, __v)?; }}", v, i, of.rust(), r),
                        });
                    }
                    _ => return None,
                }
            }
            Stmt::Return(None) if self.ret == T::Nil => self.line("return Ok(());"),
            Stmt::Return(Some(_)) if self.ret == T::Nil => return None,
            Stmt::For(f) => self.each(&f.value)?,
            Stmt::Return(Some(e)) => {
                let v = self.value(&e.value, self.ret)?;
                self.line(&format!("return Ok({});", v));
            }
            Stmt::If(i) => {
                let i = &i.value;
                let c = self.value(&i.condition.value, T::N(S::Bool))?;
                self.line(&format!("if {} {{", c));
                self.indent += 1;
                self.block(&i.then_block)?;
                self.indent -= 1;
                if let Some(e) = &i.else_block {
                    self.line("} else {");
                    self.indent += 1;
                    self.block(e)?;
                    self.indent -= 1;
                }
                self.line("}");
            }
            Stmt::While(w) => {
                let w = &w.value;
                let c = self.value(&w.condition.value, T::N(S::Bool))?;
                self.line(&format!("while {} {{", c));
                self.indent += 1;
                self.loops += 1;
                self.block(&w.body)?;
                self.loops -= 1;
                self.indent -= 1;
                self.line("}");
            }
            Stmt::Break(_) if self.loops > 0 => self.line("break;"),
            Stmt::Continue(_) if self.loops > 0 => self.line("continue;"),
            Stmt::Expr(e) => {
                let (t, code) = self.expr(&e.value)?;
                if self.ret == T::Nil && t != T::Nil {
                    return None;
                }
                self.line(&format!("let _ = {};", code));
            }
            _ => return None,
        }
        Some(())
    }

    /// `for i in a..b` and `for x in xs`.
    fn each(&mut self, f: &For) -> Fx<()> {
        self.scopes.push(HashMap::new());
        match (&f.iterable.value, f.variables.as_slice()) {
            (Expr::Range { start, end, inclusive }, [v]) => {
                let a = self.value(&start.value, T::N(S::Int))?;
                let b = self.value(&end.value, T::N(S::Int))?;
                let r = self.declare(v, T::N(S::Int));
                let b = if *inclusive { format!("({}).saturating_add(1)", b) } else { b };
                self.line(&format!("for {} in ({})..({}) {{", r, a, b));
                self.body(&f.body)?;
            }
            (xs, [v]) => {
                let place = match xs {
                    Expr::Identifier(n) => self.local(n),
                    _ => None,
                };
                let (t, code) = match place {
                    Some((r, t)) => (t, r),
                    None => self.expr(xs)?,
                };
                let of = match t {
                    T::List(of) | T::At(of) => of,
                    T::Rows(of) => {
                        let x = self.declare(v, T::List(of));
                        self.line(&format!("for mut {} in rows(&{}) {{", x, code));
                        self.body(&f.body)?;
                        self.scopes.pop();
                        return Some(());
                    }
                    _ => return None,
                };
                let x = self.declare(v, T::N(of));
                // A loop goes over the items there when it starts. Where its
                // body changes no list, those are the list's own.
                let (adds, writes, from) = (self.adds, self.writes, self.out.len());
                self.body(&f.body)?;
                let body = self.out.split_off(from);
                let k = format!("__k{}", self.n);
                if self.adds == adds && self.writes == writes && matches!(xs, Expr::Identifier(_)) {
                    let (n, get) = match t {
                        T::At(_) => (format!("{}.len()", code), format!("{}.get({})?", code, k)),
                        _ => (format!("llen::<{}>(&{})", of.rust(), code), format!("lget::<{}>(&{}, {})?", of.rust(), code, k)),
                    };
                    self.line(&format!("for {k} in 0..{n} {{ let mut {x}: {} = {get};", of.rust()));
                } else {
                    let items = match t {
                        T::At(_) => format!("{}.items()", code),
                        _ => format!("litems::<{}>(&{})", of.rust(), code),
                    };
                    self.line(&format!("for mut {x} in {items} {{"));
                }
                self.out.push_str(&body);
            }
            _ => return None,
        }
        self.scopes.pop();
        Some(())
    }

    /// A loop's body, up to its closing brace.
    fn body(&mut self, b: &Block) -> Fx<()> {
        self.indent += 1;
        self.loops += 1;
        self.block(b)?;
        self.loops -= 1;
        self.indent -= 1;
        self.line("}");
        Some(())
    }

    /// The kind of the rows' items, where `e` is `rows[i]`.
    fn rows_in(&self, e: &Expr) -> Option<S> {
        let Expr::Index { target, .. } = e else { return None };
        let Expr::Identifier(n) = &target.value else { return None };
        match self.local(n)?.1 {
            T::Rows(of) => Some(of),
            _ => None,
        }
    }

    /// A list literal's rows, each a list of `S`s.
    fn literal_rows(&mut self, items: &[Node<Expr>], of: S) -> Fx<String> {
        let mut out = Vec::new();
        for x in items {
            out.push(self.value(&x.value, T::List(of))?);
        }
        Some(format!("new_rows(vec![{}])", out.join(", ")))
    }

    /// A list literal's items, each an `S`.
    fn literal_list(&mut self, items: &[Node<Expr>], of: S) -> Fx<String> {
        let mut out = Vec::new();
        for x in items {
            let (t, code) = self.expr(&x.value)?;
            out.push(match (t, of) {
                (T::N(a), b) if a == b => code,
                (T::N(S::Int), S::Float) => format!("({} as f64)", code),
                _ => return None,
            });
        }
        Some(format!("new_list::<{}>(vec![{}])", of.rust(), out.join(", ")))
    }

    /// `e` as a value of type `want` (the checker allows no other).
    fn value(&mut self, e: &Expr, want: T) -> Fx<String> {
        match (e, want) {
            (Expr::Array(items), T::List(of)) => return self.literal_list(items, of),
            (Expr::Array(items), T::Rows(of)) => return self.literal_rows(items, of),
            (Expr::Array(items), T::At(of)) => return self.literal_list(items, of).map(|l| format!("at::<{}>(&{})", of.rust(), l)),
            (Expr::Identifier(n), T::At(of)) => {
                let (r, t) = self.local(n)?;
                return match t {
                    T::At(s) if s == of => Some(r),
                    T::List(s) if s == of => Some(format!("at::<{}>(&{})", of.rust(), r)),
                    _ => None,
                };
            }
            (_, T::At(of)) => {
                let (t, code) = self.expr(e)?;
                return (t == T::List(of)).then(|| format!("at::<{}>(&{})", of.rust(), code));
            }
            _ => {}
        }
        let (t, code) = self.expr(e)?;
        if t == want { Some(code) } else { None }
    }

    fn expr(&mut self, e: &Expr) -> Fx<(T, String)> {
        let (t, code) = match e {
            Expr::Identifier(name) => {
                let (r, t) = self.local(name)?;
                match t {
                    // The list itself, for another name or to give back.
                    T::At(s) => {
                        self.kept.push(name.clone());
                        return Some((T::List(s), format!("{}.clone()", r)));
                    }
                    T::List(_) | T::Rows(_) => return Some((t, format!("{}.clone()", r))),
                    t => return Some((t, r)),
                }
            }
            Expr::Array(items) if !items.is_empty() => {
                let mut of = None;
                for x in items {
                    // (Looked at for its kind; the code comes from `literal_list`.)
                    let (kept, adds, writes) = (self.kept.len(), self.adds, self.writes);
                    let (t, _) = self.expr(&x.value)?;
                    self.kept.truncate(kept);
                    (self.adds, self.writes) = (adds, writes);
                    let T::N(t) = t else { return None };
                    of = Some(match of {
                        None => t,
                        Some(o) if o == t => t,
                        Some(S::Int | S::Float) if t != S::Bool => S::Float,
                        _ => return None,
                    });
                }
                let of = of?;
                return Some((T::List(of), self.literal_list(items, of)?));
            }
            Expr::Index { target, index } if self.rows_in(e).is_some() => {
                let of = self.rows_in(e)?;
                let Expr::Identifier(n) = &target.value else { return None };
                let (r, _) = self.local(n)?;
                let i = self.value(&index.value, T::N(S::Int))?;
                return Some((T::List(of), format!("row(&{}, {})?.clone()", r, i)));
            }
            Expr::IfThenElse { condition, then_expr, else_expr } => {
                let c = self.value(&condition.value, T::N(S::Bool))?;
                let (t, a) = self.expr(&then_expr.value)?;
                let (u, b) = self.expr(&else_expr.as_ref()?.value)?;
                if t != u || t == T::Nil {
                    return None;
                }
                return Some((t, format!("(if {} {{ {} }} else {{ {} }})", c, a, b)));
            }
            Expr::Call { callee, args } => {
                let Expr::Identifier(name) = &callee.value else { return None };
                if self.local(name).is_some() {
                    return None;
                }
                if let Some(f) = name.strip_prefix("__math_") {
                    let (s, code) = self.math(f, args)?;
                    return Some((T::N(s), code));
                }
                return self.call(name, args);
            }
            Expr::MethodCall { object, method, args } if method == "repeat" => {
                let (t, l) = self.expr(&object.value)?;
                let (T::List(_), [n]) = (t, args.as_slice()) else { return None };
                let n = self.value(&n.value, T::N(S::Int))?;
                return Some((t, format!("{{ let __l = {}; lrepeat(&__l, {}) }}", l, n)));
            }
            Expr::MethodCall { object, method, args } if method == "push" => {
                let [x] = args.as_slice() else { return None };
                let Expr::Identifier(name) = &object.value else {
                    let of = self.rows_in(&object.value)?;
                    let (_, row) = self.expr(&object.value)?;
                    let v = self.value(&x.value, T::N(of))?;
                    self.adds += 1;
                    return Some((T::Nil, format!("{{ let __r = {}; let __v = {}; lpush::<{}>(&__r, __v)? }}", row, v, of.rust())));
                };
                let (r, t) = self.local(name)?;
                if let T::Rows(of) = t {
                    let v = self.value(&x.value, T::List(of))?;
                    self.adds += 1;
                    return Some((T::Nil, format!("{{ let __v = {}; push_row(&{}, __v) }}", v, r)));
                }
                let (T::List(of) | T::At(of)) = t else { return None };
                let v = self.value(&x.value, T::N(of))?;
                self.adds += 1;
                return Some((T::Nil, format!("{{ let __v = {}; lpush::<{}>(&{}, __v)? }}", v, of.rust(), r)));
            }
            _ => {
                let (s, code) = self.number(e)?;
                (T::N(s), code)
            }
        };
        Some((t, code))
    }

    /// A call of another fast function.
    fn call(&mut self, name: &str, args: &[Node<Expr>]) -> Fx<(T, String)> {
        let sig = self.sigs.get(name)?.clone();
        if sig.params.len() != args.len() {
            return None;
        }
        let adds = self.adds;
        let mut vs = Vec::new();
        for (a, p) in args.iter().zip(&sig.params) {
            vs.push(self.value(&a.value, *p)?);
        }
        let lists = sig.params.iter().any(|p| p.is_list());
        if lists {
            self.writes += 1;
        }
        let code = if self.adds > adds && sig.params.iter().any(|p| matches!(p, T::At(_))) {
            // An argument adds to a list, which may move its items: the
            // places are taken once every argument is ready.
            let mut lets = String::new();
            let mut late = Vec::new();
            for (i, ((v, p), a)) in vs.iter().zip(&sig.params).zip(args).enumerate() {
                match (p, &a.value) {
                    (T::At(_), Expr::Identifier(_)) => late.push(v.clone()),
                    (T::At(of), _) => {
                        let l = v.strip_prefix(&format!("at::<{}>(&", of.rust()))?.strip_suffix(')')?;
                        lets.push_str(&format!("let __a{} = {}; ", i, l));
                        late.push(format!("at::<{}>(&__a{})", of.rust(), i));
                    }
                    _ => {
                        lets.push_str(&format!("let __a{} = {}; ", i, v));
                        late.push(format!("__a{}", i));
                    }
                }
            }
            format!("{{ {}x_{}({})? }}", lets, ident(name), late.join(", "))
        } else {
            format!("x_{}({})?", ident(name), vs.join(", "))
        };
        if !sig.still {
            self.adds += 1;
        }
        Some((sig.ret, code))
    }

    /// `math.sqrt(x)` and the others that give the same number however they're called.
    fn math(&mut self, f: &str, args: &[Node<Expr>]) -> Fx<(S, String)> {
        if !self.math {
            return None;
        }
        let mut xs = Vec::new();
        let mut decimals = true;
        // The same numbers as they are, while they're all whole.
        let mut whole = Vec::new();
        for a in args {
            xs.push(match self.expr(&a.value)? {
                (T::N(S::Float), x) => x,
                (T::N(S::Int), x) => {
                    decimals = false;
                    whole.push(x.clone());
                    format!("({} as f64)", x)
                }
                _ => return None,
            });
        }
        // `abs`, `min` and `max` of whole numbers are whole.
        if whole.len() == xs.len() {
            match (f, whole.as_slice()) {
                ("abs", [x]) => return Some((S::Int, format!("iabs({})?", x))),
                ("min", [x, y]) => return Some((S::Int, format!("({}).min({})", x, y))),
                ("max", [x, y]) => return Some((S::Int, format!("({}).max({})", x, y))),
                _ => {}
            }
        }
        Some(match (f, xs.as_slice()) {
            ("sqrt" | "sin" | "cos" | "tan" | "atan" | "asin" | "acos" | "exp" | "log10" | "log2", [x]) => (S::Float, format!("{}.{}()", x, f)),
            ("log", [x]) => (S::Float, format!("{}.ln()", x)),
            ("abs", [x]) if decimals => (S::Float, format!("{}.abs()", x)),
            ("min", [x, y]) if decimals => (S::Float, format!("fmin({}, {})", x, y)),
            ("max", [x, y]) if decimals => (S::Float, format!("fmax({}, {})", x, y)),
            ("floor" | "ceil" | "round", [x]) => (S::Int, format!("({}.{}() as i64)", x, f)),
            ("atan2" | "hypot", [x, y]) => (S::Float, format!("{}.{}({})", x, f, y)),
            ("pow", [x, y]) => (S::Float, format!("{}.powf({})", x, y)),
            _ => return None,
        })
    }

    /// `bits.and(a, b)` and the others, as `modules.rs` does them.
    fn bits(&mut self, f: &str, args: &[Node<Expr>]) -> Fx<(S, String)> {
        let mut xs = Vec::new();
        for a in args {
            xs.push(self.value(&a.value, T::N(S::Int))?);
        }
        let known = |k: usize| matches!(&args[k].value, Expr::Literal(l) if matches!(l.value, Literal::Int(0..=63)));
        let code = match (f, xs.as_slice()) {
            ("and", [a, b]) => format!("({} & {})", a, b),
            ("or", [a, b]) => format!("({} | {})", a, b),
            ("xor", [a, b]) => format!("({} ^ {})", a, b),
            ("not", [a]) => format!("(!{})", a),
            ("shiftLeft", [a, n]) if known(1) => format!("({} << {})", a, n),
            ("shiftRight", [a, n]) if known(1) => format!("({} >> {})", a, n),
            ("shiftLeft", [a, n]) => format!("shl({}, {})?", a, n),
            ("shiftRight", [a, n]) => format!("shr({}, {})?", a, n),
            ("signed", [a, n]) => format!("signed({}, {})?", a, n),
            _ => return None,
        };
        Some((S::Int, code))
    }

    /// An item, or the length, of a list.
    fn number(&mut self, e: &Expr) -> Fx<(S, String)> {
        let length = match e {
            Expr::MemberAccess { target, field } if field == "length" => Some(&target.value),
            Expr::MethodCall { object, method, args } if method == "length" && args.is_empty() => Some(&object.value),
            _ => None,
        };
        let (list, index) = match (length, e) {
            (Some(l), _) => (l, None),
            (None, Expr::Index { target, index }) => (&target.value, Some(&index.value)),
            _ => return self.scalar(e),
        };
        // `rows[i][k]`: the row read where it is, unless finding k changes a list.
        if let (Some(of), Some(k), Expr::Index { target, index: i }) = (self.rows_in(list), index, list) {
            let Expr::Identifier(n) = &target.value else { return None };
            let (r, _) = self.local(n)?;
            let i = self.value(&i.value, T::N(S::Int))?;
            let (adds, writes) = (self.adds, self.writes);
            let k = self.value(k, T::N(S::Int))?;
            let own = if self.adds == adds && self.writes == writes { "" } else { ".clone()" };
            let by = if own.is_empty() { "" } else { "&" };
            return Some((of, format!("{{ let __r = row(&{}, {})?{}; lget::<{}>({}__r, {})? }}", r, i, own, of.rust(), by, k)));
        }
        let (t, r) = match list {
            Expr::Identifier(n) => {
                let (r, t) = self.local(n)?;
                (t, r)
            }
            other => self.expr(other)?,
        };
        if let (T::Rows(_), None) = (t, index) {
            return Some((S::Int, format!("({}.len() as i64)", r)));
        }
        let (T::List(of) | T::At(of)) = t else { return None };
        let at = matches!(t, T::At(_));
        Some(match index {
            None if at => (S::Int, format!("{}.len()", r)),
            None => (S::Int, format!("llen::<{}>(&{})", of.rust(), r)),
            Some(i) => {
                let i = self.value(i, T::N(S::Int))?;
                (of, if at { format!("{}.get({})?", r, i) } else { format!("lget::<{}>(&{}, {})?", of.rust(), r, i) })
            }
        })
    }

    /// `e`, a number or a boolean.
    fn plain(&mut self, e: &Expr) -> Fx<(S, String)> {
        match self.expr(e)? {
            (T::N(s), code) => Some((s, code)),
            _ => None,
        }
    }

    /// `if c { a } else { b }` as a value. (Of two kinds, the usual code: it
    /// gives each as it is, a whole number or a decimal.)
    fn choice(&mut self, c: &Expr, then: impl FnOnce(&mut Self) -> Fx<(S, String)>, other: impl FnOnce(&mut Self) -> Fx<(S, String)>) -> Fx<(S, String)> {
        let c = self.value(c, T::N(S::Bool))?;
        let (t, a) = then(self)?;
        let (o, b) = other(self)?;
        (t == o).then(|| (t, format!("(if {} {{ {} }} else {{ {} }})", c, a, b)))
    }

    /// A block's value: its last expression's, after its other statements.
    fn block_value(&mut self, b: &Block) -> Fx<(S, String)> {
        let (last, rest) = b.statements.split_last()?;
        self.scopes.push(HashMap::new());
        let saved = std::mem::take(&mut self.out);
        let mut go = || -> Fx<(S, String)> {
            for s in rest {
                self.at(s);
                self.stmt(&s.value)?;
            }
            self.at(last);
            match &last.value {
                Stmt::Expr(e) => self.plain(&e.value),
                Stmt::If(i) => {
                    let i = &i.value;
                    let other = i.else_block.as_ref()?;
                    self.choice(&i.condition.value, |e| e.block_value(&i.then_block), |e| e.block_value(other))
                }
                _ => None,
            }
        };
        let got = go();
        let before = std::mem::replace(&mut self.out, saved);
        self.scopes.pop();
        let (t, v) = got?;
        Some((t, if before.is_empty() { v } else { format!("{{\n{}{} }}", before, v) }))
    }

    fn scalar(&mut self, e: &Expr) -> Fx<(S, String)> {
        Some(match e {
            Expr::Block(b) => self.block_value(b)?,
            Expr::Literal(l) => match &l.value {
                Literal::Int(n) => (S::Int, format!("{}_i64", n)),
                Literal::Float(f) => (S::Float, float_text(*f)),
                Literal::Bool(b) => (S::Bool, b.to_string()),
                _ => return None,
            },
            Expr::UnaryOp { op, operand } => {
                let (t, a) = self.plain(&operand.value)?;
                match (op, t) {
                    (UnaryOpKind::Neg, S::Int) => (S::Int, format!("ineg({})?", a)),
                    (UnaryOpKind::Neg, S::Float) => (S::Float, format!("(-{})", a)),
                    (UnaryOpKind::Not, S::Bool) => (S::Bool, format!("(!{})", a)),
                    _ => return None,
                }
            }
            Expr::BinaryOp { op, left, right } => self.binary(*op, &left.value, &right.value)?,
            // Methods on numbers, as `value.rs` does them.
            Expr::MethodCall { object, method, args } => {
                if matches!(&object.value, Expr::Identifier(m) if m == "math") && self.local("math").is_none() {
                    return self.math(method, args);
                }
                if self.bits && matches!(&object.value, Expr::Identifier(m) if m == "bits") && self.local("bits").is_none() {
                    return self.bits(method, args);
                }
                let (t, x) = self.plain(&object.value)?;
                let one = |e: &mut Self| -> Fx<String> {
                    match args.as_slice() {
                        [a] => e.value(&a.value, T::N(t)),
                        _ => None,
                    }
                };
                if !matches!(method.as_str(), "min" | "max") && !args.is_empty() {
                    return None;
                }
                match (t, method.as_str()) {
                    (S::Int, "toFloat") => (S::Float, format!("({} as f64)", x)),
                    (S::Int, "abs") => (S::Int, format!("iabs({})?", x)),
                    (S::Int, "min") => (S::Int, format!("{}.min({})", x, one(self)?)),
                    (S::Int, "max") => (S::Int, format!("{}.max({})", x, one(self)?)),
                    (S::Float, "abs") => (S::Float, format!("{}.abs()", x)),
                    (S::Float, "toInt") => (S::Int, format!("whole({}.trunc())?", x)),
                    (S::Float, "round") => (S::Int, format!("whole({}.round())?", x)),
                    (S::Float, "floor") => (S::Int, format!("whole({}.floor())?", x)),
                    (S::Float, "ceil") => (S::Int, format!("whole({}.ceil())?", x)),
                    (S::Float, "isNaN") => (S::Bool, format!("{}.is_nan()", x)),
                    (S::Float, "min") => (S::Float, format!("fmin({}, {})", x, one(self)?)),
                    (S::Float, "max") => (S::Float, format!("fmax({}, {})", x, one(self)?)),
                    _ => return None,
                }
            }
            _ => return None,
        })
    }

    fn binary(&mut self, op: BinaryOpKind, l: &Expr, r: &Expr) -> Fx<(S, String)> {
        use BinaryOpKind::*;
        let (lt, a) = self.plain(l)?;
        let (rt, b) = self.plain(r)?;
        if matches!(op, And | Or) {
            if lt != S::Bool || rt != S::Bool {
                return None;
            }
            let o = if op == And { "&&" } else { "||" };
            return Some((S::Bool, format!("({} {} {})", a, o, b)));
        }
        if lt == S::Bool || rt == S::Bool {
            return match op {
                Eq | Ne if lt == rt => Some((S::Bool, format!("({} {} {})", a, if op == Eq { "==" } else { "!=" }, b))),
                _ => None,
            };
        }
        // A whole number and a decimal: the whole number widens.
        let (t, a, b) = match (lt, rt) {
            (S::Int, S::Int) => (S::Int, a, b),
            (S::Float, S::Float) => (S::Float, a, b),
            (S::Int, S::Float) => (S::Float, format!("({} as f64)", a), b),
            (S::Float, S::Int) => (S::Float, a, format!("({} as f64)", b)),
            _ => return None,
        };
        Some(match (t, op) {
            (S::Int, Add) => (S::Int, format!("iadd({}, {})?", a, b)),
            (S::Int, Sub) => (S::Int, format!("isub({}, {})?", a, b)),
            (S::Int, Mul) => (S::Int, format!("imul({}, {})?", a, b)),
            (S::Int, Div) => (S::Int, format!("idiv({}, {})?", a, b)),
            (S::Int, Mod) => (S::Int, format!("irem({}, {})?", a, b)),
            (S::Float, Add) => (S::Float, format!("({} + {})", a, b)),
            (S::Float, Sub) => (S::Float, format!("({} - {})", a, b)),
            (S::Float, Mul) => (S::Float, format!("({} * {})", a, b)),
            (S::Float, Div) => (S::Float, format!("({} / {})", a, b)),
            (S::Float, Mod) => (S::Float, format!("({} % {})", a, b)),
            (S::Int, Eq) | (S::Float, Eq) => (S::Bool, format!("({} == {})", a, b)),
            (S::Int, Ne) | (S::Float, Ne) => (S::Bool, format!("({} != {})", a, b)),
            (S::Int, Lt) => (S::Bool, format!("({} < {})", a, b)),
            (S::Int, Gt) => (S::Bool, format!("({} > {})", a, b)),
            (S::Int, Le) => (S::Bool, format!("({} <= {})", a, b)),
            (S::Int, Ge) => (S::Bool, format!("({} >= {})", a, b)),
            // Decimals compare as IEEE says (false with NaN), like the values.
            (S::Float, Lt) => (S::Bool, format!("({} < {})", a, b)),
            (S::Float, Gt) => (S::Bool, format!("({} > {})", a, b)),
            (S::Float, Le) => (S::Bool, format!("({} <= {})", a, b)),
            (S::Float, Ge) => (S::Bool, format!("({} >= {})", a, b)),
            _ => return None,
        })
    }
}

/// Whether a statement, last in a function without a declared result, gives
/// nothing for sure (a function's last expression is what it gives).
fn gives_nothing(s: &Stmt) -> bool {
    match s {
        // (`stmt` refuses a value given: `value_free`.)
        Stmt::If(i) => i.value.then_block.statements.iter().chain(i.value.else_block.iter().flat_map(|b| &b.statements)).all(|s| gives_nothing(&s.value)),
        Stmt::Expr(e) => matches!(&e.value, Expr::MethodCall { method, .. } if method == "push") || matches!(&e.value, Expr::Call { .. }),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fast(src: &str) -> Vec<String> {
        let program = crate::frontend::parser::Parser::new(src).parse_program().unwrap();
        let mut names: Vec<String> = plan(&program).into_keys().collect();
        names.sort();
        names
    }

    #[test]
    fn only_number_functions_get_a_fast_path() {
        let src = "
func fib(n: Int) -> Int { if n < 2 { return n } return fib(n - 1) + fib(n - 2) }
func area(w: Float, h: Float) -> Float { w * h }
func big(x: Int) -> Bool { x > 10 && area(1.0, 2.0) > 1.0 }
func untyped(x) -> Int { x }
func shows(x: Int) -> Int { print(x)  x }
func callsShows(x: Int) -> Int { shows(x) + 1 }
func text(x: Int) -> String { \"a\" }
func maybe(x: Int) -> Int { if x > 0 { return 1 } }
";
        assert_eq!(fast(src), ["area", "big", "fib"]);
    }

    #[test]
    fn functions_of_number_lists_get_one_too() {
        let src = "
func pick(xs: [Float], i: Int) -> Float { xs[i] }
func grow(xs: [Int], n: Int) { xs.push(n) }
func callsGrow(xs: [Int]) -> Int { grow(xs, 1)  xs[0] }
func names(xs: [String]) -> Int { xs.length }
func shows(xs: [Int]) { print(xs) }
";
        let program = crate::frontend::parser::Parser::new(src).parse_program().unwrap();
        assert_eq!(fast(src), ["callsGrow", "grow", "pick"]);
        let code = plan(&program);
        // Its items' place, when nothing can move them; the list, when it may grow.
        assert!(code["pick"].code.contains("damn_rt::fast::At<f64>"), "{}", code["pick"].code);
        for f in ["grow", "callsGrow"] {
            assert!(!code[f].code.contains("At<"), "{}", code[f].code);
        }
        // A list of something else goes to the usual version.
        assert!(code["pick"].keeps_usual && code["pick"].code.contains("s_pick(l_xs, l_i)"));
    }

    #[test]
    fn the_fast_path_keeps_the_checks() {
        let src = "func f(a: Int, b: Int) -> Int { a / b + a * b - -a }";
        let program = crate::frontend::parser::Parser::new(src).parse_program().unwrap();
        let code = &plan(&program)["f"].code;
        for check in ["idiv(", "imul(", "isub(", "iadd(", "ineg("] {
            assert!(code.contains(check), "{} in {}", check, code);
        }
        // The usual function unwraps the values and calls the fast one.
        assert!(code.contains("fn f_f(l_a: V, l_b: V) -> R"));
        assert!(code.contains("arg_int(l_a, \"f\", \"a\")?"));
    }
}
