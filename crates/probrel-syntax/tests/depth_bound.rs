//! P0012 bounds the depth of the tree the parser builds, not the length of one
//! chain (issue #11). Every pass after the parser recurses over that tree, and
//! so does its destructor.
//!
//! A level is an expression, a pattern, a type expression or a block. A block
//! used as an expression is one level, not two; statements, arguments and match
//! arms are not levels, because they never nest in themselves.

use probrel_syntax::ast::*;
use probrel_syntax::{ParseResult, parse, with_big_stack};

/// The bound P0012 names in its message.
const MAX_NESTING: usize = 1024;

// ---- measuring a tree, independently of the parser ----

#[derive(Clone, Copy)]
enum Node<'a> {
    Expr(&'a Expr),
    Block(&'a Block),
    Stmt(&'a Stmt),
    Pattern(&'a Pattern),
    Type(&'a TypeExpr),
}

/// What a walk of a tree found: its depth in levels, and its depth in nodes
/// with every expression, block, statement, pattern and type counted (what a
/// pass that has one function per kind of node spends in stack frames).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Depth {
    levels: usize,
    nodes: usize,
}

/// Walks with an explicit stack, so that a tree deeper than the bound is
/// measured instead of overflowing the stack of the test.
fn depth<'a>(program: &'a Program) -> Depth {
    let mut found = Depth::default();
    // A node with the levels and nodes above it.
    let mut todo: Vec<(Node<'a>, Depth)> = Vec::new();
    let root = Depth::default();
    for item in &program.items {
        match item {
            TopLevel::Enum(e) => {
                let fields = e.variants.iter().flat_map(|v| &v.fields);
                todo.extend(fields.map(|t| (Node::Type(t), root)));
            }
            TopLevel::Record(r) => {
                todo.extend(r.fields.iter().map(|f| (Node::Type(&f.ty), root)));
            }
            TopLevel::Fn(f) => {
                todo.extend(f.params.iter().map(|p| (Node::Type(&p.ty), root)));
                todo.push((Node::Type(&f.ret), root));
                todo.push((Node::Block(&f.body), root));
            }
            TopLevel::Stmt(s) => todo.push((Node::Stmt(s), root)),
        }
    }
    while let Some((node, above)) = todo.pop() {
        let is_level = match node {
            Node::Stmt(_) => false,
            Node::Expr(e) => !matches!(e.kind, ExprKind::Block(_)),
            Node::Block(_) | Node::Pattern(_) | Node::Type(_) => true,
        };
        let here = Depth {
            levels: above.levels + usize::from(is_level),
            nodes: above.nodes + 1,
        };
        found.levels = found.levels.max(here.levels);
        found.nodes = found.nodes.max(here.nodes);
        let mut child = |n: Node<'a>| todo.push((n, here));
        match node {
            Node::Stmt(s) => match &s.kind {
                StmtKind::Let { pat, ty, value } => {
                    child(Node::Pattern(pat));
                    if let Some(ty) = ty {
                        child(Node::Type(ty));
                    }
                    child(Node::Expr(value));
                }
                StmtKind::For { pat, iter, body } => {
                    child(Node::Pattern(pat));
                    child(Node::Expr(iter));
                    child(Node::Block(body));
                }
                StmtKind::Expr(e) => child(Node::Expr(e)),
            },
            Node::Block(b) => b.stmts.iter().for_each(|s| child(Node::Stmt(s))),
            Node::Pattern(p) => match &p.kind {
                PatternKind::Wildcard | PatternKind::Var(_) | PatternKind::Lit(_) => {}
                PatternKind::Ctor { args, .. } => {
                    args.iter().for_each(|p| child(Node::Pattern(p)));
                }
                PatternKind::Tuple(ps) => ps.iter().for_each(|p| child(Node::Pattern(p))),
            },
            Node::Type(t) => match &t.kind {
                TypeKind::Unit => {}
                TypeKind::Named { args, .. } => args.iter().for_each(|t| child(Node::Type(t))),
                TypeKind::Tuple(ts) => ts.iter().for_each(|t| child(Node::Type(t))),
                TypeKind::Fn { params, ret } => {
                    params.iter().for_each(|t| child(Node::Type(t)));
                    child(Node::Type(ret));
                }
            },
            Node::Expr(e) => match &e.kind {
                ExprKind::Lit(_) | ExprKind::Var(_) | ExprKind::UName(_) => {}
                ExprKind::Tuple(es) | ExprKind::List(es) => {
                    es.iter().for_each(|e| child(Node::Expr(e)));
                }
                ExprKind::RecordLit { fields, base, .. } => {
                    fields.iter().for_each(|f| child(Node::Expr(&f.value)));
                    if let Some(base) = base {
                        child(Node::Expr(base));
                    }
                }
                ExprKind::Block(b) => child(Node::Block(b)),
                ExprKind::Call { callee, args } => {
                    child(Node::Expr(callee));
                    args.iter().for_each(|a| child(Node::Expr(&a.value)));
                }
                ExprKind::Method { receiver, args, .. } => {
                    child(Node::Expr(receiver));
                    for a in args.iter().flatten() {
                        child(Node::Expr(&a.value));
                    }
                }
                ExprKind::Unary { expr, .. } => child(Node::Expr(expr)),
                ExprKind::Binary { lhs, rhs, .. } => {
                    child(Node::Expr(lhs));
                    child(Node::Expr(rhs));
                }
                ExprKind::Lambda { params, body } => {
                    for ty in params.iter().filter_map(|p| p.ty.as_ref()) {
                        child(Node::Type(ty));
                    }
                    child(Node::Expr(body));
                }
                ExprKind::If { cond, then, else_ } => {
                    child(Node::Expr(cond));
                    child(Node::Block(then));
                    if let Some(e) = else_ {
                        child(Node::Expr(e));
                    }
                }
                ExprKind::Match { scrutinee, arms } => {
                    child(Node::Expr(scrutinee));
                    for arm in arms {
                        child(Node::Pattern(&arm.pat));
                        child(Node::Expr(&arm.body));
                    }
                }
            },
        }
    }
    found
}

/// Parses `src` and looks at the result on the compiler's own big stack: a
/// tree deeper than the bound, which is what this file guards against, then
/// fails an assertion instead of overflowing the test's stack in its
/// destructor.
fn parsed<R: Send>(src: &str, look: impl FnOnce(&ParseResult) -> R + Send) -> R {
    with_big_stack(|| look(&parse(src)))
}

fn codes(r: &ParseResult) -> Vec<&'static str> {
    r.diagnostics.iter().map(|d| d.code).collect()
}

/// The codes reported for `src` and the depth of the tree that came back.
fn outcome(src: &str) -> (Vec<&'static str>, Depth) {
    parsed(src, |r| (codes(r), depth(&r.program)))
}

#[track_caller]
fn assert_too_deep(src: &str, what: &str) {
    let (codes, depth) = outcome(src);
    assert_eq!(codes, vec!["P0012"], "{what}");
    assert!(depth.levels <= MAX_NESTING, "{what}: {depth:?}");
}

/// Asserts that `src` parses and returns the depth of its tree in levels.
#[track_caller]
fn accepted(src: &str, what: &str) -> usize {
    let (codes, depth) = outcome(src);
    assert_eq!(codes, Vec::<&str>::new(), "{what}");
    assert!(depth.levels <= MAX_NESTING, "{what}: {depth:?}");
    depth.levels
}

// ---- the measure itself ----

#[test]
fn the_measure_counts_levels_as_documented() {
    let levels = |src: &str| accepted(src, src);
    assert_eq!(levels("1"), 1);
    assert_eq!(levels("((1))"), 1);
    assert_eq!(levels("1 + 2"), 2);
    assert_eq!(levels("1 + 2 + 3"), 3);
    assert_eq!(levels("1 + 2 * 3"), 3);
    assert_eq!(levels("f(1)(2)"), 3);
    assert_eq!(levels("f(g(1))"), 3);
    assert_eq!(levels("x.f.g"), 3);
    assert_eq!(levels("-!x"), 3);
    assert_eq!(levels("[[1]]"), 3);
    assert_eq!(levels("|a| |b| 1"), 3);
    // A block expression is one level; its statements are none.
    assert_eq!(levels("{ 1 }"), 2);
    assert_eq!(levels("{ { 1 } }"), 3);
    assert_eq!(levels("{ let a = 1\n a }"), 2);
    // `if`, its block, the expression in the block.
    assert_eq!(levels("if c { 1 }"), 3);
    assert_eq!(levels("if c { 1 } else { 2 }"), 3);
    assert_eq!(levels("if c { 1 } else if d { 2 }"), 4);
    assert_eq!(levels("for x in xs { 1 }"), 2);
    assert_eq!(levels("for x in xs { for y in ys { 1 } }"), 3);
    assert_eq!(levels("match x { Some(Some(_)) => 1 }"), 4);
    assert_eq!(levels("let x: List<List<Int>> = 1"), 3);
    assert_eq!(levels("let x: Int -> Int -> Int = 1"), 3);
    assert_eq!(levels("let x: List<Int> -> Int = 1"), 3);
    assert_eq!(levels("fn f(x: List<Int>) -> Int {\n [1]\n}"), 3);
    assert_eq!(levels("enum E { A(List<List<Int>>), B }"), 3);
}

// ---- the reproductions of the issue ----

/// `levels` chains of `links` links each, every one in the parenthesised first
/// operand of the next: the generator of the issue.
fn nested_chains(levels: usize, links: usize, atom: &str, link: &str) -> String {
    let mut e = format!("{atom}{}", link.repeat(links));
    for _ in 1..levels {
        e = format!("({e}){}", link.repeat(links));
    }
    e
}

#[test]
fn operator_chains_in_the_first_operand_of_one_another_are_too_deep() {
    for levels in [2, 4, 17, 40] {
        let src = format!(
            "let y = {}\nprint(y)\n",
            nested_chains(levels, 1000, "1", "+1")
        );
        assert_too_deep(&src, &format!("{levels} x 1000 operators"));
    }
}

#[test]
fn call_chains_in_the_callee_of_one_another_are_too_deep() {
    for levels in [2, 4, 17, 40] {
        let src = format!("let y = {}\n", nested_chains(levels, 1000, "f", "()"));
        assert_too_deep(&src, &format!("{levels} x 1000 calls"));
    }
}

#[test]
fn field_chains_in_the_receiver_of_one_another_are_too_deep() {
    for levels in [2, 4, 17, 40] {
        let src = format!("let y = {}\n", nested_chains(levels, 1000, "x", ".f"));
        assert_too_deep(&src, &format!("{levels} x 1000 fields"));
        let src = format!("let y = {}\n", nested_chains(levels, 1000, "x", ".f(1)"));
        assert_too_deep(&src, &format!("{levels} x 1000 method calls"));
    }
}

#[test]
fn chains_of_different_kinds_add_up() {
    // Fields under operators, twice: about 4000 levels in 8 KB.
    let inner = format!("x{}{}", ".f".repeat(1000), "+1".repeat(1000));
    let src = format!(
        "let y = ({inner}){}{}\n",
        ".f".repeat(1000),
        "+1".repeat(1000)
    );
    assert_too_deep(&src, "fields under operators under fields under operators");
    // 600 + 600: neither chain is long, the tree is deep.
    let src = format!("let y = (x{}){}\n", ".f".repeat(600), "+1".repeat(600));
    assert_too_deep(&src, "operators over fields");
    let src = format!("let y = (1{}){}\n", "+1".repeat(600), "()".repeat(600));
    assert_too_deep(&src, "calls over operators");
}

#[test]
fn a_deep_operand_anywhere_in_a_chain_counts() {
    let chain = format!("1{}", "+1".repeat(1000));
    for (src, what) in [
        (
            format!("1 + ({chain}){}", "+1".repeat(1000)),
            "second operand",
        ),
        (
            format!("1 - ({chain}){}", "*2".repeat(1000)),
            "first factor",
        ),
        (
            format!("f({chain}){}", "()".repeat(1000)),
            "argument of the first call",
        ),
        (
            format!("x.f({chain}){}", ".g".repeat(1000)),
            "argument of the first method",
        ),
        (
            format!("-({chain}){}", ".g".repeat(1000)),
            "receiver under a minus",
        ),
        (
            format!("[{chain}]{}", ".g".repeat(1000)),
            "list as a receiver",
        ),
        (
            format!("{{ {chain} }}{}", ".g".repeat(1000)),
            "block as a receiver",
        ),
        (
            format!("(if c {{ {chain} }} else {{ 1 }}){}", "+1".repeat(1000)),
            "branch of an operand",
        ),
        (
            format!("(match c {{ _ => {chain} }}){}", "+1".repeat(1000)),
            "arm of an operand",
        ),
        (
            format!("(|a| {chain}){}", "()".repeat(1000)),
            "body of a called lambda",
        ),
    ] {
        assert_too_deep(&format!("let y = {src}\n"), what);
    }
}

#[test]
fn a_deep_tree_is_not_built_on_the_way_to_an_error() {
    // Each level may take every link the old per-chain count allowed: over
    // 500 000 levels in 1 MB. Dropping such a tree overflows any stack, so it
    // must never exist, not even until the first diagnostic.
    let mut e = format!("{}x", "(".repeat(1000));
    for level in (1..=1000).rev() {
        e.push(')');
        e.push_str(&".f".repeat(1023 - level));
    }
    assert_too_deep(&format!("let y = {e}\n"), "a thousand nested field chains");
}

// ---- the exact bound ----

/// A chain of `outer` links over a chain of `inner` links: `inner + outer + 1`
/// levels with the innermost operand.
fn two_chains(inner: usize, outer: usize, atom: &str, link: &str) -> String {
    format!(
        "let y = ({atom}{}){}\n",
        link.repeat(inner),
        link.repeat(outer)
    )
}

#[test]
fn the_tree_may_be_exactly_as_deep_as_the_bound() {
    for (atom, link) in [("1", "+1"), ("f", "()"), ("x", ".f"), ("x", ".f(1)")] {
        // An argument is one more call to `expr`, which the count of the
        // parser's own recursion has no room for after 1022 links.
        let longest = if link == ".f(1)" { 1021 } else { 1022 };
        for inner in [1, 400, 1000, longest] {
            let outer = MAX_NESTING - 1 - inner;
            let levels = accepted(&two_chains(inner, outer, atom, link), link);
            assert_eq!(levels, MAX_NESTING, "{link} {inner}+{outer}");
            assert_too_deep(&two_chains(inner, outer + 1, atom, link), link);
            assert_too_deep(&two_chains(inner + 1, outer, atom, link), link);
        }
    }
}

#[test]
fn a_chain_is_as_tall_as_its_tallest_operand_plus_its_links() {
    // 500 links over operands 500 levels tall: 1000 levels, not 250 000.
    let operand = format!("({})", nested_chains(1, 499, "1", "*2"));
    let src = format!("let y = {operand}{}\n", format!(" + {operand}").repeat(500));
    assert_eq!(accepted(&src, "tall operands"), 1000);
    // The tall operand is the last one, right under the root: its 1001
    // levels and the root.
    let src = format!(
        "let y = 1{} + ({})\n",
        "+1".repeat(20),
        nested_chains(1, 1000, "1", "*2")
    );
    assert_eq!(accepted(&src, "tall last operand"), 1002);
    // The same for the argument of the last call.
    let src = format!(
        "let y = f{}({})\n",
        "()".repeat(20),
        nested_chains(1, 1000, "1", "+1")
    );
    assert_eq!(accepted(&src, "tall last argument"), 1002);
}

// ---- what was accepted and is not deep stays accepted ----

#[test]
fn a_flat_chain_of_a_thousand_operators_parses() {
    let src = format!("let y = 1{}\n", " + 1".repeat(1000));
    assert_eq!(accepted(&src, "1000 operators"), 1001);
    // The longest chain there ever was room for.
    let src = format!("let y = 1{}\n", " + 1".repeat(1023));
    assert_eq!(accepted(&src, "1023 operators"), MAX_NESTING);
}

#[test]
fn a_thousand_nested_parentheses_parse() {
    let src = format!("let y = {}1{}\n", "(".repeat(1000), ")".repeat(1000));
    assert_eq!(accepted(&src, "1000 parentheses"), 1);
}

#[test]
fn parentheses_do_not_make_a_tree_deeper() {
    // No node for a pair of parentheses, so a chain inside a thousand of them
    // and a chain outside add up to 201 levels only.
    let inner = format!(
        "{}1{}{}",
        "(".repeat(900),
        "+1".repeat(100),
        ")".repeat(900)
    );
    let src = format!("let y = {inner}{}\n", "+1".repeat(100));
    assert_eq!(accepted(&src, "chains across parentheses"), 201);
    let src = format!("let y = {}1+1{}+1\n", "(".repeat(1022), ")".repeat(1022));
    assert_eq!(accepted(&src, "a sum at the bottom of the parentheses"), 3);
}

#[test]
fn a_chain_of_a_thousand_small_terms_parses() {
    let src = format!("let y = f(a){}\n", " + f(b)".repeat(999));
    assert_eq!(accepted(&src, "1000 calls added"), 1001);
    let src = format!(
        "let y = g(a, [1], (2, 3)){}\n",
        " + g(b, [1], (2, 3))".repeat(999)
    );
    assert_eq!(
        accepted(&src, "1000 calls with small arguments added"),
        1002
    );
    let src = format!("let y = a.x * 2{}\n", " + a.x * 2".repeat(999));
    assert_eq!(accepted(&src, "1000 products added"), 1002);
}

#[test]
fn a_method_chain_of_a_thousand_links_parses() {
    // The first link is the deepest, 1000 levels down; what counts on top of
    // it is its own argument, not the arguments of all the links.
    let src = format!("let y = xs{}\n", ".map(|x| x + 1)".repeat(1000));
    assert_eq!(accepted(&src, "1000 methods with lambdas"), 1003);
    let src = format!("let y = xs{}\n", ".get(i + 1, [a])".repeat(1000));
    assert_eq!(accepted(&src, "1000 methods with two arguments"), 1002);
    let src = format!("let y = f{}\n", "(a, b.c)".repeat(1000));
    assert_eq!(accepted(&src, "1000 calls"), 1002);
}

// ---- type expressions ----

#[test]
fn an_arrow_after_a_generic_type_counts() {
    // `A<T> -> Int` puts `A<T>` under the arrow after `T` was parsed, so each
    // round adds two levels.
    let ty = |n: usize| format!("{}Int{}", "A<".repeat(n), " -> Int>".repeat(n));
    let src = |n: usize| format!("fn f(x: {}) -> Int {{\n 1\n}}\n", ty(n));
    assert_eq!(accepted(&src(10), "10 rounds"), 21);
    assert_eq!(accepted(&src(511), "511 rounds"), 1023);
    assert_too_deep(&src(512), "512 rounds");
    assert_too_deep(&src(1022), "1022 rounds");
    let src = format!("let x: {}List<Int> = 1\n", "List<Int> -> ".repeat(1023));
    assert_too_deep(&src, "generic parameters of 1023 arrows");
    let src = format!("let x: {}List<Int> = 1\n", "List<Int> -> ".repeat(1022));
    assert_eq!(
        accepted(&src, "generic parameters of 1022 arrows"),
        MAX_NESTING
    );
}

// ---- generated programs ----

/// SplitMix64: a fixed stream, so a failure names a program that fails again.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn between(&mut self, low: usize, high: usize) -> usize {
        low + self.below(high - low + 1)
    }
}

