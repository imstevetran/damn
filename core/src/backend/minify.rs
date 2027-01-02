//! Minifying a page's script (swc's minifier): shorter names, no spaces or
//! comments, code that can't run taken out. It also says, for each place in
//! the result, which line of the code it was given that place came from, so
//! the page's source map can still point at the `.ely` lines.

use swc_core::common::{sync::Lrc, FileName, Globals, Mark, SourceMap, GLOBALS};
use swc_core::ecma::ast::{EsVersion, Expr, ExprStmt, ParenExpr, Program};
use swc_core::ecma::codegen::{text_writer::JsWriter, Config, Emitter};
use swc_core::ecma::minifier::option::{CompressOptions, ExtraOptions, MangleOptions, MinifyOptions};
use swc_core::ecma::minifier::optimize;
use swc_core::ecma::parser::{parse_file_as_module, EsSyntax, Syntax};
use swc_core::ecma::transforms::base::{fixer::fixer, resolver};
use swc_core::ecma::visit::{VisitMut, VisitMutWith};

/// A place in the minified code: (line, column in UTF-16 units, line of the
/// code it came from), all counted from 0.
pub type Point = (u32, u32, usize);

pub struct Minified {
    pub code: String,
    pub points: Vec<Point>,
}

/// Minifies `code`, an ES module (a page's `app.js`).
pub fn minify(code: &str) -> Result<Minified, String> {
    let cm: Lrc<SourceMap> = Default::default();
    let fm = cm.new_source_file(Lrc::new(FileName::Anon), code.to_string());
    let mut errors = Vec::new();
    let module = parse_file_as_module(&fm, Syntax::Es(EsSyntax::default()), EsVersion::latest(), None, &mut errors)
        .map_err(|e| format!("couldn't read the generated JavaScript to minify it: {:?}", e.kind()))?;
    GLOBALS.set(&Globals::new(), || {
        let unresolved_mark = Mark::new();
        let top_level_mark = Mark::new();
        let mut program = Program::Module(module);
        program.visit_mut_with(&mut resolver(unresolved_mark, top_level_mark, false));
        let options = MinifyOptions {
            // collapse_vars and inline are off: each moved `let b = g()` into
            // an `a && b` that reads it (inline after inlining the function
            // it's in), so g() wasn't called when a was false (gap 114).
            // sequences, and more than one pass, folded an assignment into the
            // next line's `||`, `&&` or `??`, so it ran only sometimes (issue 61).
            compress: Some(CompressOptions { module: true, collapse_vars: false, inline: 0, sequences: 0, passes: 1, ..Default::default() }),
            mangle: Some(MangleOptions { top_level: Some(true), ..Default::default() }),
            ..Default::default()
        };
        let extra = ExtraOptions { unresolved_mark, top_level_mark, mangle_name_cache: None };
        let mut program = optimize(program, cm.clone(), None, None, &options, &extra);
        program.visit_mut_with(&mut fixer(None));
        program.visit_mut_with(&mut StatementStarts);

        let mut out = Vec::new();
        let mut map = Vec::new();
        {
            let mut emitter = Emitter {
                cfg: Config::default().with_minify(true),
                cm: cm.clone(),
                comments: None,
                wr: JsWriter::new(cm.clone(), "\n", &mut out, Some(&mut map)),
            };
            emitter.emit_program(&program).map_err(|e| format!("couldn't write the minified JavaScript: {}", e))?;
        }
        let code = String::from_utf8(out).map_err(|e| e.to_string())?;
        let mut points: Vec<Point> = map
            .iter()
            .filter(|(pos, _)| !pos.is_dummy())
            .map(|(pos, at)| (at.line, at.col, cm.lookup_char_pos(*pos).line.saturating_sub(1)))
            .collect();
        points.sort();
        points.dedup_by_key(|p| (p.0, p.1));
        // Never hand on a script the browser would refuse.
        let check = cm.new_source_file(Lrc::new(FileName::Anon), code.clone());
        let mut errors = Vec::new();
        if let Err(e) = parse_file_as_module(&check, Syntax::Es(EsSyntax::default()), EsVersion::latest(), None, &mut errors) {
            return Err(format!(
                "the minified JavaScript doesn't parse ({:?}); this is a bug in Damn's --release build: please report it. A build without --release works",
                e.kind()
            ));
        }
        Ok(Minified { code, points })
    })
}

/// A statement can't start with `function`, `class` or `{`: they'd be read
/// as a declaration or a block. The minifier can leave one there (a function
/// it inlined, called at once, starting a loop's body), so such a statement's
/// expression goes in brackets.
struct StatementStarts;

