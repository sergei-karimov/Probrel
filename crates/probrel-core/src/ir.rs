//! Core IR: A-normal form with de Bruijn slots (plan-3 spec § 3).
//!
//! Invariants the machine relies on:
//! - `Local(k)` is the k-th binding from the top of the environment;
//! - a function body starts from its closure's environment (an empty one for a
//!   global), with the arguments pushed in reverse order, so `Local(i)` is the
//!   i-th parameter;
//! - `Tail` returns the value of its computation without pushing a frame;
//! - `Nested` holds an `Expr` used where a value is needed.
//!
//! Debug names (`Let::name`, `Lam::params`, `For::name`) exist only for
//! `dump --stage core`; the machine ignores them.

use probrel_syntax::Span;
use probrel_syntax::ast::{FnKind, Lit};

pub use crate::prim::PrimOp;

pub type Slot = u32;
pub type GlobalId = u32;
/// Identifies a syntactic `sample`/`observe`/`infer`/model-call site (§ 6).
pub type SiteId = u32;

/// Enum variant: which enum and which variant of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tag {
    pub enum_id: u32,
    pub variant: u32,
}

#[derive(Clone, Debug)]
pub enum Atom {
    Local(Slot),
    Global(GlobalId),
    Lit(Lit),
    /// A built-in function used as a value (`xs.map(to_float)`).
    Builtin(PrimOp),
    /// A constructor with its arity: `Ctor(tag, 0)` is the nullary value
    /// itself (`Victim`), `Ctor(tag, n)` with `n > 0` is the constructor used
    /// as a function (`map(xs, Call)`).
    Ctor(Tag, u32),
}

#[derive(Debug)]
pub struct Comp {
    pub kind: CompKind,
    pub span: Span,
}

#[derive(Debug)]
pub enum CompKind {
    Atom(Atom),
    App(Atom, Vec<Atom>),
    Prim(PrimOp, Vec<Atom>),
    RunModel(GlobalId, Vec<Atom>, SiteId),
    MkModel(GlobalId, Vec<Atom>),
    Lam(Box<Lam>),
    CtorApp(Tag, Vec<Atom>),
    Tuple(Vec<Atom>),
    List(Vec<Atom>),
    Sample(Atom, SiteId),
    Observe(Atom, Atom, SiteId),
    Factor(Atom),
    Infer(Atom, Atom, SiteId),
    /// `if`/`match`/`for`/block used where a value is needed.
    Nested(Box<Expr>),
}

#[derive(Debug)]
pub struct Lam {
    pub arity: u32,
    /// Debug names of the parameters, first parameter first.
    pub params: Vec<String>,
    pub body: Expr,
}

#[derive(Debug)]
pub enum Expr {
    Ret(Atom),
    /// The computation's value is the function's result; no frame is pushed.
    Tail(Comp),
    Let {
        name: String,
        comp: Comp,
        body: Box<Expr>,
    },
    If(Atom, Box<Expr>, Box<Expr>),
    Match(Atom, Vec<Arm>),
    /// `body` runs for each element of `list` (the element is a new binding),
    /// then `rest` runs.
    For {
        list: Atom,
        name: String,
        body: Box<Expr>,
        rest: Box<Expr>,
    },
}

/// Destroys the tree in a loop. A block of N statements is a chain N levels
/// deep, and the destructor the compiler would generate needs a stack frame per
/// level: on the thread of whoever drops the last handle to a compiled program,
/// which may have a small stack.
impl Drop for Expr {
    fn drop(&mut self) {
        let mut pending = Vec::new();
        detach(self, &mut pending);
        while let Some(mut e) = pending.pop() {
            detach(&mut e, &mut pending);
            // `e` has only leaves left, so its own destructor ends at once.
        }
    }
}

/// Moves the expressions directly inside `e` to `pending`, leaving leaves.
///
/// `pending` is taken from its end, so the rest of the block goes in first and
/// the statement's own expression after it: that one is destroyed at once, and
/// the list does not collect a node per statement while the chain is walked.
fn detach(e: &mut Expr, pending: &mut Vec<Expr>) {
    match e {
        Expr::Ret(_) => {}
        Expr::Tail(comp) => detach_comp(comp, pending),
        Expr::Let { comp, body, .. } => {
            take(body, pending);
            detach_comp(comp, pending);
        }
        Expr::If(_, then, else_) => {
            // An `else if` chain continues in the `else` branch.
            take(else_, pending);
            take(then, pending);
        }
        Expr::Match(_, arms) => {
            for arm in arms {
                take(&mut arm.body, pending);
            }
        }
        Expr::For { body, rest, .. } => {
            take(rest, pending);
            take(body, pending);
        }
    }
}

fn detach_comp(comp: &mut Comp, pending: &mut Vec<Expr>) {
    match &mut comp.kind {
        CompKind::Lam(lam) => take(&mut lam.body, pending),
        CompKind::Nested(e) => take(e, pending),
        _ => {}
    }
}

fn take(slot: &mut Expr, pending: &mut Vec<Expr>) {
    if !matches!(slot, Expr::Ret(_)) {
        pending.push(std::mem::replace(slot, Expr::Ret(Atom::Local(0))));
    }
}

#[derive(Debug)]
pub struct Arm {
    pub pat: Pat,
    /// How many bindings the pattern introduces, in order of appearance.
    pub binds: u32,
    pub body: Expr,
}

#[derive(Debug)]
pub enum Pat {
    Wildcard,
    Bind,
    Lit(Lit),
    Ctor(Tag, Vec<Pat>),
    Tuple(Vec<Pat>),
}

#[derive(Debug)]
pub struct CoreFn {
    pub name: String,
    pub kind: FnKind,
    /// Arity, debug parameter names and body: a global referred to as a value
    /// becomes a closure over the empty environment, so it shares `Lam` with
    /// lambdas.
    pub lam: Lam,
    pub span: Span,
}

#[derive(Debug)]
pub struct EnumInfo {
    pub name: String,
    pub variants: Vec<VariantInfo>,
}

#[derive(Debug)]
pub struct VariantInfo {
    pub name: String,
    pub arity: u32,
    pub field_names: Vec<String>,
}

#[derive(Debug)]
pub struct Program {
    /// Enum and variant names with arities: needed by `match` and by printing values.
    pub enums: Vec<EnumInfo>,
    /// Synthetic functions first (`MAP` … `FIND`), then the program's own.
    pub globals: Vec<CoreFn>,
    /// Top-level statements.
    pub main: Expr,
}

/// Global ids of the synthetic higher-order functions (§ 4.3). They are fixed
/// before lowering starts, so a user function with HIR index `i` gets
/// `SYNTHETIC_COUNT + i` and no renumbering is ever needed.
pub const MAP: GlobalId = 0;
pub const FILTER: GlobalId = 1;
pub const FOLD: GlobalId = 2;
pub const COUNT: GlobalId = 3;
pub const ANY: GlobalId = 4;
pub const ALL: GlobalId = 5;
pub const FIND: GlobalId = 6;
pub const SYNTHETIC_COUNT: GlobalId = 7;

/// `None` and `Some` of the prelude's `Option` (stage-1 spec § 3): the
/// primitives and synthetic functions that return an `Option` build these.
pub const OPTION_NONE: Tag = Tag {
    enum_id: probrel_types::prelude::OPTION_ENUM,
    variant: probrel_types::prelude::NONE_TAG,
};
pub const OPTION_SOME: Tag = Tag {
    enum_id: probrel_types::prelude::OPTION_ENUM,
    variant: probrel_types::prelude::SOME_TAG,
};