const TYPE_SHAPES: usize = 7;

/// A type that repeats one way of nesting `n` times around `inner`.
fn wrap_type(shape: usize, n: usize, inner: &str) -> String {
    let rep = |s: &str| s.repeat(n);
    match shape {
        0 => format!("{}{inner}{}", rep("List<"), rep(">")),
        1 => format!("{}{inner}", rep("Int -> ")),
        // The arrow is added above a type that is already built.
        2 => format!("{}{inner}{}", rep("A<"), rep(" -> Int>")),
        3 => format!("{}{inner}{}", rep("(Int, "), rep(")")),
        4 => format!("{}{inner}{}", rep("("), rep(") -> Int")),
        5 => format!("{}{inner}{}", rep("("), rep(")")),
        _ => format!("{}{inner}", rep("List<Int> -> ")),
    }
}

const PATTERN_SHAPES: usize = 4;

fn wrap_pattern(shape: usize, n: usize, inner: &str) -> String {
    let rep = |s: &str| s.repeat(n);
    match shape {
        0 => format!("{}{inner}{}", rep("Some("), rep(")")),
        1 => format!("{}{inner}{}", rep("(_, "), rep(")")),
        2 => format!("{}{inner}{}", rep("("), rep(")")),
        _ => format!("{}{inner}{}", rep("Pair(1, "), rep(")")),
    }
}

