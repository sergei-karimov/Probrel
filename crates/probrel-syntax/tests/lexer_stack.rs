//! The lexer on a small stack. A token can be megabytes long (a string
//! literal, a comment) and so can a run of tokens the lexer skips; neither may
//! cost a stack frame per character or per skipped token. That has to hold in
//! a build without optimisation too, where no call is turned into a jump:
//! tests are built that way.
//!
//! Every input is lexed on a thread with a 128 KiB stack. A frame per level
//! overflows it within a few hundred levels; the inputs have hundreds of
//! thousands.

use TokenKind::*;
use probrel_syntax::{Diagnostic, Span, Token, TokenKind, lex};

fn lex_on_a_small_stack(src: &str) -> (Vec<Token>, Vec<Diagnostic>) {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(128 * 1024)
            .spawn_scoped(scope, || lex(src))
            .expect("spawn")
            .join()
            .expect("the lexer does not panic")
    })
}

/// Tokens of a source that lexes cleanly, without the trailing `Eof`.
fn tokens(src: &str) -> Vec<Token> {
    let (mut toks, diags) = lex_on_a_small_stack(src);
    assert!(diags.is_empty(), "{:?}", &diags[..diags.len().min(3)]);
    assert_eq!(toks.pop().map(|t| t.kind), Some(Eof));
    toks
}

fn tok(kind: TokenKind, start: usize, end: usize) -> Token {
    Token {
        kind,
        span: Span::new(start, end),
    }
}

fn ident(name: &str, start: usize) -> Token {
    tok(Ident(name.to_owned()), start, start + name.len())
}

/// The only token of the stream, a string literal: its value and its span.
/// Megabytes of text are kept out of the failure message.
fn only_string(toks: Vec<Token>) -> (String, Span) {
    assert_eq!(toks.len(), 1, "{} tokens", toks.len());
    let t = toks.into_iter().next().expect("one token");
    match t.kind {
        Str(value) => (value, t.span),
        other => panic!("not a string: {}", other.describe()),
    }
}

/// Characters of two, three and four bytes: each width takes its own path
/// through the lexer.
const NON_ASCII: &str = "ж€😀ы";

#[test]
fn a_string_of_a_million_non_ascii_characters() {
    let body = NON_ASCII.repeat(250_000);
    assert_eq!(body.chars().count(), 1_000_000);
    let (value, span) = only_string(tokens(&format!("\"{body}\"")));
    assert!(value == body, "the text of the literal changed");
    assert_eq!(span, Span::new(0, body.len() + 2));
}

