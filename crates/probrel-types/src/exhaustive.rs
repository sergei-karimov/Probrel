//! Exhaustiveness, reachability and refutability of patterns (plan-2 spec
//! § 7), with Maranget's usefulness algorithm ("Warnings for pattern
//! matching", 2007). Runs on HIR after pass C, so all types are final.

use std::collections::HashSet;

use probrel_syntax::ast::Lit;
use probrel_syntax::{Diagnostic, Span};

use crate::codes;
use crate::hir::*;
use crate::prelude::{NONE_TAG, OPTION_ENUM, SOME_TAG};
use crate::ty::{EnumId, Ty};

/// All pattern diagnostics of a program: K0401, K0402 (warning), K0403.
pub(crate) fn check(p: &Program) -> Vec<Diagnostic> {
    let mut cx = Cx {
        enums: &p.enums,
        diags: Vec::new(),
    };
    for g in &p.globals {
        cx.block(&g.body);
    }
    cx.block(&p.main);
    cx.diags
}

/// A constructor as the algorithm sees it.
#[derive(Clone, Debug, PartialEq)]
enum Ctor {
    Variant(EnumId, u32),
    Bool(bool),
    Unit,
    Tuple(usize),
    /// A literal of an infinite type (`Int`, `Float`, `String`), by its text.
    Lit(String),
}

#[derive(Clone, Debug)]
enum Pat {
    Wild,
    Ctor(Ctor, Vec<Pat>),
}

struct Cx<'a> {
    enums: &'a [EnumDef],
    diags: Vec<Diagnostic>,
}

