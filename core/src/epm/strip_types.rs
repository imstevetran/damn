//! TypeScript as the JavaScript it runs as, for the exact porter: its types
//! are taken out of the text (annotations, `as T`, `x!`, generics,
//! interfaces, type aliases, `declare`, `implements`, `private`), each
//! replaced by spaces, so every line and column stays where it was and a
//! problem is reported at the TypeScript's own line.
//!
//! What TypeScript adds that runs (an `enum`, a `namespace` with code,
//! `constructor(private x)`, decorators) isn't taken out: it's refused,
//! named, so the port says what it can't do yet.

use crate::error::{CompileError, Result};
use std::sync::Arc;
use swc_core::common::{BytePos, FileName, SourceMap, Span, Spanned};
use swc_core::ecma::ast::*;
use swc_core::ecma::parser::{Parser, StringInput, Syntax, TsSyntax};
use swc_core::ecma::visit::{Visit, VisitWith};

/// Is this a TypeScript file (by its name)?
pub fn is_typescript(label: &str) -> bool {
    let l = label.to_ascii_lowercase();
    (l.ends_with(".ts") || l.ends_with(".mts") || l.ends_with(".cts")) && !l.ends_with(".d.ts")
}

/// The JavaScript a TypeScript file runs as, with its lines kept.
pub fn strip_types(source: &str, label: &str) -> Result<String> {
    let cm: Arc<SourceMap> = Default::default();
    let fm = cm.new_source_file(FileName::Custom(label.to_string()).into(), source.to_string());
    let syntax = Syntax::Typescript(TsSyntax { tsx: false, decorators: false, dts: false, no_early_errors: true, disallow_ambiguous_jsx_like: true });
    let mut parser = Parser::new(syntax, StringInput::from(&*fm), None);
    let module = parser.parse_program().map_err(|e| {
        let line = cm.lookup_char_pos(e.span().lo).line;
        CompileError::new(format!("{}:{}: this TypeScript doesn't parse: {}", label, line, e.kind().msg()))
    })?;
    let mut s = Strip { source, base: fm.start_pos, cuts: Vec::new(), refused: None, cm: &cm, label };
    module.visit_with(&mut s);
    if let Some(e) = s.refused {
        return Err(e);
    }
    let mut cuts = s.cuts;
    cuts.sort();
    // Each cut becomes spaces (its line breaks stay); cuts inside a cut are done.
    let mut out: Vec<u8> = source.as_bytes().to_vec();
    let mut done = 0;
    for (from, to) in cuts {
        let from = from.max(done);
        for b in out.iter_mut().take(to).skip(from) {
            if *b != b'\n' && *b != b'\r' {
                *b = b' ';
            }
        }
        done = done.max(to);
    }
    // Spaces in place of whole characters keep the text UTF-8 (a cut never
    // splits a character: its ends are the parser's own).
    String::from_utf8(out).map_err(|_| CompileError::new(format!("{}: a type was cut inside a character", label)))
}

struct Strip<'a> {
    source: &'a str,
    base: BytePos,
    cuts: Vec<(usize, usize)>,
    refused: Option<CompileError>,
    cm: &'a SourceMap,
    label: &'a str,
}

impl Strip<'_> {
    fn at(&self, p: BytePos) -> usize {
        (p.0 - self.base.0) as usize
    }

    fn cut(&mut self, s: Span) {
        if !s.is_dummy() {
            self.cuts.push((self.at(s.lo), self.at(s.hi)));
        }
    }

    fn cut_between(&mut self, from: BytePos, to: BytePos) {
        if from < to {
            self.cuts.push((self.at(from), self.at(to)));
        }
    }

    /// A whole statement or member, with the `;` and the space after it.
    fn cut_item(&mut self, s: Span) {
        let mut end = self.at(s.hi);
        let bytes = self.source.as_bytes();
        while end < bytes.len() && matches!(bytes[end], b' ' | b'\t') {
            end += 1;
        }
        if end < bytes.len() && bytes[end] == b';' {
            end += 1;
        }
        self.cuts.push((self.at(s.lo), end));
    }

    fn refuse(&mut self, s: Span, what: &str) {
        if self.refused.is_none() {
            let line = self.cm.lookup_char_pos(s.lo).line;
            self.refused = Some(CompileError::new(format!("{}:{}: {} isn't supported yet", self.label, line, what)));
        }
    }

    /// A word written before `to` (from `from` on): `private`, `readonly`...
    fn cut_words(&mut self, from: BytePos, to: BytePos, words: &[&str]) {
        let (a, b) = (self.at(from), self.at(to));
        if a >= b || b > self.source.len() {
            return;
        }
        let text = &self.source[a..b];
        let mut i = 0;
        for part in text.split_inclusive(|c: char| c.is_whitespace()) {
            let w = part.trim_end();
            if words.contains(&w) {
                self.cuts.push((a + i, a + i + w.len()));
            }
            i += part.len();
        }
    }

    /// `function f(this: Window, x)`: the `this` parameter, with its comma.
    fn this_param(&mut self, params: &[Param]) {
        if let Some(Param { pat: Pat::Ident(i), span, .. }) = params.first() {
            if &*i.id.sym == "this" {
                let end = params.get(1).map(|p| p.span.lo).unwrap_or(span.hi);
                self.cut_between(span.lo, end);
            }
        }
    }
}

