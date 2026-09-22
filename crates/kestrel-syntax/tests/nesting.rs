use kestrel_syntax::parse;

// F2: deeply nested input must not overflow the stack. The parser bounds
// recursion through `expr`, `block`, `pattern` and `type_expr` at 256 active
// levels and reports exactly one K0012 instead of crashing (spec § 8).

#[test]
fn ten_thousand_nested_braces_report_one_diagnostic_and_do_not_panic() {
    let src = format!("{}{}", "{".repeat(10_000), "}".repeat(10_000));
    let r = parse(&src);
    let codes: Vec<&str> = r.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, vec!["K0012"], "{:#?}", r.diagnostics);
}

#[test]
fn ten_thousand_nested_parens_report_one_diagnostic_and_do_not_panic() {
    let src = format!("let x = {}1{}", "(".repeat(10_000), ")".repeat(10_000));
    let r = parse(&src);
    let codes: Vec<&str> = r.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, vec!["K0012"], "{:#?}", r.diagnostics);
}

#[test]
fn two_hundred_nested_blocks_parse_with_no_diagnostics() {
    let src = format!("{}{}", "{".repeat(200), "}".repeat(200));
    let r = parse(&src);
    assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
}

// Self-recursion that does not pass through `expr` (unary operators, `else
// if` chains) must be bounded too.

#[test]
fn hundred_thousand_unary_minuses_report_one_diagnostic_and_do_not_panic() {
    let src = format!("let x = {}1", "-".repeat(100_000));
    let r = parse(&src);
    let codes: Vec<&str> = r.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, vec!["K0012"], "{:#?}", r.diagnostics);
}

#[test]
fn ten_thousand_else_ifs_report_one_diagnostic_and_do_not_panic() {
    let src = format!("if a {{ 1 }}{}", " else if a { 1 }".repeat(10_000));
    let r = parse(&src);
    let codes: Vec<&str> = r.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, vec!["K0012"], "{:#?}", r.diagnostics);
}

#[test]
fn two_hundred_unary_minuses_parse_with_no_diagnostics() {
    let src = format!("let x = {}1", "-".repeat(200));
    let r = parse(&src);
    assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
}