const EXPR_SHAPES: usize = 36;

/// Whether a shape of `wrap_expr` has a place for a type or for a pattern.
fn takes_type_and_pattern(shape: usize) -> (bool, bool) {
    match shape {
        16 => (true, false),
        19 => (true, true),
        21 | 33 => (false, true),
        _ => (false, false),
    }
}

/// An expression that repeats one way of nesting `n` times around `inner`.
/// `ty` and `pat` go where the shape has a place for one.
fn wrap_expr(shape: usize, n: usize, inner: &str, ty: &str, pat: &str) -> String {
    let rep = |s: &str| s.repeat(n);
    match shape {
        // Chains above a finished first operand: the hole of the issue.
        0 => format!("({inner}){}", rep(" + 1")),
        1 => format!("({inner}){}", rep("()")),
        2 => format!("({inner}){}", rep(".f")),
        3 => format!("({inner}){}", rep(".f(1)")),
        4 => format!("({inner}){}{}", rep(".f"), rep(" * 2")),
        // The deep operand elsewhere in a chain.
        5 => format!("1 + ({inner}){}", rep(" + 1")),
        6 => format!("1 - ({inner}){}", rep(" * 2")),
        7 => format!("f({inner}){}", rep("(1)")),
        8 => format!("x.f({inner}){}", rep(".g")),
        9 => format!("f{}({inner})", rep("(1)")),
        10 => format!("1{} + ({inner})", rep(" + 1")),
        11 => format!("1{} == ({inner}){}", rep(" + 1"), rep(" * 2")),
        // Nesting that goes through `expr` again.
        12 => format!("{}{inner}{}", rep("("), rep(")")),
        13 => format!("{}({inner})", rep("-")),
        14 => format!("{}({inner})", rep("!")),
        15 => format!("({}{inner})", rep("|a| ")),
        16 => format!("(|a: {ty}, b| {}{inner})", rep("|a| ")),
        17 => format!("{}{inner}{}", rep("{ "), rep(" }")),
        18 => format!("{}{inner}{}", rep("{ let a = "), rep("\n a }")),
        19 => format!(
            "{{ let {pat}: {ty} = {}{inner}{}\n a }}",
            rep("{ let a = "),
            rep("\n a }")
        ),
        20 => format!("{}{inner}{}", rep("match 1 { _ => "), rep(" }")),
        21 => format!(
            "match 1 {{ 0 => 1, {pat} => {}{inner}{} }}",
            rep("match 1 { _ => "),
            rep(" }")
        ),
        22 => format!("{}({inner}){}", rep("match "), rep(" { _ => 1 }")),
        23 => format!("{}{inner}{}", rep("if c { "), rep(" } else { 1 }")),
        24 => format!("{}{inner}{}", rep("if c { 1 } else { "), rep(" }")),
        25 => format!("{}({inner}){}", rep("if "), rep(" { 1 }")),
        26 => format!("if c {{ 1 }}{} else {{ {inner} }}", rep(" else if c { 1 }")),
        27 => format!("if c {{ {inner} }}{}", rep(" else if c { 1 }")),
        28 => format!("{}{inner}{}", rep("["), rep("]")),
        29 => format!("{}{inner}{}", rep("(1, "), rep(")")),
        30 => format!("{}{inner}{}", rep("R { a: "), rep(" }")),
        31 => format!("{}{inner}{}", rep("R { ..("), rep(") }")),
        32 => format!("{{ {}{inner}{} }}", rep("for x in xs { "), rep(" }")),
        33 => format!(
            "{{ {}for {pat} in ({inner}) {{ 1 }}{} }}",
            rep("for x in xs { "),
            rep(" }")
        ),
        34 => format!("{}{inner}{}", rep("f("), rep(")")),
        _ => format!("{}{inner}{}", rep("g(1, a: "), rep(")")),
    }
}

