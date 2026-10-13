//! Pass C (spec § 4.5): defaulting, then every type in HIR replaced by its
//! final form.

use crate::hir::*;
use crate::unify::Unifier;

pub(crate) fn finish(u: &mut Unifier, p: &mut Program) {
    u.default_all();
    for local in &mut p.locals {
        local.scheme.ty = u.zonk(&local.scheme.ty);
    }
    for g in &mut p.globals {
        block(u, &mut g.body);
    }
    block(u, &mut p.main);
}

fn block(u: &Unifier, b: &mut Block) {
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

fn expr(u: &Unifier, e: &mut Expr) {
    e.ty = u.zonk(&e.ty);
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

fn pattern(u: &Unifier, p: &mut Pattern) {
    p.ty = u.zonk(&p.ty);
    match &mut p.kind {
        PatternKind::Ctor(_, _, args) | PatternKind::Tuple(args) => {
            args.iter_mut().for_each(|a| pattern(u, a));
        }
        PatternKind::Wildcard | PatternKind::Bind(_) | PatternKind::Lit(_) => {}
    }
}
