//! Expressions: `infer` and `check` modes (spec § 6.1–6.2).

use probrel_syntax::ast::{self, BinOp, ExprKind, LambdaParam, Lit, UnOp};

use super::{Checker, Ctx, R, Reason};
use crate::annot::{TypeScope, lower_type};
use crate::hir;
use crate::ty::{Scheme, Ty};

pub(crate) fn lit_ty(l: &Lit) -> Ty {
    match l {
        Lit::Int(_) => Ty::Int,
        Lit::Float(_) => Ty::Float,
        Lit::Bool(_) => Ty::Bool,
        Lit::Str(_) => Ty::Str,
        Lit::Unit => Ty::Unit,
    }
}

impl Checker {
    /// Infers the type of `e`.
    pub fn infer(&mut self, e: &ast::Expr) -> R<hir::Expr> {
        if let Some(h) = self.take_prepared(e) {
            return Ok(h);
        }
        let span = e.span;
        let (kind, ty) = match &e.kind {
            ExprKind::Lit(l) => (hir::ExprKind::Lit(l.clone()), lit_ty(l)),
            ExprKind::Var(name) | ExprKind::UName(name) => {
                return self.value_ref(name, span, false);
            }
            ExprKind::Tuple(es) => {
                let hs = es.iter().map(|x| self.infer(x)).collect::<R<Vec<_>>>()?;
                let ty = Ty::Tuple(hs.iter().map(|h| h.ty.clone()).collect());
                (hir::ExprKind::Tuple(hs), ty)
            }
            ExprKind::List(es) => {
                let mut hs = Vec::new();
                let elem = match es.first() {
                    None => self.fresh(),
                    Some(first) => {
                        let h = self.infer(first)?;
                        let ty = h.ty.clone();
                        hs.push(h);
                        ty
                    }
                };
                if let Some(first) = es.first() {
                    let reason: Reason = Some((first.span, "тип первого элемента".into()));
                    for x in &es[1..] {
                        hs.push(self.check(x, &elem, &reason)?);
                    }
                }
                (hir::ExprKind::List(hs), Ty::list(elem))
            }
            ExprKind::RecordLit { name, fields, base } => {
                return self.record_lit(name, fields, base.as_deref(), span);
            }
            ExprKind::Block(b) => {
                let h = self.block(b, None)?;
                let ty = h.tail.as_ref().map_or(Ty::Unit, |t| t.ty.clone());
                (hir::ExprKind::Block(h), ty)
            }
            ExprKind::Call { callee, args } => {
                return self.call(callee, args, span, false);
            }
            ExprKind::Method {
                receiver,
                name,
                args,
            } => return self.method(receiver, name, args.as_deref(), span, false),
            ExprKind::Unary { op, expr } => {
                let operand_ty = match op {
                    UnOp::Neg => self.fresh_num(),
                    UnOp::Not => Ty::Bool,
                };
                let h = self.check(expr, &operand_ty, &None)?;
                (
                    hir::ExprKind::Unary {
                        op: *op,
                        expr: Box::new(h),
                    },
                    operand_ty,
                )
            }
            ExprKind::Binary { op, lhs, rhs } => return self.binary(*op, lhs, rhs, span),
            ExprKind::Lambda { params, body } => return self.lambda(params, body, None, span),
            ExprKind::If { cond, then, else_ } => {
                return self.if_expr(cond, then, else_.as_deref(), None, span);
            }
            ExprKind::Match { scrutinee, arms } => {
                return self.match_expr(scrutinee, arms, None, span);
            }
        };
        Ok(hir::Expr { kind, ty, span })
    }

