//! HIR → Core (plan-3 spec § 4): A-normal form, de Bruijn slots, built-in
//! functions resolved to `PrimOp`, tail positions marked.

use probrel_syntax::ast::{BinOp, Lit, UnOp};
use probrel_syntax::with_big_stack;
use probrel_types::hir;
use probrel_types::prelude::BuiltinId;
use probrel_types::ty::Ty;

use crate::ir::*;
use crate::synthetic;

/// Lowers a checked program. Runs on a big stack: the HIR is as deep as the
/// AST the parser accepts (1024 levels).
pub fn lower(program: &hir::Program) -> Program {
    with_big_stack(|| Lowerer::new(program).program())
}

/// An atom that may still have to be resolved: a binding's slot depends on how
/// many bindings the surrounding computation adds after it, so locals are kept
/// as absolute depth positions until the atom is placed into a node.
#[derive(Clone)]
enum Ref {
    Fixed(Atom),
    Pos(usize),
}

/// Bindings to wrap around an expression, outermost first.
type Binds = Vec<(String, Comp)>;

/// A statement lowered as far as it goes without the rest of its block.
enum Pending {
    /// `let x = e` and an expression statement: the rest goes under the bindings.
    Binds(Binds),
    /// `let pattern = e`: the rest is the body of the single arm, under the
    /// pattern's `binds` bindings.
    Pattern {
        out: Binds,
        scrutinee: Atom,
        pat: Pat,
        binds: usize,
    },
    /// `for`: the rest runs after the loop.
    For {
        out: Binds,
        list: Atom,
        name: String,
        body: Expr,
    },
}

/// How a built-in function lowers.
enum Lowering {
    /// One primitive for every type.
    Op(PrimOp),
    /// Chosen by the type of the first argument (`abs`, `min`, `max`, `clamp`) or
    /// of its elements (`sum`, `sort`).
    NumOp {
        int: PrimOp,
        float: PrimOp,
        on_elem: bool,
    },
    /// A synthetic Core function (`map`, `filter`, `fold`).
    Global(GlobalId),
    /// A `Float` constant (`inf`, `pi`).
    Const(f64),
    Sample,
    Observe,
    Factor,
    Condition,
    Infer,
}

struct Lowerer<'a> {
    hir: &'a hir::Program,
    /// One entry per binding in scope, bottom first; `Some` names a HIR local.
    scope: Vec<Option<hir::LocalId>>,
    sites: SiteId,
    temps: u32,
}

impl<'a> Lowerer<'a> {
    fn new(hir: &'a hir::Program) -> Self {
        Lowerer {
            hir,
            scope: Vec::new(),
            sites: 0,
            temps: 0,
        }
    }

    fn program(mut self) -> Program {
        let hir = self.hir;
        let enums = hir
            .enums
            .iter()
            .map(|e| EnumInfo {
                name: e.name.clone(),
                variants: e
                    .variants
                    .iter()
                    .map(|v| VariantInfo {
                        name: v.name.clone(),
                        arity: v.fields.len() as u32,
                        field_names: v.field_names.clone(),
                    })
                    .collect(),
            })
            .collect();
        let mut globals = synthetic::functions();
        debug_assert_eq!(globals.len() as GlobalId, SYNTHETIC_COUNT);
        for g in &hir.globals {
            let f = self.global(g);
            globals.push(f);
        }
        self.temps = 0;
        let main = self.block(&hir.main);
        debug_assert!(self.scope.is_empty());
        Program {
            enums,
            globals,
            main,
        }
    }

    fn global(&mut self, g: &hir::GlobalDef) -> CoreFn {
        self.temps = 0;
        let params: Vec<String> = g.params.iter().map(|&id| self.local_name(id)).collect();
        // Arguments are pushed in reverse, so `Local(0)` is the first parameter.
        for &id in g.params.iter().rev() {
            self.scope.push(Some(id));
        }
        let body = self.block(&g.body);
        self.scope.truncate(self.scope.len() - g.params.len());
        CoreFn {
            name: g.name.clone(),
            kind: g.kind,
            lam: Lam {
                arity: g.params.len() as u32,
                params,
                body,
            },
            span: g.span,
        }
    }

