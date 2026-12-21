//! Names used as values, calls, UFCS methods, model calls and effects
//! (spec § 5.2, § 6.2–6.3). Call-position rules follow the resolved binding,
//! not the written name: a local `sample` is an ordinary value.

use probrel_syntax::ast::{self, ExprKind, FnKind, Ident};
use probrel_syntax::{Diagnostic, Span};

use super::{Checker, Ctx, R, Res};
use crate::codes;
use crate::hir::{self, ModelCall};
use crate::prelude::{BuiltinKind, OPTION_ENUM, SOME_TAG};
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
            Res::Ctor(en, tag) if en == OPTION_ENUM => {
                let t = self.fresh();
                let ty = if tag == SOME_TAG {
                    Ty::func(vec![t.clone()], Ty::option(t))
                } else {
                    Ty::option(t)
                };
                (hir::ExprKind::Ctor(en, tag), ty)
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
        args: Option<&[ast::Arg]>,
        span: Span,
        wants_model: bool,
    ) -> R<hir::Expr> {
        // Without arguments `receiver.name` is a field when the receiver is a
        // record, so the type of the receiver decides. Inferring it, and then
        // again as an argument of the call, doubled the work on every link of
        // `d.abs.abs.abs…` (issue #13).
        let mut prepared = None;
        if args.is_none() {
            match &receiver.kind {
                // A function is never a record.
                ExprKind::Lambda { .. } => {}
                // `check` hands the parameter type into these forms, so they
                // are checked against it again below. What the first look
                // found is kept, so that the receivers nested inside them are
                // looked at once each, not once per enclosing link.
                ExprKind::Block(_)
                | ExprKind::Match { .. }
                | ExprKind::If { else_: Some(_), .. } => {
                    let key = (receiver.span.start, receiver.span.end);
                    if !self.not_records.contains(&key) {
                        let base = self.infer(receiver)?;
                        if let Ok(field) = self.field(base, name, span)? {
                            return Ok(field);
                        }
                        self.not_records.insert(key);
                    }
                }
                // Anything else `check` infers and unifies, so the receiver
                // is used as it was inferred here.
                _ => {
                    let base = self.infer(receiver)?;
                    match self.field(base, name, span)? {
                        Ok(field) => return Ok(field),
                        Err(base) => prepared = Some(base),
                    }
                }
            }
        }
        let callee = ast::Expr {
            kind: ExprKind::Var(name.name.clone()),
            span: name.span,
        };
        let receiver_arg = ast::Arg {
            name: None,
            value: receiver.clone(),
            span: receiver.span,
        };
        let all: Vec<ast::Arg> = std::iter::once(receiver_arg)
            .chain(args.unwrap_or_default().iter().cloned())
            .collect();
        if let Some(base) = prepared {
            self.prepared = Some((&all[0].value as *const ast::Expr, base));
        }
        let result = self.call(&callee, &all, span, wants_model);
        // Not taken if the call failed before its arguments.
        self.prepared = None;
        result
    }

    /// `base.name` as a field of a record, P0107 if the record has no such
    /// field, or `base` back if it is not a record.
    fn field(
        &mut self,
        base: hir::Expr,
        name: &Ident,
        span: Span,
    ) -> R<Result<hir::Expr, hir::Expr>> {
        let resolved = self.u.resolve(&base.ty);
        if let Ty::Enum(enum_id) = resolved
            && let Some(fields) = self.enums[enum_id as usize].record_fields()
        {
            let Some(index) = fields.iter().position(|f| f == &name.name) else {
                return Err(self.error(Diagnostic::new(
                    codes::UNKNOWN_FIELD,
                    format!("неизвестное поле `{}` записи", name.name),
                    name.span,
                )));
            };
            let arity = fields.len() as u32;
            return Ok(Ok(hir::Expr {
                ty: self.enums[enum_id as usize].variants[0].fields[index].clone(),
                kind: hir::ExprKind::Field {
                    base: Box::new(base),
                    enum_id,
                    index: index as u32,
                    arity,
                },
                span,
            }));
        }
        if matches!(resolved, Ty::Error) {
            return Ok(Ok(hir::Expr {
                kind: hir::ExprKind::Field {
                    base: Box::new(base),
                    enum_id: 0,
                    index: 0,
                    arity: 0,
                },
                ty: Ty::Error,
                span,
            }));
        }
        Ok(Err(base))
    }

    /// The receiver prepared by `method` if `e` is the argument it stands for.
    pub(super) fn take_prepared(&mut self, e: &ast::Expr) -> Option<hir::Expr> {
        match &self.prepared {
            Some((at, _)) if std::ptr::eq(*at, e) => self.prepared.take().map(|(_, h)| h),
            _ => None,
        }
    }

    /// `wants_model`: the call sits where a `Model<…>` is expected (see
    /// `model_call`).
    pub fn call(
        &mut self,
        callee: &ast::Expr,
        args: &[ast::Arg],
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
        let names = name.and_then(|n| match self.lookup(n) {
            Some(Res::Global(id)) => Some(self.globals[id as usize].param_names.clone()),
            _ => None,
        });
        let ordered = self.order_args(args, names.as_deref(), span)?;
        let args_h = self.check_args(&ordered, param_tys, span)?;
        Ok(hir::Expr {
            kind: hir::ExprKind::Call {
                callee: Box::new(callee_h),
                args: args_h,
            },
            ty: ret,
            span,
        })
    }

    /// The parameter and result types of a callee, or P0203. `None`
    /// parameters mean "unknown after an earlier error".
    fn callee_type(&mut self, callee: &hir::Expr, n_args: usize) -> R<(Option<Vec<Ty>>, Ty)> {
        match self.u.resolve(&callee.ty) {
            Ty::Fn(ps, r) => Ok((Some(ps.to_vec()), Ty::clone(&r))),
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
    /// § 6.2), after checking their number (P0202).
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
        args: &[ast::Arg],
        span: Span,
        wants_model: bool,
    ) -> R<hir::Expr> {
        let scheme = self.globals[id as usize].scheme.clone();
        let Ty::Fn(params, ret) = self.u.instantiate(&scheme, self.level) else {
            unreachable!("signatures are function types")
        };
        let names = self.globals[id as usize].param_names.clone();
        let ordered = self.order_args(args, Some(&names), span)?;
        let args_h = self.check_args(&ordered, Some(params.to_vec()), span)?;
        let (mode, ty) = if self.ctx == Ctx::Model && !wants_model {
            (ModelCall::Run, Ty::clone(&ret))
        } else {
            (ModelCall::Make, Ty::model(Ty::clone(&ret)))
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

    fn order_args<'a>(
        &mut self,
        args: &'a [ast::Arg],
        names: Option<&[String]>,
        span: Span,
    ) -> R<Vec<&'a ast::Expr>> {
        if args.iter().all(|a| a.name.is_none()) {
            return Ok(args.iter().map(|a| &a.value).collect());
        }
        let Some(names) = names else {
            let arg = args.iter().find(|a| a.name.is_some()).unwrap();
            let name = arg.name.as_ref().unwrap();
            return Err(self.error(Diagnostic::new(
                codes::BAD_NAMED_ARGUMENT,
                format!(
                    "неверный именованный аргумент `{}`: имя параметра недоступно",
                    name.name
                ),
                name.span,
            )));
        };
        let mut used = vec![false; names.len()];
        let mut ordered: Vec<Option<&ast::Expr>> = vec![None; names.len()];
        let mut next_pos = 0;
        for arg in args {
            let index = if let Some(name) = &arg.name {
                let Some(index) = names.iter().position(|n| n == &name.name) else {
                    return Err(self.error(Diagnostic::new(
                        codes::BAD_NAMED_ARGUMENT,
                        format!(
                            "неверный именованный аргумент `{}`: такого параметра нет",
                            name.name
                        ),
                        name.span,
                    )));
                };
                index
            } else {
                while next_pos < used.len() && used[next_pos] {
                    next_pos += 1;
                }
                if next_pos >= names.len() {
                    return Err(self.error(Diagnostic::new(
                        codes::ARG_COUNT,
                        format!(
                            "неверное число аргументов: ожидалось {}, передано {}",
                            names.len(),
                            args.len()
                        ),
                        span,
                    )));
                }
                next_pos
            };
            if used[index] {
                let shown = arg
                    .name
                    .as_ref()
                    .map(|n| n.name.as_str())
                    .unwrap_or("позиционный");
                return Err(self.error(Diagnostic::new(
                    codes::BAD_NAMED_ARGUMENT,
                    format!("неверный именованный аргумент `{shown}`: аргумент указан повторно"),
                    arg.span,
                )));
            }
            used[index] = true;
            ordered[index] = Some(&arg.value);
        }
        if used.iter().any(|x| !x) {
            let missing = names
                .iter()
                .enumerate()
                .find_map(|(i, name)| (!used[i]).then_some(name.as_str()))
                .unwrap_or("<неизвестен>");
            return Err(self.error(Diagnostic::new(
                codes::BAD_NAMED_ARGUMENT,
                format!("неверный именованный аргумент: не указан параметр `{missing}`"),
                span,
            )));
        }
        Ok(ordered.into_iter().map(Option::unwrap).collect())
    }
}
