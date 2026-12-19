//! Exhaustiveness, reachability and refutability of patterns (plan-2 spec
//! § 7), with Maranget's usefulness algorithm ("Warnings for pattern
//! matching", 2007). Runs on HIR after pass C, so all types are final.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use probrel_syntax::ast::Lit;
use probrel_syntax::{Diagnostic, Span};

use crate::codes;
use crate::hir::*;
use crate::limits::MAX_SUBPATTERNS;
use crate::prelude::{NONE_TAG, OPTION_ENUM, SOME_TAG};
use crate::ty::{EnumId, Ty};

/// All pattern diagnostics of a program: P0401, P0402 (warning), P0403.
pub(crate) fn check(p: &Program) -> Vec<Diagnostic> {
    let mut cx = Cx {
        enums: &p.enums,
        diags: Vec::new(),
        clean: HashMap::new(),
    };
    for g in &p.globals {
        cx.block(&g.body);
    }
    cx.block(&p.main);
    cx.diags
}

/// A constructor as the algorithm sees it.
#[derive(Clone, Debug, PartialEq)]
enum Ctor {
    Variant(EnumId, u32),
    Bool(bool),
    Unit,
    Tuple(usize),
    /// A literal of an infinite type (`Int`, `Float`, `String`), by its text.
    Lit(String),
}

#[derive(Clone, Debug)]
enum Pat {
    Wild,
    Ctor(Ctor, Vec<Pat>),
}

/// A row of patterns, or the types of its columns, read from the front.
/// Specializing a matrix puts the sub-patterns in front of what follows the
/// first column, and that rest is shared, not copied: copying it on every
/// level took memory that grew with the square of the width of a pattern.
type Stack<'a, T> = Option<Rc<Node<'a, T>>>;

struct Node<'a, T> {
    head: &'a T,
    tail: Stack<'a, T>,
}

fn push<'a, T>(head: &'a T, tail: Stack<'a, T>) -> Stack<'a, T> {
    Some(Rc::new(Node { head, tail }))
}

/// `items` in front of `tail`, in order.
fn push_all<'a, T>(
    items: impl DoubleEndedIterator<Item = &'a T>,
    tail: Stack<'a, T>,
) -> Stack<'a, T> {
    items.rev().fold(tail, |rest, item| push(item, rest))
}

fn split<'a, 'b, T>(s: &'b Stack<'a, T>) -> Option<(&'a T, &'b Stack<'a, T>)> {
    s.as_deref().map(|n| (n.head, &n.tail))
}

static WILD: Pat = Pat::Wild;
static ERROR: Ty = Ty::Error;

/// The walk took more than `MAX_SUBPATTERNS` columns (P0404).
struct TooLarge;

struct Cx<'a> {
    enums: &'a [EnumDef],
    diags: Vec<Diagnostic>,
    /// Enums known to contain no `Ty::Error`, and those known to contain one.
    clean: HashMap<EnumId, bool>,
}

impl<'a> Cx<'a> {
    fn block(&mut self, b: &Block) {
        for s in &b.stmts {
            match s {
                Stmt::Let { pat, value } => {
                    self.expr(value);
                    self.irrefutable(pat, "let");
                }
                Stmt::For { pat, iter, body } => {
                    self.expr(iter);
                    self.irrefutable(pat, "for");
                    self.block(body);
                }
                Stmt::Expr(e) => self.expr(e),
            }
        }
        if let Some(tail) = &b.tail {
            self.expr(tail);
        }
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Lit(_)
            | ExprKind::Local(_)
            | ExprKind::Global(_)
            | ExprKind::Ctor(..)
            | ExprKind::Builtin(_) => {}
            ExprKind::Tuple(es) | ExprKind::List(es) => es.iter().for_each(|x| self.expr(x)),
            ExprKind::CallModel { args, .. } => args.iter().for_each(|x| self.expr(x)),
            ExprKind::Block(b) => self.block(b),
            ExprKind::Call { callee, args } => {
                self.expr(callee);
                args.iter().for_each(|x| self.expr(x));
            }
            ExprKind::Field { base, .. } => self.expr(base),
            ExprKind::RecordUpdate { base, fields, .. } => {
                self.expr(base);
                fields.iter().flatten().for_each(|x| self.expr(x));
            }
            ExprKind::Lambda { body, .. } => self.expr(body),
            ExprKind::Unary { expr, .. } => self.expr(expr),
            ExprKind::Binary { lhs, rhs, .. } => {
                self.expr(lhs);
                self.expr(rhs);
            }
            ExprKind::If { cond, then, else_ } => {
                self.expr(cond);
                self.block(then);
                if let Some(e) = else_ {
                    self.expr(e);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.expr(scrutinee);
                arms.iter().for_each(|a| self.expr(&a.body));
                self.match_arms(&scrutinee.ty, arms, e.span);
            }
        }
    }