/// How the sizes of the pieces of one generated program are chosen.
#[derive(Clone, Copy, PartialEq)]
enum Sizes {
    /// Every piece is small: the program is far from any bound.
    Small,
    /// The pieces add up to about the bound.
    AtTheBound,
    /// Some pieces are as long as a whole chain may be.
    Large,
}

/// Builds program text out of nested shapes.
struct Generator {
    rng: Rng,
    sizes: Sizes,
    /// More than the text built so far can use of either count, the parser's
    /// recursion or the height of the tree: twice every repetition and a
    /// little for the shape itself.
    cost: usize,
}

impl Generator {
    fn new(seed: u64, sizes: Sizes) -> Generator {
        Generator {
            rng: Rng(seed),
            sizes,
            cost: 0,
        }
    }

    fn spend(&mut self, n: usize) -> usize {
        self.cost += 2 * n + 4;
        n
    }

    /// How many times each of `parts` nested shapes repeats.
    fn repetitions(&mut self, parts: usize) -> Vec<usize> {
        let rng = &mut self.rng;
        let list: Vec<usize> = match self.sizes {
            Sizes::Small => (0..parts).map(|_| rng.between(1, 20)).collect(),
            Sizes::AtTheBound => {
                // Random cuts of a total that is about the bound.
                let total = rng.between(MAX_NESTING - 80, MAX_NESTING + 40);
                let mut cuts: Vec<usize> = (1..parts).map(|_| rng.below(total + 1)).collect();
                cuts.extend([0, total]);
                cuts.sort_unstable();
                cuts.windows(2).map(|w| w[1] - w[0]).collect()
            }
            Sizes::Large => (0..parts)
                .map(|_| match rng.below(3) {
                    0 => rng.between(1, 5),
                    1 => rng.between(300, 700),
                    _ => rng.between(990, 1030),
                })
                .collect(),
        };
        list.into_iter().map(|n| self.spend(n)).collect()
    }

