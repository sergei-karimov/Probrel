//! Union-find unification with levels (Rémy) and the built-in `Num`
//! constraint (plan-2 spec § 4.2–4.3, § 4.5).

use std::collections::HashMap;
use std::ops::Deref;
use std::rc::Rc;

use crate::limits::MAX_TYPE_DEPTH;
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

/// A walk that has reached `depth` constructors from the root may look at a
/// constructor only below the bound: one at `MAX_TYPE_DEPTH` makes the type
/// one level too deep.
fn within(t: &Ty, depth: usize) -> Result<(), UnifyError> {
    if depth >= MAX_TYPE_DEPTH && has_children(t) {
        return Err(UnifyError::TooDeep);
    }
    Ok(())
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
    /// the result would be deeper than `MAX_TYPE_DEPTH`.
    pub fn zonk(&self, ty: &Ty) -> Ty {
        self.try_zonk(ty).unwrap_or(Ty::Error)
    }

    /// `zonk`, or `UnifyError::TooDeep`.
    pub fn try_zonk(&self, ty: &Ty) -> Result<Ty, UnifyError> {
        self.zonk_from(ty, 0)
    }

    fn zonk_from(&self, ty: &Ty, depth: usize) -> Result<Ty, UnifyError> {
        let t = self.head(ty);
        within(&t, depth)?;
        try_map_ty(&t, &mut |c| self.zonk_from(c, depth + 1))
    }

    /// Whether `ty`, links followed, is deeper than `MAX_TYPE_DEPTH`.
    pub fn too_deep(&self, ty: &Ty) -> bool {
        self.unbound_vars(ty, &mut Vec::new()).is_err()
    }

    pub fn unify(&mut self, a: &Ty, b: &Ty) -> Result<(), UnifyError> {
        self.unify_from(a, b, 0)
    }

    fn unify_from(&mut self, a: &Ty, b: &Ty, depth: usize) -> Result<(), UnifyError> {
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
            (Ty::Var(v), t) | (t, Ty::Var(v)) => return self.bind(*v, t),
            _ => {}
        }
        within(&a, depth)?;
        within(&b, depth)?;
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
            | (Ty::Model(x), Ty::Model(y)) => self.unify_from(x, y, depth),
            (Ty::Tuple(xs), Ty::Tuple(ys)) if xs.len() == ys.len() => {
                for (x, y) in xs.iter().zip(ys) {
                    self.unify_from(x, y, depth)?;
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
                for (x, y) in xs.iter().zip(ys) {
                    self.unify_from(x, y, depth)?;
                }
                self.unify_from(xr, yr, depth)
            }
            _ => Err(UnifyError::Mismatch),
        }
    }

    /// Binds unbound `v` to the non-variable type `t`.
    fn bind(&mut self, v: TyVar, t: &Ty) -> Result<(), UnifyError> {
        let (level, num) = self.unbound(v);
        let mut free = Vec::new();
        self.unbound_vars(t, &mut free)?;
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
    /// a left-to-right walk meets them first; `TooDeep` past the bound.
    fn unbound_vars(&self, t: &Ty, out: &mut Vec<TyVar>) -> Result<(), UnifyError> {
        self.unbound_vars_from(t, 0, out)
    }

    fn unbound_vars_from(
        &self,
        t: &Ty,
        depth: usize,
        out: &mut Vec<TyVar>,
    ) -> Result<(), UnifyError> {
        let t = self.head(t);
        within(&t, depth)?;
        match &*t {
            Ty::Var(w) => {
                if !out.contains(w) {
                    out.push(*w);
                }
            }
            t => {
                for c in children(t) {
                    self.unbound_vars_from(c, depth + 1, out)?;
                }
            }
        }
        Ok(())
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
    /// `TooDeep`, with nothing changed, if `ty` is deeper than the bound.
    pub fn generalize_into(
        &mut self,
        ty: &Ty,
        level: u32,
        next_gen: &mut GenId,
        gens: &mut Vec<(GenId, GenInfo)>,
    ) -> Result<(), UnifyError> {
        let mut free = Vec::new();
        self.unbound_vars(ty, &mut free)?;
        for v in free {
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

/// Direct children of a type constructor, in order.
fn children(t: &Ty) -> Vec<&Ty> {
    match t {
        Ty::Tuple(elems) => elems.iter().collect(),
        Ty::List(e) | Ty::Option(e) | Ty::Dist(e) | Ty::Model(e) => vec![&**e],
        Ty::Fn(params, ret) => params.iter().chain(std::iter::once(&**ret)).collect(),
        _ => Vec::new(),
    }
}

/// Rebuilds `t` with `f` applied to each direct child.
fn map_ty(t: &Ty, f: &mut impl FnMut(&Ty) -> Ty) -> Ty {
    try_map_ty(t, &mut |c| Ok::<_, ()>(f(c))).unwrap_or(Ty::Error)
}

/// `map_ty` with a child that may fail.
fn try_map_ty<E>(t: &Ty, f: &mut impl FnMut(&Ty) -> Result<Ty, E>) -> Result<Ty, E> {
    Ok(match t {
        Ty::Tuple(elems) => Ty::Tuple(elems.iter().map(&mut *f).collect::<Result<_, _>>()?),
        Ty::List(e) => Ty::List(Box::new(f(e)?)),
        Ty::Option(e) => Ty::Option(Box::new(f(e)?)),
        Ty::Dist(e) => Ty::Dist(Box::new(f(e)?)),
        Ty::Model(e) => Ty::Model(Box::new(f(e)?)),
        Ty::Fn(params, ret) => Ty::Fn(
            params.iter().map(&mut *f).collect::<Result<_, _>>()?,
            Box::new(f(ret)?),
        ),
        other => other.clone(),
    })
}

/// Replaces the `Gen`s in `subst`, leaving every other `Gen` in place.
pub fn substitute(t: &Ty, subst: &HashMap<GenId, Ty>) -> Ty {
    match t {
        Ty::Gen(id) => subst.get(id).cloned().unwrap_or(Ty::Gen(*id)),
        other => map_ty(other, &mut |c| substitute(c, subst)),
    }
}