impl Visit for Strip<'_> {
    // ----- types written on values
    fn visit_ts_type_ann(&mut self, t: &TsTypeAnn) {
        self.cut(t.span);
    }
    fn visit_ts_type_param_decl(&mut self, t: &TsTypeParamDecl) {
        self.cut(t.span);
    }
    fn visit_ts_type_param_instantiation(&mut self, t: &TsTypeParamInstantiation) {
        self.cut(t.span);
    }
    fn visit_ts_as_expr(&mut self, e: &TsAsExpr) {
        e.expr.visit_with(self);
        self.cut_between(e.expr.span().hi, e.span.hi);
    }
    fn visit_ts_satisfies_expr(&mut self, e: &TsSatisfiesExpr) {
        e.expr.visit_with(self);
        self.cut_between(e.expr.span().hi, e.span.hi);
    }
    fn visit_ts_const_assertion(&mut self, e: &TsConstAssertion) {
        e.expr.visit_with(self);
        self.cut_between(e.expr.span().hi, e.span.hi);
    }
    fn visit_ts_non_null_expr(&mut self, e: &TsNonNullExpr) {
        e.expr.visit_with(self);
        self.cut_between(e.expr.span().hi, e.span.hi);
    }
    fn visit_ts_type_assertion(&mut self, e: &TsTypeAssertion) {
        self.cut_between(e.span.lo, e.expr.span().lo);
        e.expr.visit_with(self);
    }
    fn visit_ts_instantiation(&mut self, e: &TsInstantiation) {
        e.expr.visit_with(self);
        self.cut(e.type_args.span);
    }
    // `x?: string`: the `?` too.
    fn visit_binding_ident(&mut self, b: &BindingIdent) {
        if b.id.optional {
            // From the name's end (in an arrow's parameters its span takes the `?` in).
            let name_end = BytePos(b.id.span.lo.0 + b.id.sym.len() as u32);
            let end = b.type_ann.as_ref().map(|t| t.span.lo).unwrap_or(b.span().hi);
            self.cut_between(name_end, end.max(name_end));
        }
        b.visit_children_with(self);
    }

    // ----- declarations that are only types
    fn visit_stmt(&mut self, s: &Stmt) {
        match s {
            Stmt::Decl(Decl::TsInterface(i)) => self.cut_item(i.span),
            Stmt::Decl(Decl::TsTypeAlias(t)) => self.cut_item(t.span),
            Stmt::Decl(Decl::TsEnum(e)) if e.declare => self.cut_item(e.span),
            Stmt::Decl(Decl::TsEnum(e)) => self.refuse(e.span, "a TypeScript `enum`"),
            Stmt::Decl(Decl::TsModule(m)) if m.declare || only_types(m) => self.cut_item(m.span),
            Stmt::Decl(Decl::TsModule(m)) => self.refuse(m.span, "a TypeScript `namespace` with code in it"),
            Stmt::Decl(Decl::Var(v)) if v.declare => self.cut_item(v.span),
            Stmt::Decl(Decl::Fn(f)) if f.declare || f.function.body.is_none() => self.cut_item(f.function.span),
            Stmt::Decl(Decl::Class(c)) if c.declare => self.cut_item(c.class.span),
            other => other.visit_children_with(self),
        }
    }
    fn visit_module_item(&mut self, item: &ModuleItem) {
        match item {
            ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(e)) => match &e.decl {
                Decl::TsInterface(_) | Decl::TsTypeAlias(_) => self.cut_item(e.span),
                Decl::TsModule(m) if m.declare || only_types(m) => self.cut_item(e.span),
                Decl::Var(v) if v.declare => self.cut_item(e.span),
                Decl::Fn(f) if f.declare || f.function.body.is_none() => self.cut_item(e.span),
                Decl::Class(c) if c.declare => self.cut_item(e.span),
                Decl::TsEnum(en) if en.declare => self.cut_item(e.span),
                _ => e.visit_children_with(self),
            },
            // `import type { A } from`, `export type { A }`: types only.
            ModuleItem::ModuleDecl(ModuleDecl::Import(i)) if i.type_only => self.cut_item(i.span),
            ModuleItem::ModuleDecl(ModuleDecl::ExportNamed(e)) if e.type_only => self.cut_item(e.span),
            ModuleItem::ModuleDecl(ModuleDecl::ExportAll(e)) if e.type_only => self.cut_item(e.span),
            ModuleItem::ModuleDecl(ModuleDecl::Import(i)) => {
                // `import { type A, b }`: `type A` and its comma.
                let specs = &i.specifiers;
                let typed: Vec<bool> = specs.iter().map(|s| matches!(s, ImportSpecifier::Named(n) if n.is_type_only)).collect();
                if typed.iter().all(|t| *t) && !specs.is_empty() {
                    self.cut_item(i.span);
                } else {
                    for (k, s) in specs.iter().enumerate() {
                        if typed[k] {
                            let end = specs.get(k + 1).map(|n| n.span().lo).unwrap_or(s.span().hi);
                            self.cut_between(s.span().lo, end);
                        }
                    }
                }
            }
            ModuleItem::ModuleDecl(ModuleDecl::ExportNamed(e)) => {
                let specs = &e.specifiers;
                let typed: Vec<bool> = specs.iter().map(|s| matches!(s, ExportSpecifier::Named(n) if n.is_type_only)).collect();
                if typed.iter().all(|t| *t) && !specs.is_empty() {
                    self.cut_item(e.span);
                } else {
                    for (k, s) in specs.iter().enumerate() {
                        if typed[k] {
                            let end = specs.get(k + 1).map(|n| n.span().lo).unwrap_or(s.span().hi);
                            self.cut_between(s.span().lo, end);
                        }
                    }
                }
            }
            ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(i)) if i.is_type_only => self.cut_item(i.span),
            ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(i)) => self.refuse(i.span, "TypeScript's `import x = require(...)`"),
            ModuleItem::ModuleDecl(ModuleDecl::TsExportAssignment(e)) => self.refuse(e.span, "TypeScript's `export =`"),
            ModuleItem::ModuleDecl(ModuleDecl::TsNamespaceExport(e)) => self.cut_item(e.span),
            ModuleItem::Stmt(s) => self.visit_stmt(s),
            other => other.visit_children_with(self),
        }
    }

    // ----- classes
    fn visit_class(&mut self, c: &Class) {
        if !c.decorators.is_empty() {
            self.refuse(c.span, "a decorator");
        }
        if let (Some(first), Some(last)) = (c.implements.first(), c.implements.last()) {
            // `implements A, B` (the keyword before the first).
            let lo = self.at(first.span.lo);
            let head = &self.source[self.at(c.span.lo)..lo];
            if let Some(k) = head.rfind("implements") {
                let from = self.at(c.span.lo) + k;
                self.cuts.push((from, self.at(last.span.hi)));
            }
        }
        if c.is_abstract {
            // `abstract class`: the word.
            let lo = self.at(c.span.lo);
            let text = &self.source[lo.saturating_sub(20)..lo + 8.min(self.source.len() - lo)];
            if let Some(k) = text.rfind("abstract") {
                let from = lo.saturating_sub(20) + k;
                self.cuts.push((from, from + "abstract".len()));
            }
        }
        c.visit_children_with(self);
    }
    fn visit_class_member(&mut self, m: &ClassMember) {
        const WORDS: &[&str] = &["public", "private", "protected", "readonly", "override", "abstract", "declare"];
        match m {
            // A field with only a type (`tokens: Token[];`), `declare`d, or
            // abstract: nothing runs. `[key: string]: T`: an index signature.
            ClassMember::ClassProp(p) if p.value.is_none() || p.declare || p.is_abstract => self.cut_item(p.span),
            ClassMember::TsIndexSignature(s) => self.cut_item(s.span),
            ClassMember::Method(f) if f.function.body.is_none() => self.cut_item(f.span),
            ClassMember::Constructor(c) if c.body.is_none() => self.cut_item(c.span),
            ClassMember::PrivateMethod(f) if f.function.body.is_none() => self.cut_item(f.span),
            ClassMember::ClassProp(p) => {
                self.cut_words(p.span.lo, p.key.span().lo, WORDS);
                if p.is_optional || p.definite {
                    let end = p.type_ann.as_ref().map(|t| t.span.lo).unwrap_or(p.key.span().hi);
                    self.cut_between(p.key.span().hi, end);
                }
                if !p.decorators.is_empty() {
                    self.refuse(p.span, "a decorator");
                }
                p.visit_children_with(self);
            }
            ClassMember::Method(f) => {
                self.cut_words(f.span.lo, f.key.span().lo, WORDS);
                if f.is_optional {
                    self.refuse(f.span, "an optional method");
                }
                if !f.function.decorators.is_empty() {
                    self.refuse(f.span, "a decorator");
                }
                f.visit_children_with(self);
            }
            // `#cache?: Token;`: a private field must be declared to be used,
            // so it stays (`#cache;`); its `?` or `!` goes with the type.
            ClassMember::PrivateProp(p) => {
                self.cut_words(p.span.lo, p.key.span.lo, WORDS);
                if p.is_optional || p.definite {
                    let end = p.type_ann.as_ref().map(|t| t.span.lo).unwrap_or(p.key.span.hi);
                    self.cut_between(p.key.span.hi, end);
                }
                p.visit_children_with(self);
            }
            ClassMember::Constructor(c) => {
                self.cut_words(c.span.lo, c.key.span().lo, WORDS);
                for p in &c.params {
                    if let ParamOrTsParamProp::TsParamProp(tp) = p {
                        self.refuse(tp.span, "a constructor parameter that's a field (`constructor(private x)`)");
                    }
                }
                c.visit_children_with(self);
            }
            other => other.visit_children_with(self),
        }
    }

    fn visit_function(&mut self, f: &Function) {
        self.this_param(&f.params);
        if !f.decorators.is_empty() {
            self.refuse(f.span, "a decorator");
        }
        f.visit_children_with(self);
    }
}