    fn match_arms(&mut self, ty: &Ty, arms: &[Arm], span: Span) {
        // Skip pattern diagnostics if the scrutinee type contains Error (spec § 6.4).
        if self.contains_error(ty) {
            return;
        }
        if let Some(arm) = arms.iter().find(|a| too_large(&a.pat)) {
            self.too_large(arm.pat.span);
            return;
        }
        let lowered: Vec<Pat> = arms.iter().map(|a| lower(&a.pat)).collect();
        let tys = push(ty, None);
        let mut rows: Vec<Stack<Pat>> = Vec::new();
        for (arm, pat) in arms.iter().zip(&lowered) {
            let row = push(pat, None);
            match self.useful(&rows, &row, &tys, 0) {
                Err(TooLarge) => return self.too_large(span),
                Ok(None) => self.diags.push(Diagnostic::warning(
                    codes::UNREACHABLE_ARM,
                    "ветка никогда не выполнится: предыдущие ветки покрывают все её значения",
                    arm.pat.span,
                )),
                Ok(Some(_)) => {}
            }
            rows.push(row);
        }
        match self.useful(&rows, &push(&WILD, None), &tys, 0) {
            Err(TooLarge) => self.too_large(span),
            Ok(Some(w)) => self.diags.push(Diagnostic::new(
                codes::NON_EXHAUSTIVE,
                format!(
                    "`match` не покрывает все случаи: например, `{}`",
                    self.show(&w[0])
                ),
                span,
            )),
            Ok(None) => {}
        }
    }

    fn irrefutable(&mut self, pat: &Pattern, what: &str) {
        // Skip pattern diagnostics if the pattern type contains Error (spec § 6.4).
        if self.contains_error(&pat.ty) {
            return;
        }
        if too_large(pat) {
            return self.too_large(pat.span);
        }
        let lowered = lower(pat);
        let rows = [push(&lowered, None)];
        match self.useful(&rows, &push(&WILD, None), &push(&pat.ty, None), 0) {
            Err(TooLarge) => self.too_large(pat.span),
            Ok(Some(w)) => self.diags.push(Diagnostic::new(
                codes::REFUTABLE_PATTERN,
                format!(
                    "образец в `{what}` может не совпасть: например, `{}`",
                    self.show(&w[0])
                ),
                pat.span,
            )),
            Ok(None) => {}
        }
    }

    fn too_large(&mut self, span: Span) {
        self.diags.push(Diagnostic::new(
            codes::PATTERN_TOO_LARGE,
            format!("слишком большой образец (больше {MAX_SUBPATTERNS} подобразцов)"),
            span,
        ));
    }

