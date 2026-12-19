//! Limits of the type checker (issues #13, #23). Every program here used to
//! exhaust the stack, the memory or the time of `check`; now it ends with a
//! diagnostic (P0207, P0208, P0404) or checks quickly. Next to each new limit
//! stand the programs that must stay accepted.

mod common;

use std::time::{Duration, Instant};

use common::{diags, hir};
use probrel_syntax::parse;
use probrel_types::hir_print::program_to_sexpr;
use probrel_types::ty::{Ty, TyNames, TyPrinter};
use probrel_types::unify::{Unifier, UnifyError};
use probrel_types::{CheckResult, check, limits};

/// The documented values; a change of either is a change of the language.
const TYPE_DEPTH: usize = 2048;
const SUBPATTERNS: usize = 4096;
const TYPE_SIZE: usize = 16384;

fn checked(src: &str) -> CheckResult {
    let parsed = parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse: {:#?}",
        &parsed.diagnostics[..parsed.diagnostics.len().min(3)]
    );
    check(&parsed.program)
}

/// `CODE @start..end` of every diagnostic: pins a report whose message would
/// be too long to read.
fn codes(src: &str) -> Vec<String> {
    let r = checked(src);
    let failed = r.diagnostics.iter().any(|d| d.is_error());
    assert_eq!(r.hir.is_none(), failed, "HIR exists exactly without errors");
    r.diagnostics
        .iter()
        .map(|d| format!("{} @{}..{}", d.code, d.span.start, d.span.end))
        .collect()
}

fn accepted(src: &str) {
    assert_eq!(codes(src), Vec::<String>::new());
}

/// Fails if `f` takes longer than `limit`. The limits below are an order of
/// magnitude above what the fixed checker needs in a debug build; the unfixed
/// one needed minutes or more.
fn within<R>(limit: Duration, f: impl FnOnce() -> R) -> R {
    let start = Instant::now();
    let out = f();
    let took = start.elapsed();
    assert!(took < limit, "took {took:?}, limit {limit:?}");
    out
}

fn on_a_stack_of<R: Send>(bytes: usize, f: impl FnOnce() -> R + Send) -> R {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(bytes)
            .spawn_scoped(scope, f)
            .expect("spawn")
            .join()
            .expect("no panic")
    })
}

fn tuple(n: usize, elem: &str) -> String {
    format!("({})", vec![elem; n].join(", "))
}

#[test]
fn the_limits_have_their_documented_values() {
    assert_eq!(limits::MAX_TYPE_DEPTH, TYPE_DEPTH);
    assert_eq!(limits::MAX_SUBPATTERNS, SUBPATTERNS);
    assert_eq!(limits::MAX_TYPE_SIZE, TYPE_SIZE);
}

// ---- 1. Patterns: P0404 ----

/// The reproduction of the issue: 13 000 elements overflowed the stack in a
/// debug build, 36 000 in a release one. The type of a tuple of 36 000
/// elements is itself past the size bound (issue #23).
#[test]
fn a_match_on_a_very_wide_tuple_is_rejected_instead_of_overflowing() {
    let src = |n| {
        format!(
            "let t = {}\nlet r = match t {{\n    {} => 1\n}}\nprint(r)\n",
            tuple(n, "0"),
            tuple(n, "_")
        )
    };
    let wide = src(13_000);
    let pat_start = wide.find("    (").unwrap() + 4;
    let pat_end = wide.find(" => 1").unwrap();
    assert_eq!(codes(&wide), [format!("P0404 @{pat_start}..{pat_end}")]);
    assert_eq!(codes(&src(36_000)), ["P0208 @4..5"]);
}

/// 6 000 elements took 0.9 GB: every level kept a copy of the rest of the row.
#[test]
fn a_very_wide_let_pattern_is_rejected() {
    let src = format!("let {} = {}\n", tuple(6_000, "_"), tuple(6_000, "0"));
    let pat_end = src.find(" = ").unwrap();
    assert_eq!(codes(&src), [format!("P0404 @4..{pat_end}")]);
}

#[test]
fn p0404_names_the_bound() {
    let src = format!(
        "let {} = {}\n",
        tuple(SUBPATTERNS + 1, "_"),
        tuple(SUBPATTERNS + 1, "0")
    );
    let pat_end = src.find(" = ").unwrap();
    assert_eq!(
        diags(&src),
        format!("P0404 слишком большой образец (больше {SUBPATTERNS} подобразцов) @4..{pat_end}")
    );
}

/// The bound counts the sub-patterns of one pattern: `SUBPATTERNS` of them
/// are accepted, one more is not. `let`, `for` and `match` share it.
#[test]
fn the_pattern_bound_is_exact() {
    let at = (tuple(SUBPATTERNS, "_"), tuple(SUBPATTERNS, "0"));
    let past = (tuple(SUBPATTERNS + 1, "_"), tuple(SUBPATTERNS + 1, "0"));

    accepted(&format!("let {} = {}\n", at.0, at.1));
    let src = format!("let {} = {}\n", past.0, past.1);
    assert_eq!(codes(&src), [format!("P0404 @4..{}", 4 + past.0.len())]);

    accepted(&format!("for {} in [{}] {{\n}}\n", at.0, at.1));
    let src = format!("for {} in [{}] {{\n}}\n", past.0, past.1);
    assert_eq!(codes(&src), [format!("P0404 @4..{}", 4 + past.0.len())]);

    accepted(&format!(
        "let r = match {} {{\n    {} => 1\n}}\n",
        at.1, at.0
    ));
    let src = format!("let r = match {} {{\n    {} => 1\n}}\n", past.1, past.0);
    let pat_start = src.find("    (").unwrap() + 4;
    assert_eq!(
        codes(&src),
        [format!("P0404 @{pat_start}..{}", pat_start + past.0.len())]
    );
}

