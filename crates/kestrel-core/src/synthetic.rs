//! `map`, `filter` and `fold` built directly in Core (plan-3 spec § 4.3).
//!
//! They are ordinary Core functions, so the machine executes them and a stop
//! inside a callback needs no special case. Their ids are fixed (`MAP`,
//! `FILTER`, `FOLD`), and a user function with HIR index `i` gets
//! `SYNTHETIC_COUNT + i`, so nothing is ever renumbered.

use kestrel_syntax::Span;
use kestrel_syntax::ast::FnKind;

use crate::ir::*;

fn comp(kind: CompKind) -> Comp {
    Comp {
        kind,
        span: Span::default(),
    }
}

fn let_(name: &str, kind: CompKind, body: Expr) -> Expr {
    Expr::Let {
        name: name.into(),
        comp: comp(kind),
        body: Box::new(body),
    }
}

fn prim(op: PrimOp, args: Vec<Atom>) -> CompKind {
    CompKind::Prim(op, args)
}

fn func(name: &str, params: &[&str], body: Expr) -> CoreFn {
    CoreFn {
        name: name.into(),
        kind: FnKind::Fn,
        lam: Lam {
            arity: params.len() as u32,
            params: params.iter().map(|p| (*p).into()).collect(),
            body,
        },
        span: Span::default(),
    }
}

/// The synthetic functions, in the order their ids demand.
pub fn functions() -> Vec<CoreFn> {
    vec![map(), filter(), fold()]
}

/// `fn map(xs, f) { if is_empty(xs) { [] } else { cons(f(head(xs)), map(tail(xs), f)) } }`
fn map() -> CoreFn {
    func(
        "map",
        &["xs", "f"],
        // xs = Local(0), f = Local(1)
        let_(
            "empty",
            prim(PrimOp::IsEmpty, vec![Atom::Local(0)]),
            Expr::If(
                Atom::Local(0),
                Box::new(Expr::Tail(comp(CompKind::List(vec![])))),
                // empty = 0, xs = 1, f = 2
                Box::new(let_(
                    "h",
                    prim(PrimOp::Head, vec![Atom::Local(1)]),
                    let_(
                        "fh",
                        CompKind::App(Atom::Local(3), vec![Atom::Local(0)]),
                        let_(
                            "t",
                            prim(PrimOp::Tail, vec![Atom::Local(3)]),
                            let_(
                                "m",
                                CompKind::App(
                                    Atom::Global(MAP),
                                    vec![Atom::Local(0), Atom::Local(5)],
                                ),
                                Expr::Tail(comp(prim(
                                    PrimOp::Cons,
                                    vec![Atom::Local(2), Atom::Local(0)],
                                ))),
                            ),
                        ),
                    ),
                )),
            ),
        ),
    )
}

/// `fn filter(xs, p) { … if p(head(xs)) { cons(head(xs), rest) } else { rest } }`
/// The predicate runs before the recursive call, so effects keep source order.
fn filter() -> CoreFn {
    func(
        "filter",
        &["xs", "p"],
        // xs = Local(0), p = Local(1)
        let_(
            "empty",
            prim(PrimOp::IsEmpty, vec![Atom::Local(0)]),
            Expr::If(
                Atom::Local(0),
                Box::new(Expr::Tail(comp(CompKind::List(vec![])))),
                // empty = 0, xs = 1, p = 2
                Box::new(let_(
                    "h",
                    prim(PrimOp::Head, vec![Atom::Local(1)]),
                    let_(
                        "t",
                        prim(PrimOp::Tail, vec![Atom::Local(2)]),
                        let_(
                            "keep",
                            CompKind::App(Atom::Local(4), vec![Atom::Local(1)]),
                            let_(
                                "rest",
                                CompKind::App(
                                    Atom::Global(FILTER),
                                    vec![Atom::Local(1), Atom::Local(5)],
                                ),
                                Expr::If(
                                    Atom::Local(1),
                                    Box::new(Expr::Tail(comp(prim(
                                        PrimOp::Cons,
                                        vec![Atom::Local(3), Atom::Local(0)],
                                    )))),
                                    Box::new(Expr::Ret(Atom::Local(0))),
                                ),
                            ),
                        ),
                    ),
                )),
            ),
        ),
    )
}

/// `fn fold(xs, acc, f) { if is_empty(xs) { acc } else { fold(tail(xs), f(acc, head(xs)), f) } }`
/// Tail-recursive: the continuation list stays the same length.
fn fold() -> CoreFn {
    func(
        "fold",
        &["xs", "acc", "f"],
        // xs = Local(0), acc = Local(1), f = Local(2)
        let_(
            "empty",
            prim(PrimOp::IsEmpty, vec![Atom::Local(0)]),
            Expr::If(
                Atom::Local(0),
                Box::new(Expr::Ret(Atom::Local(2))),
                // empty = 0, xs = 1, acc = 2, f = 3
                Box::new(let_(
                    "h",
                    prim(PrimOp::Head, vec![Atom::Local(1)]),
                    let_(
                        "t",
                        prim(PrimOp::Tail, vec![Atom::Local(2)]),
                        let_(
                            "next",
                            CompKind::App(Atom::Local(5), vec![Atom::Local(4), Atom::Local(1)]),
                            Expr::Tail(comp(CompKind::App(
                                Atom::Global(FOLD),
                                vec![Atom::Local(1), Atom::Local(0), Atom::Local(6)],
                            ))),
                        ),
                    ),
                )),
            ),
        ),
    )
}
