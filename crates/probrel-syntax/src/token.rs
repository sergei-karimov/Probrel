use logos::{FilterResult, Lexer, Logos};

use crate::Span;

/// Errors produced by the raw lexer; converted to diagnostics in `lexer.rs`.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum LexError {
    #[default]
    UnexpectedChar,
    UnterminatedComment,
    IntOverflow,
    BadEscape,
}

// The crate turns on `state_machine_codegen` of logos (see Cargo.toml), so the
// rules may loop through several states, as the string and the line comment
// do on every escape and non-ASCII character, and skipped tokens may follow
// each other in any number: neither costs a stack frame per step.
#[derive(Logos, Clone, Debug, PartialEq)]
#[logos(skip r"[ \t\r]+")]
#[logos(error = LexError)]
pub enum TokenKind {
    #[token("\n")]
    Newline,
    /// Emitted only for a multi-line comment, which `lex` turns into a
    /// `Newline` (spec § 4.2); single-line block comments are skipped.
    #[token("/*", block_comment)]
    BlockComment,
    /// Never emitted.
    #[regex(r"//[^\n]*", logos::skip, allow_greedy = true)]
    LineComment,

    #[regex(r"[0-9][0-9_]*", lex_int)]
    Int(i64),
    #[regex(r"[0-9][0-9_]*\.[0-9][0-9_]*([eE][+-]?[0-9]+)?", lex_float)]
    #[regex(r"[0-9][0-9_]*[eE][+-]?[0-9]+", lex_float)]
    Float(f64),
    #[regex(r#""([^"\\\n]|\\[^\n])*""#, lex_string)]
    Str(String),
    #[regex(r"[a-z_][a-zA-Z0-9_]*", |lex| lex.slice().to_string())]
    Ident(String),
    #[regex(r"[A-Z][a-zA-Z0-9_]*", |lex| lex.slice().to_string())]
    UIdent(String),

    #[token("enum")]
    Enum,
    #[token("record")]
    Record,
    #[token("fn")]
    Fn,
    #[token("model")]
    Model,
    #[token("let")]
    Let,
    #[token("if")]
    If,
    #[token("else")]
    Else,
    #[token("match")]
    Match,
    #[token("for")]
    For,
    #[token("in")]
    In,
    #[token("true")]
    True,
    #[token("false")]
    False,
    #[token("_", priority = 3)]
    Underscore,

    #[token("(")]
    LParen,
    #[token(")")]
    RParen,
    #[token("[")]
    LBracket,
    #[token("]")]
    RBracket,
    #[token("{")]
    LBrace,
    #[token("}")]
    RBrace,
    #[token(",")]
    Comma,
    #[token(":")]
    Colon,
    #[token(".")]
    Dot,
    #[token("..")]
    DotDot,
    #[token("->")]
    Arrow,
    #[token("=>")]
    FatArrow,
    #[token("=")]
    Eq,
    #[token("|")]
    Pipe,

    #[token("+")]
    Plus,
    #[token("-")]
    Minus,
    #[token("*")]
    Star,
    #[token("/")]
    Slash,
    #[token("%")]
    Percent,
    #[token("==")]
    EqEq,
    #[token("!=")]
    NotEq,
    #[token("<")]
    Lt,
    #[token("<=")]
    Le,
    #[token(">")]
    Gt,
    #[token(">=")]
    Ge,
    #[token("&&")]
    AndAnd,
    #[token("||")]
    OrOr,
    #[token("!")]
    Bang,

    /// Appended by the layout pass; never produced by logos.
    Eof,

    /// Placeholder for a token logos could not lex; `lex_raw` pushes this
    /// with the error's span after recording the lexer diagnostic, so the
    /// layout pass and the parser see an ordinary (non-continuing) token
    /// instead of silently losing the position. Never produced by logos.
    Error,
}

impl TokenKind {
    /// A line whose last token is one of these continues on the next line (spec § 4.2, rule 2).
    pub fn continues_line(&self) -> bool {
        use TokenKind::*;
        matches!(
            self,
            Plus | Minus
                | Star
                | Slash
                | Percent
                | EqEq
                | NotEq
                | Lt
                | Le
                | Gt
                | Ge
                | AndAnd
                | OrOr
                | Comma
                | Eq
                | Arrow
                | FatArrow
                | Colon
                | LParen
                | LBracket
                | LBrace
                | Pipe
        )
    }

    /// Human-readable description for "expected X, found Y" messages.
    pub fn describe(&self) -> String {
        use TokenKind::*;
        match self {
            Newline => "перевод строки".into(),
            Eof => "конец файла".into(),
            Error => "ошибочный токен".into(),
            Int(n) => format!("число `{n}`"),
            Float(x) => format!("число `{x:?}`"),
            Str(_) => "строка".into(),
            Ident(s) => format!("идентификатор `{s}`"),
            UIdent(s) => format!("идентификатор `{s}`"),
            BlockComment | LineComment => "комментарий".into(),
            other => format!("`{}`", other.text()),
        }
    }

    fn text(&self) -> &'static str {
        use TokenKind::*;
        match self {
            Enum => "enum",
            Record => "record",
            Fn => "fn",
            Model => "model",
            Let => "let",
            If => "if",
            Else => "else",
            Match => "match",
            For => "for",
            In => "in",
            True => "true",
            False => "false",
            Underscore => "_",
            LParen => "(",
            RParen => ")",
            LBracket => "[",
            RBracket => "]",
            LBrace => "{",
            RBrace => "}",
            Comma => ",",
            Colon => ":",
            Dot => ".",
            DotDot => "..",
            Arrow => "->",
            FatArrow => "=>",
            Eq => "=",
            Pipe => "|",
            Plus => "+",
            Minus => "-",
            Star => "*",
            Slash => "/",
            Percent => "%",
            EqEq => "==",
            NotEq => "!=",
            Lt => "<",
            Le => "<=",
            Gt => ">",
            Ge => ">=",
            AndAnd => "&&",
            OrOr => "||",
            Bang => "!",
            Newline | Eof | Error | Int(_) | Float(_) | Str(_) | Ident(_) | UIdent(_)
            | BlockComment | LineComment => "",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

fn block_comment(lex: &mut Lexer<TokenKind>) -> FilterResult<(), LexError> {
    let bytes = lex.remainder().as_bytes();
    let mut depth = 1usize;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"/*") {
            depth += 1;
            i += 2;
        } else if bytes[i..].starts_with(b"*/") {
            depth -= 1;
            i += 2;
            if depth == 0 {
                lex.bump(i);
                // A comment spanning lines separates them like a line break.
                return if bytes[..i].contains(&b'\n') {
                    FilterResult::Emit(())
                } else {
                    FilterResult::Skip
                };
            }
        } else {
            i += 1;
        }
    }
    lex.bump(bytes.len());
    FilterResult::Error(LexError::UnterminatedComment)
}

fn lex_int(lex: &mut Lexer<TokenKind>) -> Result<i64, LexError> {
    lex.slice()
        .replace('_', "")
        .parse()
        .map_err(|_| LexError::IntOverflow)
}

fn lex_float(lex: &mut Lexer<TokenKind>) -> f64 {
    lex.slice()
        .replace('_', "")
        .parse()
        .expect("regex guarantees a valid float")
}

fn lex_string(lex: &mut Lexer<TokenKind>) -> Result<String, LexError> {
    let body = &lex.slice()[1..lex.slice().len() - 1];
    let mut out = String::with_capacity(body.len());
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            _ => return Err(LexError::BadEscape),
        }
    }
    Ok(out)
}