    /// The same for a type or a pattern inside an expression: mostly small,
    /// now and then the tallest thing in it.
    fn repetitions_aside(&mut self) -> Vec<usize> {
        let n = match self.sizes {
            Sizes::Small => self.rng.between(0, 20),
            _ if self.rng.below(8) == 0 => self.rng.between(100, 600),
            _ => self.rng.between(0, 3),
        };
        vec![self.spend(n)]
    }

    fn ty(&mut self, repetitions: Vec<usize>) -> String {
        let mut t = ["Int", "T", "()", "List<Int>"][self.rng.below(4)].to_owned();
        for n in repetitions {
            t = wrap_type(self.rng.below(TYPE_SHAPES), n, &t);
        }
        t
    }

    fn pattern(&mut self, repetitions: Vec<usize>) -> String {
        let mut p = ["a", "_", "1", "None", "()"][self.rng.below(5)].to_owned();
        for n in repetitions {
            p = wrap_pattern(self.rng.below(PATTERN_SHAPES), n, &p);
        }
        p
    }

    fn expr(&mut self, repetitions: Vec<usize>) -> String {
        let mut e = ["1", "x", "f(a, 2)", "[1, 2]", "{ 1 }", "()"][self.rng.below(6)].to_owned();
        for n in repetitions {
            let shape = self.rng.below(EXPR_SHAPES);
            let (has_type, has_pattern) = takes_type_and_pattern(shape);
            let (mut ty, mut pat) = (String::new(), String::new());
            if has_type {
                let aside = self.repetitions_aside();
                ty = self.ty(aside);
            }
            if has_pattern {
                let aside = self.repetitions_aside();
                pat = self.pattern(aside);
            }
            e = wrap_expr(shape, n, &e, &ty, &pat);
        }
        e
    }