/// Nested sub-patterns count like neighbours: the bound is on the size of a
/// pattern, not on the width of one tuple.
#[test]
fn nested_subpatterns_count_too() {
    // A tuple of pairs: one sub-pattern per pair and two per pair inside it.
    let pairs = SUBPATTERNS / 3;
    let at = (tuple(pairs, "(_, _)"), tuple(pairs, "(0, 0)"));
    assert_eq!(3 * pairs + 1, SUBPATTERNS);
    accepted(&format!(
        "let ({}, _) = ({}, 0)\n",
        &at.0[1..at.0.len() - 1],
        &at.1[1..at.1.len() - 1]
    ));
    let src = format!(
        "let ({}, _, _) = ({}, 0, 0)\n",
        &at.0[1..at.0.len() - 1],
        &at.1[1..at.1.len() - 1]
    );
    assert_eq!(codes(&src).len(), 1);
    assert!(codes(&src)[0].starts_with("P0404 @4.."));
}

/// The check that a `match` covers everything walks the arms together, and
/// can need more columns than any single arm: here two arms, 2 051
/// sub-patterns each, meet in one row. That report is on the `match`.
#[test]
fn arms_that_are_too_large_only_together_are_reported_on_the_match() {
    let half = SUBPATTERNS / 2 + 1;
    let fields = vec!["Int"; half].join(", ");
    let binds = vec!["_"; half].join(", ");
    let zeros = vec!["0"; half].join(", ");
    let src = format!(
        "enum A {{ MkA({fields}), Other }}\nenum B {{ MkB({fields}) }}\nlet r = match (MkA({zeros}), MkB({zeros})) {{\n    (MkA({binds}), _) => 1\n    (_, MkB({binds})) => 2\n    (Other, _) => 3\n}}\n"
    );
    let start = src.find("match").unwrap();
    let third = src.find("(Other, _)").unwrap();
    assert_eq!(
        codes(&src),
        [
            // The third arm adds nothing to the second, which is beside the point here.
            format!("P0402 @{third}..{}", third + 10),
            format!("P0404 @{start}..{}", src.len() - 1)
        ]
    );
}

/// The bound is on the size of one pattern, not on the number of arms.
#[test]
fn a_match_with_5000_simple_arms_stays_accepted() {
    let arms: String = (0..5_000).map(|i| format!("    {i} => {i}\n")).collect();
    let src = format!("fn f(n: Int) -> Int {{\n    match n {{\n{arms}        _ => 0\n    }}\n}}\n");
    within(Duration::from_secs(20), || accepted(&src));

    let variants: Vec<String> = (0..5_000).map(|i| format!("V{i}")).collect();
    let arms: String = variants
        .iter()
        .map(|v| format!("        {v} => 1\n"))
        .collect();
    let src = format!(
        "enum E {{ {} }}\nfn f(e: E) -> Int {{\n    match e {{\n{arms}    }}\n}}\n",
        variants.join(", ")
    );
    within(Duration::from_secs(20), || accepted(&src));
}

#[test]
fn a_match_on_a_tuple_of_a_few_hundred_elements_stays_accepted() {
    let n = 300;
    let mut arms = String::new();
    for i in (0..n).step_by(15) {
        let mut elems = vec!["_"; n];
        elems[i] = "true";
        arms += &format!("        ({}) => {i}\n", elems.join(", "));
    }
    let params = vec!["Bool"; n].join(", ");
    let src = format!(
        "fn f(t: ({params})) -> Int {{\n    match t {{\n{arms}        _ => 0\n    }}\n}}\n"
    );
    within(Duration::from_secs(20), || accepted(&src));
}

/// The witness of a wide pattern is still spelled out in column order.
#[test]
fn a_wide_refutable_pattern_still_gets_its_witness() {
    let n = 300;
    let mut elems = vec!["_"; n];
    elems[117] = "true";
    let mut witness = vec!["_"; n];
    witness[117] = "false";
    let params = vec!["Bool"; n].join(", ");
    let src = format!(
        "fn f(t: ({params})) -> Int {{\n    let ({}) = t\n    0\n}}\n",
        elems.join(", ")
    );
    let start = src.find("let (").unwrap() + 4;
    assert_eq!(
        diags(&src),
        format!(
            "P0403 образец в `let` может не совпасть: например, `({})` @{start}..{}",
            witness.join(", "),
            start + 2 + elems.join(", ").len()
        )
    );
}

/// A pattern that is too large hides nothing else: the other statements are
/// still checked, and the oversized `match` is reported once.
#[test]
fn p0404_is_reported_once_per_statement_and_does_not_stop_the_check() {
    let wide = tuple(SUBPATTERNS + 1, "_");
    let zeros = tuple(SUBPATTERNS + 1, "0");
    let src = format!(
        "let a = match {zeros} {{\n    {wide} => 1\n    {wide} => 2\n}}\nlet b = match true {{\n    true => 1\n}}\n"
    );
    let found = codes(&src);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].starts_with("P0404 @"), "{found:?}");
    assert!(found[1].starts_with("P0401 @"), "{found:?}");
}

// ---- 2. Types: P0207 ----

/// `fn w<T>(x: T) -> List<…<T>…>` with `levels` lists: each call adds
/// `levels` to the depth of a type without any nesting in the source.
fn wrapper(levels: usize) -> String {
    format!(
        "fn w<T>(x: T) -> {}T{} {{\n    w(x)\n}}\n",
        "List<".repeat(levels),
        ">".repeat(levels)
    )
}

/// The reproduction of the issue: every line doubles the depth of the type.
fn doubling_chain(lines: usize) -> String {
    let mut src = "let w0 = |x| [x]\n".to_owned();
    for i in 1..=lines {
        src += &format!("let w{i} = |x| w{}(w{}(x))\n", i - 1, i - 1);
    }
    src + &format!("let v = w{lines}(1)\n")
}