    // --- environment ------------------------------------------------------

    fn depth(&self) -> usize {
        self.scope.len()
    }

    fn resolve(&self, r: Ref) -> Atom {
        match r {
            Ref::Fixed(a) => a,
            Ref::Pos(pos) => Atom::Local((self.depth() - pos - 1) as Slot),
        }
    }

    fn local_name(&self, id: hir::LocalId) -> String {
        self.hir.locals[id as usize].name.clone()
    }

    /// Adds a binding and returns its depth position.
    fn bind(
        &mut self,
        name: String,
        comp: Comp,
        out: &mut Binds,
        id: Option<hir::LocalId>,
    ) -> usize {
        out.push((name, comp));
        self.scope.push(id);
        self.depth() - 1
    }

    fn temp(&mut self) -> String {
        let n = self.temps;
        self.temps += 1;
        format!("t{n}")
    }

    /// Wraps `body` in the bindings and drops them from the scope.
    fn wrap(&mut self, binds: Binds, body: Expr) -> Expr {
        self.scope.truncate(self.depth() - binds.len());
        binds
            .into_iter()
            .rev()
            .fold(body, |body, (name, comp)| Expr::Let {
                name,
                comp,
                body: Box::new(body),
            })
    }

    fn next_site(&mut self) -> SiteId {
        let s = self.sites;
        self.sites += 1;
        s
    }

    // --- expressions ------------------------------------------------------

    /// An expression that is already an atom: no computation, no binding.
    fn trivial(&self, e: &hir::Expr) -> Option<Ref> {
        match &e.kind {
            hir::ExprKind::Lit(l) => Some(Ref::Fixed(Atom::Lit(l.clone()))),
            hir::ExprKind::Local(id) => {
                let pos = self
                    .scope
                    .iter()
                    .rposition(|s| *s == Some(*id))
                    .expect("HIR local is in scope");
                Some(Ref::Pos(pos))
            }
            hir::ExprKind::Global(g) => Some(Ref::Fixed(Atom::Global(global_id(*g)))),
            hir::ExprKind::Ctor(en, v) => Some(Ref::Fixed(Atom::Ctor(
                Tag {
                    enum_id: *en,
                    variant: *v,
                },
                self.variant_arity(*en, *v),
            ))),
            hir::ExprKind::Builtin(id) => Some(Ref::Fixed(self.builtin_atom(*id, &e.ty))),
            _ => None,
        }
    }

    /// The expression's value as an atom; its computations land in `out`.
    fn ref_of(&mut self, e: &hir::Expr, out: &mut Binds) -> Ref {
        if let Some(r) = self.trivial(e) {
            return r;
        }
        let comp = self.comp(e, out);
        let name = self.temp();
        Ref::Pos(self.bind(name, comp, out, None))
    }

    /// Several operands: every binding is added before any atom is resolved,
    /// so the slots account for all of them.
    fn refs(&mut self, es: &[hir::Expr], out: &mut Binds) -> Vec<Atom> {
        let mut refs = Vec::with_capacity(es.len());
        for e in es {
            refs.push(self.ref_of(e, out));
        }
        refs.into_iter().map(|r| self.resolve(r)).collect()
    }

    /// The expression as one computation; operands land in `out`.
    fn comp(&mut self, e: &hir::Expr, out: &mut Binds) -> Comp {
        let kind = self.comp_kind(e, out);
        Comp { kind, span: e.span }
    }

