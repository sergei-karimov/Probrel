//! Types, schemes and their user-facing printing (plan-2 spec § 4.1, § 4.6).

use std::collections::HashMap;
use std::sync::Arc;

use crate::unify::Unifier;

/// Index of an enum in the program's enum table (prelude `Strategy` included).
pub type EnumId = u32;

/// Index of a generic parameter; unique within one top-level item (spec § 4.1).
pub type GenId = u32;

/// A type variable created during inference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TyVar(pub u32);

/// A type. The parts of a constructor are shared, not owned: a copy costs the
/// same whatever the size, and `(p, p)` holds the type of `p` once. A walk
/// still meets a shared part as often as it is reached, so the size that
/// `limits::MAX_TYPE_SIZE` bounds counts it that often too.
#[derive(Clone, Debug, PartialEq)]
pub enum Ty {
    Int,
    Float,
    Bool,
    Str,
    Unit,
    /// Two or more elements.
    Tuple(Arc<[Ty]>),
    List(Arc<Ty>),
    /// The prelude's `Option<T>` (enum `OPTION_ENUM` at run time).
    Option(Arc<Ty>),
    Dist(Arc<Ty>),
    Model(Arc<Ty>),
    /// n-ary function, n ≥ 0.
    Fn(Arc<[Ty]>, Arc<Ty>),
    Enum(EnumId),
    /// Inference variable; never left in HIR after defaulting.
    Var(TyVar),
    /// Generic parameter: bound in a scheme, rigid inside its own body.
    Gen(GenId),
    /// Placeholder after a reported error; unifies silently with anything.
    Error,
}

impl Ty {
    pub fn tuple(elems: Vec<Ty>) -> Ty {
        Ty::Tuple(elems.into())
    }

    pub fn list(elem: Ty) -> Ty {
        Ty::List(Arc::new(elem))
    }

    pub fn option(elem: Ty) -> Ty {
        Ty::Option(Arc::new(elem))
    }

    pub fn dist(elem: Ty) -> Ty {
        Ty::Dist(Arc::new(elem))
    }

    pub fn model(elem: Ty) -> Ty {
        Ty::Model(Arc::new(elem))
    }

    pub fn func(params: Vec<Ty>, ret: Ty) -> Ty {
        Ty::Fn(params.into(), Arc::new(ret))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GenInfo {
    /// The parameter only admits `Int` or `Float` (prelude signatures only).
    pub num: bool,
}

/// `∀ gens. ty`. Only the listed `Gen` indices are bound; any other `Gen` in
/// `ty` is a rigid parameter of the enclosing declaration (spec § 4.1).
#[derive(Clone, Debug, PartialEq)]
pub struct Scheme {
    pub gens: Vec<(GenId, GenInfo)>,
    pub ty: Ty,
}

impl Scheme {
    pub fn mono(ty: Ty) -> Scheme {
        Scheme {
            gens: Vec::new(),
            ty,
        }
    }
}

/// Names needed to print types: enum names by id, generic names by id.
pub struct TyNames<'a> {
    pub enums: &'a [String],
    pub gens: &'a HashMap<GenId, String>,
}

/// Prints types for diagnostics. Inference variables are named `'a`, `'b`, …
/// in order of appearance; the naming is shared by every type printed through
/// the same printer, so one message stays consistent.
pub struct TyPrinter<'a> {
    unifier: &'a Unifier,
    names: TyNames<'a>,
    vars: HashMap<TyVar, String>,
}

impl<'a> TyPrinter<'a> {
    pub fn new(unifier: &'a Unifier, names: TyNames<'a>) -> TyPrinter<'a> {
        TyPrinter {
            unifier,
            names,
            vars: HashMap::new(),
        }
    }

    pub fn print(&mut self, ty: &Ty) -> String {
        let ty = self.unifier.zonk(ty);
        let mut out = String::new();
        self.write(&ty, &mut out);
        out
    }

    fn write(&mut self, ty: &Ty, out: &mut String) {
        match ty {
            Ty::Int => out.push_str("Int"),
            Ty::Float => out.push_str("Float"),
            Ty::Bool => out.push_str("Bool"),
            Ty::Str => out.push_str("String"),
            Ty::Unit => out.push_str("()"),
            Ty::Error => out.push('?'),
            Ty::Tuple(elems) => {
                out.push('(');
                self.write_list(elems, out);
                out.push(')');
            }
            Ty::List(elem) => self.write_app("List", elem, out),
            Ty::Option(elem) => self.write_app("Option", elem, out),
            Ty::Dist(elem) => self.write_app("Dist", elem, out),
            Ty::Model(elem) => self.write_app("Model", elem, out),
            Ty::Fn(params, ret) => {
                out.push('(');
                self.write_list(params, out);
                out.push_str(") -> ");
                self.write(ret, out);
            }
            Ty::Enum(id) => out.push_str(&self.names.enums[*id as usize]),
            Ty::Gen(id) => match self.names.gens.get(id) {
                Some(name) => out.push_str(name),
                None => out.push_str(&format!("T{id}")),
            },
            Ty::Var(v) => {
                if self.unifier.is_num(*v) {
                    out.push_str("числовой тип");
                } else {
                    let next = self.vars.len();
                    let name = self
                        .vars
                        .entry(*v)
                        .or_insert_with(|| format!("'{}", var_name(next)));
                    out.push_str(name);
                }
            }
        }
    }

    fn write_app(&mut self, head: &str, arg: &Ty, out: &mut String) {
        out.push_str(head);
        out.push('<');
        self.write(arg, out);
        out.push('>');
    }

    fn write_list(&mut self, tys: &[Ty], out: &mut String) {
        for (i, ty) in tys.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            self.write(ty, out);
        }
    }
}

/// `a`..`z`, then `a1`, `b1`, …
fn var_name(n: usize) -> String {
    let letter = (b'a' + (n % 26) as u8) as char;
    if n < 26 {
        letter.to_string()
    } else {
        format!("{letter}{}", n / 26)
    }
}
