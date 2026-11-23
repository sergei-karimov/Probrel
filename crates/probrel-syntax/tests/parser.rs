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

/// Diagnostics as `CODE message @start..end`, then the recovered AST.
fn errors(src: &str) -> String {
    let r = parse(src);
    let mut lines: Vec<String> = r
        .diagnostics
        .iter()
        .map(|d| format!("{} {} @{}..{}", d.code, d.message, d.span.start, d.span.end))
        .collect();
    lines.push("---".into());
    lines.push(program_to_sexpr(&r.program));
    lines.join("\n")
}

#[test]
fn enums() {
    insta::assert_snapshot!(ast("enum Role { Victim, Perpetrator }\nenum Obs {\n    Call(Int),\n    Pair(Int, Bool),\n}"), @r"
    (enum Role (Victim) (Perpetrator))
    (enum Obs (Call Int) (Pair Int Bool))
    ");
}

#[test]
fn records() {
    insta::assert_snapshot!(ast("record Company { country: String, revenue: Float }"), @r"
    (record Company (country String) (revenue Float))
    ");
}

#[test]
fn fn_and_model_declarations() {
    insta::assert_snapshot!(ast("fn id<T>(x: T) -> T { x }\nmodel m(a: Int, f: (Int, Int) -> Bool) -> Dist<(Int, Bool)> {\n    a\n}"), @r"
    (fn id <T> ((x T)) -> T (block x))
    (model m ((a Int) (f (-> (Int Int) Bool))) -> (Dist (tuple Int Bool)) (block a))
    ");
}

#[test]
fn types() {
    insta::assert_snapshot!(ast("let a: () -> Int = f\nlet b: ((Int, Bool)) -> Int -> Int = g\nlet c: List<List<Int>> = xs"), @r"
    (let a : (-> () Int) f)
    (let b : (-> ((tuple Int Bool)) (-> (Int) Int)) g)
    (let c : (List (List Int)) xs)
    ");
}

#[test]
fn let_and_for_with_patterns() {
    insta::assert_snapshot!(ast("let (x, _) = p\nfor (i, v) in pairs {\n    print(v)\n}"), @r"
    (let (tuple x _) p)
    (for (tuple i v) pairs (block (call print v)))
    ");
}

#[test]
fn blank_lines_inside_blocks() {
    insta::assert_snapshot!(ast("fn f() -> Int {\n\n    let x = 1\n\n    x\n}"), @"(fn f () -> Int (block (let x 1) x))");
}

#[test]
fn multi_line_block_comments_act_as_line_breaks() {
    insta::assert_snapshot!(ast("let x = 1 /* c\n*/ let y = 2\nfn f() -> Int {\n    let a = g(1 /* in\n parens */, 2) /* multi\n    line */ a\n}"), @r"
    (let x 1)
    (let y 2)
    (fn f () -> Int (block (let a (call g 1 2)) a))
    ");
}

#[test]
fn basic_expressions() {
    insta::assert_snapshot!(ast("f(1, 2)(3)\n(1, \"s\", 2.5)\n[1, 2, 3,]\n[]\n()\n{ x }"), @r#"
    (call (call f 1 2) 3)
    (tuple 1 "s" 2.5)
    (list 1 2 3)
    (list)
    ()
    (block x)
    "#);
}

#[test]
fn one_element_tuples_are_rejected() {
    insta::assert_snapshot!(errors("let x = (1,)"), @r"
    K0011 кортежей из одного элемента нет @8..12
    ---
    ");
    insta::assert_snapshot!(errors("let t: (Int,) = x"), @r"
    K0011 кортежей из одного элемента нет @7..13
    ---
    ");
}

#[test]
fn recovery_reports_several_errors_and_keeps_good_statements() {
    insta::assert_snapshot!(errors("let = 5\nlet y = 2\nfn f() -> Int {\n    let a = )\n    a\n}\nlet z = 3"), @r"
    K0010 ожидалось: образец, найдено: `=` @4..5
    K0010 ожидалось: выражение, найдено: `)` @46..47
    ---
    (let y 2)
    (fn f () -> Int (block a))
    (let z 3)
    ");
}

#[test]
fn statements_need_a_newline_between_them() {
    insta::assert_snapshot!(errors("let x = 1 let y = 2"), @r"
    K0010 ожидалось: перевод строки, найдено: `let` @10..13
    ---
    (let x 1)
    ");
}

#[test]
fn structural_errors() {
    insta::assert_snapshot!(errors("enum E { A B }"), @r"
    K0010 ожидалось: `,` или `}`, найдено: идентификатор `B` @11..12
    ---
    ");
    insta::assert_snapshot!(errors("fn f(x: Int) -> Int {\n    x"), @r"
    K0010 ожидалось: `}`, найдено: конец файла @27..27
    ---
    ");
}
