use probrel_syntax::{parse, program_to_sexpr};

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

// F1: a lexer error must not swallow the next statement's diagnostics. The
// lexer keeps an `Error` placeholder token in place of the bad input, so the
// newline-layout pass still treats the broken line as ended and the parser
// does not add a second diagnostic for the placeholder itself.

#[test]
fn lexer_error_does_not_swallow_next_line() {
    insta::assert_snapshot!(errors("let s = \"привет\" + ☃\nlet x = )"), @r"
    K0001 неожиданный символ `☃` @25..28
    K0010 ожидалось: выражение, найдено: `)` @37..38
    ---
    ");
}

#[test]
fn int_overflow_does_not_cascade() {
    insta::assert_snapshot!(errors("let a = 99999999999999999999\nlet b = 2"), @r"
    K0003 целое число `99999999999999999999` не помещается в Int (i64) @8..28
    ---
    (let b 2)
    ");
}

#[test]
fn bad_escape_does_not_cascade() {
    insta::assert_snapshot!(errors("let s = \"\\q\"\nlet b = 2"), @r#"
    K0004 некорректная escape-последовательность; допустимы \n \t \" \\ @8..12
    ---
    (let b 2)
    "#);
}

// F3: recovery must sync on the enclosing block's own `}`, not on a `}`
// that belongs to an already-open `match` (or other bracket) inside the
// broken statement.

#[test]
fn recovery_does_not_sync_on_matchs_own_brace() {
    insta::assert_snapshot!(
        errors(
            "fn f(r: Role) -> Float {\n    match r {\n        Victim => 3.0\n        Other => )\n        Last => 1.0\n    }\n    2.0\n}\nlet z = 1"
        ),
        @r"
    K0010 ожидалось: выражение, найдено: `)` @78..79
    ---
    (fn f ((r Role)) -> Float (block 2.0))
    (let z 1)
    "
    );
}

#[test]
fn recovery_does_not_sync_on_matchs_brace_inside_a_call_argument() {
    insta::assert_snapshot!(
        errors("let y = f(|x| match x { A => ) })\nlet z = 1"),
        @r"
    K0010 ожидалось: выражение, найдено: `)` @29..30
    ---
    (let z 1)
    "
    );
}

#[test]
fn unterminated_string_does_not_cascade() {
    let r = parse("let s = \"abc\nlet b = 2");
    for d in &r.diagnostics {
        assert!(!d.message.contains("let"), "{:?}", r.diagnostics);
        assert!(!d.message.contains("конец файла"), "{:?}", r.diagnostics);
    }
    assert_eq!(program_to_sexpr(&r.program), "(let b 2)");
}

// A closer that does not match the innermost open delimiter must not be
// swallowed by recovery: braces dominate parens and brackets, so a `}` closes
// every paren/bracket left open inside it, and a `}` with no open brace left
// is the enclosing block's own closer.

#[test]
fn missing_paren_inside_block_does_not_swallow_rest_of_file() {
    insta::assert_snapshot!(errors("fn g() -> Int {\n    let y = f(1, 2\n}\nlet z = 1"), @r"
    K0010 ожидалось: `,` или `)`, найдено: `}` @35..36
    ---
    (fn g () -> Int (block))
    (let z 1)
    ");
}

#[test]
fn missing_bracket_inside_block_does_not_swallow_rest_of_file() {
    insta::assert_snapshot!(errors("fn g() -> Int {\n    let y = [1, 2\n}\nlet z = 1"), @r"
    K0010 ожидалось: `,` или `]`, найдено: `}` @34..35
    ---
    (fn g () -> Int (block))
    (let z 1)
    ");
}

#[test]
fn lexer_error_inside_open_paren_does_not_swallow_rest_of_file() {
    insta::assert_snapshot!(errors("fn g() -> Int {\n    let y = f(1 ☃\n}\nlet z = 1"), @r"
    K0001 неожиданный символ `☃` @32..35
    ---
    (fn g () -> Int (block))
    (let z 1)
    ");
}

#[test]
fn stray_paren_inside_braces_is_skipped_not_matched_across_them() {
    insta::assert_snapshot!(errors("fn f(x: Role) -> Int {\n    let y = g(|v| match v { A => ) })\n    2\n}\nlet z = 1"), @r"
    K0010 ожидалось: выражение, найдено: `)` @56..57
    ---
    (fn f ((x Role)) -> Int (block 2))
    (let z 1)
    ");
}
