use probrel_syntax::{TokenKind, lex};

/// Renders the token stream compactly: identifiers and numbers verbatim,
/// significant newlines as `⏎`, everything else as its source text.
fn shape(src: &str) -> String {
    let (toks, diags) = lex(src);
    assert!(diags.is_empty(), "{diags:?}");
    toks.iter()
        .filter(|t| t.kind != TokenKind::Eof)
        .map(|t| match &t.kind {
            TokenKind::Ident(s) | TokenKind::UIdent(s) => s.clone(),
            TokenKind::Int(n) => n.to_string(),
            TokenKind::Newline => "⏎".to_string(),
            other => other.describe().trim_matches('`').to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn newline_rules() {
    let cases: &[(&str, &str, &str)] = &[
        ("statements are separated", "a\nb", "a ⏎ b"),
        (
            "blank lines and comment lines collapse",
            "a\n\n// c\n\nb",
            "a ⏎ b",
        ),
        (
            "leading and trailing newlines vanish or collapse",
            "\n\na\n\n",
            "a ⏎",
        ),
        ("rule 1: inside parentheses", "f(a,\nb\n)", "f ( a , b )"),
        ("rule 1: inside brackets", "[1\n2]", "[ 1 2 ]"),
        ("rule 1: braces keep newlines", "{\na\nb\n}", "{ a ⏎ b ⏎ }"),
        (
            "rule 1: braces inside parens keep newlines",
            "f(|x| {\na\nb\n})",
            "f ( | x | { a ⏎ b ⏎ } )",
        ),
        ("rule 2: trailing binary operator", "a +\nb", "a + b"),
        ("rule 2: trailing ||", "a ||\nb", "a || b"),
        ("rule 2: trailing =", "let x =\n1", "let x = 1"),
        ("rule 2: trailing =>", "A =>\n1", "A => 1"),
        ("rule 2: trailing ->", "fn f() ->\nInt", "fn f ( ) -> Int"),
        ("rule 2: trailing comma", "a,\nb", "a , b"),
        ("rule 2: trailing colon", "x:\nInt", "x : Int"),
        ("rule 2: trailing pipe", "|x|\nx", "| x | x"),
        (
            "rule 3: leading dot",
            "xs\n.map(f)\n.len",
            "xs . map ( f ) . len",
        ),
        (
            "multi-line block comment separates statements",
            "let x = 1 /* c\n*/ let y = 2",
            "let x = 1 ⏎ let y = 2",
        ),
        ("single-line block comment does not", "a /* c */ b", "a b"),
        (
            "multi-line block comment inside parentheses",
            "f(a /* c\n*/, b)",
            "f ( a , b )",
        ),
        (
            "multi-line block comment inside braces",
            "{ a /* c\n*/ b }",
            "{ a ⏎ b }",
        ),
        (
            "multi-line block comment after an operator",
            "a + /* c\n*/ b",
            "a + b",
        ),
        (
            "comment-only lines collapse with neighbours",
            "a\n/* c\n*/\nb",
            "a ⏎ b",
        ),
        ("leading minus starts a new statement", "a\n-b", "a ⏎ - b"),
        (
            "closing brace then else keeps the newline for the parser",
            "}\nelse",
            "} ⏎ else",
        ),
    ];
    for (name, src, expected) in cases {
        assert_eq!(&shape(src), expected, "case: {name}");
    }
}
