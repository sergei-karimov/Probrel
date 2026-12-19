//! Blocks and statements; `let` generalization (spec § 4.3, § 6.2).

use probrel_syntax::ast::{self, StmtKind};

use super::{Checker, R, Reason};
use crate::hir;
use crate::ty::{GenId, Scheme, Ty};

impl Checker {
    /// Checks a block in a new scope. With `expected`, the block's value
    /// (its last expression, or `()`) is checked against it.
    pub fn block(&mut self, b: &ast::Block, expected: Option<(&Ty, &Reason)>) -> R<hir::Block> {
        self.push_scope();
        let result = self.block_in_scope(b, expected);
        self.pop_scope();
        result
    }

    fn block_in_scope(
        &mut self,
        b: &ast::Block,
        expected: Option<(&Ty, &Reason)>,
    ) -> R<hir::Block> {
        let (last, init) = match b.stmts.split_last() {
            Some((last, init)) if matches!(last.kind, StmtKind::Expr(_)) => (Some(last), init),
            _ => (None, b.stmts.as_slice()),
        };
        let mut stmts = Vec::new();
        for s in init {
            stmts.push(self.stmt(s)?);
        }
        let tail = match last {
            Some(ast::Stmt {
                kind: StmtKind::Expr(e),
                ..
            }) => Some(Box::new(match expected {
                Some((t, reason)) => self.check(e, t, reason)?,
                None => self.infer(e)?,
            })),
            _ => {
                if let Some((t, reason)) = expected {
                    self.unify_at(t, &Ty::Unit, b.span, reason)?;
                }
                None
            }
        };
        Ok(hir::Block {
            stmts,
            tail,
            span: b.span,
        })
    }

    pub fn stmt(&mut self, s: &ast::Stmt) -> R<hir::Stmt> {
        match &s.kind {
            StmtKind::Let { pat, ty, value } => self.let_stmt(pat, ty.as_ref(), value),
            StmtKind::For { pat, iter, body } => {
                let elem = self.fresh();
                let iter_h = self.check(iter, &Ty::list(elem.clone()), &None)?;
                self.push_scope();
                let result = self.for_body(pat, &elem, body);
                self.pop_scope();
                let (pat, body) = result?;
                Ok(hir::Stmt::For {
                    pat,
                    iter: iter_h,
                    body,
                })
            }
            StmtKind::Expr(e) => Ok(hir::Stmt::Expr(self.infer(e)?)),
        }
    }

    fn for_body(
        &mut self,
        pat: &ast::Pattern,
        elem: &Ty,
        body: &ast::Block,
    ) -> R<(hir::Pattern, hir::Block)> {
        let pat_h = self.pattern(pat, elem)?;
        let body_h = self.block(body, None)?;
        Ok((pat_h, body_h))
    }

    /// `let p (: T)? = e`: `e` and the pattern are checked one level deeper.
    /// Then every name the pattern bound is generalized (spec § 4.3): each
    /// name's own type is generalized in turn (not the whole value's, so a
    /// variable no bound name's type mentions — e.g. one that only occurs
    /// under a wildcard — is never turned into a `Gen`), but all the names
    /// share one accumulated `gens` list rather than each starting fresh.
    /// Sharing matters when two names' types mention the same variable —
    /// e.g. two components of one tuple built from a single polymorphic
    /// value, as in `let (f, g) = dup(|z| z)`: the first name to be
    /// generalized promotes the variable to a `Gen` once, and because the
    /// list is shared, the second name still finds that `Gen` when it
    /// keeps only the ids its own type mentions, instead of seeing an
    /// already-rigid `Gen` that nothing in *its* scheme binds. That keeps
    /// both names polymorphic, and keeps the invariant that a `Gen(i)` in
    /// the resulting HIR is always bound by some name's scheme (spec § 4.5,
    /// `hir.rs`'s invariant).
    fn let_stmt(
        &mut self,
        pat: &ast::Pattern,
        ann: Option<&ast::TypeExpr>,
        value: &ast::Expr,
    ) -> R<hir::Stmt> {
        self.level += 1;
        let result = self.let_parts(pat, ann, value);
        self.level -= 1;
        let (pat_h, value_h, first_pat_local) = result?;
        let mut gens = Vec::new();
        for i in first_pat_local..self.locals.len() {
            let ty = self.locals[i].scheme.ty.clone();
            if self
                .u
                .generalize_into(&ty, self.level, &mut self.next_gen, &mut gens)
                .is_err()
            {
                // Every name of the pattern gets the error type, so that
                // nothing that uses them is reported again.
                for local in &mut self.locals[first_pat_local..] {
                    local.scheme = Scheme::mono(Ty::Error);
                }
                return Err(self.too_deep(pat.span));
            }
        }
        for local in &mut self.locals[first_pat_local..] {
            let ty = self.u.zonk(&local.scheme.ty);
            let mut used = Vec::new();
            gens_in(&ty, &mut used);
            local.scheme = Scheme {
                gens: gens
                    .iter()
                    .filter(|(id, _)| used.contains(id))
                    .copied()
                    .collect(),
                ty,
            };
        }
        Ok(hir::Stmt::Let {
            pat: pat_h,
            value: value_h,
        })
    }

    fn let_parts(
        &mut self,
        pat: &ast::Pattern,
        ann: Option<&ast::TypeExpr>,
        value: &ast::Expr,
    ) -> R<(hir::Pattern, hir::Expr, usize)> {
        let value_h = match ann {
            Some(te) => {
                let t = self.lower(te)?;
                let reason: Reason = Some((te.span, "так объявлен тип".into()));
                self.check(value, &t, &reason)?
            }
            None => self.infer(value)?,
        };
        // Locals created from here on are exactly the pattern's bindings.
        let first_pat_local = self.locals.len();
        let pat_h = self.pattern(pat, &value_h.ty.clone())?;
        Ok((pat_h, value_h, first_pat_local))
    }
}

/// `Gen` ids occurring anywhere in `t`, for filtering a shared `gens` list
/// down to the ones a particular local's own type actually mentions.
fn gens_in(t: &Ty, out: &mut Vec<GenId>) {
    match t {
        Ty::Gen(id) => out.push(*id),
        Ty::Tuple(ts) => ts.iter().for_each(|x| gens_in(x, out)),
        Ty::List(x) | Ty::Option(x) | Ty::Dist(x) | Ty::Model(x) => gens_in(x, out),
        Ty::Fn(ps, r) => {
            ps.iter().for_each(|x| gens_in(x, out));
            gens_in(r, out);
        }
        _ => {}
    }
}