    /// Checks `e` against `expected`; `reason` explains where it came from.
    pub fn check(&mut self, e: &ast::Expr, expected: &Ty, reason: &Reason) -> R<hir::Expr> {
        let span = e.span;
        if let Some(h) = self.take_prepared(e) {
            // A receiver is prepared only in a form that `check` infers and
            // unifies, like below, unless a model is expected here: a call
            // then builds the model instead of running it, so it is inferred
            // again.
            let model_call = matches!(e.kind, ExprKind::Call { .. } | ExprKind::Method { .. });
            if !(model_call && self.expects_model(expected)) {
                self.unify_at(expected, &h.ty, span, reason)?;
                return Ok(h);
            }
        }
        match &e.kind {
            ExprKind::Lambda { params, body } => {
                return self.lambda(params, body, Some((expected, reason)), span);
            }
            ExprKind::If {
                cond,
                then,
                else_: Some(else_),
            } => return self.if_expr(cond, then, Some(else_), Some((expected, reason)), span),
            ExprKind::Match { scrutinee, arms } => {
                return self.match_expr(scrutinee, arms, Some((expected, reason)), span);
            }
            ExprKind::Block(b) => {
                let h = self.block(b, Some((expected, reason)))?;
                return Ok(hir::Expr {
                    kind: hir::ExprKind::Block(h),
                    ty: expected.clone(),
                    span,
                });
            }
            ExprKind::Call { callee, args } if self.expects_model(expected) => {
                let h = self.call(callee, args, span, true)?;
                self.unify_at(expected, &h.ty, span, reason)?;
                return Ok(h);
            }
            ExprKind::Method {
                receiver,
                name,
                args,
            } if self.expects_model(expected) => {
                let h = self.method(receiver, name, args.as_deref(), span, true)?;
                self.unify_at(expected, &h.ty, span, reason)?;
                return Ok(h);
            }
            _ => {}
        }
        let h = self.infer(e)?;
        self.unify_at(expected, &h.ty, span, reason)?;
        Ok(h)
    }

