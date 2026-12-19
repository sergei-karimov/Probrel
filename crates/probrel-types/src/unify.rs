//! Union-find unification with levels (Rémy) and the built-in `Num`
//! constraint (plan-2 spec § 4.2–4.3, § 4.5).

use std::collections::{HashMap, HashSet};
use std::ops::Deref;
use std::rc::Rc;
use std::sync::Arc;

use crate::limits::{MAX_TYPE_DEPTH, MAX_TYPE_SIZE};
use crate::ty::{GenId, GenInfo, Scheme, Ty, TyVar};

#[derive(Clone, Debug)]
enum VarState {
    Unbound {
        level: u32,
        num: bool,
    },
    /// Shared, so that a walk can hold on to it while it binds variables.
    Link(Rc<Ty>),
}

/// Why two types failed to unify. The caller turns it into a diagnostic,
/// printing the two original types it tried to unify.
#[derive(Clone, Debug, PartialEq)]
pub enum UnifyError {
    /// Different type constructors somewhere inside (P0201).
    Mismatch,
    /// A variable would contain itself (P0204).
    Occurs,
    /// A `Num` variable met a non-numeric type (P0205); the offending type.
    NotNum(Ty),
    /// Two function types with different parameter counts.
    Arity { left: usize, right: usize },
    /// A type deeper than `MAX_TYPE_DEPTH` (P0207): the walk stopped there.
    TooDeep,
    /// A type larger than `MAX_TYPE_SIZE` (P0208): the walk stopped there.
    TooLarge,
}

impl UnifyError {
    /// Whether the error is a bound of `limits` rather than a type error.
    pub fn is_past_bound(&self) -> bool {
        matches!(self, UnifyError::TooDeep | UnifyError::TooLarge)
    }
}

/// A type with the links at its head followed: borrowed from the caller, or
/// a link's target, shared with the variable.
enum Head<'t> {
    Borrowed(&'t Ty),
    Linked(Rc<Ty>),
}

impl Deref for Head<'_> {
    type Target = Ty;

    fn deref(&self) -> &Ty {
        match self {
            Head::Borrowed(t) => t,
            Head::Linked(t) => t,
        }
    }
}

/// The nodes one walk over a type has reached so far, each counted as often
/// as it was reached: a walk stops past `MAX_TYPE_SIZE` of them, however few
/// distinct nodes share them.
#[derive(Default)]
struct Walk {
    reached: usize,
}

impl Walk {
    /// Admits `t`, reached `depth` constructors from the root. A constructor
    /// at `MAX_TYPE_DEPTH` makes the type one level too deep.
    fn enter(&mut self, t: &Ty, depth: usize) -> Result<(), UnifyError> {
        self.enter_pair(t, t, depth)
    }

    /// Admits `a` and `b`, compared with each other, as one node: past the
    /// bound, both types are.
    fn enter_pair(&mut self, a: &Ty, b: &Ty, depth: usize) -> Result<(), UnifyError> {
        if depth >= MAX_TYPE_DEPTH && (has_children(a) || has_children(b)) {
            return Err(UnifyError::TooDeep);
        }
        self.reached += 1;
        if self.reached > MAX_TYPE_SIZE {
            return Err(UnifyError::TooLarge);
        }
        Ok(())
    }
}

fn has_children(t: &Ty) -> bool {
    matches!(
        t,
        Ty::Tuple(_) | Ty::List(_) | Ty::Option(_) | Ty::Dist(_) | Ty::Model(_) | Ty::Fn(..)
    )
}

#[derive(Default)]
pub struct Unifier {
    vars: Vec<VarState>,
}

impl Unifier {
    pub fn new() -> Unifier {
        Unifier::default()
    }

    pub fn fresh(&mut self, level: u32, num: bool) -> Ty {
        self.vars.push(VarState::Unbound { level, num });
        Ty::Var(TyVar(self.vars.len() as u32 - 1))
    }

    /// Whether `v` is an unbound variable carrying the `Num` constraint.
    pub fn is_num(&self, v: TyVar) -> bool {
        matches!(self.vars[v.0 as usize], VarState::Unbound { num: true, .. })
    }

    /// Follows links at the head of `ty` only.
    pub fn resolve(&self, ty: &Ty) -> Ty {
        self.head(ty).clone()
    }