/// `w11` would map `'a` to a list 2048 levels deep: a function type of depth
/// 2049. Twelve lines took 3.4 s and 546 MB, each further line four times that.
#[test]
fn a_type_that_doubles_on_every_line_is_rejected() {
    let src = doubling_chain(12);
    let at = src.find("w11 =").unwrap();
    within(Duration::from_secs(20), || {
        assert_eq!(
            diags(&src),
            format!(
                "P0207 слишком глубокий тип (больше {TYPE_DEPTH} уровней вложенности) @{at}..{}",
                at + 3
            )
        );
    });
    for lines in [13, 40, 200] {
        let src = doubling_chain(lines);
        within(Duration::from_secs(20), || {
            assert_eq!(codes(&src), [format!("P0207 @{at}..{}", at + 3)]);
        });
    }
}

/// A list `levels` deep around `w(w(1))`, whose own type is 2000 deep.
fn lists_around_2000(levels: usize) -> String {
    format!(
        "{}let v = {}w(w(1)){}\n",
        wrapper(1000),
        "[".repeat(levels),
        "]".repeat(levels)
    )
}

/// Depth counts the type constructors on the longest path: `Int` is 0,
/// `List<Int>` is 1. 2048 is accepted, 2049 is not.
#[test]
fn the_type_depth_bound_is_exact() {
    let at_bound = lists_around_2000(TYPE_DEPTH - 2000);
    within(Duration::from_secs(20), || accepted(&at_bound));

    let past = lists_around_2000(TYPE_DEPTH - 2000 + 1);
    let v = past.find("let v = ").unwrap() + 4;
    within(Duration::from_secs(20), || {
        assert_eq!(codes(&past), [format!("P0207 @{v}..{}", v + 1)]);
    });
}

/// P0012 stops nesting at 1024 levels, so syntax alone gives a type about
/// 1030 deep; such a program was legal and stays legal.
#[test]
fn a_type_1030_levels_deep_stays_accepted() {
    let src = format!(
        "fn deep(x: Int) -> {}Int{} {{\n    deep(x)\n}}\nlet v = {}deep(1){}\n",
        "List<".repeat(1000),
        ">".repeat(1000),
        "[".repeat(30),
        "]".repeat(30)
    );
    let r = within(Duration::from_secs(20), || checked(&src));
    assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
    let hir = r.hir.expect("no errors, so HIR exists");
    let v = hir.locals.iter().find(|l| l.name == "v").expect("local v");
    assert_eq!(depth(&v.scheme.ty), 1030);
}

/// Depth as the checker counts it, without recursion.
fn depth(ty: &Ty) -> usize {
    let mut deepest = 0;
    let mut todo = vec![(ty, 0)];
    while let Some((t, d)) = todo.pop() {
        deepest = deepest.max(d);
        match t {
            Ty::Tuple(elems) => todo.extend(elems.iter().map(|e| (e, d + 1))),
            Ty::List(e) | Ty::Option(e) | Ty::Dist(e) | Ty::Model(e) => todo.push((e, d + 1)),
            Ty::Fn(params, ret) => {
                todo.extend(params.iter().map(|p| (p, d + 1)));
                todo.push((ret, d + 1));
            }
            _ => {}
        }
    }
    deepest
}

/// What two declarations at the nesting limit give together: a declared type
/// about 1000 deep inside an expression about 1000 deep. Still under the bound.
#[test]
fn a_deep_annotation_inside_a_deep_expression_stays_accepted() {
    let src = format!(
        "fn deep(x: Int) -> {}Int{} {{\n    deep(x)\n}}\nlet v = {}deep(1){}\n",
        "List<".repeat(1000),
        ">".repeat(1000),
        "[".repeat(1000),
        "]".repeat(1000)
    );
    let r = within(Duration::from_secs(30), || checked(&src));
    assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
    let hir = r.hir.expect("no errors, so HIR exists");
    let v = hir.locals.iter().find(|l| l.name == "v").expect("local v");
    assert_eq!(depth(&v.scheme.ty), 2000);
}

/// A type at the bound goes through every later stage of the checker's
/// output: it is printed, cloned, compared and dropped on a thread with the
/// default stack of a Rust thread, 2 MiB, in the build the tests run in.
/// These walks recurse once per level; the facade runs them on the
/// compiler's 16 MiB stack.
#[test]
fn a_type_at_the_bound_is_printed_and_dropped_on_an_ordinary_thread() {
    let r = checked(&lists_around_2000(TYPE_DEPTH - 2000));
    let hir = r.hir.expect("no errors, so HIR exists");
    let v = hir.locals.iter().find(|l| l.name == "v").expect("local v");
    assert_eq!(depth(&v.scheme.ty), TYPE_DEPTH);
    let printed = program_to_sexpr(&hir);
    assert!(printed.contains(&"List<".repeat(TYPE_DEPTH)));
    on_a_stack_of(2 * 1024 * 1024, move || {
        let copy = v_type(&hir).clone();
        assert!(copy == *v_type(&hir));
        drop(hir);
        drop(copy);
    });
}

fn v_type(hir: &probrel_types::hir::Program) -> &Ty {
    &hir.locals
        .iter()
        .find(|l| l.name == "v")
        .expect("local v")
        .scheme
        .ty
}

/// `|x0, …, xn| { x0 == [x1]  x1 == [x2]  … }`: no statement builds a deep
/// type, but `x0` ends up `n` lists deep through the chain of variables.
fn variable_chain(n: usize, last: &str) -> String {
    let params: Vec<String> = (0..=n).map(|i| format!("x{i}")).collect();
    let mut body = String::new();
    for i in 0..n {
        body += &format!("    x{i} == [x{}]\n", i + 1);
    }
    format!("let f = |{}| {{\n{body}{last}}}\n", params.join(", "))
}

/// 50 000 variables overflowed the stack in a debug build, and 2 000 took
/// about a minute: every walk copied the rest of the type at every level.
#[test]
fn a_type_deep_through_a_chain_of_variables_is_rejected() {
    for n in [3_000, 50_000] {
        let src = variable_chain(n, "    true\n");
        within(Duration::from_secs(20), || {
            assert_eq!(codes(&src), ["P0207 @4..5"]);
        });
    }
}

