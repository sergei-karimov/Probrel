//! S-expression rendering of HIR with types, for `kestrel dump --stage hir`
//! and snapshot tests. Leaves (literals, names) print bare; most compound
//! expressions print as `(head : Type …)`. Two exceptions print without a
//! type: `ExprKind::Block`, whose type is its tail's (or `()`), and
//! `ExprKind::Lambda`, whose type is given by its parameters' binders and
//! its body's own printed type.

use std::collections::HashMap;

use kestrel_syntax::ast::{FnKind, Lit, UnOp};
use kestrel_syntax::with_big_stack;

use crate::hir::*;
use crate::ty::{GenId, Scheme, Ty, TyNames, TyPrinter};
use crate::unify::Unifier;

/// Runs on a big stack, like `kestrel_types::check`: the HIR mirrors the AST,
/// which the parser allows to be 1024 levels deep, and this printer recurses
/// once per level, so an ordinary ~2 MiB thread (what `cargo test` gives a
/// worker) can overflow its stack on a deeply nested program.
pub fn program_to_sexpr(p: &Program) -> String {
    with_big_stack(|| program_to_sexpr_in(p))
}

fn program_to_sexpr_in(p: &Program) -> String {
    let enum_names: Vec<String> = p.enums.iter().map(|e| e.name.clone()).collect();
    let empty = Unifier::new();
    let mut lines = Vec::new();
    for e in p.enums.iter().filter(|e| !e.prelude) {
        let mut printer = Printer::new(p, &empty, &enum_names, HashMap::new());
        lines.push(printer.enum_def(e));
    }
    for g in &p.globals {
        let gens = g
            .gen_names
            .iter()
            .enumerate()
            .map(|(i, n)| (i as GenId, n.clone()))
            .collect();
        let mut printer = Printer::new(p, &empty, &enum_names, gens);
        lines.push(printer.global(g));
    }
    for s in &p.main.stmts {
        let mut printer = Printer::new(p, &empty, &enum_names, HashMap::new());
        lines.push(printer.stmt(s));
    }
    lines.join("\n")
}

struct Printer<'a> {
    program: &'a Program,
    unifier: &'a Unifier,
    enum_names: &'a [String],
    gens: HashMap<GenId, String>,
}