impl Cx<'_> {
    fn block(&mut self, b: &Block) {
        for s in &b.stmts {
            match s {
                Stmt::Let { pat, value } => {
                    self.expr(value);
                    self.irrefutable(pat, "let");
                }
                Stmt::For { pat, iter, body } => {
                    self.expr(iter);
                    self.irrefutable(pat, "for");
                    self.block(body);
                }
                Stmt::Expr(e) => self.expr(e),
            }
        }
        if let Some(tail) = &b.tail {
            self.expr(tail);
        }
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Lit(_)
            | ExprKind::Local(_)
            | ExprKind::Global(_)
            | ExprKind::Ctor(..)
            | ExprKind::Builtin(_) => {}
            ExprKind::Tuple(es) | ExprKind::List(es) => es.iter().for_each(|x| self.expr(x)),
            ExprKind::CallModel { args, .. } => args.iter().for_each(|x| self.expr(x)),
            ExprKind::Block(b) => self.block(b),
            ExprKind::Call { callee, args } => {
                self.expr(callee);
                args.iter().for_each(|x| self.expr(x));
            }
            ExprKind::Field { base, .. } => self.expr(base),
            ExprKind::RecordUpdate { base, fields, .. } => {
                self.expr(base);
                fields.iter().flatten().for_each(|x| self.expr(x));
            }
            ExprKind::Lambda { body, .. } => self.expr(body),
            ExprKind::Unary { expr, .. } => self.expr(expr),
            ExprKind::Binary { lhs, rhs, .. } => {
                self.expr(lhs);
                self.expr(rhs);
            }
            ExprKind::If { cond, then, else_ } => {
                self.expr(cond);
                self.block(then);
                if let Some(e) = else_ {
                    self.expr(e);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.expr(scrutinee);
                arms.iter().for_each(|a| self.expr(&a.body));
                self.match_arms(&scrutinee.ty, arms, e.span);
            }
        }
    }

    fn match_arms(&mut self, ty: &Ty, arms: &[Arm], span: Span) {
        // Skip pattern diagnostics if the scrutinee type contains Error (spec § 6.4).
        if self.contains_error(ty) {
            return;
        }
        let tys = [ty.clone()];
        let mut rows: Vec<Vec<Pat>> = Vec::new();
        for arm in arms {
            let row = vec![lower(&arm.pat)];
            if self.useful(&rows, &row, &tys).is_none() {
                self.diags.push(Diagnostic::warning(
                    codes::UNREACHABLE_ARM,
                    "ветка никогда не выполнится: предыдущие ветки покрывают все её значения",
                    arm.pat.span,
                ));
            }
            rows.push(row);
        }
        if let Some(w) = self.useful(&rows, &[Pat::Wild], &tys) {
            self.diags.push(Diagnostic::new(
                codes::NON_EXHAUSTIVE,
                format!(
                    "`match` не покрывает все случаи: например, `{}`",
                    self.show(&w[0])
                ),
                span,
            ));
        }
    }

    fn irrefutable(&mut self, pat: &Pattern, what: &str) {
        // Skip pattern diagnostics if the pattern type contains Error (spec § 6.4).
        if self.contains_error(&pat.ty) {
            return;
        }
        let rows = vec![vec![lower(pat)]];
        if let Some(w) = self.useful(&rows, &[Pat::Wild], std::slice::from_ref(&pat.ty)) {
            self.diags.push(Diagnostic::new(
                codes::REFUTABLE_PATTERN,
                format!(
                    "образец в `{what}` может не совпасть: например, `{}`",
                    self.show(&w[0])
                ),
                pat.span,
            ));
        }
    }

    /// Whether row `q` matches a value no row of `rows` matches; if so, a
    /// witness: one pattern per column of `q`.
    fn useful(&self, rows: &[Vec<Pat>], q: &[Pat], tys: &[Ty]) -> Option<Vec<Pat>> {
        let Some((head, rest_q)) = q.split_first() else {
            return rows.is_empty().then(Vec::new);
        };
        let (ty, rest_tys) = (&tys[0], &tys[1..]);
        match head {
            Pat::Ctor(c, args) => {
                let fields = self.field_tys(c, ty, args.len());
                self.useful_ctor(rows, c, args.clone(), rest_q, &fields, rest_tys)
            }
            Pat::Wild => {
                let heads: Vec<&Ctor> = rows
                    .iter()
                    .filter_map(|r| match &r[0] {
                        Pat::Ctor(c, _) => Some(c),
                        Pat::Wild => None,
                    })
                    .collect();
                let sig = self.signature(ty);
                if let Some(sig) = &sig
                    && sig.iter().all(|(c, _)| heads.contains(&c))
                {
                    return sig.iter().find_map(|(c, fields)| {
                        let wilds = vec![Pat::Wild; fields.len()];
                        self.useful_ctor(rows, c, wilds, rest_q, fields, rest_tys)
                    });
                }
                let default: Vec<Vec<Pat>> = rows
                    .iter()
                    .filter(|r| matches!(r[0], Pat::Wild))
                    .map(|r| r[1..].to_vec())
                    .collect();
                let rest_w = self.useful(&default, rest_q, rest_tys)?;
                let missing = match &sig {
                    Some(sig) if !heads.is_empty() => sig
                        .iter()
                        .find(|(c, _)| !heads.contains(&c))
                        .map(|(c, fields)| Pat::Ctor(c.clone(), vec![Pat::Wild; fields.len()]))
                        .unwrap_or(Pat::Wild),
                    _ => Pat::Wild,
                };
                Some(std::iter::once(missing).chain(rest_w).collect())
            }
        }
    }

    /// Usefulness after specializing on constructor `c` with argument
    /// patterns `args` (of types `fields`); rebuilds the witness.
    fn useful_ctor(
        &self,
        rows: &[Vec<Pat>],
        c: &Ctor,
        args: Vec<Pat>,
        rest_q: &[Pat],
        fields: &[Ty],
        rest_tys: &[Ty],
    ) -> Option<Vec<Pat>> {
        let n = args.len();
        let specialized: Vec<Vec<Pat>> = rows
            .iter()
            .filter_map(|r| {
                let sub: Vec<Pat> = match &r[0] {
                    Pat::Ctor(c2, sub) if c2 == c => sub.clone(),
                    Pat::Ctor(..) => return None,
                    Pat::Wild => vec![Pat::Wild; n],
                };
                Some(sub.into_iter().chain(r[1..].iter().cloned()).collect())
            })
            .collect();
        let q: Vec<Pat> = args.into_iter().chain(rest_q.iter().cloned()).collect();
        let tys: Vec<Ty> = fields.iter().chain(rest_tys).cloned().collect();
        let w = self.useful(&specialized, &q, &tys)?;
        let (sub, rest) = w.split_at(n);
        Some(
            std::iter::once(Pat::Ctor(c.clone(), sub.to_vec()))
                .chain(rest.iter().cloned())
                .collect(),
        )
    }

    /// The complete constructor set of `ty` with field types, or `None` for
    /// infinite or pattern-less types.
    fn signature(&self, ty: &Ty) -> Option<Vec<(Ctor, Vec<Ty>)>> {
        match ty {
            Ty::Enum(e) => Some(
                self.enums[*e as usize]
                    .variants
                    .iter()
                    .enumerate()
                    .map(|(i, v)| (Ctor::Variant(*e, i as u32), v.fields.clone()))
                    .collect(),
            ),
            Ty::Option(t) => Some(vec![
                (Ctor::Variant(OPTION_ENUM, NONE_TAG), vec![]),
                (Ctor::Variant(OPTION_ENUM, SOME_TAG), vec![(**t).clone()]),
            ]),
            Ty::Bool => Some(vec![
                (Ctor::Bool(false), vec![]),
                (Ctor::Bool(true), vec![]),
            ]),
            Ty::Unit => Some(vec![(Ctor::Unit, vec![])]),
            Ty::Tuple(ts) => Some(vec![(Ctor::Tuple(ts.len()), ts.clone())]),
            _ => None,
        }
    }

    fn field_tys(&self, c: &Ctor, ty: &Ty, n: usize) -> Vec<Ty> {
        match (c, ty) {
            (Ctor::Variant(OPTION_ENUM, SOME_TAG), Ty::Option(t)) => vec![(**t).clone()],
            (Ctor::Variant(e, t), _) => {
                self.enums[*e as usize].variants[*t as usize].fields.clone()
            }
            (Ctor::Tuple(_), Ty::Tuple(ts)) => ts.clone(),
            _ => vec![Ty::Error; n],
        }
    }

    /// Whether `ty` contains `Ty::Error` anywhere, including inside the
    /// field types of an enum's constructors (recursively, e.g. through a
    /// tuple field), so a name bound to an error type — or an enum one of
    /// whose fields failed to lower to a real type — never cascades into a
    /// spurious pattern diagnostic (plan-2 spec § 6.4). Guards against
    /// self-recursive enums (`enum List { Cons(Int, List), Nil }`) by
    /// tracking which enums are already being visited.
    fn contains_error(&self, ty: &Ty) -> bool {
        self.contains_error_in(ty, &mut HashSet::new())
    }

    fn contains_error_in(&self, ty: &Ty, visiting: &mut HashSet<EnumId>) -> bool {
        match ty {
            Ty::Error => true,
            Ty::Tuple(ts) => ts.iter().any(|t| self.contains_error_in(t, visiting)),
            Ty::Enum(e) => {
                visiting.insert(*e)
                    && self.enums[*e as usize]
                        .variants
                        .iter()
                        .any(|v| v.fields.iter().any(|f| self.contains_error_in(f, visiting)))
            }
            _ => false,
        }
    }

    fn show(&self, p: &Pat) -> String {
        match p {
            Pat::Wild => "_".into(),
            Pat::Ctor(c, args) => {
                let args: Vec<String> = args.iter().map(|a| self.show(a)).collect();
                match c {
                    Ctor::Variant(e, t) => {
                        let name = &self.enums[*e as usize].variants[*t as usize].name;
                        if args.is_empty() {
                            name.clone()
                        } else {
                            format!("{name}({})", args.join(", "))
                        }
                    }
                    Ctor::Bool(b) => b.to_string(),
                    Ctor::Unit => "()".into(),
                    Ctor::Tuple(_) => format!("({})", args.join(", ")),
                    Ctor::Lit(text) => text.clone(),
                }
            }
        }
    }
}

fn lower(p: &Pattern) -> Pat {
    match &p.kind {
        PatternKind::Wildcard | PatternKind::Bind(_) => Pat::Wild,
        PatternKind::Lit(Lit::Bool(b)) => Pat::Ctor(Ctor::Bool(*b), vec![]),
        PatternKind::Lit(Lit::Unit) => Pat::Ctor(Ctor::Unit, vec![]),
        PatternKind::Lit(Lit::Int(n)) => Pat::Ctor(Ctor::Lit(n.to_string()), vec![]),
        PatternKind::Lit(Lit::Float(x)) => Pat::Ctor(Ctor::Lit(format!("{x:?}")), vec![]),
        PatternKind::Lit(Lit::Str(s)) => Pat::Ctor(Ctor::Lit(format!("{s:?}")), vec![]),
        PatternKind::Ctor(e, t, args) => {
            Pat::Ctor(Ctor::Variant(*e, *t), args.iter().map(lower).collect())
        }
        PatternKind::Tuple(ps) => Pat::Ctor(Ctor::Tuple(ps.len()), ps.iter().map(lower).collect()),
    }
}
