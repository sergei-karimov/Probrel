//! Names used as values, calls, UFCS methods, model calls and effects
//! (spec § 5.2, § 6.2–6.3). Call-position rules follow the resolved binding,
//! not the written name: a local `sample` is an ordinary value.

use kestrel_syntax::ast::{self, ExprKind, FnKind, Ident};
use kestrel_syntax::{Diagnostic, Span};

use super::{Checker, Ctx, R, Res};
use crate::codes;
use crate::hir::{self, ModelCall};
use crate::prelude::BuiltinKind;
use crate::ty::Ty;

impl Checker {
    /// A name used as a value. `in_call` is true when it is the callee of a
    /// call (or the method name of a UFCS call).
    pub fn value_ref(&mut self, name: &str, span: Span, in_call: bool) -> R<hir::Expr> {
        let Some(res) = self.lookup(name) else {
            if in_call {
                if let Some(&enum_id) = self.enum_ids.get(name) {
                    if self.enums[enum_id as usize].record_fields().is_some() {
                        return Err(self.error(Diagnostic::new(
                            codes::RECORD_POSITIONAL,
                            format!("запись `{name}` не имеет позиционного конструктора; используйте `{name} {{ ... }}`"),
                            span,
                        )));
                    }
                }
            }
            return Err(self.unknown_name(name, span));
        };
        let (kind, ty) = match res {
            Res::Local(id) => {
                let scheme = self.locals[id as usize].scheme.clone();
                (
                    hir::ExprKind::Local(id),
                    self.u.instantiate(&scheme, self.level),
                )
            }
            Res::Global(id) => {
                let sig = &self.globals[id as usize];
                if sig.kind == FnKind::Model && !in_call {
                    return Err(self.not_callable_value(&format!("модель `{name}`"), span));
                }
                let scheme = sig.scheme.clone();
                (
                    hir::ExprKind::Global(id),
                    self.u.instantiate(&scheme, self.level),
                )
            }
            Res::Ctor(en, tag) => {
                let fields = self.enums[en as usize].variants[tag as usize]
                    .fields
                    .clone();
                let ty = if fields.is_empty() {
                    Ty::Enum(en)
                } else {
                    Ty::func(fields, Ty::Enum(en))
                };
                (hir::ExprKind::Ctor(en, tag), ty)
            }
            Res::Builtin(id) => {
                let builtin = &self.builtins[id as usize];
                if builtin.kind == BuiltinKind::Effect && !in_call {
                    return Err(self.not_callable_value(&format!("`{name}`"), span));
                }
                let scheme = builtin.scheme.clone();
                (
                    hir::ExprKind::Builtin(id),
                    self.u.instantiate(&scheme, self.level),
                )
            }
        };
        Ok(hir::Expr { kind, ty, span })
    }

    fn not_callable_value(&mut self, what: &str, span: Span) -> super::Reported {
        let d = Diagnostic::new(
            codes::NOT_IN_CALL_POSITION,
            format!("{what} можно только вызвать, но не использовать как значение"),
            span,
        );
        self.error(d)
    }

    /// `receiver.name(args)` is `name(receiver, args)`; `receiver.name` is
    /// `name(receiver)` (spec § 4.5).
    pub fn method(
        &mut self,
        receiver: &ast::Expr,
        name: &Ident,
        args: Option<&[ast::Expr]>,
        span: Span,
        wants_model: bool,
    ) -> R<hir::Expr> {
        if args.is_none() {
            let base = self.infer(receiver)?;
            if let Ty::Enum(enum_id) = self.u.resolve(&base.ty) {
                if let Some(fields) = self.enums[enum_id as usize].record_fields() {
                    if let Some(index) = fields.iter().position(|f| f == &name.name) {
                        return Ok(hir::Expr {
                            ty: self.enums[enum_id as usize].variants[0].fields[index].clone(),
                            kind: hir::ExprKind::Field {
                                base: Box::new(base),
                                enum_id,
                                index: index as u32,
                                arity: fields.len() as u32,
                            },
                            span,
                        });
                    }
                    return Err(self.error(Diagnostic::new(
                        codes::UNKNOWN_FIELD,
                        format!("неизвестное поле `{}` записи", name.name),
                        name.span,
                    )));
                }
            }
            if matches!(self.u.resolve(&base.ty), Ty::Error) {
                return Ok(hir::Expr { kind: hir::ExprKind::Field { base: Box::new(base), enum_id: 0, index: 0, arity: 0 }, ty: Ty::Error, span });
            }
        }
        let callee = ast::Expr {
            kind: ExprKind::Var(name.name.clone()),
            span: name.span,
        };
        let all: Vec<&ast::Expr> = std::iter::once(receiver)
            .chain(args.unwrap_or_default())
            .collect();
        self.call(&callee, &all, span, wants_model)
    }