impl<'a> Printer<'a> {
    fn new(
        program: &'a Program,
        unifier: &'a Unifier,
        enum_names: &'a [String],
        gens: HashMap<GenId, String>,
    ) -> Printer<'a> {
        Printer {
            program,
            unifier,
            enum_names,
            gens,
        }
    }

    fn ty(&self, ty: &Ty) -> String {
        let names = TyNames {
            enums: self.enum_names,
            gens: &self.gens,
        };
        TyPrinter::new(self.unifier, names).print(ty)
    }

    /// `<T1, T2> ty` for a generalized scheme, plain `ty` otherwise.
    fn scheme(&self, s: &Scheme) -> String {
        if s.gens.is_empty() {
            return self.ty(&s.ty);
        }
        let bound: Vec<String> = s
            .gens
            .iter()
            .map(|(id, _)| self.ty(&Ty::Gen(*id)))
            .collect();
        format!("<{}> {}", bound.join(", "), self.ty(&s.ty))
    }

    fn enum_def(&mut self, e: &EnumDef) -> String {
        let variants: Vec<String> = e
            .variants
            .iter()
            .map(|v| {
                let fields: Vec<String> = v.fields.iter().map(|f| self.ty(f)).collect();
                paren(&v.name, &fields)
            })
            .collect();
        let parts: Vec<String> = std::iter::once(e.name.clone()).chain(variants).collect();
        paren("enum", &parts)
    }

    fn global(&mut self, g: &GlobalDef) -> String {
        let head = match g.kind {
            FnKind::Fn => "fn",
            FnKind::Model => "model",
        };
        let Ty::Fn(_, ret) = &g.scheme.ty else {
            unreachable!("a declaration's scheme is a function type")
        };
        let mut parts = vec![g.name.clone()];
        if !g.gen_names.is_empty() {
            parts.push(format!("<{}>", g.gen_names.join(" ")));
        }
        let params: Vec<String> = g.params.iter().map(|id| self.binder(*id)).collect();
        parts.push(format!("({})", params.join(" ")));
        parts.push("->".into());
        parts.push(self.ty(ret));
        parts.push(self.block(&g.body));
        paren(head, &parts)
    }

    /// `(name : Type)` for a local, with its scheme.
    fn binder(&self, id: LocalId) -> String {
        let local = &self.program.locals[id as usize];
        format!("({} : {})", local.name, self.scheme(&local.scheme))
    }

    fn block(&mut self, b: &Block) -> String {
        let mut parts: Vec<String> = b.stmts.iter().map(|s| self.stmt(s)).collect();
        if let Some(tail) = &b.tail {
            parts.push(self.expr(tail));
        }
        paren("block", &parts)
    }

    fn stmt(&mut self, s: &Stmt) -> String {
        match s {
            Stmt::Let { pat, value } => paren("let", &[self.pattern(pat), self.expr(value)]),
            Stmt::For { pat, iter, body } => paren(
                "for",
                &[self.pattern(pat), self.expr(iter), self.block(body)],
            ),
            Stmt::Expr(e) => self.expr(e),
        }
    }

    fn expr(&mut self, e: &Expr) -> String {
        let typed = |me: &Self, head: &str, parts: Vec<String>| -> String {
            let mut all = vec![":".to_string(), me.ty(&e.ty)];
            all.extend(parts);
            paren(head, &all)
        };
        match &e.kind {
            ExprKind::Lit(l) => lit(l),
            ExprKind::Local(id) => self.program.locals[*id as usize].name.clone(),
            ExprKind::Global(id) => self.program.globals[*id as usize].name.clone(),
            ExprKind::Ctor(en, tag) => self.program.enums[*en as usize].variants[*tag as usize]
                .name
                .clone(),
            ExprKind::Builtin(id) => self.program.builtins[*id as usize].name.to_string(),
            ExprKind::Tuple(es) => {
                let parts = es.iter().map(|x| self.expr(x)).collect();
                typed(self, "tuple", parts)
            }
            ExprKind::List(es) => {
                let parts = es.iter().map(|x| self.expr(x)).collect();
                typed(self, "list", parts)
            }
            ExprKind::Block(b) => self.block(b),
            ExprKind::Call { callee, args } => {
                let parts = std::iter::once(callee.as_ref())
                    .chain(args)
                    .map(|x| self.expr(x))
                    .collect();
                typed(self, "call", parts)
            }
            ExprKind::Field { base, index, .. } => format!("(field {} {})", self.expr(base), index),
            ExprKind::RecordUpdate { base, fields, .. } => {
                let parts: Vec<String> = fields
                    .iter()
                    .map(|f| f.as_ref().map_or_else(|| "_".into(), |x| self.expr(x)))
                    .collect();
                let base = self.expr(base);
                typed(self, "update", std::iter::once(base).chain(parts).collect())
            }
            ExprKind::CallModel { model, args, mode } => {
                let head = match mode {
                    ModelCall::Run => "run",
                    ModelCall::Make => "make",
                };
                let parts = std::iter::once(self.program.globals[*model as usize].name.clone())
                    .chain(args.iter().map(|x| self.expr(x)))
                    .collect();
                typed(self, head, parts)
            }
            ExprKind::Lambda { params, body } => {
                let ps: Vec<String> = params.iter().map(|id| self.binder(*id)).collect();
                paren("lambda", &[format!("({})", ps.join(" ")), self.expr(body)])
            }
            ExprKind::Unary { op, expr } => {
                let head = match op {
                    UnOp::Neg => "-",
                    UnOp::Not => "!",
                };
                let parts = vec![self.expr(expr)];
                typed(self, head, parts)
            }
            ExprKind::Binary { op, lhs, rhs } => {
                let parts = vec![self.expr(lhs), self.expr(rhs)];
                typed(self, op.symbol(), parts)
            }
            ExprKind::If { cond, then, else_ } => {
                let mut parts = vec![self.expr(cond), self.block(then)];
                if let Some(e) = else_ {
                    parts.push(self.expr(e));
                }
                typed(self, "if", parts)
            }
            ExprKind::Match { scrutinee, arms } => {
                let mut parts = vec![self.expr(scrutinee)];
                for arm in arms {
                    parts.push(format!(
                        "({} => {})",
                        self.pattern(&arm.pat),
                        self.expr(&arm.body)
                    ));
                }
                typed(self, "match", parts)
            }
        }
    }

    fn pattern(&mut self, p: &Pattern) -> String {
        match &p.kind {
            PatternKind::Wildcard => "_".into(),
            PatternKind::Bind(id) => self.binder(*id),
            PatternKind::Lit(l) => lit(l),
            PatternKind::Ctor(en, tag, args) => {
                let name = self.program.enums[*en as usize].variants[*tag as usize]
                    .name
                    .clone();
                if args.is_empty() {
                    name
                } else {
                    let parts: Vec<String> = args.iter().map(|a| self.pattern(a)).collect();
                    paren(&name, &parts)
                }
            }
            PatternKind::Tuple(ps) => {
                let parts: Vec<String> = ps.iter().map(|a| self.pattern(a)).collect();
                paren("tuple", &parts)
            }
        }
    }
}

fn lit(l: &Lit) -> String {
    match l {
        Lit::Int(n) => n.to_string(),
        Lit::Float(x) => format!("{x:?}"),
        Lit::Bool(b) => b.to_string(),
        Lit::Str(s) => format!("{s:?}"),
        Lit::Unit => "()".into(),
    }
}

fn paren(head: &str, parts: &[String]) -> String {
    if parts.is_empty() {
        format!("({head})")
    } else {
        format!("({head} {})", parts.join(" "))
    }
}