    fn item(&mut self) -> String {
        let parts = self.rng.between(1, 5);
        let repetitions = self.repetitions(parts);
        match self.rng.below(10) {
            0 => format!("{}\n", self.expr(repetitions)),
            1 => format!(
                "fn f(x: Int) -> Int {{\n let b = 1\n {}\n}}\n",
                self.expr(repetitions)
            ),
            2 => format!("fn f(x: {}) -> Int {{\n 1\n}}\n", self.ty(repetitions)),
            3 => format!("fn f(x: Int) -> {} {{\n 1\n}}\n", self.ty(repetitions)),
            4 => format!("enum E {{ A(Int, {}), B }}\n", self.ty(repetitions)),
            5 => format!("record R {{ a: Int, b: {} }}\n", self.ty(repetitions)),
            6 => format!("let {} = 1\n", self.pattern(repetitions)),
            7 => format!("let y: {} = 1\n", self.ty(repetitions)),
            8 => format!("for a in xs {{\n {}\n}}\n", self.expr(repetitions)),
            _ => format!("let y = {}\n", self.expr(repetitions)),
        }
    }

    /// One or two items. One program in eight is then damaged: what the
    /// parser returns for it is a part of a tree, under the same bound.
    fn program(&mut self) -> Generated {
        self.cost = 0;
        let mut src = self.item();
        if self.rng.below(2) == 0 {
            src.push_str(&self.item());
        }
        let broken = self.rng.below(8) == 0;
        if broken {
            let at = self.rng.below(src.len() + 1);
            let junk = [")", "}", " let ", "\n", " = ", "]", " ) + ("][self.rng.below(7)];
            src.insert_str(at, junk);
        }
        Generated {
            src,
            cost: self.cost,
            broken,
        }
    }
}

