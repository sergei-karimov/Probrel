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
fn named_arguments_are_checked_in_parameter_order() {
    insta::assert_snapshot!(hir("fn exposure(company: Int, multiplier: Float) -> Float { multiplier }\nlet x = exposure(multiplier: 2.0, company: 7)"), @r#"
    (fn exposure ((company : Int) (multiplier : Float)) -> Float (block multiplier))
    (let (x : Float) (call : Float exposure 7 2.0))
    "#);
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
fn record_literal_is_nominal_and_fields_are_checked() {
    insta::assert_snapshot!(hir("record Company { country: String, revenue: Float }\nlet c = Company { country: \"EE\", revenue: 1.0 }"), @r#"
    (enum Company (Company String Float))
    (let (c : Company) (call : Company Company "EE" 1.0))
    "#);
}

#[test]
fn record_field_access_lowers_as_a_typed_field() {
    insta::assert_snapshot!(hir("record Company { country: String, revenue: Float }\nlet c = Company { country: \"EE\", revenue: 1.0 }\nlet r = c.revenue"), @r#"
    (enum Company (Company String Float))
    (let (c : Company) (call : Company Company "EE" 1.0))
    (let (r : Float) (field c 1))
    "#);
}

#[test]
fn record_update_is_typed_and_keeps_the_base_once() {
    insta::assert_snapshot!(hir("record Company { country: String, revenue: Float }\nlet c = Company { country: \"EE\", revenue: 1.0 }\nlet d = Company { ..c, revenue: 2.0 }"), @r#"
    (enum Company (Company String Float))
    (let (c : Company) (call : Company Company "EE" 1.0))
    (let (d : Company) (update : Company c _ 2.0))
    "#);
}

#[test]
fn generalization_leaves_no_unbound_generics() {
    // The third and fourth lines also cover a variable shared by two bound
    // names across statements (`g`'s scheme, then a fresh use of it in
    // `h`'s own `let`): under the earlier, per-name-independent version of
    // this fix, `h` ended up with an *empty* scheme mentioning a `Gen` only
    // some other statement's scheme bound, which the per-line check below
    // catches but a whole-output check would miss (that other statement's
    // scheme "covers" the token by coincidence).
    let out = hir(
        "let _ = |x| x\nlet (a, _) = (|x| x, |y| y)\nlet n = a(1)\nlet dup = |p| (p, p)\nlet (f, g) = dup(|z| z)\nlet h = g",
    );
    insta::assert_snapshot!(out, @r"
    (let _ (lambda ((x : ())) x))
    (let (tuple (a : <T0> (T0) -> T0) _) (tuple : ((T0) -> T0, (()) -> ()) (lambda ((x : T0)) x) (lambda ((y : ())) y)))
    (let (n : Int) (call : Int a 1))
    (let (dup : <T1> (T1) -> (T1, T1)) (lambda ((p : T1)) (tuple : (T1, T1) p p)))
    (let (tuple (f : <T2> (T2) -> T2) (g : <T2> (T2) -> T2)) (call : ((T2) -> T2, (T2) -> T2) dup (lambda ((z : T2)) z)))
    (let (h : <T3> (T3) -> T3) g)
    ");
    // Per printed line (per statement): every `T<n>` token on that line
    // must be bound by a scheme header (` : <…> `) on that *same* line —
    // not merely somewhere in the whole output — and only the exact
    // ` : <…> ` scheme-header syntax counts as a binder, not an ordinary
    // generic type application like `List<T0>`.
    for line in out.lines() {
        let mut bound = std::collections::HashSet::new();
        let mut rest = line;
        while let Some(pos) = rest.find(" : <") {
            let after = &rest[pos + " : <".len()..];
            let Some(end) = after.find('>') else { break };
            bound.extend(after[..end].split(", "));
            rest = &after[end..];
        }
        for tok in line.split(|c: char| !c.is_alphanumeric()) {
            if let Some(rest) = tok.strip_prefix('T')
                && !rest.is_empty()
                && rest.chars().all(|c| c.is_ascii_digit())
            {
                assert!(
                    bound.contains(tok),
                    "`{tok}` occurs on a line but no scheme on that line binds it: {line}\nfull output:\n{out}"
                );
            }
        }
    }
}

#[test]
fn a_type_variable_shared_by_two_names_stays_polymorphic_for_both() {
    insta::assert_snapshot!(hir("let dup = |p| (p, p)\nlet (f, g) = dup(|z| z)\nlet a = f(1)\nlet b = g(true)"), @r"
    (let (dup : <T0> (T0) -> (T0, T0)) (lambda ((p : T0)) (tuple : (T0, T0) p p)))
    (let (tuple (f : <T1> (T1) -> T1) (g : <T1> (T1) -> T1)) (call : ((T1) -> T1, (T1) -> T1) dup (lambda ((z : T1)) z)))
    (let (a : Int) (call : Int f 1))
    (let (b : Bool) (call : Bool g true))
    ");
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
    let parsed = probrel_syntax::parse(&src);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let r = probrel_types::check(&parsed.program);
    assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
}

/// A generalized local keeps the generic parameters found inside a tuple, so
/// each use instantiates them afresh.
#[test]
fn a_tuple_local_stays_polymorphic() {
    assert_eq!(
        common::diags(
            "let p = (|x| x, 0)\nlet a = match p { (f, _) => f(1) }\nlet b = match p { (f, _) => f(true) }"
        ),
        ""
    );
}
