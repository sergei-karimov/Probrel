use probrel_syntax::{parse, program_to_sexpr};

/// Parses `src`, requires no diagnostics, returns the S-expression form.
fn ast(src: &str) -> String {
    let r = parse(src);
    assert!(
        r.diagnostics.is_empty(),
        "unexpected diagnostics: {:#?}",
        r.diagnostics
    );
    program_to_sexpr(&r.program)
}

#[test]
fn operator_precedence_and_associativity() {
    insta::assert_snapshot!(ast("1 + 2 * 3 - 4\na || b && c == d\n-x * !y\na < b == c >= d\n10 % 3 / 2"), @r"
    (- (+ 1 (* 2 3)) 4)
    (|| a (&& b (== c d)))
    (* (- x) (! y))
    (== (< a b) (>= c d))
    (/ (% 10 3) 2)
    ");
}

#[test]
fn methods_and_grouping() {
    insta::assert_snapshot!(ast("f(1, 2)(3)\npost.prob(Victim)\nxs\n    .map(f)\n    .len\n(1, \"s\", 2.5)\n[1, 2, 3,]\n[]\n()\n(1 + 2) * 3"), @r#"
    (call (call f 1 2) 3)
    (mcall post prob Victim)
    (get (mcall xs map f) len)
    (tuple 1 "s" 2.5)
    (list 1 2 3)
    (list)
    ()
    (* (+ 1 2) 3)
    "#);
}

#[test]
fn lambdas() {
    insta::assert_snapshot!(ast("|x| x + 1\n|x: Int, y| x * y\n|| 42\nmap(xs, |x| {\n    let y = x * 2\n    y\n})"), @r"
    (lambda (x) (+ x 1))
    (lambda ((x Int) y) (* x y))
    (lambda () 42)
    (call map xs (lambda (x) (block (let y (* x 2)) y)))
    ");
}

#[test]
fn if_else_chains_and_else_on_next_line() {
    insta::assert_snapshot!(ast("if a { 1 } else if b { 2 } else { 3 }\nif c {\n    1\n}\nelse {\n    2\n}\nif d { x }"), @r"
    (if a (block 1) (if b (block 2) (block 3)))
    (if c (block 1) (block 2))
    (if d (block x))
    ");
}

// F5: pin if/match/lambda as binary operands. `if` and `match` are ordinary
// primary expressions, so they may appear as an operator's operand; a bare
// lambda may not, since only `expr` (not `binary`) checks for a leading `|`.

#[test]
fn if_and_match_are_valid_binary_operands() {
    insta::assert_snapshot!(
        ast("1 + if c { 1 } else { 2 }"),
        @"(+ 1 (if c (block 1) (block 2)))"
    );
    insta::assert_snapshot!(
        ast("-match x { _ => 1 }"),
        @"(- (match x (_ => 1)))"
    );
}

#[test]
fn a_bare_lambda_is_not_a_valid_binary_operand() {
    let r = parse("1 + |x| x");
    let codes: Vec<&str> = r.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, vec!["P0010"], "{:#?}", r.diagnostics);
}

#[test]
fn record_literals_and_updates() {
    let r = parse(
        "let c = Company { country: \"EE\", revenue: 1.0 }\nlet d = Company { ..c, revenue: 2.0 }",
    );
    assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
    assert_eq!(
        program_to_sexpr(&r.program),
        "(let c (record Company (country \"EE\") (revenue 1.0)))\n(let d (record Company (revenue 2.0) (.. c)))"
    );
}

#[test]
fn record_literals_are_disabled_in_block_only_scrutinees() {
    let r = parse("if x == Calm { print(1) }\nmatch x { Calm => 1 }\nfor x in Calm { print(x) }");
    assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
}

#[test]
fn parenthesized_scrutinee_can_contain_a_record_literal() {
    let r = parse("if (Company { country: \"EE\" }) == x { print(1) }");
    assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
}

#[test]
fn match_arms_by_newline_or_comma() {
    insta::assert_snapshot!(ast("match role {\n    Victim => 3.0\n    Perpetrator => 8.0\n}\nmatch o { Call(n) => n, Pair(n, _) => -n, _ => 0 }\nmatch t {\n    (0, true) => \"a\",\n    (-1, b) => \"b\",\n    \"s\" => \"c\",\n}"), @r#"
    (match role (Victim => 3.0) (Perpetrator => 8.0))
    (match o ((Call n) => n) ((Pair n _) => (- n)) (_ => 0))
    (match t ((tuple 0 true) => "a") ((tuple -1 b) => "b") ("s" => "c"))
    "#);
}
