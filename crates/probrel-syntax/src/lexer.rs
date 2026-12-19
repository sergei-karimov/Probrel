use logos::Logos;

use crate::token::{LexError, Token, TokenKind};
use crate::{Diagnostic, Span, codes};

/// Tokenizes `src` and applies the newline rules of spec § 4.2.
/// The result always ends with exactly one `Eof` token.
pub fn lex(src: &str) -> (Vec<Token>, Vec<Diagnostic>) {
    let mut diags = Vec::new();
    let raw = lex_raw(src, &mut diags);
    (layout(raw, src.len()), diags)
}

fn lex_raw(src: &str, diags: &mut Vec<Diagnostic>) -> Vec<Token> {
    let mut lexer = TokenKind::lexer(src);
    let mut out = Vec::new();
    while let Some(result) = lexer.next() {
        let span = Span::new(lexer.span().start, lexer.span().end);
        match result {
            // A multi-line block comment acts as one source newline, so the
            // layout rules below apply to it like to any other line break.
            Ok(TokenKind::BlockComment) => out.push(Token {
                kind: TokenKind::Newline,
                span,
            }),
            Ok(kind) => out.push(Token { kind, span }),
            Err(err) => {
                diags.push(lex_error(err, span, lexer.slice()));
                // Keep a placeholder so the layout pass sees an ordinary,
                // non-continuing token here instead of silently dropping
                // the position (spec § 8): otherwise rule 2 would delete
                // the following newline and glue the next line onto the
                // broken statement.
                out.push(Token {
                    kind: TokenKind::Error,
                    span,
                });
            }
        }
    }
    out
}

fn lex_error(err: LexError, span: Span, slice: &str) -> Diagnostic {
    match err {
        LexError::UnexpectedChar => Diagnostic::new(
            codes::UNEXPECTED_CHAR,
            format!("неожиданный символ `{slice}`"),
            span,
        ),
        LexError::UnterminatedComment => Diagnostic::new(
            codes::UNTERMINATED_COMMENT,
            "незакрытый блочный комментарий",
            Span::new(span.start as usize, span.start as usize + 2),
        ),
        LexError::IntOverflow => Diagnostic::new(
            codes::INT_OVERFLOW,
            format!("целое число `{slice}` не помещается в Int (i64)"),
            span,
        ),
        LexError::BadEscape => Diagnostic::new(
            codes::BAD_ESCAPE,
            "некорректная escape-последовательность; допустимы \\n \\t \\\" \\\\",
            span,
        ),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Delim {
    Paren,
    Bracket,
    Brace,
}

/// Drops every `Newline` that does not end a statement (spec § 4.2).
fn layout(raw: Vec<Token>, src_len: usize) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::with_capacity(raw.len() + 1);
    let mut stack: Vec<Delim> = Vec::new();
    let mut ahead = Lookahead::new(&raw);
    for (i, tok) in raw.iter().enumerate() {
        match tok.kind {
            TokenKind::Newline => {
                if keep_newline(&out, &stack, ahead.significant_after(i)) {
                    out.push(tok.clone());
                }
                continue;
            }
            TokenKind::LParen => stack.push(Delim::Paren),
            TokenKind::LBracket => stack.push(Delim::Bracket),
            TokenKind::LBrace => stack.push(Delim::Brace),
            TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                // Mismatched closers are reported by the parser; here we only track depth.
                stack.pop();
            }
            _ => {}
        }
        out.push(tok.clone());
    }
    // The bound that keeps the pass linear in the number of tokens.
    debug_assert!(
        ahead.steps <= raw.len(),
        "the lookahead took {} steps over {} tokens",
        ahead.steps,
        raw.len()
    );
    out.push(Token {
        kind: TokenKind::Eof,
        span: Span::new(src_len, src_len),
    });
    out
}

/// Finds the first token after a position that is not a `Newline` (rule 3
/// needs it), for positions asked in increasing order.
///
/// Every newline of a run has the same answer. Scanning the run again from
/// each of its newlines made the layout quadratic in the length of the run:
/// 200 000 blank lines took seconds. The cursor never moves back, so a token
/// is stepped over at most once however often the question is asked.
struct Lookahead<'a> {
    raw: &'a [Token],
    /// Where the last scan stopped: at a token that is not a newline, or at
    /// the end. Everything between the position it started after and here is
    /// a newline, so the answer holds for those positions too.
    next: usize,
    /// Tokens stepped over so far; `layout` and the tests check the bound.
    steps: usize,
}

impl<'a> Lookahead<'a> {
    fn new(raw: &'a [Token]) -> Self {
        Lookahead {
            raw,
            next: 0,
            steps: 0,
        }
    }

    fn significant_after(&mut self, i: usize) -> Option<&'a TokenKind> {
        if self.next <= i {
            self.next = i + 1;
            while self
                .raw
                .get(self.next)
                .is_some_and(|t| t.kind == TokenKind::Newline)
            {
                self.next += 1;
                self.steps += 1;
            }
        }
        self.raw.get(self.next).map(|t| &t.kind)
    }
}

fn keep_newline(out: &[Token], stack: &[Delim], next: Option<&TokenKind>) -> bool {
    // Rule 1: inside ( ) or [ ] newlines are insignificant; inside { } they are.
    if matches!(stack.last(), Some(Delim::Paren | Delim::Bracket)) {
        return false;
    }
    // Leading newlines and runs of newlines collapse.
    let Some(last) = out.last() else { return false };
    if last.kind == TokenKind::Newline {
        return false;
    }
    // Rule 2: the line ends with an operator or an opening token.
    if last.kind.continues_line() {
        return false;
    }
    // Rule 3: the next line starts with `.`.
    if next == Some(&TokenKind::Dot) {
        return false;
    }
    true
}

#[cfg(test)]
mod tests;
