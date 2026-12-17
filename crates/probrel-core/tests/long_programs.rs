//! Long statement sequences. A block of N statements lowers to a Core chain N
//! levels deep, so nothing that produces, prints or destroys that chain may
//! need a stack frame per level.

use probrel_core::ir::{Arm, Atom, Comp, CompKind, Expr, Lam, Pat, Program};
use probrel_core::lower;
use probrel_syntax::Span;
use probrel_syntax::ast::Lit;

/// More statements than a recursive pass survives on the 16 MiB stack of the
/// compiler thread, in a debug build and in a release one.
const LONG: usize = 50_000;

/// Parses, checks and lowers; panics with the diagnostics if any appear.
fn lowered(src: &str) -> Program {
    let parsed = probrel_syntax::parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse: {:#?}",
        &parsed.diagnostics[..parsed.diagnostics.len().min(3)]
    );
    let checked = probrel_types::check(&parsed.program);
    assert!(
        checked.diagnostics.is_empty(),
        "check: {:#?}",
        &checked.diagnostics[..checked.diagnostics.len().min(3)]
    );
    lower(&checked.hir.expect("no errors, so HIR exists"))
}

fn repeated(n: usize, statement: impl Fn(usize) -> String) -> String {
    (0..n).map(statement).collect()
}

/// Number of levels along the statement spine: the body of a `let`, the rest
/// after a `for`, the single arm a pattern `let` lowers to.
fn spine(mut e: &Expr) -> usize {
    let mut levels = 0;
    loop {
        e = match e {
            Expr::Let { body, .. } => body,
            Expr::For { rest, .. } => rest,
            Expr::Match(_, arms) if arms.len() == 1 => &arms[0].body,
            _ => return levels,
        };
        levels += 1;
    }
}

#[test]
fn many_plain_lets_lower() {
    let p = lowered(&repeated(LONG, |i| format!("let x{i} = {i}\n")));
    assert_eq!(spine(&p.main), LONG);
}

#[test]
fn many_expression_statements_lower() {
    let p = lowered(&repeated(LONG, |_| "print(1)\n".to_owned()));
    assert_eq!(spine(&p.main), LONG);
}

#[test]
fn many_pattern_lets_lower() {
    // Each statement is a tuple (one `let`) and a one-arm `match`.
    let p = lowered(&repeated(LONG, |i| format!("let (a{i}, b{i}) = (1, 2)\n")));
    assert_eq!(spine(&p.main), 2 * LONG);
}

#[test]
fn many_for_loops_lower() {
    let src = format!(
        "let xs = [1]\n{}",
        repeated(LONG, |_| "for x in xs {\n}\n".to_owned())
    );
    let p = lowered(&src);
    assert_eq!(spine(&p.main), LONG + 1);
}

#[test]
fn a_long_function_body_lowers() {
    let src = format!(
        "fn f() -> Int {{\n{}    0\n}}\nprint(f())\n",
        repeated(LONG, |i| format!("    let x{i} = {i}\n"))
    );
    let p = lowered(&src);
    let f = p.globals.last().expect("the program's own function");
    assert_eq!(f.name, "f");
    assert_eq!(spine(&f.lam.body), LONG);
}

/// Destroys `value` on a thread whose stack holds a fixed number of frames
/// only: the thread a host drops a compiled program on may be that small.
fn drop_on_a_small_stack<T: Send>(value: T) {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(128 * 1024)
            .spawn_scoped(scope, move || drop(value))
            .expect("spawn")
            .join()
            .expect("the destructor does not panic")
    })
}

#[test]
fn a_long_program_is_destroyed_without_a_frame_per_statement() {
    // Every kind of statement: two levels for a pattern `let` (the tuple and
    // the `match`), two for a loop over a literal (the list and the `for`).
    let p = lowered(&repeated(LONG, |i| {
        format!("let x{i} = {i}\nlet (a{i}, b{i}) = (1, 2)\nfor x in [1] {{\n}}\n")
    }));
    assert_eq!(spine(&p.main), 5 * LONG);
    drop_on_a_small_stack(p);
}

#[test]
fn a_wide_expression_is_destroyed_without_a_frame_per_operand() {
    // One statement; every element is a temporary, so the chain is as deep as
    // the list is long.
    let src = format!("let xs = [{}]\n", vec!["1 + 1"; LONG].join(", "));
    let p = lowered(&src);
    assert_eq!(spine(&p.main), LONG + 1);
    drop_on_a_small_stack(p);
}

fn unit() -> Atom {
    Atom::Lit(Lit::Unit)
}

fn comp(kind: CompKind) -> Comp {
    Comp {
        kind,
        span: Span::default(),
    }
}

/// The destructor follows every edge of the tree in a loop, not only the
/// statement spine: bodies of lambdas, nested expressions, both branches of an
/// `if`, every arm of a `match`, the body of a loop and what follows it.
#[test]
fn a_deep_tree_is_destroyed_without_a_frame_per_level() {
    let leaf = || Expr::Ret(unit());
    let arm = |body| Arm {
        pat: Pat::Wildcard,
        binds: 0,
        body,
    };
    let mut e = leaf();
    for level in 0..LONG {
        e = match level % 10 {
            0 => Expr::Tail(comp(CompKind::Nested(Box::new(e)))),
            1 => Expr::Tail(comp(CompKind::Lam(Box::new(Lam {
                arity: 0,
                params: Vec::new(),
                body: e,
            })))),
            2 => Expr::Let {
                name: String::new(),
                comp: comp(CompKind::Nested(Box::new(e))),
                body: Box::new(leaf()),
            },
            3 => Expr::Let {
                name: String::new(),
                comp: comp(CompKind::Tuple(Vec::new())),
                body: Box::new(e),
            },
            4 => Expr::If(unit(), Box::new(e), Box::new(leaf())),
            5 => Expr::If(unit(), Box::new(leaf()), Box::new(e)),
            6 => Expr::Match(unit(), vec![arm(e), arm(leaf()), arm(leaf())]),
            7 => Expr::Match(unit(), vec![arm(leaf()), arm(e), arm(leaf())]),
            8 => Expr::Match(unit(), vec![arm(leaf()), arm(leaf()), arm(e)]),
            _ => Expr::For {
                list: unit(),
                name: String::new(),
                body: Box::new(e),
                rest: Box::new(leaf()),
            },
        };
    }
    drop_on_a_small_stack(e);
}

/// The same for a chain that runs through what follows each loop.
#[test]
fn a_long_chain_of_loops_is_destroyed_without_a_frame_per_level() {
    let mut e = Expr::Ret(unit());
    for _ in 0..LONG {
        e = Expr::For {
            list: unit(),
            name: String::new(),
            body: Box::new(Expr::Ret(unit())),
            rest: Box::new(e),
        };
    }
    drop_on_a_small_stack(e);
}
