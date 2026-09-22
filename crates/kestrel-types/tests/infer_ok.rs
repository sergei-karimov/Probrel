//! Programs the checker accepts, pinned as HIR with types (spec § 6).

mod common;
use common::hir;

#[test]
fn literals_operators_and_num() {
    insta::assert_snapshot!(hir("let x = 1 + 2\nlet y = 2.5 * 2.0\nlet z = x < 3 && true\nlet s = \"a\""), @r#"
    (let (x : Int) (+ : Int 1 2))
    (let (y : Float) (* : Float 2.5 2.0))
    (let (z : Bool) (&& : Bool (< : Bool x 3) true))
    (let (s : String) "a")
    "#);
}

#[test]
fn local_let_is_polymorphic() {
    insta::assert_snapshot!(hir("let id = |x| x\nlet n = id(1)\nlet b = id(true)"), @r"
    (let (id : <T0> (T0) -> T0) (lambda ((x : T0)) x))
    (let (n : Int) (call : Int id 1))
    (let (b : Bool) (call : Bool id true))
    ");
}

#[test]
fn local_scheme_keeps_the_enclosing_generic_free() {
    insta::assert_snapshot!(hir("fn keep<T>(x: T) -> (T, T) {\n    let pair = |y| (x, y)\n    pair(x)\n}"), @"(fn keep <T> ((x : T)) -> (T, T) (block (let (pair : <T1> (T1) -> (T, T1)) (lambda ((y : T1)) (tuple : (T, T1) x y))) (call : (T, T) pair x)))");
}

#[test]
fn num_lets_are_monomorphic_and_default_to_int_at_the_end() {
    insta::assert_snapshot!(hir("let add = |a, b| a + b\nlet r = add(1.0, 2.0)\nlet inc = |a| a + 1"), @r"
    (let (add : (Float, Float) -> Float) (lambda ((a : Float) (b : Float)) (+ : Float a b)))
    (let (r : Float) (call : Float add 1.0 2.0))
    (let (inc : (Int) -> Int) (lambda ((a : Int)) (+ : Int a 1)))
    ");
}

#[test]
fn unconstrained_variables_default_to_unit() {
    insta::assert_snapshot!(hir("let e = []\nlet u = print([])"), @r"
    (let (e : <T0> List<T0>) (list : List<T0>))
    (let (u : ()) (call : () print (list : List<()>)))
    ");
}

#[test]
fn ufcs_and_lambda_parameters_typed_from_context() {
    insta::assert_snapshot!(hir("let xs = [1, 2, 3]\nlet ys = xs.map(|x| x * 2).filter(|x| x > 2)\nlet n = ys.len"), @r"
    (let (xs : List<Int>) (list : List<Int> 1 2 3))
    (let (ys : List<Int>) (call : List<Int> filter (call : List<Int> map xs (lambda ((x : Int)) (* : Int x 2))) (lambda ((x : Int)) (> : Bool x 2))))
    (let (n : Int) (call : Int len ys))
    ");
}

#[test]
fn recursion_and_mutual_recursion() {
    insta::assert_snapshot!(hir("fn fact(n: Int) -> Int {\n    if n <= 1 { 1 } else { n * fact(n - 1) }\n}\nfn even(n: Int) -> Bool { if n == 0 { true } else { odd(n - 1) } }\nfn odd(n: Int) -> Bool { if n == 0 { false } else { even(n - 1) } }"), @r"
    (fn fact ((n : Int)) -> Int (block (if : Int (<= : Bool n 1) (block 1) (block (* : Int n (call : Int fact (- : Int n 1)))))))
    (fn even ((n : Int)) -> Bool (block (if : Bool (== : Bool n 0) (block true) (block (call : Bool odd (- : Int n 1))))))
    (fn odd ((n : Int)) -> Bool (block (if : Bool (== : Bool n 0) (block false) (block (call : Bool even (- : Int n 1))))))
    ");
}

#[test]
fn a_local_shadowing_a_builtin_is_an_ordinary_value() {
    insta::assert_snapshot!(hir("let sample = 3\nlet t = sample + 1"), @r"
    (let (sample : Int) 3)
    (let (t : Int) (+ : Int sample 1))
    ");
}

#[test]
fn enums_constructors_patterns_match_and_if() {
    insta::assert_snapshot!(hir("enum Obs { Call(Int), Quiet }\nlet o = Call(3)\nlet k = match o { Call(n) => n, Quiet => 0 }\nlet (a, (b, c)) = (1, (true, \"s\"))\nlet f = Call\nlet v = if k > 1 { print(k) }"), @r#"
    (enum Obs (Call Int) (Quiet))
    (let (o : Obs) (call : Obs Call 3))
    (let (k : Int) (match : Int o ((Call (n : Int)) => n) (Quiet => 0)))
    (let (tuple (a : Int) (tuple (b : Bool) (c : String))) (tuple : (Int, (Bool, String)) 1 (tuple : (Bool, String) true "s")))
    (let (f : (Int) -> Obs) Call)
    (let (v : ()) (if : () (> : Bool k 1) (block (call : () print k))))
    "#);
}

#[test]
fn generalization_leaves_no_unbound_generics() {
    let out = hir("let _ = |x| x\nlet (a, _) = (|x| x, |y| y)\nlet n = a(1)");
    insta::assert_snapshot!(out, @r"
    (let _ (lambda ((x : ())) x))
    (let (tuple (a : <T0> (T0) -> T0) _) (tuple : ((T0) -> T0, (()) -> ()) (lambda ((x : T0)) x) (lambda ((y : ())) y)))
    (let (n : Int) (call : Int a 1))
    ");
    let bound: std::collections::HashSet<String> = out
        .split('<')
        .skip(1)
        .filter_map(|s| s.split('>').next())
        .flat_map(|s| s.split(", ").map(str::to_string))
        .collect();
    for tok in out.split(|c: char| !c.is_alphanumeric()) {
        if let Some(rest) = tok.strip_prefix('T')
            && !rest.is_empty()
            && rest.chars().all(|c| c.is_ascii_digit())
        {
            assert!(
                bound.contains(tok),
                "`{tok}` occurs in the output but no scheme binds it: {out}"
            );
        }
    }
}

#[test]
fn tuple_pattern_gives_each_name_its_own_scheme() {
    insta::assert_snapshot!(hir("let (f, g) = (|x| x, |y| y)\nlet a = f(1)\nlet b = g(true)"), @r"
    (let (tuple (f : <T0> (T0) -> T0) (g : <T1> (T1) -> T1)) (tuple : ((T0) -> T0, (T1) -> T1) (lambda ((x : T0)) x) (lambda ((y : T1)) y)))
    (let (a : Int) (call : Int f 1))
    (let (b : Bool) (call : Bool g true))
    ");
}

#[test]
fn deep_programs_check_from_an_ordinary_test_thread() {
    let src = format!("let x = {}1", "-".repeat(1000));
    let parsed = kestrel_syntax::parse(&src);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let r = kestrel_types::check(&parsed.program);
    assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
}
