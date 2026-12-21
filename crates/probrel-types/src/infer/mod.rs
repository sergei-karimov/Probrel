//! Bidirectional type checking over levelled unification (plan-2 spec § 6).
//! One `Checker` walks the whole program; name resolution and inference
//! share its stack of scopes.

mod call;
mod decl;
mod expr;
mod pattern;
mod stmt;

use std::collections::{HashMap, HashSet};

use probrel_syntax::ast::{self, FnKind};
use probrel_syntax::{Diagnostic, Span};

use crate::codes;
use crate::hir::{self, EnumDef, GlobalId, LocalId, LocalInfo};
use crate::prelude::{Builtin, BuiltinId};
use crate::ty::{EnumId, GenId, Scheme, Ty, TyNames, TyPrinter};
use crate::unify::{Unifier, UnifyError};

/// A diagnostic has already been recorded for this failure.
pub(crate) struct Reported;

pub(crate) type R<T> = Result<T, Reported>;

/// Where an expected type came from; becomes a secondary label of a
/// mismatch diagnostic (spec § 6.1).
pub(crate) type Reason = Option<(Span, String)>;

/// Effect context (spec § 6.3).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ctx {
    Pure,
    Model,
}

/// What a value name resolved to.
#[derive(Clone, Copy)]
pub(crate) enum Res {
    Local(LocalId),
    Global(GlobalId),
    Ctor(EnumId, u32),
    Builtin(BuiltinId),
}

/// A `fn`/`model` signature collected in pass A.
pub(crate) struct GlobalSig {
    pub kind: FnKind,
    pub scheme: Scheme,
    pub gen_names: Vec<String>,
    pub param_names: Vec<String>,
}

pub(crate) struct Checker {
    pub u: Unifier,
    pub diags: Vec<Diagnostic>,
    pub enums: Vec<EnumDef>,
    pub enum_ids: HashMap<String, EnumId>,
    pub ctors: HashMap<String, (EnumId, u32)>,
    pub globals: Vec<GlobalSig>,
    pub global_ids: HashMap<String, GlobalId>,
    pub builtins: Vec<Builtin>,
    pub builtin_ids: HashMap<&'static str, BuiltinId>,
    pub locals: Vec<LocalInfo>,
    pub scopes: Vec<HashMap<String, LocalId>>,
    /// Names bound by top-level `let`s, for P0105 inside bodies.
    pub top_level_lets: HashSet<String>,
    /// Checking a `fn`/`model` body (top-level `let`s are invisible).
    pub in_body: bool,
    pub level: u32,
    pub ctx: Ctx,
    /// Next free `Gen` index of the current top-level item (spec § 4.1).
    pub next_gen: GenId,
    /// Generic parameters of the current signature, by written name.
    pub gen_scope: HashMap<String, GenId>,
    /// Their names by id, for printing types in messages.
    pub gen_names: HashMap<GenId, String>,
    /// A method receiver already inferred, and the argument expression it
    /// stands for; see `Checker::method`.
    pub prepared: Option<(*const ast::Expr, hir::Expr)>,
    /// Spans of method receivers known not to be records; see
    /// `Checker::method`.
    pub not_records: HashSet<(u32, u32)>,
}

impl Checker {
    pub fn error(&mut self, d: Diagnostic) -> Reported {
        self.diags.push(d);
        Reported
    }

    pub fn fresh(&mut self) -> Ty {
        self.u.fresh(self.level, false)
    }

    pub fn fresh_num(&mut self) -> Ty {
        self.u.fresh(self.level, true)
    }

    /// Prints several types with one shared variable naming.
    pub fn show(&self, tys: &[&Ty]) -> Vec<String> {
        let enum_names: Vec<String> = self.enums.iter().map(|e| e.name.clone()).collect();
        let names = TyNames {
            enums: &enum_names,
            gens: &self.gen_names,
        };
        let mut printer = TyPrinter::new(&self.u, names);
        tys.iter().map(|t| printer.print(t)).collect()
    }