    fn binary(
        &mut self,
        op: BinOp,
        lhs: &ast::Expr,
        rhs: &ast::Expr,
        span: probrel_syntax::Span,
    ) -> R<hir::Expr> {
        let (lh, rh, ty) = match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                let n = self.fresh_num();
                let lh = self.check(lhs, &n, &None)?;
                let rh = self.check(rhs, &n, &None)?;
                (lh, rh, n)
            }
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                let n = self.fresh_num();
                let lh = self.check(lhs, &n, &None)?;
                let rh = self.check(rhs, &n, &None)?;
                (lh, rh, Ty::Bool)
            }
            BinOp::Eq | BinOp::Ne => {
                let lh = self.infer(lhs)?;
                let reason: Reason = Some((lhs.span, "тип левой части".into()));
                let rh = self.check(rhs, &lh.ty.clone(), &reason)?;
                (lh, rh, Ty::Bool)
            }
            BinOp::And | BinOp::Or => {
                let lh = self.check(lhs, &Ty::Bool, &None)?;
                let rh = self.check(rhs, &Ty::Bool, &None)?;
                (lh, rh, Ty::Bool)
            }
        };
        Ok(hir::Expr {
            kind: hir::ExprKind::Binary {
                op,
                lhs: Box::new(lh),
                rhs: Box::new(rh),
            },
            ty,
            span,
        })
    }

    /// Lambdas are always pure (spec § 6.3). Against an expected function
    /// type of the same arity, parameters take the expected types.
    fn lambda(
        &mut self,
        params: &[LambdaParam],
        body: &ast::Expr,
        expected: Option<(&Ty, &Reason)>,
        span: probrel_syntax::Span,
    ) -> R<hir::Expr> {
        let expected_fn = expected.and_then(|(t, _)| match self.u.resolve(t) {
            Ty::Fn(ps, r) if ps.len() == params.len() => Some((ps, Ty::clone(&r))),
            _ => None,
        });
        let mut param_tys = Vec::new();
        for (i, p) in params.iter().enumerate() {
            let annotated = match &p.ty {
                Some(te) => Some(self.lower(te)?),
                None => None,
            };
            let ty = match (&expected_fn, annotated) {
                (Some((ps, _)), Some(a)) => {
                    self.unify_at(&ps[i], &a, p.name.span, &None)?;
                    a
                }
                (Some((ps, _)), None) => ps[i].clone(),
                (None, Some(a)) => a,
                (None, None) => self.fresh(),
            };
            param_tys.push(ty);
        }
        self.push_scope();
        let ids: Vec<_> = params
            .iter()
            .zip(&param_tys)
            .map(|(p, t)| self.bind_local(&p.name.name, Scheme::mono(t.clone()), p.name.span))
            .collect();
        let saved = self.ctx;
        self.ctx = Ctx::Pure;
        let body_h = match &expected_fn {
            Some((_, r)) => self.check(body, r, &None),
            None => self.infer(body),
        };
        self.ctx = saved;
        self.pop_scope();
        let body_h = body_h?;
        let ty = Ty::func(param_tys, body_h.ty.clone());
        let h = hir::Expr {
            kind: hir::ExprKind::Lambda {
                params: ids,
                body: Box::new(body_h),
            },
            ty: ty.clone(),
            span,
        };
        if let (Some((t, reason)), None) = (expected, &expected_fn) {
            self.unify_at(t, &ty, span, reason)?;
        }
        Ok(h)
    }

    fn if_expr(
        &mut self,
        cond: &ast::Expr,
        then: &ast::Block,
        else_: Option<&ast::Expr>,
        expected: Option<(&Ty, &Reason)>,
        span: probrel_syntax::Span,
    ) -> R<hir::Expr> {
        let cond_h = self.check(cond, &Ty::Bool, &None)?;
        let Some(else_) = else_ else {
            let reason: Reason = Some((span, "у `if` без `else` значение ветки — `()`".into()));
            let then_h = self.block(then, Some((&Ty::Unit, &reason)))?;
            let h = hir::Expr {
                kind: hir::ExprKind::If {
                    cond: Box::new(cond_h),
                    then: then_h,
                    else_: None,
                },
                ty: Ty::Unit,
                span,
            };
            if let Some((t, reason)) = expected {
                self.unify_at(t, &Ty::Unit, span, reason)?;
            }
            return Ok(h);
        };
        let (then_h, else_h, ty) = match expected {
            Some((t, reason)) => {
                let then_h = self.block(then, Some((t, reason)))?;
                let else_h = self.check(else_, t, reason)?;
                (then_h, else_h, t.clone())
            }
            None => {
                let then_h = self.block(then, None)?;
                let ty = then_h.tail.as_ref().map_or(Ty::Unit, |t| t.ty.clone());
                let reason: Reason = Some((then.span, "тип первой ветки".into()));
                let else_h = self.check(else_, &ty, &reason)?;
                (then_h, else_h, ty)
            }
        };
        Ok(hir::Expr {
            kind: hir::ExprKind::If {
                cond: Box::new(cond_h),
                then: then_h,
                else_: Some(Box::new(else_h)),
            },
            ty,
            span,
        })
    }

    fn match_expr(
        &mut self,
        scrutinee: &ast::Expr,
        arms: &[ast::Arm],
        expected: Option<(&Ty, &Reason)>,
        span: probrel_syntax::Span,
    ) -> R<hir::Expr> {
        let scrut = self.infer(scrutinee)?;
        let mut result: Option<(Ty, Reason)> = expected.map(|(t, r)| (t.clone(), r.clone()));
        let mut arms_h = Vec::new();
        for arm in arms {
            self.push_scope();
            let checked = self.arm(arm, &scrut.ty, &mut result);
            self.pop_scope();
            arms_h.push(checked?);
        }
        let ty = match result {
            Some((t, _)) => t,
            None => self.fresh(),
        };
        Ok(hir::Expr {
            kind: hir::ExprKind::Match {
                scrutinee: Box::new(scrut),
                arms: arms_h,
            },
            ty,
            span,
        })
    }

    /// One arm: the first arm fixes the result type unless it is expected.
    fn arm(
        &mut self,
        arm: &ast::Arm,
        scrut_ty: &Ty,
        result: &mut Option<(Ty, Reason)>,
    ) -> R<hir::Arm> {
        let pat = self.pattern(&arm.pat, scrut_ty)?;
        let body = match result {
            Some((t, reason)) => {
                let (t, reason) = (t.clone(), reason.clone());
                self.check(&arm.body, &t, &reason)?
            }
            None => {
                let h = self.infer(&arm.body)?;
                *result = Some((
                    h.ty.clone(),
                    Some((arm.body.span, "тип первой ветки".into())),
                ));
                h
            }
        };
        Ok(hir::Arm { pat, body })
    }

    /// Inside a model, whether a call checked against `expected` should build
    /// a `Model<…>` value instead of running the model (spec § 6.3).
    fn expects_model(&self, expected: &Ty) -> bool {
        self.ctx == Ctx::Model && matches!(self.u.resolve(expected), Ty::Model(_))
    }

    /// Lowers a written type in the current signature's generic scope.
    pub fn lower(&mut self, te: &ast::TypeExpr) -> R<Ty> {
        let scope = TypeScope {
            enums: &self.enum_ids,
            gens: &self.gen_scope,
        };
        lower_type(te, &scope).map_err(|d| self.error(d))
    }
}