    /// `wants_model`: the call sits where a `Model<…>` is expected (see
    /// `model_call`).
    pub fn call(
        &mut self,
        callee: &ast::Expr,
        args: &[&ast::Expr],
        span: Span,
        wants_model: bool,
    ) -> R<hir::Expr> {
        let name = match &callee.kind {
            ExprKind::Var(n) | ExprKind::UName(n) => Some(n.as_str()),
            _ => None,
        };
        let callee_h = match name {
            Some(n) => {
                match self.lookup(n) {
                    Some(Res::Global(id)) if self.globals[id as usize].kind == FnKind::Model => {
                        return self.model_call(id, args, span, wants_model);
                    }
                    Some(Res::Builtin(id))
                        if self.builtins[id as usize].kind == BuiltinKind::Effect
                            && self.ctx == Ctx::Pure =>
                    {
                        let d = Diagnostic::new(
                            codes::EFFECT_OUTSIDE_MODEL,
                            format!("`{n}` допустим только внутри `model`"),
                            callee.span,
                        );
                        return Err(self.error(d));
                    }
                    _ => {}
                }
                self.value_ref(n, callee.span, true)?
            }
            None => self.infer(callee)?,
        };
        let (param_tys, ret) = self.callee_type(&callee_h, args.len())?;
        let args_h = self.check_args(args, param_tys, span)?;
        Ok(hir::Expr {
            kind: hir::ExprKind::Call {
                callee: Box::new(callee_h),
                args: args_h,
            },
            ty: ret,
            span,
        })
    }

    /// The parameter and result types of a callee, or K0203. `None`
    /// parameters mean "unknown after an earlier error".
    fn callee_type(&mut self, callee: &hir::Expr, n_args: usize) -> R<(Option<Vec<Ty>>, Ty)> {
        match self.u.resolve(&callee.ty) {
            Ty::Fn(ps, r) => Ok((Some(ps), *r)),
            Ty::Error => Ok((None, Ty::Error)),
            v @ Ty::Var(_) => {
                let ps: Vec<Ty> = (0..n_args).map(|_| self.fresh()).collect();
                let r = self.fresh();
                self.unify_at(&v, &Ty::func(ps.clone(), r.clone()), callee.span, &None)?;
                Ok((Some(ps), r))
            }
            other => {
                let t = self.show(&[&other]).remove(0);
                let d = Diagnostic::new(
                    codes::NOT_A_FUNCTION,
                    format!("вызывается не функция: тип `{t}`"),
                    callee.span,
                );
                Err(self.error(d))
            }
        }
    }

    /// Checks arguments left to right against the parameter types (spec
    /// § 6.2), after checking their number (K0202).
    fn check_args(
        &mut self,
        args: &[&ast::Expr],
        params: Option<Vec<Ty>>,
        span: Span,
    ) -> R<Vec<hir::Expr>> {
        let Some(params) = params else {
            return args.iter().map(|a| self.infer(a)).collect();
        };
        if params.len() != args.len() {
            let d = Diagnostic::new(
                codes::ARG_COUNT,
                format!(
                    "неверное число аргументов: ожидалось {}, передано {}",
                    params.len(),
                    args.len()
                ),
                span,
            );
            return Err(self.error(d));
        }
        args.iter()
            .zip(&params)
            .map(|(a, p)| self.check(a, p, &None))
            .collect()
    }

    /// A call of a `model` (spec § 6.3): `Make` (a `Model<T>` value) in the
    /// pure context, and inside a model where a `Model<…>` is expected (the
    /// model argument of `infer`, a `Model<T>` parameter, `let m: Model<T>`);
    /// `Run` everywhere else inside a model.
    fn model_call(
        &mut self,
        id: hir::GlobalId,
        args: &[&ast::Expr],
        span: Span,
        wants_model: bool,
    ) -> R<hir::Expr> {
        let scheme = self.globals[id as usize].scheme.clone();
        let Ty::Fn(params, ret) = self.u.instantiate(&scheme, self.level) else {
            unreachable!("signatures are function types")
        };
        let args_h = self.check_args(args, Some(params), span)?;
        let (mode, ty) = if self.ctx == Ctx::Model && !wants_model {
            (ModelCall::Run, *ret)
        } else {
            (ModelCall::Make, Ty::model(*ret))
        };
        Ok(hir::Expr {
            kind: hir::ExprKind::CallModel {
                model: id,
                args: args_h,
                mode,
            },
            ty,
            span,
        })
    }
}