struct Generated {
    src: String,
    cost: usize,
    /// The text was damaged on purpose after it was generated.
    broken: bool,
}

/// What a batch of generated programs showed.
#[derive(Debug, Default)]
struct Seen {
    accepted: usize,
    rejected: usize,
    deepest_accepted: usize,
    most_nodes: usize,
}

fn check_generated(seed: u64, count: usize, sizes: Sizes) -> Seen {
    let mut generator = Generator::new(seed, sizes);
    let mut seen = Seen::default();
    for i in 0..count {
        let g = generator.program();
        let (codes, depth) = outcome(&g.src);
        let show = || {
            let head: String = g.src.chars().take(300).collect();
            format!("program {i} of seed {seed} ({} bytes): {head}", g.src.len())
        };
        // Whatever the parser returns, with or without diagnostics.
        assert!(
            depth.levels <= MAX_NESTING,
            "{depth:?}, {codes:?}: {}",
            show()
        );
        // A level is at most a block expression, its block and a statement.
        assert!(
            depth.nodes <= 3 * MAX_NESTING,
            "{depth:?}, {codes:?}: {}",
            show()
        );
        let too_deep = codes.iter().filter(|c| **c == "P0012").count();
        assert!(too_deep <= 1, "{codes:?}: {}", show());
        if !g.broken && g.cost <= MAX_NESTING - 100 {
            assert!(
                codes.is_empty(),
                "comfortably small, yet {codes:?}: {}",
                show()
            );
        }
        if codes.is_empty() {
            seen.accepted += 1;
            seen.deepest_accepted = seen.deepest_accepted.max(depth.levels);
            seen.most_nodes = seen.most_nodes.max(depth.nodes);
        } else {
            seen.rejected += 1;
        }
    }
    println!("seed {seed}: {seen:?}");
    seen
}