    /// Whether row `q` matches a value no row of `rows` matches; if so, a
    /// witness: one pattern per column of `q`.
    ///
    /// Recurses once per column it takes off `q`, `depth` of them so far. A
    /// single pattern has at most `MAX_SUBPATTERNS + 1` (itself and its
    /// sub-patterns); a `match` can need more, since its arms meet in one
    /// row, and is refused past that.
    fn useful(
        &self,
        rows: &[Stack<'a, Pat>],
        q: &Stack<'a, Pat>,
        tys: &Stack<'a, Ty>,
        depth: usize,
    ) -> Result<Option<Vec<Pat>>, TooLarge> {
        let Some((head, rest_q)) = split(q) else {
            return Ok(rows.is_empty().then(Vec::new));
        };
        if depth > MAX_SUBPATTERNS {
            return Err(TooLarge);
        }
        let (ty, rest_tys) = split(tys).expect("a type per column");
        let first = |r: &Stack<'a, Pat>| split(r).expect("rows are as wide as `q`").0;
        match head {
            Pat::Ctor(c, args) => {
                let fields = self.field_tys(c, ty, args.len());
                self.useful_ctor(rows, c, args.iter(), rest_q, &fields, rest_tys, depth)
            }
            Pat::Wild => {
                let heads: Vec<&Ctor> = rows
                    .iter()
                    .filter_map(|r| match first(r) {
                        Pat::Ctor(c, _) => Some(c),
                        Pat::Wild => None,
                    })
                    .collect();
                let sig = self.signature(ty);
                if let Some(sig) = &sig
                    && sig.iter().all(|(c, _)| heads.contains(&c))
                {
                    for (c, fields) in sig {
                        let wilds = std::iter::repeat_n(&WILD, fields.len());
                        let w =
                            self.useful_ctor(rows, c, wilds, rest_q, fields, rest_tys, depth)?;
                        if w.is_some() {
                            return Ok(w);
                        }
                    }
                    return Ok(None);
                }
                let default: Vec<Stack<Pat>> = rows
                    .iter()
                    .filter(|r| matches!(first(r), Pat::Wild))
                    .map(|r| split(r).expect("a column").1.clone())
                    .collect();
                let Some(rest_w) = self.useful(&default, rest_q, rest_tys, depth + 1)? else {
                    return Ok(None);
                };
                let missing = match &sig {
                    Some(sig) if !heads.is_empty() => sig
                        .iter()
                        .find(|(c, _)| !heads.contains(&c))
                        .map(|(c, fields)| Pat::Ctor(c.clone(), vec![Pat::Wild; fields.len()]))
                        .unwrap_or(Pat::Wild),
                    _ => Pat::Wild,
                };
                Ok(Some(std::iter::once(missing).chain(rest_w).collect()))
            }
        }
    }

    /// Usefulness after specializing on constructor `c` with argument
    /// patterns `args` (of types `fields`); rebuilds the witness.
    #[allow(clippy::too_many_arguments)]
    fn useful_ctor(
        &self,
        rows: &[Stack<'a, Pat>],
        c: &Ctor,
        args: impl DoubleEndedIterator<Item = &'a Pat> + ExactSizeIterator,
        rest_q: &Stack<'a, Pat>,
        fields: &[&'a Ty],
        rest_tys: &Stack<'a, Ty>,
        depth: usize,
    ) -> Result<Option<Vec<Pat>>, TooLarge> {
        let n = args.len();
        let specialized: Vec<Stack<Pat>> = rows
            .iter()
            .filter_map(|r| {
                let (first, rest) = split(r).expect("rows are as wide as `q`");
                match first {
                    Pat::Ctor(c2, sub) if c2 == c => Some(push_all(sub.iter(), rest.clone())),
                    Pat::Ctor(..) => None,
                    Pat::Wild => Some(push_all(std::iter::repeat_n(&WILD, n), rest.clone())),
                }
            })
            .collect();
        let q = push_all(args, rest_q.clone());
        let tys = push_all(fields.iter().copied(), rest_tys.clone());
        let Some(mut w) = self.useful(&specialized, &q, &tys, depth + 1)? else {
            return Ok(None);
        };
        let rest = w.split_off(n);
        Ok(Some(
            std::iter::once(Pat::Ctor(c.clone(), w))
                .chain(rest)
                .collect(),
        ))
    }

    /// The complete constructor set of `ty` with field types, or `None` for
    /// infinite or pattern-less types.
    fn signature(&self, ty: &'a Ty) -> Option<Vec<(Ctor, Vec<&'a Ty>)>> {
        match ty {
            Ty::Enum(e) => Some(
                self.enums[*e as usize]
                    .variants
                    .iter()
                    .enumerate()
                    .map(|(i, v)| (Ctor::Variant(*e, i as u32), v.fields.iter().collect()))
                    .collect(),
            ),
            Ty::Option(t) => Some(vec![
                (Ctor::Variant(OPTION_ENUM, NONE_TAG), vec![]),
                (Ctor::Variant(OPTION_ENUM, SOME_TAG), vec![&**t]),
            ]),
            Ty::Bool => Some(vec![
                (Ctor::Bool(false), vec![]),
                (Ctor::Bool(true), vec![]),
            ]),
            Ty::Unit => Some(vec![(Ctor::Unit, vec![])]),
            Ty::Tuple(ts) => Some(vec![(Ctor::Tuple(ts.len()), ts.iter().collect())]),
            _ => None,
        }
    }

    fn field_tys(&self, c: &Ctor, ty: &'a Ty, n: usize) -> Vec<&'a Ty> {
        match (c, ty) {
            (Ctor::Variant(OPTION_ENUM, SOME_TAG), Ty::Option(t)) => vec![&**t],
            (Ctor::Variant(e, t), _) => self.enums[*e as usize].variants[*t as usize]
                .fields
                .iter()
                .collect(),
            (Ctor::Tuple(_), Ty::Tuple(ts)) => ts.iter().collect(),
            _ => vec![&ERROR; n],
        }
    }

    /// Whether `ty` contains `Ty::Error` anywhere, including inside the
    /// field types of an enum's constructors (recursively, e.g. through a
    /// tuple field), so a name bound to an error type — or an enum one of
    /// whose fields failed to lower to a real type — never cascades into a
    /// spurious pattern diagnostic (plan-2 spec § 6.4).
    ///
    /// Walks with its own stack: a chain of enums, each holding the next, may
    /// be as long as the program. Enums are visited once, which also guards
    /// against self-recursive ones (`enum List { Cons(Int, List), Nil }`),
    /// and the answer for an enum is kept, so the next pattern over the same
    /// chain does not walk it again.
    fn contains_error(&mut self, ty: &Ty) -> bool {
        let mut visiting: HashSet<EnumId> = HashSet::new();
        let mut todo: Vec<&Ty> = vec![ty];
        while let Some(t) = todo.pop() {
            match t {
                Ty::Error => {
                    if let Ty::Enum(e) = ty {
                        self.clean.insert(*e, false);
                    }
                    return true;
                }
                Ty::Tuple(ts) => todo.extend(ts.iter()),
                Ty::Enum(e) => match self.clean.get(e) {
                    Some(true) => {}
                    Some(false) => {
                        if let Ty::Enum(start) = ty {
                            self.clean.insert(*start, false);
                        }
                        return true;
                    }
                    None => {
                        if visiting.insert(*e) {
                            let enums = self.enums;
                            todo.extend(enums[*e as usize].variants.iter().flat_map(|v| &v.fields));
                        }
                    }
                },
                _ => {}
            }
        }
        // Everything reachable from the enums visited has been seen, and none
        // of it is an error.
        for e in visiting {
            self.clean.insert(e, true);
        }
        false
    }

    fn show(&self, p: &Pat) -> String {
        match p {
            Pat::Wild => "_".into(),
            Pat::Ctor(c, args) => {
                let args: Vec<String> = args.iter().map(|a| self.show(a)).collect();
                match c {
                    Ctor::Variant(e, t) => {
                        let name = &self.enums[*e as usize].variants[*t as usize].name;
                        if args.is_empty() {
                            name.clone()
                        } else {
                            format!("{name}({})", args.join(", "))
                        }
                    }
                    Ctor::Bool(b) => b.to_string(),
                    Ctor::Unit => "()".into(),
                    Ctor::Tuple(_) => format!("({})", args.join(", ")),
                    Ctor::Lit(text) => text.clone(),
                }
            }
        }
    }
}

/// Whether `p` has more than `MAX_SUBPATTERNS` sub-patterns.
fn too_large(p: &Pattern) -> bool {
    let mut count = 0usize;
    let mut todo: Vec<&Pattern> = vec![p];
    while let Some(p) = todo.pop() {
        let subs: &[Pattern] = match &p.kind {
            PatternKind::Ctor(_, _, args) => args,
            PatternKind::Tuple(ps) => ps,
            _ => &[],
        };
        count += subs.len();
        if count > MAX_SUBPATTERNS {
            return true;
        }
        todo.extend(subs);
    }
    false
}

fn lower(p: &Pattern) -> Pat {
    match &p.kind {
        PatternKind::Wildcard | PatternKind::Bind(_) => Pat::Wild,
        PatternKind::Lit(Lit::Bool(b)) => Pat::Ctor(Ctor::Bool(*b), vec![]),
        PatternKind::Lit(Lit::Unit) => Pat::Ctor(Ctor::Unit, vec![]),
        PatternKind::Lit(Lit::Int(n)) => Pat::Ctor(Ctor::Lit(n.to_string()), vec![]),
        PatternKind::Lit(Lit::Float(x)) => Pat::Ctor(Ctor::Lit(format!("{x:?}")), vec![]),
        PatternKind::Lit(Lit::Str(s)) => Pat::Ctor(Ctor::Lit(format!("{s:?}")), vec![]),
        PatternKind::Ctor(e, t, args) => {
            Pat::Ctor(Ctor::Variant(*e, *t), args.iter().map(lower).collect())
        }
        PatternKind::Tuple(ps) => Pat::Ctor(Ctor::Tuple(ps.len()), ps.iter().map(lower).collect()),
    }
}