    fn comp_kind(&mut self, e: &hir::Expr, out: &mut Binds) -> CompKind {
        if let Some(r) = self.trivial(e) {
            return CompKind::Atom(self.resolve(r));
        }
        match &e.kind {
            hir::ExprKind::Tuple(items) => CompKind::Tuple(self.refs(items, out)),
            hir::ExprKind::List(items) => CompKind::List(self.refs(items, out)),
            hir::ExprKind::Field {
                base,
                enum_id,
                index,
                arity,
            } => {
                let base_ref = self.ref_of(base, out);
                let base = self.resolve(base_ref);
                let pat = Pat::Ctor(
                    Tag {
                        enum_id: *enum_id,
                        variant: 0,
                    },
                    (0..*arity).map(|_| Pat::Bind).collect(),
                );
                CompKind::Nested(Box::new(Expr::Match(
                    base,
                    vec![Arm {
                        pat,
                        binds: *arity,
                        body: Expr::Ret(Atom::Local(*index)),
                    }],
                )))
            }
            hir::ExprKind::RecordUpdate {
                base,
                fields,
                enum_id,
            } => {
                let base_ref = self.ref_of(base, out);
                let base_atom = self.resolve(base_ref);
                let arity = fields.len() as u32;
                let mut args = Vec::with_capacity(fields.len());
                for (index, field) in fields.iter().enumerate() {
                    let r = if let Some(field) = field {
                        self.ref_of(field, out)
                    } else {
                        let pat = Pat::Ctor(
                            Tag {
                                enum_id: *enum_id,
                                variant: 0,
                            },
                            (0..arity).map(|_| Pat::Bind).collect(),
                        );
                        let comp = Comp {
                            kind: CompKind::Nested(Box::new(Expr::Match(
                                base_atom.clone(),
                                vec![Arm {
                                    pat,
                                    binds: arity,
                                    body: Expr::Ret(Atom::Local(index as Slot)),
                                }],
                            ))),
                            span: e.span,
                        };
                        let name = self.temp();
                        Ref::Pos(self.bind(name, comp, out, None))
                    };
                    args.push(r);
                }
                CompKind::CtorApp(
                    Tag {
                        enum_id: *enum_id,
                        variant: 0,
                    },
                    args.into_iter().map(|r| self.resolve(r)).collect(),
                )
            }
            hir::ExprKind::Call { callee, args } => self.call(callee, args, out),
            hir::ExprKind::CallModel { model, args, mode } => {
                let args = self.refs(args, out);
                match mode {
                    hir::ModelCall::Run => {
                        CompKind::RunModel(global_id(*model), args, self.next_site())
                    }
                    hir::ModelCall::Make => CompKind::MkModel(global_id(*model), args),
                }
            }
            hir::ExprKind::Lambda { params, body } => {
                let names: Vec<String> = params.iter().map(|&id| self.local_name(id)).collect();
                for &id in params.iter().rev() {
                    self.scope.push(Some(id));
                }
                let lam_body = self.tail(body);
                self.scope.truncate(self.depth() - params.len());
                CompKind::Lam(Box::new(Lam {
                    arity: params.len() as u32,
                    params: names,
                    body: lam_body,
                }))
            }
            hir::ExprKind::Unary { op, expr } => {
                let op = match op {
                    UnOp::Not => PrimOp::Not,
                    UnOp::Neg if is_float(&expr.ty) => PrimOp::FloatNeg,
                    UnOp::Neg => PrimOp::IntNeg,
                };
                let a = self.ref_of(expr, out);
                CompKind::Prim(op, vec![self.resolve(a)])
            }
            hir::ExprKind::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs, out),
            // `if`, `match` and blocks in a value position keep their shape and
            // run under the `LetK` frame of the binding that needs them.
            hir::ExprKind::If { .. } | hir::ExprKind::Match { .. } | hir::ExprKind::Block(_) => {
                CompKind::Nested(Box::new(self.tail(e)))
            }
            hir::ExprKind::Lit(_)
            | hir::ExprKind::Local(_)
            | hir::ExprKind::Global(_)
            | hir::ExprKind::Ctor(..)
            | hir::ExprKind::Builtin(_) => unreachable!("handled by `trivial`"),
        }
    }

    fn binary(&mut self, op: BinOp, lhs: &hir::Expr, rhs: &hir::Expr, out: &mut Binds) -> CompKind {
        // `&&` and `||` short-circuit, so the right operand becomes a branch.
        if matches!(op, BinOp::And | BinOp::Or) {
            let cond = self.ref_of(lhs, out);
            let cond = self.resolve(cond);
            let right = self.tail(rhs);
            let stop = Expr::Ret(Atom::Lit(Lit::Bool(matches!(op, BinOp::Or))));
            let (then, else_) = match op {
                BinOp::And => (right, stop),
                _ => (stop, right),
            };
            return CompKind::Nested(Box::new(Expr::If(cond, Box::new(then), Box::new(else_))));
        }
        let float = is_float(&lhs.ty);
        let op = match (op, float) {
            (BinOp::Eq, _) => PrimOp::Eq,
            (BinOp::Ne, _) => PrimOp::Ne,
            (BinOp::Lt, false) => PrimOp::IntLt,
            (BinOp::Lt, true) => PrimOp::FloatLt,
            (BinOp::Le, false) => PrimOp::IntLe,
            (BinOp::Le, true) => PrimOp::FloatLe,
            (BinOp::Gt, false) => PrimOp::IntGt,
            (BinOp::Gt, true) => PrimOp::FloatGt,
            (BinOp::Ge, false) => PrimOp::IntGe,
            (BinOp::Ge, true) => PrimOp::FloatGe,
            (BinOp::Add, false) => PrimOp::IntAdd,
            (BinOp::Add, true) => PrimOp::FloatAdd,
            (BinOp::Sub, false) => PrimOp::IntSub,
            (BinOp::Sub, true) => PrimOp::FloatSub,
            (BinOp::Mul, false) => PrimOp::IntMul,
            (BinOp::Mul, true) => PrimOp::FloatMul,
            (BinOp::Div, false) => PrimOp::IntDiv,
            (BinOp::Div, true) => PrimOp::FloatDiv,
            (BinOp::Rem, false) => PrimOp::IntRem,
            (BinOp::Rem, true) => PrimOp::FloatRem,
            (BinOp::And | BinOp::Or, _) => unreachable!("short-circuited above"),
        };
        // Both operands are resolved from the final depth: the left one may
        // have been bound before the right one's bindings existed.
        let l = self.ref_of(lhs, out);
        let r = self.ref_of(rhs, out);
        CompKind::Prim(op, vec![self.resolve(l), self.resolve(r)])
    }

    /// A call: built-in, constructor or ordinary function.
    fn call(&mut self, callee: &hir::Expr, args: &[hir::Expr], out: &mut Binds) -> CompKind {
        match &callee.kind {
            hir::ExprKind::Builtin(id) => self.builtin_call(*id, args, out),
            hir::ExprKind::Ctor(en, v) => CompKind::CtorApp(
                Tag {
                    enum_id: *en,
                    variant: *v,
                },
                self.refs(args, out),
            ),
            _ => {
                let f = self.ref_of(callee, out);
                let args = self.refs(args, out);
                CompKind::App(self.resolve(f), args)
            }
        }
    }

    fn builtin_call(&mut self, id: BuiltinId, args: &[hir::Expr], out: &mut Binds) -> CompKind {
        let float = args
            .first()
            .map(|a| match self.builtin(id) {
                Lowering::NumOp { on_elem: true, .. } => is_float(elem_ty(&a.ty)),
                _ => is_float(&a.ty),
            })
            .unwrap_or(false);
        match self.builtin(id) {
            Lowering::Op(op) => CompKind::Prim(op, self.refs(args, out)),
            Lowering::NumOp { int, float: f, .. } => {
                CompKind::Prim(if float { f } else { int }, self.refs(args, out))
            }
            Lowering::Global(g) => {
                let args = self.refs(args, out);
                CompKind::App(Atom::Global(g), args)
            }
            Lowering::Const(x) => CompKind::Atom(Atom::Lit(Lit::Float(x))),
            Lowering::Sample => {
                let args = self.refs(args, out);
                CompKind::Sample(args[0].clone(), self.next_site())
            }
            Lowering::Observe => {
                let args = self.refs(args, out);
                CompKind::Observe(args[0].clone(), args[1].clone(), self.next_site())
            }
            Lowering::Factor => {
                let args = self.refs(args, out);
                CompKind::Factor(args[0].clone())
            }
            // `condition(b)` is `factor(0.0)` or `factor(-inf)`.
            Lowering::Condition => {
                let args = self.refs(args, out);
                let keep = factor_comp(0.0);
                let drop = factor_comp(f64::NEG_INFINITY);
                CompKind::Nested(Box::new(Expr::If(
                    args[0].clone(),
                    Box::new(Expr::Tail(keep)),
                    Box::new(Expr::Tail(drop)),
                )))
            }
            Lowering::Infer => {
                let args = self.refs(args, out);
                CompKind::Infer(args[0].clone(), args[1].clone(), self.next_site())
            }
        }
    }

    /// An expression whose value is the result of the enclosing function (or
    /// of the enclosing `Nested`): no frame is needed.
    fn tail(&mut self, e: &hir::Expr) -> Expr {
        if let Some(r) = self.trivial(e) {
            return Expr::Ret(self.resolve(r));
        }
        match &e.kind {
            hir::ExprKind::Block(b) => self.block(b),
            hir::ExprKind::If { cond, then, else_ } => {
                let mut out = Binds::new();
                let c = self.ref_of(cond, &mut out);
                let c = self.resolve(c);
                let then = self.block(then);
                let else_ = match else_ {
                    Some(e) => self.tail(e),
                    None => Expr::Ret(Atom::Lit(Lit::Unit)),
                };
                let node = Expr::If(c, Box::new(then), Box::new(else_));
                self.wrap(out, node)
            }
            hir::ExprKind::Match { scrutinee, arms } => {
                let mut out = Binds::new();
                let s = self.ref_of(scrutinee, &mut out);
                let s = self.resolve(s);
                let arms = arms.iter().map(|a| self.arm(a)).collect();
                self.wrap(out, Expr::Match(s, arms))
            }
            _ => {
                let mut out = Binds::new();
                let comp = self.comp(e, &mut out);
                // `Tail(Nested(e))` and `e` evaluate identically — both leave
                // the value to the frame the caller pushed — so drop the layer.
                let node = match comp.kind {
                    CompKind::Nested(inner) => *inner,
                    kind => Expr::Tail(Comp {
                        kind,
                        span: comp.span,
                    }),
                };
                self.wrap(out, node)
            }
        }
    }

    fn arm(&mut self, a: &hir::Arm) -> Arm {
        let mut ids = Vec::new();
        collect_binds(&a.pat, &mut ids);
        let pat = self.pat(&a.pat);
        let body = self.under_pattern(&ids, |this| this.tail(&a.body));
        Arm {
            pat,
            binds: ids.len() as u32,
            body,
        }
    }

    /// Runs `f` with the pattern's bindings in scope. They enter in reverse, so
    /// the first binding of the pattern is `Local(0)`.
    fn under_pattern<R>(&mut self, ids: &[hir::LocalId], f: impl FnOnce(&mut Self) -> R) -> R {
        for &id in ids.iter().rev() {
            self.scope.push(Some(id));
        }
        let r = f(self);
        self.scope.truncate(self.depth() - ids.len());
        r
    }

    fn pat(&self, p: &hir::Pattern) -> Pat {
        match &p.kind {
            hir::PatternKind::Wildcard => Pat::Wildcard,
            hir::PatternKind::Bind(_) => Pat::Bind,
            hir::PatternKind::Lit(l) => Pat::Lit(l.clone()),
            hir::PatternKind::Ctor(en, v, args) => Pat::Ctor(
                Tag {
                    enum_id: *en,
                    variant: *v,
                },
                args.iter().map(|a| self.pat(a)).collect(),
            ),
            hir::PatternKind::Tuple(items) => {
                Pat::Tuple(items.iter().map(|a| self.pat(a)).collect())
            }
        }
    }

    // --- statements -------------------------------------------------------

    fn block(&mut self, b: &hir::Block) -> Expr {
        self.stmts(&b.stmts, b.tail.as_deref())
    }

    /// Lowers a statement sequence in a loop: a block may hold any number of
    /// statements, and each of them adds a level to the Core chain, so the
    /// depth of this function must not depend on their count.
    ///
    /// The statements are lowered front to back, which fixes the scope, the
    /// temporaries and the sites; what each of them wraps around the rest of
    /// the block waits in `pending` until the tail is lowered, and is then
    /// applied back to front.
    fn stmts(&mut self, stmts: &[hir::Stmt], tail: Option<&hir::Expr>) -> Expr {
        let mut pending = Vec::with_capacity(stmts.len());
        for stmt in stmts {
            pending.push(self.stmt(stmt));
        }
        let mut rest = match tail {
            Some(e) => self.tail(e),
            None => Expr::Ret(Atom::Lit(Lit::Unit)),
        };
        while let Some(stmt) = pending.pop() {
            rest = self.close(stmt, rest);
        }
        rest
    }

    /// Lowers one statement up to the point where the rest of its block is
    /// needed, leaving its bindings in scope for the statements that follow.
    fn stmt(&mut self, stmt: &hir::Stmt) -> Pending {
        let mut out = Binds::new();
        match stmt {
            hir::Stmt::Let {
                pat:
                    hir::Pattern {
                        kind: hir::PatternKind::Bind(id),
                        ..
                    },
                value,
            } => {
                let comp = self.comp(value, &mut out);
                let name = self.local_name(*id);
                self.bind(name, comp, &mut out, Some(*id));
                Pending::Binds(out)
            }
            hir::Stmt::Let { pat, value } => {
                // An irrefutable pattern (plan 2 reports P0403 otherwise):
                // one `match` arm destructures it.
                let v = self.ref_of(value, &mut out);
                let scrutinee = self.resolve(v);
                let mut ids = Vec::new();
                collect_binds(pat, &mut ids);
                let pat = self.pat(pat);
                // The pattern's bindings enter in reverse, so the first one is
                // `Local(0)`; `close` drops them again.
                for &id in ids.iter().rev() {
                    self.scope.push(Some(id));
                }
                Pending::Pattern {
                    out,
                    scrutinee,
                    pat,
                    binds: ids.len(),
                }
            }
            hir::Stmt::For { pat, iter, body } => {
                let list = self.ref_of(iter, &mut out);
                let list = self.resolve(list);
                let (name, id) = match &pat.kind {
                    hir::PatternKind::Bind(id) => (self.local_name(*id), Some(*id)),
                    _ => (self.temp(), None),
                };
                self.scope.push(id);
                let mut ids = Vec::new();
                if id.is_none() {
                    collect_binds(pat, &mut ids);
                }
                let loop_body = if ids.is_empty() {
                    self.block(body)
                } else {
                    let core_pat = self.pat(pat);
                    let inner = self.under_pattern(&ids, |this| this.block(body));
                    Expr::Match(
                        Atom::Local(0),
                        vec![Arm {
                            pat: core_pat,
                            binds: ids.len() as u32,
                            body: inner,
                        }],
                    )
                };
                self.scope.pop();
                Pending::For {
                    out,
                    list,
                    name,
                    body: loop_body,
                }
            }
            hir::Stmt::Expr(e) => {
                let comp = self.comp(e, &mut out);
                let name = self.temp();
                self.bind(name, comp, &mut out, None);
                Pending::Binds(out)
            }
        }
    }

    /// Wraps a lowered statement around the rest of its block and takes its
    /// bindings out of scope.
    fn close(&mut self, stmt: Pending, rest: Expr) -> Expr {
        match stmt {
            Pending::Binds(out) => self.wrap(out, rest),
            Pending::Pattern {
                out,
                scrutinee,
                pat,
                binds,
            } => {
                self.scope.truncate(self.depth() - binds);
                let node = Expr::Match(
                    scrutinee,
                    vec![Arm {
                        pat,
                        binds: binds as u32,
                        body: rest,
                    }],
                );
                self.wrap(out, node)
            }
            Pending::For {
                out,
                list,
                name,
                body,
            } => {
                let node = Expr::For {
                    list,
                    name,
                    body: Box::new(body),
                    rest: Box::new(rest),
                };
                self.wrap(out, node)
            }
        }
    }

    // --- built-ins --------------------------------------------------------

    fn variant_arity(&self, en: u32, v: u32) -> u32 {
        self.hir.enums[en as usize].variants[v as usize]
            .fields
            .len() as u32
    }

    /// A built-in used as a value: its type decides the numeric primitives.
    fn builtin_atom(&self, id: BuiltinId, ty: &Ty) -> Atom {
        match self.builtin(id) {
            Lowering::Op(op) => Atom::Builtin(op),
            Lowering::NumOp {
                int,
                float,
                on_elem,
            } => {
                let arg = match ty {
                    Ty::Fn(params, _) => params.first(),
                    _ => None,
                };
                let arg = arg.map(|t| if on_elem { elem_ty(t) } else { t });
                Atom::Builtin(if arg.is_some_and(is_float) {
                    float
                } else {
                    int
                })
            }
            Lowering::Global(g) => Atom::Global(g),
            Lowering::Const(x) => Atom::Lit(Lit::Float(x)),
            Lowering::Sample
            | Lowering::Observe
            | Lowering::Factor
            | Lowering::Condition
            | Lowering::Infer => {
                unreachable!("plan 2 rejects an effect built-in used as a value")
            }
        }
    }

    fn builtin(&self, id: BuiltinId) -> Lowering {
        let num = |int: PrimOp, float: PrimOp| Lowering::NumOp {
            int,
            float,
            on_elem: false,
        };
        match self.hir.builtins[id as usize].name {
            "sample" => Lowering::Sample,
            "observe" => Lowering::Observe,
            "factor" => Lowering::Factor,
            "condition" => Lowering::Condition,
            "infer" => Lowering::Infer,
            "Bernoulli" => Lowering::Op(PrimOp::Bernoulli),
            "Categorical" => Lowering::Op(PrimOp::Categorical),
            "UniformInt" => Lowering::Op(PrimOp::UniformInt),
            "Binomial" => Lowering::Op(PrimOp::Binomial),
            "Poisson" => Lowering::Op(PrimOp::Poisson),
            "Normal" => Lowering::Op(PrimOp::Normal),
            "Uniform" => Lowering::Op(PrimOp::Uniform),
            "Beta" => Lowering::Op(PrimOp::Beta),
            "Gamma" => Lowering::Op(PrimOp::Gamma),
            "Exponential" => Lowering::Op(PrimOp::Exponential),
            "prob" => Lowering::Op(PrimOp::Prob),
            "log_prob" => Lowering::Op(PrimOp::LogProb),
            "mean" => Lowering::Op(PrimOp::Mean),
            "variance" => Lowering::Op(PrimOp::Variance),
            "quantile" => Lowering::Op(PrimOp::Quantile),
            "table" => Lowering::Op(PrimOp::Table),
            "samples" => Lowering::Op(PrimOp::Samples),
            "log_evidence" => Lowering::Op(PrimOp::LogEvidence),
            "ess" => Lowering::Op(PrimOp::Ess),
            "to_float" => Lowering::Op(PrimOp::ToFloat),
            "floor" => Lowering::Op(PrimOp::Floor),
            "round" => Lowering::Op(PrimOp::Round),
            "abs" => num(PrimOp::IntAbs, PrimOp::FloatAbs),
            "min" => num(PrimOp::IntMin, PrimOp::FloatMin),
            "max" => num(PrimOp::IntMax, PrimOp::FloatMax),
            "exp" => Lowering::Op(PrimOp::Exp),
            "log" => Lowering::Op(PrimOp::Log),
            "sqrt" => Lowering::Op(PrimOp::Sqrt),
            "pow" => Lowering::Op(PrimOp::Pow),
            "ceil" => Lowering::Op(PrimOp::Ceil),
            "trunc" => Lowering::Op(PrimOp::Trunc),
            "clamp" => num(PrimOp::IntClamp, PrimOp::FloatClamp),
            "log1p" => Lowering::Op(PrimOp::Log1p),
            "expm1" => Lowering::Op(PrimOp::Expm1),
            "log2" => Lowering::Op(PrimOp::Log2),
            "log10" => Lowering::Op(PrimOp::Log10),
            "sigmoid" => Lowering::Op(PrimOp::Sigmoid),
            "logit" => Lowering::Op(PrimOp::Logit),
            "logsumexp" => Lowering::Op(PrimOp::Logsumexp),
            "lgamma" => Lowering::Op(PrimOp::Lgamma),
            "div_floor" => Lowering::Op(PrimOp::DivFloor),
            "mod_floor" => Lowering::Op(PrimOp::ModFloor),
            "inf" => Lowering::Const(f64::INFINITY),
            "pi" => Lowering::Const(std::f64::consts::PI),
            "len" => Lowering::Op(PrimOp::Len),
            "range" => Lowering::Op(PrimOp::Range),
            "map" => Lowering::Global(MAP),
            "filter" => Lowering::Global(FILTER),
            "fold" => Lowering::Global(FOLD),
            "sum" => Lowering::NumOp {
                int: PrimOp::IntSum,
                float: PrimOp::FloatSum,
                on_elem: true,
            },
            "sort" => Lowering::NumOp {
                int: PrimOp::IntSort,
                float: PrimOp::FloatSort,
                on_elem: true,
            },
            "zip" => Lowering::Op(PrimOp::Zip),
            "head" => Lowering::Op(PrimOp::Head),
            "tail" => Lowering::Op(PrimOp::Tail),
            "reverse" => Lowering::Op(PrimOp::Reverse),
            "get" => Lowering::Op(PrimOp::Get),
            "append" => Lowering::Op(PrimOp::Append),
            "is_empty" => Lowering::Op(PrimOp::IsEmpty),
            "insert" => Lowering::Op(PrimOp::Insert),
            "remove" => Lowering::Op(PrimOp::Remove),
            "set" => Lowering::Op(PrimOp::Set),
            "take" => Lowering::Op(PrimOp::Take),
            "drop" => Lowering::Op(PrimOp::Drop),
            "last" => Lowering::Op(PrimOp::Last),
            "contains" => Lowering::Op(PrimOp::Contains),
            "count" => Lowering::Global(COUNT),
            "any" => Lowering::Global(ANY),
            "all" => Lowering::Global(ALL),
            "find" => Lowering::Global(FIND),
            "index_of" => Lowering::Op(PrimOp::IndexOf),
            "lookup" => Lowering::Op(PrimOp::Lookup),
            "unwrap_or" => Lowering::Op(PrimOp::UnwrapOr),
            "concat" => Lowering::Op(PrimOp::Concat),
            "to_string" => Lowering::Op(PrimOp::ToString),
            "print" => Lowering::Op(PrimOp::Print),
            name => unreachable!("built-in `{name}` has no lowering"),
        }
    }
}

/// User globals follow the synthetic ones, with no renumbering (§ 4.3).
fn global_id(g: hir::GlobalId) -> GlobalId {
    SYNTHETIC_COUNT + g
}

fn factor_comp(log_w: f64) -> Comp {
    Comp {
        kind: CompKind::Factor(Atom::Lit(Lit::Float(log_w))),
        span: probrel_syntax::Span::default(),
    }
}

fn is_float(ty: &Ty) -> bool {
    matches!(ty, Ty::Float)
}

/// The element type of a list; the type itself when it is not a list.
fn elem_ty(ty: &Ty) -> &Ty {
    match ty {
        Ty::List(t) => t,
        other => other,
    }
}

/// The pattern's bindings, in order of appearance.
fn collect_binds(p: &hir::Pattern, out: &mut Vec<hir::LocalId>) {
    match &p.kind {
        hir::PatternKind::Wildcard | hir::PatternKind::Lit(_) => {}
        hir::PatternKind::Bind(id) => out.push(*id),
        hir::PatternKind::Ctor(_, _, args) => {
            for a in args {
                collect_binds(a, out);
            }
        }
        hir::PatternKind::Tuple(items) => {
            for i in items {
                collect_binds(i, out);
            }
        }
    }
}