    /// Unifies the `expected` type with the type `found` at `span`, turning
    /// a failure into P0201 / P0204 / P0205 with `reason` as a label.
    pub fn unify_at(&mut self, expected: &Ty, found: &Ty, span: Span, reason: &Reason) -> R<()> {
        let Err(mut err) = self.u.unify(expected, found) else {
            return Ok(());
        };
        // A type past a bound cannot be printed in a message: that is the
        // error to report, whatever else is wrong.
        if let Some(bound) = self
            .u
            .past_bound(expected)
            .or_else(|| self.u.past_bound(found))
        {
            err = bound;
        }
        if err.is_past_bound() {
            return Err(self.past_bound(&err, span));
        }
        let [e, f] = <[String; 2]>::try_from(self.show(&[expected, found])).expect("two types");
        let mut d = match err {
            UnifyError::TooDeep | UnifyError::TooLarge => unreachable!("reported above"),
            UnifyError::Mismatch | UnifyError::Arity { .. } => Diagnostic::new(
                codes::TYPE_MISMATCH,
                format!("несовпадение типов: ожидался `{e}`, найден `{f}`"),
                span,
            ),
            UnifyError::Occurs => Diagnostic::new(
                codes::INFINITE_TYPE,
                format!("бесконечный тип: `{e}` не может совпадать с `{f}`"),
                span,
            ),
            UnifyError::NotNum(t) => {
                let t = self.show(&[&t]).remove(0);
                Diagnostic::new(
                    codes::NOT_NUMERIC,
                    format!("тип `{t}` не числовой: здесь нужен `Int` или `Float`"),
                    span,
                )
            }
        };
        if let Some((rspan, rmsg)) = reason {
            d = d.with_label(*rspan, rmsg.clone());
        }
        Err(self.error(d))
    }

    /// P0207 or P0208 at `span`, for `TooDeep` or `TooLarge`.
    pub fn past_bound(&mut self, err: &UnifyError, span: Span) -> Reported {
        self.error(past_bound(err, span))
    }

    // ---- scopes ----

    pub fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    pub fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    pub fn bind_local(&mut self, name: &str, scheme: Scheme, span: Span) -> LocalId {
        let id = self.locals.len() as LocalId;
        self.locals.push(LocalInfo {
            name: name.to_string(),
            scheme,
            span,
        });
        self.scopes
            .last_mut()
            .expect("a scope is always open while checking")
            .insert(name.to_string(), id);
        id
    }

    /// Resolves a value name: locals (innermost first), then globals,
    /// constructors, built-ins (spec § 5.2).
    pub fn lookup(&self, name: &str) -> Option<Res> {
        if let Some(id) = self.scopes.iter().rev().find_map(|s| s.get(name)) {
            return Some(Res::Local(*id));
        }
        if let Some(id) = self.global_ids.get(name) {
            return Some(Res::Global(*id));
        }
        if let Some((en, tag)) = self.ctors.get(name) {
            return Some(Res::Ctor(*en, *tag));
        }
        self.builtin_ids.get(name).map(|id| Res::Builtin(*id))
    }

    /// P0105 for a top-level `let` used inside a body, P0101 otherwise, with
    /// the closest visible name as a hint.
    pub fn unknown_name(&mut self, name: &str, span: Span) -> Reported {
        if self.in_body && self.top_level_lets.contains(name) {
            let d = Diagnostic::new(
                codes::TOP_LEVEL_LET_IN_BODY,
                format!("переменная верхнего уровня `{name}` недоступна внутри `fn`/`model`"),
                span,
            )
            .with_note("передайте её параметром");
            return self.error(d);
        }
        let visible = self
            .scopes
            .iter()
            .flat_map(|s| s.keys().map(String::as_str))
            .chain(self.global_ids.keys().map(String::as_str))
            .chain(self.ctors.keys().map(String::as_str))
            .chain(self.builtin_ids.keys().copied());
        let mut d = Diagnostic::new(
            codes::UNKNOWN_NAME,
            format!("неизвестное имя `{name}`"),
            span,
        );
        if let Some(hint) = closest(name, visible) {
            d = d.with_note(format!("возможно, имелось в виду `{hint}`"));
        }
        self.error(d)
    }
}

/// The candidate within edit distance 2 of `name`, closest first, then
/// alphabetically first.
pub(crate) fn closest<'a>(name: &str, candidates: impl Iterator<Item = &'a str>) -> Option<String> {
    candidates
        .filter(|c| *c != name)
        .map(|c| (levenshtein(name, c), c))
        .filter(|(d, _)| *d <= 2)
        .min()
        .map(|(_, c)| c.to_string())
}

fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != *cb);
            cur.push((prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}

/// P0207 for `TooDeep`, a type nested deeper than `MAX_TYPE_DEPTH`; P0208
/// for `TooLarge`, a type larger than `MAX_TYPE_SIZE`.
pub(crate) fn past_bound(err: &UnifyError, span: Span) -> Diagnostic {
    match err {
        UnifyError::TooDeep => Diagnostic::new(
            codes::TYPE_TOO_DEEP,
            format!(
                "слишком глубокий тип (больше {} уровней вложенности)",
                crate::limits::MAX_TYPE_DEPTH
            ),
            span,
        ),
        UnifyError::TooLarge => Diagnostic::new(
            codes::TYPE_TOO_LARGE,
            format!(
                "слишком большой тип (больше {} узлов)",
                crate::limits::MAX_TYPE_SIZE
            ),
            span,
        ),
        other => unreachable!("not a bound: {other:?}"),
    }
}