    fn head<'t>(&self, ty: &'t Ty) -> Head<'t> {
        let mut head = Head::Borrowed(ty);
        while let Ty::Var(v) = &*head {
            match &self.vars[v.0 as usize] {
                VarState::Link(next) => head = Head::Linked(next.clone()),
                VarState::Unbound { .. } => break,
            }
        }
        head
    }

    /// Replaces every linked variable in `ty`, recursively; `Ty::Error` if
    /// the result would be past a bound of `limits`.
    pub fn zonk(&self, ty: &Ty) -> Ty {
        self.try_zonk(ty).unwrap_or(Ty::Error)
    }

    /// `zonk`, or `TooDeep` / `TooLarge`. The parts without a linked
    /// variable stay shared with `ty`.
    pub fn try_zonk(&self, ty: &Ty) -> Result<Ty, UnifyError> {
        Ok(self
            .zonk_node(ty, 0, &mut Walk::default())?
            .unwrap_or_else(|| ty.clone()))
    }

    /// `t` zonked, or `None` if that is `t` itself.
    fn zonk_node(&self, t: &Ty, depth: usize, walk: &mut Walk) -> Result<Option<Ty>, UnifyError> {
        let head = self.head(t);
        walk.enter(&head, depth)?;
        let depth = depth + 1;
        let changed = match &*head {
            Ty::Tuple(elems) => self.zonk_all(elems, depth, walk)?.map(Ty::Tuple),
            Ty::List(e) => self.zonk_part(e, depth, walk)?.map(Ty::List),
            Ty::Option(e) => self.zonk_part(e, depth, walk)?.map(Ty::Option),
            Ty::Dist(e) => self.zonk_part(e, depth, walk)?.map(Ty::Dist),
            Ty::Model(e) => self.zonk_part(e, depth, walk)?.map(Ty::Model),
            Ty::Fn(params, ret) => {
                let new_params = self.zonk_all(params, depth, walk)?;
                let new_ret = self.zonk_part(ret, depth, walk)?;
                (new_params.is_some() || new_ret.is_some()).then(|| {
                    Ty::Fn(
                        new_params.unwrap_or_else(|| params.clone()),
                        new_ret.unwrap_or_else(|| ret.clone()),
                    )
                })
            }
            _ => None,
        };
        Ok(match head {
            Head::Borrowed(_) => changed,
            Head::Linked(target) => Some(changed.unwrap_or_else(|| (*target).clone())),
        })
    }

    fn zonk_part(
        &self,
        t: &Arc<Ty>,
        depth: usize,
        walk: &mut Walk,
    ) -> Result<Option<Arc<Ty>>, UnifyError> {
        Ok(self.zonk_node(t, depth, walk)?.map(Arc::new))
    }

    fn zonk_all(
        &self,
        ts: &Arc<[Ty]>,
        depth: usize,
        walk: &mut Walk,
    ) -> Result<Option<Arc<[Ty]>>, UnifyError> {
        let mut changed: Option<Vec<Ty>> = None;
        for (i, t) in ts.iter().enumerate() {
            match (self.zonk_node(t, depth, walk)?, &mut changed) {
                (Some(z), Some(out)) => out.push(z),
                (Some(z), None) => {
                    let mut out = ts[..i].to_vec();
                    out.push(z);
                    changed = Some(out);
                }
                (None, Some(out)) => out.push(t.clone()),
                (None, None) => {}
            }
        }
        Ok(changed.map(Arc::from))
    }

    /// The bound of `limits` that `ty`, links followed, is past, if any.
    pub fn past_bound(&self, ty: &Ty) -> Option<UnifyError> {
        self.unbound_vars(ty).err()
    }

    pub fn unify(&mut self, a: &Ty, b: &Ty) -> Result<(), UnifyError> {
        self.unify_from(a, b, 0, &mut Walk::default())
    }

    /// Unifies `a` and `b`, `depth` constructors below the roots. The walk
    /// counts one node per pair it compares, and the nodes of every type it
    /// binds a variable to.
    fn unify_from(
        &mut self,
        a: &Ty,
        b: &Ty,
        depth: usize,
        walk: &mut Walk,
    ) -> Result<(), UnifyError> {
        let (a, b) = (self.head(a), self.head(b));
        match (&*a, &*b) {
            (Ty::Error, _) | (_, Ty::Error) => return Ok(()),
            (Ty::Var(x), Ty::Var(y)) if x == y => return Ok(()),
            (Ty::Var(x), Ty::Var(y)) => {
                let (lx, nx) = self.unbound(*x);
                let (ly, ny) = self.unbound(*y);
                self.vars[y.0 as usize] = VarState::Unbound {
                    level: lx.min(ly),
                    num: nx || ny,
                };
                self.vars[x.0 as usize] = VarState::Link(Rc::new((*b).clone()));
                return Ok(());
            }
            (Ty::Var(v), t) | (t, Ty::Var(v)) => return self.bind(*v, t, walk),
            _ => {}
        }
        walk.enter_pair(&a, &b, depth)?;
        let depth = depth + 1;
        match (&*a, &*b) {
            (Ty::Int, Ty::Int)
            | (Ty::Float, Ty::Float)
            | (Ty::Bool, Ty::Bool)
            | (Ty::Str, Ty::Str)
            | (Ty::Unit, Ty::Unit) => Ok(()),
            (Ty::Gen(x), Ty::Gen(y)) if x == y => Ok(()),
            (Ty::Enum(x), Ty::Enum(y)) if x == y => Ok(()),
            (Ty::List(x), Ty::List(y))
            | (Ty::Option(x), Ty::Option(y))
            | (Ty::Dist(x), Ty::Dist(y))
            | (Ty::Model(x), Ty::Model(y)) => self.unify_from(x, y, depth, walk),
            (Ty::Tuple(xs), Ty::Tuple(ys)) if xs.len() == ys.len() => {
                for (x, y) in xs.iter().zip(ys.iter()) {
                    self.unify_from(x, y, depth, walk)?;
                }
                Ok(())
            }
            (Ty::Fn(xs, xr), Ty::Fn(ys, yr)) => {
                if xs.len() != ys.len() {
                    return Err(UnifyError::Arity {
                        left: xs.len(),
                        right: ys.len(),
                    });
                }
                for (x, y) in xs.iter().zip(ys.iter()) {
                    self.unify_from(x, y, depth, walk)?;
                }
                self.unify_from(xr, yr, depth, walk)
            }
            _ => Err(UnifyError::Mismatch),
        }
    }

    /// Binds unbound `v` to the non-variable type `t`; `walk` counts the
    /// nodes of `t`.
    fn bind(&mut self, v: TyVar, t: &Ty, walk: &mut Walk) -> Result<(), UnifyError> {
        let (level, num) = self.unbound(v);
        let mut found = Found::default();
        self.unbound_vars_from(t, 0, walk, &mut found)?;
        let free = found.order;
        if free.contains(&v) {
            return Err(UnifyError::Occurs);
        }
        if num && !matches!(t, Ty::Int | Ty::Float) {
            return Err(UnifyError::NotNum(t.clone()));
        }
        // Lowers every unbound variable in `t` to at most `level`.
        for w in free {
            if let VarState::Unbound { level: l, num } = self.vars[w.0 as usize] {
                self.vars[w.0 as usize] = VarState::Unbound {
                    level: l.min(level),
                    num,
                };
            }
        }
        self.vars[v.0 as usize] = VarState::Link(Rc::new(t.clone()));
        Ok(())
    }

    fn unbound(&self, v: TyVar) -> (u32, bool) {
        match self.vars[v.0 as usize] {
            VarState::Unbound { level, num } => (level, num),
            VarState::Link(_) => unreachable!("resolve() returns only unbound variables"),
        }
    }

    /// The unbound variables of `t`, links followed, each once, in the order
    /// a left-to-right walk meets them first; `TooDeep` or `TooLarge` past a
    /// bound.
    fn unbound_vars(&self, t: &Ty) -> Result<Vec<TyVar>, UnifyError> {
        let mut found = Found::default();
        self.unbound_vars_from(t, 0, &mut Walk::default(), &mut found)?;
        Ok(found.order)
    }

    fn unbound_vars_from(
        &self,
        t: &Ty,
        depth: usize,
        walk: &mut Walk,
        found: &mut Found,
    ) -> Result<(), UnifyError> {
        let t = self.head(t);
        walk.enter(&t, depth)?;
        match &*t {
            Ty::Var(w) => {
                if found.seen.insert(*w) {
                    found.order.push(*w);
                }
                Ok(())
            }
            t => for_each_part(t, |c| self.unbound_vars_from(c, depth + 1, walk, found)),
        }
    }

    /// Generalizes `ty` for a `let` checked at `level` + 1 (spec § 4.3).
    /// Unbound variables deeper than `level` without `Num` become fresh
    /// `Gen`s numbered from `next_gen` (and stay linked to them, so the
    /// binding's HIR mentions the same `Gen`); those with `Num` are not
    /// generalized and are lowered to `level`. Rigid `Gen`s are never bound.
    /// A type past the bound becomes `Ty::Error`, with nothing generalized.
    pub fn generalize(&mut self, ty: &Ty, level: u32, next_gen: &mut GenId) -> Scheme {
        let mut gens = Vec::new();
        if self
            .generalize_into(ty, level, next_gen, &mut gens)
            .is_err()
        {
            return Scheme::mono(Ty::Error);
        }
        Scheme {
            gens,
            ty: self.zonk(ty),
        }
    }

    /// Like `generalize`, but accumulates newly generalized `Gen`s into the
    /// caller's `gens` list instead of returning a fresh one. A `let`
    /// pattern that binds several names calls this once per name, sharing
    /// one `gens` list across all of them: a type variable more than one
    /// name's type mentions (e.g. two tuple components built from the same
    /// polymorphic value) is then promoted to a `Gen` only the first time
    /// it's seen, but that `Gen` still ends up in the shared list every
    /// later name can pick up — see `infer/stmt.rs::let_stmt`, which is the
    /// only other caller.
    ///
    /// `TooDeep` or `TooLarge`, with nothing changed, if `ty` is past a bound.
    pub fn generalize_into(
        &mut self,
        ty: &Ty,
        level: u32,
        next_gen: &mut GenId,
        gens: &mut Vec<(GenId, GenInfo)>,
    ) -> Result<(), UnifyError> {
        for v in self.unbound_vars(ty)? {
            let (l, num) = self.unbound(v);
            if l <= level {
                continue;
            }
            if num {
                self.vars[v.0 as usize] = VarState::Unbound { level, num };
            } else {
                let id = *next_gen;
                *next_gen += 1;
                gens.push((id, GenInfo { num: false }));
                self.vars[v.0 as usize] = VarState::Link(Rc::new(Ty::Gen(id)));
            }
        }
        Ok(())
    }

    /// Replaces the scheme's bound `Gen`s with fresh variables at `level`;
    /// free `Gen`s (rigid parameters of the enclosing item) stay.
    pub fn instantiate(&mut self, scheme: &Scheme, level: u32) -> Ty {
        if scheme.gens.is_empty() {
            return scheme.ty.clone();
        }
        let subst: HashMap<GenId, Ty> = scheme
            .gens
            .iter()
            .map(|(id, info)| (*id, self.fresh(level, info.num)))
            .collect();
        substitute(&scheme.ty, &subst)
    }

    /// Defaulting at the end of the program (spec § 4.5): unbound `Num`
    /// variables become `Int`, all other unbound variables `()`.
    pub fn default_all(&mut self) {
        for state in &mut self.vars {
            if let VarState::Unbound { num, .. } = *state {
                *state = VarState::Link(Rc::new(if num { Ty::Int } else { Ty::Unit }));
            }
        }
    }
}