#[test]
fn a_string_with_300_000_escape_sequences() {
    let (value, span) = only_string(tokens(&format!("\"{}\"", r#"\n\t\"\\"#.repeat(75_000))));
    assert!(value == "\n\t\"\\".repeat(75_000), "wrong text");
    assert_eq!(span, Span::new(0, 600_002));
}

#[test]
fn a_string_that_mixes_escapes_and_non_ascii_characters() {
    let (value, _) = only_string(tokens(&format!("\"{}\"", r"ж\n€a\\😀".repeat(100_000))));
    assert!(value == "ж\n€a\\😀".repeat(100_000), "wrong text");
}

#[test]
fn a_line_comment_of_a_million_non_ascii_characters() {
    let comment = format!("// {}", NON_ASCII.repeat(250_000));
    let src = format!("{comment}\nx");
    assert_eq!(tokens(&src), vec![ident("x", comment.len() + 1)]);
}

#[test]
fn a_line_comment_of_a_million_non_ascii_characters_at_the_end_of_input() {
    let src = format!("x // {}", NON_ASCII.repeat(250_000));
    assert_eq!(tokens(&src), vec![ident("x", 0)]);
}

#[test]
fn three_hundred_thousand_consecutive_block_comments() {
    let src = format!("{}x", "/**/".repeat(300_000));
    assert_eq!(tokens(&src), vec![ident("x", 1_200_000)]);
}

#[test]
fn a_run_of_block_comments_whitespace_and_a_line_comment() {
    // Three kinds of skipped token in turn, 600 001 of them before `x`.
    let run = "/* c */ \t".repeat(300_000);
    let src = format!("{run}// tail\nx");
    assert_eq!(tokens(&src), vec![ident("x", run.len() + 8)]);
}

#[test]
fn three_hundred_thousand_one_line_comments() {
    let src = format!("{}x", "// c\n".repeat(300_000));
    assert_eq!(tokens(&src), vec![ident("x", 1_500_000)]);
}

#[test]
fn three_hundred_thousand_one_line_comments_between_statements() {
    let src = format!("a\n{}b", "// ж\n".repeat(300_000));
    assert_eq!(
        tokens(&src),
        vec![ident("a", 0), tok(Newline, 1, 2), ident("b", 1_800_002)]
    );
}

#[test]
fn a_million_blank_lines() {
    let src = format!("{}x", "\n".repeat(1_000_000));
    assert_eq!(tokens(&src), vec![ident("x", 1_000_000)]);
}

#[test]
fn a_million_blank_lines_between_statements() {
    // The newline that ends the statement is the first of the run.
    let src = format!("a{}b", "\n".repeat(1_000_000));
    assert_eq!(
        tokens(&src),
        vec![ident("a", 0), tok(Newline, 1, 2), ident("b", 1_000_001)]
    );
}

#[test]
fn a_million_blank_lines_before_a_leading_dot() {
    // Rule 3 of the layout looks past the whole run.
    let src = format!("a{}.b", "\n".repeat(1_000_000));
    assert_eq!(
        tokens(&src),
        vec![
            ident("a", 0),
            tok(Dot, 1_000_001, 1_000_002),
            ident("b", 1_000_002)
        ]
    );
}

#[test]
fn a_million_blank_crlf_lines() {
    let src = format!("a{}b", "\r\n".repeat(1_000_000));
    assert_eq!(
        tokens(&src),
        vec![ident("a", 0), tok(Newline, 2, 3), ident("b", 2_000_001)]
    );
}

#[test]
fn three_hundred_thousand_multi_line_block_comments() {
    // A comment that spans lines is a line break, so this is a run of them.
    let src = format!("a{}b", "/*\n*/".repeat(300_000));
    assert_eq!(
        tokens(&src),
        vec![ident("a", 0), tok(Newline, 1, 6), ident("b", 1_500_001)]
    );
}

#[test]
fn a_million_spaces() {
    let src = format!("{}x", " ".repeat(1_000_000));
    assert_eq!(tokens(&src), vec![ident("x", 1_000_000)]);
}

#[test]
fn a_million_tabs_and_carriage_returns() {
    let src = format!("{}x", "\t\r".repeat(500_000));
    assert_eq!(tokens(&src), vec![ident("x", 1_000_000)]);
}

#[test]
fn half_a_million_nested_block_comments() {
    let src = format!("{}{}x", "/*".repeat(500_000), "*/".repeat(500_000));
    assert_eq!(tokens(&src), vec![ident("x", 2_000_000)]);
}

/// The single diagnostic of a source with one lexical error, and its tokens.
fn one_error(src: &str) -> (Diagnostic, Vec<Token>) {
    let (toks, mut diags) = lex_on_a_small_stack(src);
    assert_eq!(diags.len(), 1, "{} diagnostics", diags.len());
    (diags.remove(0), toks)
}

#[test]
fn an_unterminated_string_of_a_million_non_ascii_characters() {
    let src = format!("\"{}", NON_ASCII.repeat(250_000));
    let (diag, toks) = one_error(&src);
    assert_eq!(diag.code, "P0001");
    assert_eq!(diag.span, Span::new(0, src.len()));
    assert!(
        diag.message == format!("неожиданный символ `{src}`"),
        "wrong message"
    );
    assert_eq!(
        toks,
        vec![tok(Error, 0, src.len()), tok(Eof, src.len(), src.len())]
    );
}

#[test]
fn a_bad_escape_after_300_000_good_ones() {
    let src = format!("\"{}\\q\"", r"\n".repeat(300_000));
    let (diag, toks) = one_error(&src);
    assert_eq!(diag.code, "P0004");
    assert_eq!(diag.span, Span::new(0, 600_004));
    assert_eq!(toks.len(), 2);
}

#[test]
fn an_unterminated_comment_after_300_000_block_comments() {
    let src = format!("{}/* {}", "/**/".repeat(300_000), NON_ASCII.repeat(1_000));
    let (diag, toks) = one_error(&src);
    assert_eq!(diag.code, "P0002");
    assert_eq!(diag.span, Span::new(1_200_000, 1_200_002));
    assert_eq!(
        toks,
        vec![
            tok(Error, 1_200_000, src.len()),
            tok(Eof, src.len(), src.len())
        ]
    );
}
