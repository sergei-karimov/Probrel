//! Pass C (spec § 4.5): defaulting, then every type in HIR replaced by its
//! final form.
//!
//! A type can grow past `MAX_TYPE_DEPTH` or `MAX_TYPE_SIZE` through
//! variables bound one at a time, none of them deep or large on its own. Such
//! a type becomes `Ty::Error`, and the outermost expression that has it gets
//! P0207 or P0208.

use probrel_syntax::{Diagnostic, Span};

use crate::hir::*;
use crate::ty::Ty;
use crate::unify::Unifier;

struct Cx<'u> {
    u: &'u Unifier,
    diags: Vec<Diagnostic>,
    /// Inside an expression already reported.
    reported: bool,
}

pub(crate) fn finish(u: &mut Unifier, p: &mut Program) -> Vec<Diagnostic> {
    u.default_all();
    for local in &mut p.locals {
        local.scheme.ty = u.zonk(&local.scheme.ty);
    }
    let mut cx = Cx {
        u,
        diags: Vec::new(),
        reported: false,
    };
    for g in &mut p.globals {
        block(&mut cx, &mut g.body);
    }
    block(&mut cx, &mut p.main);
    cx.diags
}

impl Cx<'_> {
    fn zonk(&mut self, ty: &Ty, span: Span) -> (Ty, bool) {
        match self.u.try_zonk(ty) {
            Ok(t) => (t, false),
            Err(err) => {
                let first = !self.reported;
                if first {
                    self.diags.push(crate::infer::past_bound(&err, span));
                    self.reported = true;
                }
                (Ty::Error, first)
            }
        }
    }
}

fn block(u: &mut Cx, b: &mut Block) {
    for s in &mut b.stmts {
        match s {
            Stmt::Let { pat, value } => {
                pattern(u, pat);
                expr(u, value);
            }
            Stmt::For { pat, iter, body } => {
                pattern(u, pat);
                expr(u, iter);
                block(u, body);
            }
            Stmt::Expr(e) => expr(u, e),
        }
    }
    if let Some(tail) = &mut b.tail {
        expr(u, tail);
    }
}

fn expr(u: &mut Cx, e: &mut Expr) {
    let (ty, reported_here) = u.zonk(&e.ty, e.span);
    e.ty = ty;
    inside(u, e);
    if reported_here {
        u.reported = false;
    }
}

fn inside(u: &mut Cx, e: &mut Expr) {
    match &mut e.kind {
        ExprKind::Lit(_)
        | ExprKind::Local(_)
        | ExprKind::Global(_)
        | ExprKind::Ctor(..)
        | ExprKind::Builtin(_) => {}
        ExprKind::Tuple(es) | ExprKind::List(es) => es.iter_mut().for_each(|x| expr(u, x)),
        ExprKind::Block(b) => block(u, b),
        ExprKind::Call { callee, args } => {
            expr(u, callee);
            args.iter_mut().for_each(|x| expr(u, x));
        }
        ExprKind::Field { base, .. } => expr(u, base),
        ExprKind::RecordUpdate { base, fields, .. } => {
            expr(u, base);
            fields.iter_mut().flatten().for_each(|x| expr(u, x));
        }
        ExprKind::CallModel { args, .. } => args.iter_mut().for_each(|x| expr(u, x)),
        ExprKind::Lambda { body, .. } => expr(u, body),
        ExprKind::Unary { expr: inner, .. } => expr(u, inner),
        ExprKind::Binary { lhs, rhs, .. } => {
            expr(u, lhs);
            expr(u, rhs);
        }
        ExprKind::If { cond, then, else_ } => {
            expr(u, cond);
            block(u, then);
            if let Some(e) = else_ {
                expr(u, e);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            expr(u, scrutinee);
            for arm in arms {
                pattern(u, &mut arm.pat);
                expr(u, &mut arm.body);
            }
        }
    }
}

fn pattern(u: &mut Cx, p: &mut Pattern) {
    let (ty, reported_here) = u.zonk(&p.ty, p.span);
    p.ty = ty;
    match &mut p.kind {
        PatternKind::Ctor(_, _, args) | PatternKind::Tuple(args) => {
            args.iter_mut().for_each(|a| pattern(u, a));
        }
        PatternKind::Wildcard | PatternKind::Bind(_) | PatternKind::Lit(_) => {}
    }
    if reported_here {
        u.reported = false;
    }
}