/// The same chain met by each walk of the unifier first: the type printer
/// (a mismatch to report), `unify` itself, and the occurs check.
#[test]
fn every_walk_over_a_type_stops_at_the_bound() {
    for last in ["    x0 == 1\n", "    [x0] == [x0]\n", "    [] == [x0]\n"] {
        let src = variable_chain(3_000, last);
        let at = src.find(last.trim()).unwrap();
        let found = within(Duration::from_secs(20), || codes(&src));
        assert_eq!(found.len(), 1, "{last:?}: {found:?}");
        assert!(found[0].starts_with("P0207 @"), "{last:?}: {found:?}");
        let start: usize = found[0]["P0207 @".len()..]
            .split("..")
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert!(
            start >= at,
            "{last:?}: reported at {start}, statement at {at}"
        );
    }
}

/// A shorter chain is an ordinary program. The type of `f` holds `x0` to `xn`,
/// each a list one level shallower than the one before: (n + 1)(n + 2)/2 + 2
/// nodes, 11 478 for 150, within the size bound too.
#[test]
fn a_short_chain_of_variables_stays_accepted() {
    let src = variable_chain(150, "    true\n");
    within(Duration::from_secs(30), || accepted(&src));
}

/// A type deeper than the bound can still be put together from a legal one
/// by ordinary nesting; it is cut when the program is finished, and nothing
/// overflows on the way.
#[test]
fn a_legal_type_nested_past_the_bound_is_rejected() {
    let nest = 1_000;
    let base = lists_around_2000(TYPE_DEPTH - 2000);
    let stmt = format!("{}v{}\n", "[".repeat(nest), "]".repeat(nest));
    let src = format!("{base}{stmt}");
    let at = base.len();
    within(Duration::from_secs(30), || {
        assert_eq!(codes(&src), [format!("P0207 @{at}..{}", src.len() - 1)]);
    });
    let src = format!("{base}let u = {stmt}");
    within(Duration::from_secs(30), || {
        assert_eq!(codes(&src), [format!("P0207 @{}..{}", at + 4, at + 5)]);
    });
}

/// One oversized type is one report; names bound by the failed statement do
/// not cascade.
#[test]
fn p0207_does_not_cascade() {
    let src = format!(
        "{}let u = v\nlet n = match u {{\n    _ => 1\n}}\nprint(v)\n",
        lists_around_2000(TYPE_DEPTH - 2000 + 1)
    );
    let found = codes(&src);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("P0207 @"), "{found:?}");
}

/// The unifier's own API at the bound, on half of the compiler's 16 MiB
/// stack: every walk over a type that is 2048 levels deep, in the build the
/// tests run in.
#[test]
fn the_unifier_walks_a_type_at_the_bound_on_half_of_the_compiler_stack() {
    on_a_stack_of(8 * 1024 * 1024, || {
        let mut u = Unifier::new();
        let lists = |mut t: Ty, n: usize| {
            for _ in 0..n {
                t = Ty::list(t);
            }
            t
        };
        // Two halves joined through a variable, so that walks cross a link.
        let a = u.fresh(1, false);
        let b = u.fresh(1, false);
        let upper = lists(a.clone(), TYPE_DEPTH / 2);
        u.unify(&a, &lists(b.clone(), TYPE_DEPTH / 2)).unwrap();
        // unify + the occurs check, both sides at the bound.
        let c = u.fresh(1, false);
        u.unify(&c, &upper).unwrap();
        u.unify(&upper, &c).unwrap();
        u.unify(
            &lists(c.clone(), 0),
            &lists(lists(b.clone(), TYPE_DEPTH / 2), TYPE_DEPTH / 2),
        )
        .unwrap();
        // zonk, generalize, instantiate (substitute), print, compare, clone, drop.
        let zonked = u.zonk(&upper);
        assert!(zonked != Ty::Error);
        let mut next_gen = 0;
        let scheme = u.generalize(&upper, 0, &mut next_gen);
        assert_eq!(scheme.gens.len(), 1);
        let inst = u.instantiate(&scheme, 1);
        u.unify(&inst, &lists(Ty::Int, TYPE_DEPTH)).unwrap();
        assert!(u.zonk(&inst) == lists(Ty::Int, TYPE_DEPTH));
        let names: Vec<String> = Vec::new();
        let gens = std::collections::HashMap::new();
        let mut printer = TyPrinter::new(
            &u,
            TyNames {
                enums: &names,
                gens: &gens,
            },
        );
        assert_eq!(
            printer.print(&inst),
            format!(
                "{}Int{}",
                "List<".repeat(TYPE_DEPTH),
                ">".repeat(TYPE_DEPTH)
            )
        );
    });
}

/// One level past the bound, each entry point of the unifier refuses. The
/// walks get as deep as the bound before they refuse, so they run where the
/// compiler runs them: on a big stack.
#[test]
fn the_unifier_refuses_a_type_past_the_bound() {
    on_a_stack_of(8 * 1024 * 1024, refuses_past_the_bound);
}

fn refuses_past_the_bound() {
    let lists = |mut t: Ty, n: usize| {
        for _ in 0..n {
            t = Ty::list(t);
        }
        t
    };
    let mut u = Unifier::new();
    let a = u.fresh(1, false);
    let b = u.fresh(1, false);
    let upper = lists(a.clone(), TYPE_DEPTH / 2);
    u.unify(&a, &lists(b.clone(), TYPE_DEPTH / 2 + 1)).unwrap();
    // `upper` is now 2049 deep through the link.
    assert_eq!(u.zonk(&upper), Ty::Error);
    assert!(u.try_zonk(&upper).is_err());
    let c = u.fresh(1, false);
    assert_eq!(u.unify(&c, &upper), Err(UnifyError::TooDeep));
    assert_eq!(u.unify(&upper, &upper.clone()), Err(UnifyError::TooDeep));
    let mut next_gen = 0;
    let mut gens = Vec::new();
    assert!(
        u.generalize_into(&upper, 0, &mut next_gen, &mut gens)
            .is_err()
    );
    assert!(gens.is_empty(), "nothing is generalized in a refused type");
    // One level less is fine again.
    assert!(u.try_zonk(&lists(b, TYPE_DEPTH)).is_ok());
}

