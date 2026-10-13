//! The typed tree produced by `check` (plan-2 spec § 8): names resolved,
//! every expression and pattern typed, UFCS expanded, model calls marked
//! `Run` or `Make`. Invariants: no `Ty::Var`/`Ty::Error` anywhere; a
//! `Ty::Gen(i)` appears only where `i` is bound by the enclosing
//! declaration's signature or by the scheme of one of the enclosing `let`'s
//! bound names.

use kestrel_syntax::Span;
use kestrel_syntax::ast::{BinOp, FnKind, Lit, UnOp};

use crate::prelude::{Builtin, BuiltinId};
use crate::ty::{EnumId, Scheme, Ty};

pub type LocalId = u32;
pub type GlobalId = u32;

pub struct Program {
    /// Every enum, prelude ones (`Strategy`) first.
    pub enums: Vec<EnumDef>,
    /// `fn` and `model` declarations in source order.
    pub globals: Vec<GlobalDef>,
    /// Built-in functions; `ExprKind::Builtin` indexes this list.
    pub builtins: Vec<Builtin>,
    /// Every local binding (parameters, `let`, patterns), indexed by `LocalId`.
    pub locals: Vec<LocalInfo>,
    /// Top-level statements in order; `main.tail` is always `None`.
    pub main: Block,
}

pub struct EnumDef {
    pub name: String,
    pub variants: Vec<VariantDef>,
    /// Declared by the prelude rather than the program.
    pub prelude: bool,
}

pub struct VariantDef {
    pub name: String,
    pub fields: Vec<Ty>,
    pub field_names: Vec<String>,
}

impl EnumDef {
    pub fn record_fields(&self) -> Option<&[String]> {
        if self.variants.len() == 1 && !self.variants[0].field_names.is_empty() {
            Some(&self.variants[0].field_names)
        } else {
            None
        }
    }
}

pub struct GlobalDef {
    pub name: String,
    pub kind: FnKind,
    /// `∀ gens. (params) -> ret`.
    pub scheme: Scheme,
    /// Written names of the signature's generic parameters, by `GenId`.
    pub gen_names: Vec<String>,
    pub params: Vec<LocalId>,
    pub body: Block,
    pub span: Span,
}

pub struct LocalInfo {
    pub name: String,
    /// Monomorphic (no gens) except for generalized `let` bindings.
    pub scheme: Scheme,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelCall {
    /// Inside a `model`: runs the model, the call has type `T`.
    Run,
    /// Elsewhere: builds a deferred `Model<T>` value.
    Make,
}

pub struct Expr {
    pub kind: ExprKind,
    pub ty: Ty,
    pub span: Span,
}

pub enum ExprKind {
    Lit(Lit),
    Local(LocalId),
    Global(GlobalId),
    /// Enum constructor: enum and variant index.
    Ctor(EnumId, u32),
    Field {
        base: Box<Expr>,
        enum_id: EnumId,
        index: u32,
        arity: u32,
    },
    RecordUpdate {
        base: Box<Expr>,
        fields: Vec<Option<Expr>>,
        enum_id: EnumId,
    },
    Builtin(BuiltinId),
    Tuple(Vec<Expr>),
    List(Vec<Expr>),
    Block(Block),
    Call {
        callee: Box<Expr>,
        args: Vec<Expr>,
    },
    CallModel {
        model: GlobalId,
        args: Vec<Expr>,
        mode: ModelCall,
    },
    Lambda {
        params: Vec<LocalId>,
        body: Box<Expr>,
    },
    Unary {
        op: UnOp,
        expr: Box<Expr>,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    If {
        cond: Box<Expr>,
        then: Block,
        else_: Option<Box<Expr>>,
    },
    Match {
        scrutinee: Box<Expr>,
        arms: Vec<Arm>,
    },
}

pub struct Arm {
    pub pat: Pattern,
    pub body: Expr,
}

pub struct Block {
    pub stmts: Vec<Stmt>,
    /// The block's value; `None` means `()`.
    pub tail: Option<Box<Expr>>,
    pub span: Span,
}

pub enum Stmt {
    Let {
        pat: Pattern,
        value: Expr,
    },
    For {
        pat: Pattern,
        iter: Expr,
        body: Block,
    },
    Expr(Expr),
}

pub struct Pattern {
    pub kind: PatternKind,
    pub ty: Ty,
    pub span: Span,
}

pub enum PatternKind {
    Wildcard,
    Bind(LocalId),
    Lit(Lit),
    Ctor(EnumId, u32, Vec<Pattern>),
    Tuple(Vec<Pattern>),
}
