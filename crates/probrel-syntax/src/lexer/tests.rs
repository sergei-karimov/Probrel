//! The layout pass on token sequences built by hand: its result, and the work
//! it does on a run of newlines. Timing proves nothing about the second, so
//! the tests count the steps of the lookahead instead.

use TokenKind::*;

use super::*;

/// One-byte tokens at consecutive offsets: a span tells which token it was.
fn tokens(kinds: &[TokenKind]) -> Vec<Token> {
    kinds
        .iter()
        .enumerate()
        .map(|(i, kind)| Token {
            kind: kind.clone(),
            span: Span::new(i, i + 1),
        })
        .collect()
}

/// A statement, a run of `newlines` newlines and a line that starts with `.`:
/// the case in which every newline of the run needs the lookahead.
fn run_before_a_dot(newlines: usize) -> Vec<Token> {
    let mut kinds = vec![Ident("a".into())];
    kinds.extend(std::iter::repeat_n(Newline, newlines));
    kinds.extend([Dot, Ident("b".into())]);
    tokens(&kinds)
}

/// What the lookahead has to return: the first token after `i` that is not a
/// newline, found by scanning from `i`.
fn scan_after(raw: &[Token], i: usize) -> Option<&TokenKind> {
    raw[i + 1..]
        .iter()
        .map(|t| &t.kind)
        .find(|k| **k != Newline)
}

/// The layout as it was when it scanned ahead from every newline: quadratic in
/// the length of a run, and the reference for the result.
fn layout_by_scanning(raw: &[Token], src_len: usize) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::new();
    let mut stack: Vec<Delim> = Vec::new();
    for (i, tok) in raw.iter().enumerate() {
        match tok.kind {
            Newline => {
                if keep_newline(&out, &stack, scan_after(raw, i)) {
                    out.push(tok.clone());
                }
                continue;
            }
            LParen => stack.push(Delim::Paren),
            LBracket => stack.push(Delim::Bracket),
            LBrace => stack.push(Delim::Brace),
            RParen | RBracket | RBrace => {
                stack.pop();
            }
            _ => {}
        }
        out.push(tok.clone());
    }
    out.push(Token {
        kind: Eof,
        span: Span::new(src_len, src_len),
    });
    out
}

/// Calls `check` with every sequence of at most `max_len` of the `alphabet`.
fn for_every_sequence(alphabet: &[TokenKind], max_len: usize, mut check: impl FnMut(&[Token])) {
    let mut digits: Vec<usize> = Vec::new();
    loop {
        let kinds: Vec<TokenKind> = digits.iter().map(|&d| alphabet[d].clone()).collect();
        check(&tokens(&kinds));
        // Count up in base `alphabet.len()`; a carry out of the last digit
        // makes the sequence one token longer.
        let mut i = 0;
        loop {
            if i == digits.len() {
                digits.push(0);
                break;
            }
            digits[i] += 1;
            if digits[i] < alphabet.len() {
                break;
            }
            digits[i] = 0;
            i += 1;
        }
        if digits.len() > max_len {
            return;
        }
    }
}

#[test]
fn the_lookahead_returns_what_a_scan_from_the_position_finds() {
    let alphabet = [Newline, Dot, Ident("a".into())];
    for_every_sequence(&alphabet, 9, |raw| {
        // Asked at every position, and at the newlines only, as the layout
        // does: positions are skipped then.
        for newlines_only in [false, true] {
            let mut ahead = Lookahead::new(raw);
            for i in 0..raw.len() {
                if newlines_only && raw[i].kind != Newline {
                    continue;
                }
                assert_eq!(
                    ahead.significant_after(i),
                    scan_after(raw, i),
                    "position {i} of {raw:?}"
                );
            }
        }
    });
}

#[test]
fn the_lookahead_steps_over_each_newline_of_a_run_once() {
    const RUN: usize = 5_000;
    let raw = run_before_a_dot(RUN);
    let mut ahead = Lookahead::new(&raw);
    for i in 1..=RUN {
        assert_eq!(ahead.significant_after(i), Some(&Dot));
    }
    // From the first newline it walks to the end of the run; the other
    // newlines find the answer there. Scanning from each of them takes
    // RUN * (RUN - 1) / 2 steps: 12 497 500.
    assert_eq!(ahead.steps, RUN - 1);
}

#[test]
fn the_lookahead_never_takes_more_steps_than_there_are_tokens() {
    let alphabet = [Newline, Dot, Ident("a".into())];
    for_every_sequence(&alphabet, 9, |raw| {
        let mut ahead = Lookahead::new(raw);
        for i in 0..raw.len() {
            ahead.significant_after(i);
        }
        assert!(ahead.steps <= raw.len(), "{} steps on {raw:?}", ahead.steps);
    });
}

#[test]
fn layout_keeps_what_scanning_from_every_newline_kept() {
    // Every kind the layout tells apart: a newline, the `.` of rule 3, the
    // three kinds of bracket of rule 1, a token that continues the line
    // (rule 2) and one that does not.
    let alphabet = [
        Newline,
        Dot,
        LParen,
        RParen,
        LBracket,
        LBrace,
        RBrace,
        Plus,
        Ident("a".into()),
    ];
    for_every_sequence(&alphabet, 6, |raw| {
        assert_eq!(
            layout(raw.to_vec(), raw.len()),
            layout_by_scanning(raw, raw.len()),
            "{raw:?}"
        );
    });
}

#[test]
fn layout_of_a_long_run_of_newlines() {
    // In a debug build `layout` checks the bound on the steps itself.
    const RUN: usize = 5_000;
    let before_a_dot = run_before_a_dot(RUN);
    assert_eq!(
        layout(before_a_dot.clone(), RUN + 3),
        layout_by_scanning(&before_a_dot, RUN + 3)
    );

    let mut kinds = vec![Ident("a".into())];
    kinds.extend(std::iter::repeat_n(Newline, RUN));
    kinds.push(Ident("b".into()));
    let between_statements = tokens(&kinds);
    let out = layout(between_statements, RUN + 2);
    // The newline that stays is the first of the run.
    assert_eq!(
        out.iter().map(|t| t.span).collect::<Vec<_>>(),
        vec![
            Span::new(0, 1),
            Span::new(1, 2),
            Span::new(RUN + 1, RUN + 2),
            Span::new(RUN + 2, RUN + 2)
        ]
    );
}