// ---- 3. Types: P0208 ----

/// `let p0 = (1, 1)`, then `let pI = (pI-1, pI-1)`: the type of `pI` has
/// 2^(I+2) − 1 nodes, but is only I + 1 levels deep.
fn tuple_doubling(lines: usize) -> String {
    let mut src = "let p0 = (1, 1)\n".to_owned();
    for i in 1..=lines {
        src += &format!("let p{i} = (p{}, p{})\n", i - 1, i - 1);
    }
    src
}

/// The reproduction of issue #23. `p12` has 16 383 nodes, `p13` 32 767.
/// 20 lines took 2 s and 3.2 GB, 24 lines more than two minutes.
#[test]
fn a_type_that_doubles_in_size_on_every_line_is_rejected() {
    let src = tuple_doubling(13);
    let at = src.find("p13 =").unwrap();
    within(Duration::from_secs(20), || {
        assert_eq!(
            diags(&src),
            format!(
                "P0208 слишком большой тип (больше {TYPE_SIZE} узлов) @{at}..{}",
                at + 3
            )
        );
    });
    let src = tuple_doubling(24) + "print(p24)\n";
    within(Duration::from_secs(20), || {
        assert_eq!(codes(&src), [format!("P0208 @{at}..{}", at + 3)]);
    });
    // `p13` gets the error type, a single node, and the lines after it double
    // that again: every fourteenth line is past the bound anew.
    let src = tuple_doubling(200);
    let expected: Vec<String> = (13..=200)
        .step_by(14)
        .map(|i| {
            let at = src.find(&format!("let p{i} =")).unwrap() + 4;
            format!("P0208 @{at}..{}", at + format!("p{i}").len())
        })
        .collect();
    within(Duration::from_secs(20), || {
        assert_eq!(codes(&src), expected)
    });
}

/// `List<…>` around the type of `p12` has exactly 16 384 nodes.
#[test]
fn the_type_size_bound_is_exact() {
    within(Duration::from_secs(20), || {
        accepted(&(tuple_doubling(12) + "let ok = [p12]\n"));
    });
    let src = tuple_doubling(12) + "let bad = [[p12]]\n";
    let at = src.find("bad =").unwrap();
    within(Duration::from_secs(20), || {
        assert_eq!(codes(&src), [format!("P0208 @{at}..{}", at + 3)]);
    });
}

/// A node counts as often as a walk reaches it: the type of `p12` is
/// thirteen distinct nodes, shared, and still 16 383 nodes large.
#[test]
fn a_type_at_the_size_bound_is_printed_whole() {
    let r = within(Duration::from_secs(20), || checked(&tuple_doubling(12)));
    let hir = r.hir.expect("no errors, so HIR exists");
    let printed = program_to_sexpr(&hir);
    let p12 = printed
        .lines()
        .find(|l| l.contains("(p12 : "))
        .expect("p12 is printed");
    // The type of the pattern, then of the value: 8 192 `Int`s each.
    assert_eq!(p12.matches("Int").count(), 2 << 13);
}

/// The same type used many times stays shared: neither the time nor the
/// memory of `check` grows with its size per use.
#[test]
fn a_type_at_the_size_bound_can_be_used_many_times() {
    let mut src = tuple_doubling(12);
    for i in 0..500 {
        src += &format!("let q{i} = p12\n");
    }
    within(Duration::from_secs(60), || accepted(&src));
}

/// `|x| { let x1 = (x, x)  …  x12 }`: every copy of `x` is one node until
/// `x` is bound to `(1, 1, 1)`; then the type of `x12` has 20 479 nodes.
fn copies_of_a_variable(last: &str) -> String {
    let mut body = "    let x1 = (x, x)\n".to_owned();
    for i in 2..=12 {
        body += &format!("    let x{i} = (x{}, x{})\n", i - 1, i - 1);
    }
    format!("let f = |x| {{\n{body}    x == (1, 1, 1)\n{last}}}\n")
}

#[test]
fn a_type_large_through_a_variable_is_rejected() {
    let src = copies_of_a_variable("    x12\n");
    within(Duration::from_secs(20), || {
        assert_eq!(codes(&src), ["P0208 @4..5"]);
    });
}

/// The same type met by each walk of the unifier first: the type printer (a
/// mismatch to report), `unify` itself, and the occurs check.
#[test]
fn every_walk_over_a_type_stops_at_the_size_bound() {
    for last in [
        "    x12 == 1\n",
        "    [x12] == [x12]\n",
        "    [] == [x12]\n",
    ] {
        let src = copies_of_a_variable(last);
        let at = src.find(last.trim()).unwrap();
        let found = within(Duration::from_secs(20), || codes(&src));
        assert_eq!(found.len(), 1, "{last:?}: {found:?}");
        assert!(found[0].starts_with("P0208 @"), "{last:?}: {found:?}");
        let start: usize = found[0]["P0208 @".len()..]
            .split("..")
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert!(
            start >= at,
            "{last:?}: reported at {start}, statement at {at}"
        );
    }
}

/// `n` tuples, each of the previous one twice: 2^(n+1) − 1 nodes in n + 1
/// distinct ones.
fn shared_tuples(n: usize) -> Ty {
    let mut t = Ty::Int;
    for _ in 0..n {
        t = Ty::tuple(vec![t.clone(), t]);
    }
    t
}