#[test]
fn small_generated_programs_parse() {
    let seen = check_generated(1, 1500, Sizes::Small);
    // Only the damaged ones may fail, and damage does not always break.
    assert!(seen.accepted >= 1200, "{seen:?}");
    assert!(seen.rejected >= 50, "{seen:?}");
}

#[test]
fn generated_programs_at_the_bound_are_no_deeper_than_the_bound() {
    let seen = check_generated(2, 1500, Sizes::AtTheBound);
    // The batch is worth something only if it has both outcomes and reaches
    // the bound itself.
    assert!(seen.accepted >= 200, "{seen:?}");
    assert!(seen.rejected >= 200, "{seen:?}");
    assert_eq!(seen.deepest_accepted, MAX_NESTING, "{seen:?}");
}

#[test]
fn large_generated_programs_are_no_deeper_than_the_bound() {
    let seen = check_generated(3, 600, Sizes::Large);
    assert!(seen.accepted >= 30, "{seen:?}");
    assert!(seen.rejected >= 200, "{seen:?}");
}

/// Ways to put an operand under a chain, and the levels each adds to it.
const UNDER_A_CHAIN: [(&str, &str, usize); 12] = [
    ("(", ")", 0),
    ("1 + (", ")", 1),
    ("f(", ")", 1),
    ("x.g(1, ", ")", 1),
    ("[", "]", 1),
    ("{ ", " }", 1),
    ("(|a| ", ")", 1),
    ("(-(", "))", 1),
    ("(1, ", ")", 1),
    ("(R { a: ", " })", 1),
    ("(match c { _ => ", " })", 1),
    ("(if c { ", " } else { 1 })", 2),
];

#[test]
fn the_bound_is_exact_over_a_generated_operand() {
    // The operand is small for the parser's recursion and has every kind of
    // node in it; the links above it then decide, one level each. The bound
    // falls on the same link whatever the operand is made of only if every
    // node in it was counted once.
    let mut generator = Generator::new(4, Sizes::Small);
    for i in 0..400 {
        let parts = generator.rng.between(1, 5);
        let repetitions = generator.repetitions(parts);
        let operand = generator.expr(repetitions);
        let own = accepted(&format!("let y = {operand}\n"), &operand);
        let (before, after, added) = UNDER_A_CHAIN[generator.rng.below(UNDER_A_CHAIN.len())];
        let link = [" + 1", "()", ".f", " * 2"][generator.rng.below(4)];
        let room = MAX_NESTING - own - added;
        let src =
            |links: usize| format!("let y = {before}{operand}{after}{}\n", link.repeat(links));
        let what =
            format!("operand {i}, {own} levels, in `{before}{after}` under `{link}`: {operand}");
        assert_eq!(accepted(&src(room), &what), MAX_NESTING, "{what}");
        assert_too_deep(&src(room + 1), &what);
    }
}