/// The unbound variables a walk has found: in order, and as a set.
#[derive(Default)]
struct Found {
    order: Vec<TyVar>,
    seen: HashSet<TyVar>,
}

/// Calls `f` on each direct part of a type constructor, in order.
fn for_each_part<E>(t: &Ty, mut f: impl FnMut(&Ty) -> Result<(), E>) -> Result<(), E> {
    match t {
        Ty::Tuple(elems) => elems.iter().try_for_each(f),
        Ty::List(e) | Ty::Option(e) | Ty::Dist(e) | Ty::Model(e) => f(e),
        Ty::Fn(params, ret) => {
            params.iter().try_for_each(&mut f)?;
            f(ret)
        }
        _ => Ok(()),
    }
}

/// Replaces the `Gen`s in `subst`, leaving every other `Gen` in place; the
/// parts without one stay shared with `t`.
///
/// Not bounded: a scheme's type with a bound `Gen` is the type of a
/// generalized `let`, zonked and so within the bounds, or a signature
/// written in the program, no larger than its text.
pub fn substitute(t: &Ty, subst: &HashMap<GenId, Ty>) -> Ty {
    substitute_node(t, subst).unwrap_or_else(|| t.clone())
}

/// `t` with the `Gen`s of `subst` replaced, or `None` if that is `t` itself.
fn substitute_node(t: &Ty, subst: &HashMap<GenId, Ty>) -> Option<Ty> {
    let part = |e: &Arc<Ty>| substitute_node(e, subst).map(Arc::new);
    let all = |ts: &Arc<[Ty]>| -> Option<Arc<[Ty]>> {
        let new: Vec<Option<Ty>> = ts.iter().map(|t| substitute_node(t, subst)).collect();
        new.iter().any(Option::is_some).then(|| {
            new.into_iter()
                .zip(ts.iter())
                .map(|(n, t)| n.unwrap_or_else(|| t.clone()))
                .collect()
        })
    };
    match t {
        Ty::Gen(id) => subst.get(id).cloned(),
        Ty::Tuple(elems) => all(elems).map(Ty::Tuple),
        Ty::List(e) => part(e).map(Ty::List),
        Ty::Option(e) => part(e).map(Ty::Option),
        Ty::Dist(e) => part(e).map(Ty::Dist),
        Ty::Model(e) => part(e).map(Ty::Model),
        Ty::Fn(params, ret) => {
            let (new_params, new_ret) = (all(params), part(ret));
            (new_params.is_some() || new_ret.is_some()).then(|| {
                Ty::Fn(
                    new_params.unwrap_or_else(|| params.clone()),
                    new_ret.unwrap_or_else(|| ret.clone()),
                )
            })
        }
        _ => None,
    }
}