/// Each entry point of the unifier refuses a type past the size bound, and
/// stops at it: the type below has 2^61 − 1 nodes.
#[test]
fn the_unifier_refuses_a_type_past_the_size_bound() {
    within(Duration::from_secs(20), || {
        for n in [14, 60] {
            let big = shared_tuples(n);
            let mut u = Unifier::new();
            assert_eq!(u.zonk(&big), Ty::Error);
            assert_eq!(u.try_zonk(&big), Err(UnifyError::TooLarge));
            let c = u.fresh(1, false);
            assert_eq!(u.unify(&c, &big), Err(UnifyError::TooLarge));
            assert_eq!(u.unify(&big, &big.clone()), Err(UnifyError::TooLarge));
            let mut next_gen = 0;
            let mut gens = Vec::new();
            assert_eq!(
                u.generalize_into(&big, 0, &mut next_gen, &mut gens),
                Err(UnifyError::TooLarge)
            );
        }
        // 16 383 nodes are within the bound.
        let mut u = Unifier::new();
        let ok = shared_tuples(13);
        assert_eq!(u.try_zonk(&ok), Ok(ok.clone()));
        let c = u.fresh(1, false);
        assert_eq!(u.unify(&c, &ok), Ok(()));
        assert_eq!(u.unify(&ok, &ok.clone()), Ok(()));
    });
}

/// Variables bound to large types count towards the walk that binds them:
/// one `unify` reaches no more than `MAX_TYPE_SIZE` nodes, however many
/// variables it binds on the way.
#[test]
fn the_unifier_counts_the_types_it_binds_variables_to() {
    let mut u = Unifier::new();
    let vars: Vec<Ty> = (0..4).map(|_| u.fresh(1, false)).collect();
    // Four copies of 8 191 nodes.
    let big = Ty::tuple(vec![shared_tuples(12); 4]);
    assert_eq!(
        u.unify(&Ty::tuple(vars.clone()), &big),
        Err(UnifyError::TooLarge)
    );
    let mut u = Unifier::new();
    let vars: Vec<Ty> = (0..4).map(|_| u.fresh(1, false)).collect();
    // Four copies of 4 095 nodes, and the tuple: 16 381.
    let ok = Ty::tuple(vec![shared_tuples(11); 4]);
    assert_eq!(u.unify(&Ty::tuple(vars), &ok), Ok(()));
}

/// A variable bound to a large type, reached through many copies of itself.
#[test]
fn the_unifier_counts_a_linked_variable_as_often_as_it_is_reached() {
    within(Duration::from_secs(20), || {
        let mut u = Unifier::new();
        let a = u.fresh(1, false);
        let mut copies = a.clone();
        for _ in 0..12 {
            copies = Ty::tuple(vec![copies.clone(), copies]);
        }
        // 4 095 tuples and 4 096 copies of `a`.
        assert_eq!(u.try_zonk(&copies).map(|_| ()), Ok(()));
        u.unify(&a, &Ty::tuple(vec![Ty::Int, Ty::Int, Ty::Int]))
            .unwrap();
        // Now 4 095 + 4 096 × 4 nodes.
        assert_eq!(u.try_zonk(&copies), Err(UnifyError::TooLarge));
        let c = u.fresh(1, false);
        assert_eq!(u.unify(&c, &copies), Err(UnifyError::TooLarge));
    });
}

// ---- 4. Declarations ----

/// A chain of enums, each holding the next one.
fn enum_chain(n: usize, last: &str) -> String {
    let mut src = String::new();
    for i in 0..n {
        src += &format!("enum E{i} {{ A{i}(E{}) }}\n", i + 1);
    }
    src + &format!("enum E{n} {{ {last} }}\n")
}

/// The reproduction of the issue: `check` overflowed the stack in a debug
/// build at 40 000 declarations.
#[test]
fn a_long_chain_of_enum_declarations_is_checked() {
    let src = enum_chain(100_000, "Last")
        + "fn f(e: E0) -> Int {\n    match e {\n        A0(_) => 1\n    }\n}\n";
    within(Duration::from_secs(30), || accepted(&src));
}

/// Records can only mention records declared above them, so their chain runs
/// the other way; a `let` of the last one walks all of it.
#[test]
fn a_long_chain_of_record_declarations_is_checked() {
    let n = 100_000;
    let mut src = "record R0 { x: Int }\n".to_owned();
    for i in 1..=n {
        src += &format!("record R{i} {{ prev: (R{}, ()) }}\n", i - 1);
    }
    src += &format!("fn f(r: R{n}) -> Int {{\n    let q = r\n    0\n}}\n");
    within(Duration::from_secs(30), || accepted(&src));
}

/// An error at the far end of the chain still silences the pattern checks:
/// without it this `match` would be reported as not exhaustive.
#[test]
fn an_error_at_the_end_of_a_long_chain_is_still_found() {
    let n = 50_000;
    let mut src = String::new();
    for i in 0..n {
        src += &format!("enum E{i} {{ A{i}((Int, E{})), B{i} }}\n", i + 1);
    }
    src += &format!("enum E{n} {{ A{n}(Nope) }}\n");
    let nope = src.find("Nope").unwrap();
    src += "fn f(e: E0) -> Int {\n    match e {\n        B0 => 1\n    }\n}\n";
    assert_eq!(codes(&src), [format!("P0103 @{nope}..{}", nope + 4)]);
}

/// Every `match` and `let` asks whether its type contains an error; on a long
/// chain the answer must not be recomputed from scratch each time.
#[test]
fn many_patterns_over_a_long_chain_stay_fast() {
    let mut src = enum_chain(20_000, "Last") + "fn f(e: E0) -> Int {\n";
    for _ in 0..5_000 {
        src += "    let A0(_) = e\n";
    }
    src += "    0\n}\n";
    within(Duration::from_secs(30), || accepted(&src));
}

// ---- 5. Methods without arguments ----

/// The reproduction of the issue: 22 links took 2 s and 140 MB, every further
/// link doubled both.
#[test]
fn a_chain_of_argumentless_methods_checks_quickly() {
    for links in [22, 40, 1_000] {
        let src = format!("let d = 1.0\nlet y = d{}\nprint(y)\n", ".abs".repeat(links));
        within(Duration::from_secs(5), || accepted(&src));
    }
}