impl VisitMut for StatementStarts {
    fn visit_mut_expr_stmt(&mut self, s: &mut ExprStmt) {
        s.visit_mut_children_with(self);
        if starts_badly(&s.expr) {
            let inner = std::mem::replace(&mut s.expr, Box::new(Expr::Invalid(Default::default())));
            s.expr = Box::new(Expr::Paren(ParenExpr { span: Default::default(), expr: inner }));
        }
    }
}

/// Whether the leftmost part of `e`, as written out, is a function, a class or an object.
fn starts_badly(e: &Expr) -> bool {
    match e {
        Expr::Fn(_) | Expr::Class(_) | Expr::Object(_) => true,
        Expr::Bin(b) => starts_badly(&b.left),
        Expr::Seq(s) => s.exprs.first().is_some_and(|x| starts_badly(x)),
        Expr::Cond(c) => starts_badly(&c.test),
        Expr::Call(c) => match &c.callee {
            swc_core::ecma::ast::Callee::Expr(x) => starts_badly(x),
            _ => false,
        },
        Expr::Member(m) => starts_badly(&m.obj),
        Expr::TaggedTpl(t) => starts_badly(&t.tag),
        Expr::Update(u) => !u.prefix && starts_badly(&u.arg),
        Expr::Assign(a) => match &a.left {
            swc_core::ecma::ast::AssignTarget::Simple(swc_core::ecma::ast::SimpleAssignTarget::Member(m)) => starts_badly(&m.obj),
            _ => false,
        },
        Expr::OptChain(o) => match &*o.base {
            swc_core::ecma::ast::OptChainBase::Member(m) => starts_badly(&m.obj),
            swc_core::ecma::ast::OptChainBase::Call(c) => starts_badly(&c.callee),
        },
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A value given a name before another call keeps its place: the second
    /// call runs even when the first value is false (gap 114: `let a = f()`,
    /// `let b = g()`, `a && b` was folded into `f() && g()`).
    #[test]
    fn calls_named_before_an_and_all_run() {
        let code = "const __ely = globalThis.__elyTest = { iadd: (a, b) => a + b };\nlet calls;\nfunction probe(n) {\n  calls = __ely.iadd(calls, 1);\n  return (n > 5);\n}\nfunction both() {\n  let a = probe(1);\n  let b = probe(2);\n  return (a && b);\n}\nclass App {\n  render() { return ((\"\" + both()) + \" \") + calls; }\n}\ncalls = 0;\nconsole.log(new App().render());\n";
        let m = minify(code).unwrap();
        let Ok(out) = std::process::Command::new("node").args(["--input-type=module", "-e", &m.code]).output() else { return };
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "false 2", "{}", m.code);
    }

    /// An assignment before one that reads it runs, whatever the other says (issue 61).
    #[test]
    fn an_assignment_isnt_folded_into_the_next() {
        for op in ["||", "&&", "??"] {
            let first = if op == "&&" { "false" } else { "true" };
            let code = format!("let first = {}, second = null;\nfunction look(comes) {{ second = (second ?? comes); first = (first {} second); }}\nlook(7);\nconsole.log(first, second);\n", first, op);
            let m = minify(&code).unwrap();
            let Ok(out) = std::process::Command::new("node").args(["--input-type=module", "-e", &m.code]).output() else { return };
            assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), format!("{} 7", first), "{}", m.code);
        }
    }

    /// A small random program: functions that assign the module's variables
    /// and their own, with `&&`, `||`, `??`, `?:`, calls and returns, in the
    /// shapes the compiler writes. It prints all its state after each call.
    fn a_program(seed: u64) -> String {
        struct G(u64);
        impl G {
            fn n(&mut self, max: u64) -> u64 {
                self.0 ^= self.0 << 13;
                self.0 ^= self.0 >> 7;
                self.0 ^= self.0 << 17;
                (self.0 >> 11) % max
            }
            fn name(&mut self) -> String {
                ["a", "b", "c", "d", "x", "y", "p", "q"][self.n(8) as usize].to_string()
            }
            fn expr(&mut self, deep: u32) -> String {
                if deep == 0 || self.n(5) == 0 {
                    return if self.n(6) == 0 { ["true", "false", "null", "0", "1"][self.n(5) as usize].to_string() } else { self.name() };
                }
                let (l, r) = (self.expr(deep - 1), self.expr(deep - 1));
                match self.n(9) {
                    0 | 1 => format!("({} || {})", l, r),
                    2 | 3 => format!("({} && {})", l, r),
                    4 => format!("(({}) ?? {})", l, r),
                    5 => format!("({} ? {} : {})", l, r, self.name()),
                    6 => format!("tick({})", l),
                    7 => format!("({} === {})", l, r),
                    _ => format!("(!{})", l),
                }
            }
            fn stmt(&mut self, deep: u32) -> String {
                match self.n(8) {
                    0 if deep > 0 => format!("if ({}) {{ {} }} else {{ {} }}", self.expr(1), self.block(deep - 1), self.block(deep - 1)),
                    1 if deep > 0 => format!("if ({}) {{ {} }}", self.expr(1), self.block(deep - 1)),
                    2 => format!("{{ let t = {}; {} = (t {} {}); }}", self.expr(2), self.name(), ["||", "&&"][self.n(2) as usize], self.name()),
                    3 => format!("rec.v = {}; {} = ({} || rec.v);", self.expr(1), self.name(), self.name()),
                    _ => format!("{} = {};", self.name(), self.expr(2)),
                }
            }
            fn block(&mut self, deep: u32) -> String {
                (0..1 + self.n(4)).map(|_| self.stmt(deep)).collect::<Vec<_>>().join(" ")
            }
        }
        let mut g = G(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut out = String::from("let a = true, b = false, c = null, d = false, calls = 0;\nconst rec = { v: null }, said = [];\nfunction tick(v) { calls = calls + 1; d = !d; return v; }\n");
        for k in 0..3 {
            // (p can't read itself or q, which come later.)
            let p = g.expr(1).replace(['p', 'q'], "x");
            out += &format!("function f{}(x, y) {{ let p = {}; let q = false; {} return {}; }}\n", k, p, g.block(2), g.expr(2));
        }
        out += "for (const [x, y] of [[true, false], [false, true], [null, true], [false, false]]) { for (const f of [f0, f1, f2]) { let r; try { r = f(x, y); } catch (e) { r = \"threw\"; } said.push([r, a, b, c, d, calls, rec.v]); } }\nout.push(JSON.stringify(said));\n";
        out
    }

    /// A release build means what the program says (issue 61: `b = b || x`,
    /// then `a = a || b`, became `a = a || (b = b || x)`, and b stayed as it
    /// was). Random programs give the same, minified or not.
    #[test]
    fn random_programs_mean_the_same_minified() {
        let many: u64 = std::env::var("MINIFY_PROGRAMS").ok().and_then(|n| n.parse().ok()).unwrap_or(600);
        let run = |parts: &[String]| -> Option<Vec<String>> {
            let all: String = parts.iter().map(|p| format!("{{ {} }}\n", p)).collect();
            let file = std::env::temp_dir().join(format!("damn-minify-{}-{}.mjs", std::process::id(), parts.len() + all.len()));
            std::fs::write(&file, format!("const out = [];\n{}console.log(out.join(\"\\n\"));\n", all)).unwrap();
            let out = std::process::Command::new("node").arg(&file).output();
            let _ = std::fs::remove_file(&file);
            let out = out.ok()?;
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            Some(String::from_utf8_lossy(&out.stdout).lines().map(str::to_string).collect())
        };
        let plain: Vec<String> = (1..=many).map(a_program).collect();
        let small: Vec<String> = plain.iter().map(|p| minify(p).unwrap().code).collect();
        let (Some(want), Some(got)) = (run(&plain), run(&small)) else { return };
        assert_eq!(want.len(), many as usize);
        let wrong: Vec<usize> = (0..want.len()).filter(|&i| want[i] != got[i]).collect();
        let first = wrong.iter().min_by_key(|&&i| plain[i].len());
        assert!(wrong.is_empty(), "{} of {} programs differ; the shortest:\n{}\nminified:\n{}", wrong.len(), many, plain[*first.unwrap()], small[*first.unwrap()]);
    }

    #[test]
    fn it_gets_shorter_and_still_says_where_code_came_from() {
        let code = "// a comment\nfunction addNumbers(first, second) {\n  const total = first + second;\n  return total;\n}\nconsole.log(addNumbers(1, 2));\n";
        let m = minify(code).unwrap();
        assert!(m.code.len() < code.len() / 2, "{}", m.code);
        assert!(!m.code.contains("addNumbers") && !m.code.contains("comment"), "{}", m.code);
        // Every point comes from one of the lines given.
        assert!(!m.points.is_empty() && m.points.iter().all(|p| p.2 < 6), "{:?}", m.points);
    }

    /// An inlined function called at the start of a loop's body stays in
    /// brackets (a statement starting with `function` doesn't parse).
    #[test]
    fn a_function_never_starts_a_statement() {
        let code = "let n = 0; const xs = [1, 2];\nfunction near(t) { let lot = [0, 4]; return t > lot[0] && t < lot[1]; }\nexport function draw(want) { for (const t of xs) { if (near(t) === want) n += 1; } return n; }\n";
        let small = minify(code).unwrap();
        assert!(!small.code.contains(")function") && !small.code.contains(";function("), "{}", small.code);
    }
}