impl Checker {
    fn record_lit(
        &mut self,
        name: &ast::Ident,
        fields: &[ast::RecordExprField],
        base: Option<&ast::Expr>,
        span: probrel_syntax::Span,
    ) -> R<hir::Expr> {
        let Some(&enum_id) = self.enum_ids.get(&name.name) else {
            return Err(self.error(probrel_syntax::Diagnostic::new(
                crate::codes::UNKNOWN_NAME,
                format!("неизвестная запись `{}`", name.name),
                name.span,
            )));
        };
        let def = &self.enums[enum_id as usize];
        let Some(field_names) = def.record_fields() else {
            return Err(self.error(probrel_syntax::Diagnostic::new(
                crate::codes::UNKNOWN_NAME,
                format!("`{}` не является записью", name.name),
                name.span,
            )));
        };
        let field_names = field_names.to_vec();
        let field_types = def.variants[0].fields.clone();
        let base_h = base
            .map(|b| self.check(b, &Ty::Enum(enum_id), &None))
            .transpose()?;
        let mut values: Vec<Option<hir::Expr>> = (0..field_names.len()).map(|_| None).collect();
        for field in fields {
            let Some(index) = field_names.iter().position(|n| n == &field.name.name) else {
                return Err(self.error(probrel_syntax::Diagnostic::new(
                    crate::codes::UNKNOWN_FIELD,
                    format!(
                        "неизвестное поле `{}` записи `{}`",
                        field.name.name, name.name
                    ),
                    field.name.span,
                )));
            };
            if values[index].is_some() {
                return Err(self.error(probrel_syntax::Diagnostic::new(
                    crate::codes::DUPLICATE_FIELD,
                    format!("поле `{}` задано дважды", field.name.name),
                    field.name.span,
                )));
            }
            values[index] = Some(self.check(&field.value, &field_types[index], &None)?);
        }
        if base_h.is_none() && values.iter().any(Option::is_none) {
            let index = values.iter().position(Option::is_none).unwrap();
            return Err(self.error(probrel_syntax::Diagnostic::new(
                crate::codes::MISSING_FIELD,
                format!("не заполнено поле `{}`", field_names[index]),
                span,
            )));
        }
        if let Some(base) = base_h {
            return Ok(hir::Expr {
                kind: hir::ExprKind::RecordUpdate {
                    base: Box::new(base),
                    fields: values,
                    enum_id,
                },
                ty: Ty::Enum(enum_id),
                span,
            });
        }
        let args = values.into_iter().map(Option::unwrap).collect::<Vec<_>>();
        let callee_ty = Ty::func(field_types, Ty::Enum(enum_id));
        let callee = hir::Expr {
            kind: hir::ExprKind::Ctor(enum_id, 0),
            ty: callee_ty,
            span: name.span,
        };
        Ok(hir::Expr {
            kind: hir::ExprKind::Call {
                callee: Box::new(callee),
                args,
            },
            ty: Ty::Enum(enum_id),
            span,
        })
    }
}