/// How often the receiver is inferred shows in the HIR: every inference of a
/// lambda binds its parameter anew.
#[test]
fn a_receiver_is_inferred_once() {
    let src = "let y = [1].map(|probe| probe).len.abs.abs.abs.abs.abs.abs.abs.abs\n";
    let hir = checked(src).hir.expect("no errors, so HIR exists");
    let probes = hir.locals.iter().filter(|l| l.name == "probe").count();
    assert_eq!(probes, 1);
}

/// `check` hands the parameter type into a block, an `if` and a `match`; a
/// receiver of that form is still inferred once.
#[test]
fn receivers_that_are_blocks_and_branches_check_quickly() {
    let nested = |wrap: &dyn Fn(String) -> String| {
        let mut e = "d".to_owned();
        for _ in 0..100 {
            e = format!("{}.abs", wrap(e));
        }
        format!("let d = 1.0\nlet y = {e}\nprint(y)\n")
    };
    within(Duration::from_secs(10), || {
        accepted(&nested(&|e| format!("{{ {e} }}")));
        accepted(&nested(&|e| format!("(if true {{ {e} }} else {{ d }})")));
        accepted(&nested(&|e| format!("(match 1 {{ _ => {e} }})")));
    });
    // A lambda as the receiver, nested: `apply` takes a function.
    let mut e = "1".to_owned();
    for _ in 0..100 {
        e = format!("(|x| x + {e}).apply");
    }
    let src = format!("fn apply(g: (Int) -> Int) -> Int {{\n    g(1)\n}}\nlet y = {e}\nprint(y)\n");
    within(Duration::from_secs(10), || accepted(&src));
}

const DECLS: &str = "record Company { revenue: Float }\nmodel m() -> Int {\n    1\n}\nfn run_it(x: Model<Int>) -> Dist<Int> {\n    infer(Enumerate, x)\n}\nfn apply(g: (Int) -> Int) -> Int {\n    g(1)\n}\nfn two(a: Int, b: Int) -> Int {\n    a\n}\nlet c = Company { revenue: 1.0 }\nlet d = 1.0\n";

fn after_decls(stmt: &str) -> String {
    diags(&format!("{DECLS}{stmt}\n"))
}

