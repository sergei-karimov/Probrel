use kestrel_syntax::parse;

// F2: deeply nested input must not overflow the stack. The parser bounds
// AST depth (recursion through `expr`, `block`, `pattern`, `type_expr`, plus
// operator chains) at 1024 levels and reports exactly one K0012 instead of
// crashing (spec § 8).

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

// A left-associative operator chain builds an AST as deep as the chain is
// long, so every operator counts toward the same bound: any tree the parser
// returns stays safe for recursive walks (printer, type checker, lowering).

#[test]
fn fifty_thousand_term_chain_reports_one_diagnostic_and_does_not_panic() {
    let src = format!("let x = 1{}", " + 1".repeat(50_000));
    let r = parse(&src);
    let codes: Vec<&str> = r.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, vec!["K0012"], "{:#?}", r.diagnostics);
}

#[test]
fn fifty_thousand_call_chain_reports_one_diagnostic_and_does_not_panic() {
    let src = format!("let x = f{}", "()".repeat(50_000));
    let r = parse(&src);
    let codes: Vec<&str> = r.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, vec!["K0012"], "{:#?}", r.diagnostics);
}

#[test]
fn fifty_thousand_method_chain_reports_one_diagnostic_and_does_not_panic() {
    let src = format!("let x = xs{}", ".f(1).g".repeat(25_000));
    let r = parse(&src);
    let codes: Vec<&str> = r.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, vec!["K0012"], "{:#?}", r.diagnostics);
}

#[test]
fn thousand_link_call_and_method_chains_parse_and_print() {
    let src = format!(
        "let a = f{}\nlet b = xs{}",
        "()".repeat(999),
        ".f(1)".repeat(999)
    );
    let r = parse(&src);
    assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
    let printed = kestrel_syntax::program_to_sexpr(&r.program);
    assert_eq!(printed.matches("(call ").count(), 999);
    assert_eq!(printed.matches("(mcall ").count(), 999);
}

#[test]
fn thousand_term_chain_parses_and_prints() {
    let src = format!("let x = 1{}", " + 1".repeat(999));
    let r = parse(&src);
    assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
    let printed = kestrel_syntax::program_to_sexpr(&r.program);
    assert_eq!(printed.matches("(+ ").count(), 999);
}
