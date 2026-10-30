//! Union-find unification with levels (Rémy) and the built-in `Num`
//! constraint (plan-2 spec § 4.2–4.3, § 4.5).

use std::collections::HashMap;

use crate::ty::{GenId, GenInfo, Scheme, Ty, TyVar};

#[derive(Clone, Debug)]
enum VarState {
    Unbound { level: u32, num: bool },
    Link(Ty),
}

/// Why two types failed to unify. The caller turns it into a diagnostic,
/// printing the two original types it tried to unify.
#[derive(Clone, Debug, PartialEq)]
pub enum UnifyError {
    /// Different type constructors somewhere inside (K0201).
    Mismatch,
    /// A variable would contain itself (K0204).
    Occurs,
    /// A `Num` variable met a non-numeric type (K0205); the offending type.
    NotNum(Ty),
    /// Two function types with different parameter counts.
    Arity { left: usize, right: usize },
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
        let mut ty = ty.clone();
        while let Ty::Var(v) = ty {
            match &self.vars[v.0 as usize] {
                VarState::Link(next) => ty = next.clone(),
                VarState::Unbound { .. } => break,
            }
        }
        ty
    }

    /// Replaces every linked variable in `ty`, recursively.
    pub fn zonk(&self, ty: &Ty) -> Ty {
        map_ty(&self.resolve(ty), &mut |t| self.zonk(t))
    }

    pub fn unify(&mut self, a: &Ty, b: &Ty) -> Result<(), UnifyError> {
        let (a, b) = (self.resolve(a), self.resolve(b));
        match (&a, &b) {
            (Ty::Error, _) | (_, Ty::Error) => Ok(()),
            (Ty::Var(x), Ty::Var(y)) if x == y => Ok(()),
            (Ty::Var(x), Ty::Var(y)) => {
                let (lx, nx) = self.unbound(*x);
                let (ly, ny) = self.unbound(*y);
                self.vars[y.0 as usize] = VarState::Unbound {
                    level: lx.min(ly),
                    num: nx || ny,
                };
                self.vars[x.0 as usize] = VarState::Link(b.clone());
                Ok(())
            }
            (Ty::Var(v), t) | (t, Ty::Var(v)) => self.bind(*v, t),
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
            | (Ty::Model(x), Ty::Model(y)) => self.unify(x, y),
            (Ty::Tuple(xs), Ty::Tuple(ys)) if xs.len() == ys.len() => {
                for (x, y) in xs.iter().zip(ys) {
                    self.unify(x, y)?;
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
                    self.unify(x, y)?;
                }
                self.unify(xr, yr)
            }
            _ => Err(UnifyError::Mismatch),
        }
    }

    /// Binds unbound `v` to the non-variable type `t`.
    fn bind(&mut self, v: TyVar, t: &Ty) -> Result<(), UnifyError> {
        let (level, num) = self.unbound(v);
        if self.occurs(v, t) {
            return Err(UnifyError::Occurs);
        }
        if num && !matches!(t, Ty::Int | Ty::Float) {
            return Err(UnifyError::NotNum(t.clone()));
        }
        self.lower_levels(t, level);
        self.vars[v.0 as usize] = VarState::Link(t.clone());
        Ok(())
    }

    fn unbound(&self, v: TyVar) -> (u32, bool) {
        match self.vars[v.0 as usize] {
            VarState::Unbound { level, num } => (level, num),
            VarState::Link(_) => unreachable!("resolve() returns only unbound variables"),
        }
    }

    fn occurs(&self, v: TyVar, t: &Ty) -> bool {
        match self.resolve(t) {
            Ty::Var(w) => w == v,
            t => children(&t).iter().any(|c| self.occurs(v, c)),
        }
    }

    /// Lowers every unbound variable in `t` to at most `level`.
    fn lower_levels(&mut self, t: &Ty, level: u32) {
        match self.resolve(t) {
            Ty::Var(w) => {
                if let VarState::Unbound { level: l, num } = self.vars[w.0 as usize] {
                    self.vars[w.0 as usize] = VarState::Unbound {
                        level: l.min(level),
                        num,
                    };
                }
            }
            t => {
                for c in children(&t) {
                    self.lower_levels(&c, level);
                }
            }
        }
    }

    /// Generalizes `ty` for a `let` checked at `level` + 1 (spec § 4.3).
    /// Unbound variables deeper than `level` without `Num` become fresh
    /// `Gen`s numbered from `next_gen` (and stay linked to them, so the
    /// binding's HIR mentions the same `Gen`); those with `Num` are not
    /// generalized and are lowered to `level`. Rigid `Gen`s are never bound.
    pub fn generalize(&mut self, ty: &Ty, level: u32, next_gen: &mut GenId) -> Scheme {
        let mut gens = Vec::new();
        self.generalize_into(ty, level, next_gen, &mut gens);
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
    pub fn generalize_into(
        &mut self,
        ty: &Ty,
        level: u32,
        next_gen: &mut GenId,
        gens: &mut Vec<(GenId, GenInfo)>,
    ) {
        match self.resolve(ty) {
            Ty::Var(v) => {
                let (l, num) = self.unbound(v);
                if l <= level {
                    return;
                }
                if num {
                    self.vars[v.0 as usize] = VarState::Unbound { level, num };
                } else {
                    let id = *next_gen;
                    *next_gen += 1;
                    gens.push((id, GenInfo { num: false }));
                    self.vars[v.0 as usize] = VarState::Link(Ty::Gen(id));
                }
            }
            t => {
                for c in children(&t) {
                    self.generalize_into(&c, level, next_gen, gens);
                }
            }
        }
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
                *state = VarState::Link(if num { Ty::Int } else { Ty::Unit });
            }
        }
    }
}

/// Direct children of a type constructor.
fn children(t: &Ty) -> Vec<Ty> {
    match t {
        Ty::Tuple(elems) => elems.clone(),
        Ty::List(e) | Ty::Option(e) | Ty::Dist(e) | Ty::Model(e) => vec![(**e).clone()],
        Ty::Fn(params, ret) => params
            .iter()
            .cloned()
            .chain(std::iter::once((**ret).clone()))
            .collect(),
        _ => Vec::new(),
    }
}

/// Rebuilds `t` with `f` applied to each direct child.
fn map_ty(t: &Ty, f: &mut impl FnMut(&Ty) -> Ty) -> Ty {
    match t {
        Ty::Tuple(elems) => Ty::Tuple(elems.iter().map(&mut *f).collect()),
        Ty::List(e) => Ty::List(Box::new(f(e))),
        Ty::Option(e) => Ty::Option(Box::new(f(e))),
        Ty::Dist(e) => Ty::Dist(Box::new(f(e))),
        Ty::Model(e) => Ty::Model(Box::new(f(e))),
        Ty::Fn(params, ret) => Ty::Fn(params.iter().map(&mut *f).collect(), Box::new(f(ret))),
        other => other.clone(),
    }
}

/// Replaces the `Gen`s in `subst`, leaving every other `Gen` in place.
pub fn substitute(t: &Ty, subst: &HashMap<GenId, Ty>) -> Ty {
    match t {
        Ty::Gen(id) => subst.get(id).cloned().unwrap_or(Ty::Gen(*id)),
        other => map_ty(other, &mut |c| substitute(c, subst)),
    }
}