/// Recorded from the checker before the fix: an ill-typed receiver is
/// reported once, where and how it was reported when it was inferred twice.
#[test]
fn diagnostics_of_an_ill_typed_receiver_are_unchanged() {
    insta::assert_snapshot!(after_decls("let y = nope.abs"), @r"
    P0101 неизвестное имя `nope` @266..270
      note: возможно, имелось в виду `None`
    ");
    insta::assert_snapshot!(after_decls("let y = (1 + \"a\").abs"), @"P0201 несовпадение типов: ожидался `Int`, найден `String` @271..274");
    insta::assert_snapshot!(after_decls("let y = (if true { 1 } else { \"a\" }).abs"), @r"
    P0201 несовпадение типов: ожидался `Int`, найден `String` @288..291
      label @275..280: тип первой ветки
    ");
    insta::assert_snapshot!(after_decls("let y = (match 1 { 1 => 1.0, _ => 2 }).sqrt"), @r"
    P0201 несовпадение типов: ожидался `Float`, найден `Int` @292..293
      label @282..285: тип первой ветки
    ");
    insta::assert_snapshot!(after_decls("let y = (|x| x.revenue).apply"), @r"
    P0101 неизвестное имя `revenue` @273..280
      note: возможно, имелось в виду `reverse`
    ");
    insta::assert_snapshot!(after_decls("let y = m.run_it"), @"P0106 модель `m` можно только вызвать, но не использовать как значение @266..267");
    insta::assert_snapshot!(after_decls("let y = nope.revenue"), @r"
    P0101 неизвестное имя `nope` @266..270
      note: возможно, имелось в виду `None`
    ");
    insta::assert_snapshot!(after_decls("model o() -> Int {\n    let k = d.sample\n    k\n}"), @r"
    P0105 переменная верхнего уровня `d` недоступна внутри `fn`/`model` @289..290
      note: передайте её параметром
    ");
}

/// Recorded from the checker before the fix: a well-typed receiver that the
/// method does not accept.
#[test]
fn diagnostics_of_a_receiver_of_the_wrong_type_are_unchanged() {
    insta::assert_snapshot!(after_decls("let y = \"s\".abs"), @"P0205 тип `String` не числовой: здесь нужен `Int` или `Float` @266..269");
    insta::assert_snapshot!(after_decls("let y = \"s\".sqrt"), @"P0201 несовпадение типов: ожидался `Float`, найден `String` @266..269");
    insta::assert_snapshot!(after_decls("let y = d.abs.sqrt.len.abs"), @"P0201 несовпадение типов: ожидался `List<'a>`, найден `Float` @266..276");
    insta::assert_snapshot!(after_decls("let y = [].abs"), @"P0205 тип `List<'a>` не числовой: здесь нужен `Int` или `Float` @266..268");
    insta::assert_snapshot!(after_decls("let y = [1].len.len"), @"P0201 несовпадение типов: ожидался `List<'a>`, найден `Int` @266..273");
    insta::assert_snapshot!(after_decls("let y = d.print.abs"), @"P0205 тип `()` не числовой: здесь нужен `Int` или `Float` @266..273");
    insta::assert_snapshot!(after_decls("let y = (1, 2).abs"), @"P0205 тип `(Int, Int)` не числовой: здесь нужен `Int` или `Float` @266..272");
    insta::assert_snapshot!(after_decls("model o() -> Int {\n    let k = m().abs.run_it\n    sample(k)\n}"), @"P0201 несовпадение типов: ожидался `Model<Int>`, найден `Int` @289..296");
    insta::assert_snapshot!(after_decls("model o() -> Int {\n    Bernoulli(0.5).sample.abs\n}"), @"P0205 тип `Bool` не числовой: здесь нужен `Int` или `Float` @281..302");
}

/// Recorded from the checker before the fix: where `check` hands the
/// parameter type into the receiver, a mismatch is reported inside it.
#[test]
fn a_mismatch_inside_a_block_or_branch_receiver_is_reported_where_it_was() {
    insta::assert_snapshot!(after_decls("let y = (if true { 1 } else { 2 }).sqrt"), @"P0201 несовпадение типов: ожидался `Float`, найден `Int` @277..278");
    insta::assert_snapshot!(after_decls("let y = { 1 }.sqrt"), @"P0201 несовпадение типов: ожидался `Float`, найден `Int` @268..269");
    insta::assert_snapshot!(after_decls("let y = { }.sqrt"), @"P0201 несовпадение типов: ожидался `Float`, найден `()` @266..269");
    insta::assert_snapshot!(after_decls("let y = (match 1 { _ => 1 }).sqrt"), @"P0201 несовпадение типов: ожидался `Float`, найден `Int` @282..283");
    insta::assert_snapshot!(after_decls("let y = (|x| x + 1.0).apply"), @"P0201 несовпадение типов: ожидался `Int`, найден `Float` @275..278");
    insta::assert_snapshot!(after_decls("let y = (|x, z| x).apply"), @"P0201 несовпадение типов: ожидался `(Int) -> Int`, найден `('a, 'b) -> 'a` @267..275");
}

/// Recorded from the checker before the fix: what is wrong with the method,
/// not with the receiver.
#[test]
fn diagnostics_of_the_method_itself_are_unchanged() {
    insta::assert_snapshot!(after_decls("let y = d.nope"), @r"
    P0101 неизвестное имя `nope` @268..272
      note: возможно, имелось в виду `None`
    ");
    insta::assert_snapshot!(after_decls("let y = d.abs.nope.abs"), @r"
    P0101 неизвестное имя `nope` @272..276
      note: возможно, имелось в виду `None`
    ");
    insta::assert_snapshot!(after_decls("let y = c.revenu"), @"P0107 неизвестное поле `revenu` записи @268..274");
    insta::assert_snapshot!(after_decls("let y = c.revenue.nope"), @r"
    P0101 неизвестное имя `nope` @276..280
      note: возможно, имелось в виду `None`
    ");
    insta::assert_snapshot!(after_decls("let y = c.abs"), @"P0107 неизвестное поле `abs` записи @268..271");
    insta::assert_snapshot!(after_decls("let y = d.two"), @"P0202 неверное число аргументов: ожидалось 2, передано 1 @266..271");
    insta::assert_snapshot!(after_decls("let y = d.c"), @"P0203 вызывается не функция: тип `Company` @268..269");
    insta::assert_snapshot!(after_decls("let y = Bernoulli(0.5).sample"), @"P0301 `sample` допустим только внутри `model` @281..287");
}

/// Recorded from the checker before the fix. Inside a model, a model call
/// that is the receiver of a method taking a `Model<…>` is built, not run;
/// the same holds at the end of a block or a branch.
#[test]
fn a_model_call_as_the_receiver_is_still_built_where_a_model_is_expected() {
    let body = |receiver: &str| {
        hir(&format!(
            "{DECLS}model o() -> Int {{\n    let k = {receiver}.run_it\n    sample(k)\n}}\n"
        ))
        .lines()
        .find(|l| l.starts_with("(model o"))
        .expect("model o")
        .to_owned()
    };
    insta::assert_snapshot!(body("m()"), @"(model o () -> Int (block (let (k : Dist<Int>) (call : Dist<Int> run_it (make : Model<Int> m))) (call : Int sample k)))");
    insta::assert_snapshot!(body("{ m() }"), @"(model o () -> Int (block (let (k : Dist<Int>) (call : Dist<Int> run_it (block (make : Model<Int> m)))) (call : Int sample k)))");
    insta::assert_snapshot!(body("(if true { m() } else { m() })"), @"(model o () -> Int (block (let (k : Dist<Int>) (call : Dist<Int> run_it (if : Model<Int> true (block (make : Model<Int> m)) (block (make : Model<Int> m))))) (call : Int sample k)))");
    insta::assert_snapshot!(body("(match 1 { _ => m() })"), @"(model o () -> Int (block (let (k : Dist<Int>) (call : Dist<Int> run_it (match : Model<Int> 1 (_ => (make : Model<Int> m))))) (call : Int sample k)))");
}

/// Recorded from the checker before the fix: lambdas, blocks and branches as
/// receivers in programs that are valid.
#[test]
fn valid_receivers_of_every_form_keep_their_hir() {
    let last = |stmt: &str| {
        hir(&format!("{DECLS}{stmt}\n"))
            .lines()
            .last()
            .expect("a statement")
            .to_owned()
    };
    insta::assert_snapshot!(last("let y = (|x| x + 1).apply"), @"(let (y : Int) (call : Int apply (lambda ((x : Int)) (+ : Int x 1))))");
    insta::assert_snapshot!(last("let y = { let z = 2.0\n z }.sqrt.abs"), @"(let (y : Float) (call : Float abs (call : Float sqrt (block (let (z : Float) 2.0) z))))");
    insta::assert_snapshot!(last("let y = (if true { d } else { 2.0 }).sqrt"), @"(let (y : Float) (call : Float sqrt (if : Float true (block d) (block 2.0))))");
    insta::assert_snapshot!(last("let y = (match c { _ => c }).revenue.abs"), @"(let (y : Float) (call : Float abs (field (match : Company c (_ => c)) 0)))");
    insta::assert_snapshot!(last("let y = [d].map(|x| x.abs).len"), @"(let (y : Int) (call : Int len (call : List<Float> map (list : List<Float> d) (lambda ((x : Float)) (call : Float abs x)))))");
}
