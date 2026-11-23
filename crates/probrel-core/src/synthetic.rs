//! `map`, `filter`, `fold` (plan-3 spec § 4.3) and `count`, `any`, `all`,
//! `find` (stage-1 spec § 4) built directly in Core.
//!
//! They are ordinary Core functions, so the machine executes them and a stop
//! inside a callback needs no special case. Their ids are fixed (`MAP`,
//! `FILTER`, `FOLD`), and a user function with HIR index `i` gets
//! `SYNTHETIC_COUNT + i`, so nothing is ever renumbered.

use probrel_syntax::Span;
use probrel_syntax::ast::{FnKind, Lit};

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
    vec![map(), filter(), fold(), count(), any(), all(), find()]
}

fn bool_lit(b: bool) -> Atom {
    Atom::Lit(Lit::Bool(b))
}

/// `fn count(xs, p) { … let keep = p(head(xs)); let rest = count(tail(xs), p); if keep { rest + 1 } else { rest } }`
/// The predicate runs before the recursive call, so effects keep source order.
fn count() -> CoreFn {
    func(
        "count",
        &["xs", "p"],
        // xs = Local(0), p = Local(1)
        let_(
            "empty",
            prim(PrimOp::IsEmpty, vec![Atom::Local(0)]),
            Expr::If(
                Atom::Local(0),
                Box::new(Expr::Ret(Atom::Lit(Lit::Int(0)))),
                // empty = 0, xs = 1, p = 2
                Box::new(let_(
                    "h",
                    prim(PrimOp::Head, vec![Atom::Local(1)]),
                    let_(
                        "t",
                        prim(PrimOp::Tail, vec![Atom::Local(2)]),
                        // t = 0, h = 1, empty = 2, xs = 3, p = 4
                        let_(
                            "keep",
                            CompKind::App(Atom::Local(4), vec![Atom::Local(1)]),
                            // keep = 0, t = 1, h = 2, empty = 3, xs = 4, p = 5
                            let_(
                                "rest",
                                CompKind::App(
                                    Atom::Global(COUNT),
                                    vec![Atom::Local(1), Atom::Local(5)],
                                ),
                                // rest = 0, keep = 1
                                Expr::If(
                                    Atom::Local(1),
                                    Box::new(Expr::Tail(comp(prim(
                                        PrimOp::IntAdd,
                                        vec![Atom::Local(0), Atom::Lit(Lit::Int(1))],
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

/// The shared shape of `any`, `all` and `find`: walk the list, call `p` on
/// each head and stop at the first element whose answer equals `stop_on`.
/// `on_empty` is the result for an exhausted list; `on_stop` builds the
/// result from the stopping element (`Local(1)` there).
fn search(name: &str, id: GlobalId, stop_on: bool, on_empty: Atom, on_stop: Expr) -> CoreFn {
    // keep = 0, h = 1, empty = 2, xs = 3, p = 4
    let next = Box::new(let_(
        "t",
        prim(PrimOp::Tail, vec![Atom::Local(3)]),
        // t = 0, keep = 1, h = 2, empty = 3, xs = 4, p = 5
        Expr::Tail(comp(CompKind::App(
            Atom::Global(id),
            vec![Atom::Local(0), Atom::Local(5)],
        ))),
    ));
    let (then, else_) = if stop_on {
        (Box::new(on_stop), next)
    } else {
        (next, Box::new(on_stop))
    };
    func(
        name,
        &["xs", "p"],
        // xs = Local(0), p = Local(1)
        let_(
            "empty",
            prim(PrimOp::IsEmpty, vec![Atom::Local(0)]),
            Expr::If(
                Atom::Local(0),
                Box::new(Expr::Ret(on_empty)),
                // empty = 0, xs = 1, p = 2
                Box::new(let_(
                    "h",
                    prim(PrimOp::Head, vec![Atom::Local(1)]),
                    // h = 0, empty = 1, xs = 2, p = 3
                    let_(
                        "keep",
                        CompKind::App(Atom::Local(3), vec![Atom::Local(0)]),
                        // keep = 0, h = 1, empty = 2, xs = 3, p = 4
                        Expr::If(Atom::Local(0), then, else_),
                    ),
                )),
            ),
        ),
    )
}

/// `fn any(xs, p) { … if p(head(xs)) { true } else { any(tail(xs), p) } }`
fn any() -> CoreFn {
    search("any", ANY, true, bool_lit(false), Expr::Ret(bool_lit(true)))
}

/// `fn all(xs, p) { … if p(head(xs)) { all(tail(xs), p) } else { false } }`
fn all() -> CoreFn {
    search(
        "all",
        ALL,
        false,
        bool_lit(true),
        Expr::Ret(bool_lit(false)),
    )
}

/// `fn find(xs, p) { … if p(head(xs)) { Some(head(xs)) } else { find(tail(xs), p) } }`
fn find() -> CoreFn {
    search(
        "find",
        FIND,
        true,
        Atom::Ctor(OPTION_NONE, 0),
        Expr::Tail(comp(CompKind::CtorApp(OPTION_SOME, vec![Atom::Local(1)]))),
    )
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
