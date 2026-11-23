use TokenKind::*;
use probrel_syntax::{TokenKind, lex};

/// Token kinds without the trailing `Eof`; panics if the lexer reported errors.
fn kinds(src: &str) -> Vec<TokenKind> {
    let (toks, diags) = lex(src);
    assert!(diags.is_empty(), "unexpected diagnostics: {diags:?}");
    let mut kinds: Vec<TokenKind> = toks.into_iter().map(|t| t.kind).collect();
    assert_eq!(kinds.pop(), Some(Eof));
    kinds
}

fn id(s: &str) -> TokenKind {
    Ident(s.to_string())
}

#[test]
fn keywords_identifiers_and_literals() {
    assert_eq!(
        kinds("let model_x = Victim"),
        vec![Let, id("model_x"), Eq, UIdent("Victim".into())]
    );
    assert_eq!(kinds("_ _x"), vec![Underscore, id("_x")]);
    assert_eq!(
        kinds("1_000 1.5 1e-3 2.5E2"),
        vec![Int(1000), Float(1.5), Float(1e-3), Float(250.0)]
    );
    assert_eq!(kinds(r#""a\n\"b\"""#), vec![Str("a\n\"b\"".into())]);
    assert_eq!(kinds("true false"), vec![True, False]);
}

#[test]
fn operators_prefer_longest_match() {
    assert_eq!(
        kinds("-> => == != <= >= && || | ! = < >"),
        vec![
            Arrow, FatArrow, EqEq, NotEq, Le, Ge, AndAnd, OrOr, Pipe, Bang, Eq, Lt, Gt
        ]
    );
}

#[test]
fn comments_are_skipped_and_block_comments_nest() {
    assert_eq!(
        kinds("a /* x /* y */ z */ b // tail"),
        vec![id("a"), id("b")]
    );
}

#[test]
fn spans_are_byte_offsets() {
    // "// ы" is 5 bytes (the Cyrillic letter takes 2), then '\n' at byte 5.
    let (toks, _) = lex("// ы\nx");
    assert_eq!(toks[0].kind, id("x"));
    assert_eq!(toks[0].span, probrel_syntax::Span::new(6, 7));
}

#[test]
fn lexical_errors_are_reported_with_codes() {
    let cases = [
        ("let x = @", "P0001"),
        ("/* open", "P0002"),
        ("99999999999999999999", "P0003"),
        (r#""\q""#, "P0004"),
    ];
    for (src, code) in cases {
        let (_, diags) = lex(src);
        assert_eq!(diags.len(), 1, "{src}: {diags:?}");
        assert_eq!(diags[0].code, code, "{src}");
    }
}