/// A `namespace` with only types in it (interfaces, type aliases, `declare`s).
fn only_types(m: &TsModuleDecl) -> bool {
    fn body(b: &TsNamespaceBody) -> bool {
        match b {
            TsNamespaceBody::TsModuleBlock(block) => block.body.iter().all(|i| match i {
                ModuleItem::Stmt(Stmt::Decl(Decl::TsInterface(_) | Decl::TsTypeAlias(_))) => true,
                ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(e)) => matches!(&e.decl, Decl::TsInterface(_) | Decl::TsTypeAlias(_))
                    || matches!(&e.decl, Decl::TsModule(m) if only_types(m))
                    || matches!(&e.decl, Decl::Var(v) if v.declare)
                    || matches!(&e.decl, Decl::Fn(f) if f.declare || f.function.body.is_none()),
                ModuleItem::Stmt(Stmt::Decl(Decl::TsModule(m))) => only_types(m),
                ModuleItem::ModuleDecl(ModuleDecl::ExportNamed(e)) => e.type_only,
                ModuleItem::ModuleDecl(ModuleDecl::Import(i)) => i.type_only,
                _ => false,
            }),
            TsNamespaceBody::TsNamespaceDecl(d) => body(&d.body),
        }
    }
    m.body.as_ref().is_none_or(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn js(ts: &str) -> String {
        strip_types(ts, "a.ts").unwrap()
    }

    #[test]
    fn types_go_and_lines_stay() {
        let ts = "import type { A } from './a';\nimport { type B, c } from './b';\ninterface Opts {\n  x?: number;\n}\nexport type Id = string;\nexport function f<T>(o: Opts, y?: string): T | null {\n  return (o as any).x! as T;\n}\n";
        let out = js(ts);
        assert_eq!(out.lines().count(), ts.lines().count(), "{}", out);
        let flat = out.split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(flat, "import { c } from './b'; export function f (o , y ) { return (o ).x ; }");
    }

    #[test]
    fn an_arrows_optional_parameters() {
        let flat = js("f((a: string, b?: string) => b);").split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(flat, "f((a , b ) => b);");
    }

    #[test]
    fn classes_lose_their_types() {
        let out = js("class Lexer<T> implements Base, Other {\n  tokens: string[];\n  private options: number = 1;\n  static readonly rules = {};\n  constructor(options?: number) {\n    this.options = options!;\n  }\n  private lex(src: string): void {}\n}\n");
        let flat = out.split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(flat, "class Lexer { options = 1; static rules = {}; constructor(options ) { this.options = options ; } lex(src ) {} }");
    }

    #[test]
    fn what_runs_is_refused() {
        assert!(strip_types("enum Color { Red }", "a.ts").unwrap_err().message.contains("enum"));
        assert!(strip_types("class A { constructor(private x: number) {} }", "a.ts").is_err());
        assert!(js("export declare namespace marked {\n  export const x: number;\n}\n").trim().is_empty());
    }
}
