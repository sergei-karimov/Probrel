//! Hand-written recursive-descent parser (spec § 4.3). Expressions use Pratt
//! parsing (`expr.rs`). Errors are recorded as diagnostics and the parser
//! recovers at the next statement boundary (spec § 8).

mod expr;
mod pattern;
mod types;

use std::mem::discriminant;

use crate::ast::*;
use crate::token::{Token, TokenKind};
use crate::{Diagnostic, Span, codes, lex};

pub struct ParseResult {
    pub program: Program,
    pub diagnostics: Vec<Diagnostic>,
}

/// Lexes and parses a whole source file. Lexer and parser diagnostics are
/// returned together, in source order of discovery.
pub fn parse(src: &str) -> ParseResult {
    let (tokens, mut diagnostics) = lex(src);
    let mut parser = Parser {
        tokens,
        pos: 0,
        diags: Vec::new(),
    };
    let program = parser.program();
    diagnostics.extend(parser.diags);
    ParseResult {
        program,
        diagnostics,
    }
}

/// `Err(())` means a diagnostic has already been recorded.
type PResult<T> = Result<T, ()>;

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    diags: Vec<Diagnostic>,
}

impl Parser {
    // ---- token cursor ----

    fn peek(&self) -> &TokenKind {
        &self.tokens[self.pos].kind
    }

    fn span(&self) -> Span {
        self.tokens[self.pos].span
    }

    /// Span of the most recently consumed token.
    fn prev_span(&self) -> Span {
        self.tokens[self.pos.saturating_sub(1)].span
    }

    fn at(&self, kind: &TokenKind) -> bool {
        discriminant(self.peek()) == discriminant(kind)
    }

    fn at_eof(&self) -> bool {
        self.at(&TokenKind::Eof)
    }

    fn bump(&mut self) -> Token {
        let tok = self.tokens[self.pos].clone();
        if tok.kind != TokenKind::Eof {
            self.pos += 1;
        }
        tok
    }

    fn eat(&mut self, kind: &TokenKind) -> bool {
        if self.at(kind) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, kind: &TokenKind, what: &str) -> PResult<Span> {
        if self.at(kind) {
            Ok(self.bump().span)
        } else {
            self.error_expected(what)
        }
    }

    fn skip_newlines(&mut self) {
        while self.at(&TokenKind::Newline) {
            self.bump();
        }
    }

    // ---- diagnostics and recovery ----

    fn error_expected<T>(&mut self, what: &str) -> PResult<T> {
        // The lexer already reported a diagnostic for this position; do not
        // add a second one (spec § 8). Normal statement recovery still runs.
        if self.at(&TokenKind::Error) {
            return Err(());
        }
        let found = self.peek().describe();
        let span = self.span();
        self.diags.push(Diagnostic::new(
            codes::EXPECTED,
            format!("ожидалось: {what}, найдено: {found}"),
            span,
        ));
        Err(())
    }

    fn error_at(&mut self, code: &'static str, message: impl Into<String>, span: Span) {
        self.diags.push(Diagnostic::new(code, message, span));
    }

    /// Skips to the end of the current statement: past the next `Newline` at
    /// nesting depth 0, or up to (not past) a `}` closing the enclosing block
    /// when `in_block`. Always makes progress unless already at such a `}` or `Eof`.
    fn recover(&mut self, in_block: bool) {
        let mut depth = 0usize;
        loop {
            match self.peek() {
                TokenKind::Eof => return,
                TokenKind::Newline if depth == 0 => {
                    self.bump();
                    return;
                }
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace if depth > 0 => {
                    depth -= 1
                }
                TokenKind::RBrace if in_block => return,
                _ => {}
            }
            self.bump();
        }
    }

    // ---- identifiers ----

    fn ident(&mut self) -> PResult<Ident> {
        match self.peek().clone() {
            TokenKind::Ident(name) => Ok(Ident {
                name,
                span: self.bump().span,
            }),
            _ => self.error_expected("имя с маленькой буквы"),
        }
    }

    fn uident(&mut self) -> PResult<Ident> {
        match self.peek().clone() {
            TokenKind::UIdent(name) => Ok(Ident {
                name,
                span: self.bump().span,
            }),
            _ => self.error_expected("имя с заглавной буквы"),
        }
    }

    // ---- program, items, statements ----

    fn program(&mut self) -> Program {
        let mut items = Vec::new();
        self.skip_newlines();
        while !self.at_eof() {
            match self.top_level() {
                Ok(item) => {
                    items.push(item);
                    self.end_of_statement(false);
                }
                Err(()) => self.recover(false),
            }
            self.skip_newlines();
        }
        Program { items }
    }

    /// After a statement: require `Newline`, `Eof`, or (in a block) `}`.
    fn end_of_statement(&mut self, in_block: bool) {
        match self.peek() {
            TokenKind::Newline => {
                self.bump();
            }
            TokenKind::Eof => {}
            TokenKind::RBrace if in_block => {}
            _ => {
                let what = if in_block {
                    "перевод строки или `}`"
                } else {
                    "перевод строки"
                };
                let _ = self.error_expected::<()>(what);
                self.recover(in_block);
            }
        }
    }

    fn top_level(&mut self) -> PResult<TopLevel> {
        match self.peek() {
            TokenKind::Enum => self.enum_decl().map(TopLevel::Enum),
            TokenKind::Fn => self.fn_decl(FnKind::Fn).map(TopLevel::Fn),
            TokenKind::Model => self.fn_decl(FnKind::Model).map(TopLevel::Fn),
            _ => self.stmt().map(TopLevel::Stmt),
        }
    }

    fn enum_decl(&mut self) -> PResult<EnumDecl> {
        let start = self.bump().span; // `enum`
        let name = self.uident()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        self.skip_newlines();
        let mut variants = Vec::new();
        while !self.at(&TokenKind::RBrace) {
            let vname = self.uident()?;
            let mut fields = Vec::new();
            if self.eat(&TokenKind::LParen) {
                loop {
                    fields.push(self.type_expr()?);
                    if !self.eat(&TokenKind::Comma) || self.at(&TokenKind::RParen) {
                        break;
                    }
                }
                self.expect(&TokenKind::RParen, "`)`")?;
            }
            variants.push(Variant {
                span: vname.span.to(self.prev_span()),
                name: vname,
                fields,
            });
            self.skip_newlines();
            if !self.eat(&TokenKind::Comma) {
                break;
            }
            self.skip_newlines();
        }
        let end = self.expect(&TokenKind::RBrace, "`,` или `}`")?;
        Ok(EnumDecl {
            name,
            variants,
            span: start.to(end),
        })
    }

    fn fn_decl(&mut self, kind: FnKind) -> PResult<FnDecl> {
        let start = self.bump().span; // `fn` / `model`
        let name = self.ident()?;
        let mut generics = Vec::new();
        if self.eat(&TokenKind::Lt) {
            loop {
                generics.push(self.uident()?);
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            self.expect(&TokenKind::Gt, "`>`")?;
        }
        self.expect(&TokenKind::LParen, "`(`")?;
        let mut params = Vec::new();
        while !self.at(&TokenKind::RParen) {
            let pname = self.ident()?;
            self.expect(&TokenKind::Colon, "`:` и тип параметра")?;
            let ty = self.type_expr()?;
            params.push(Param {
                span: pname.span.to(ty.span),
                name: pname,
                ty,
            });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RParen, "`,` или `)`")?;
        self.expect(&TokenKind::Arrow, "`->` и тип результата")?;
        let ret = self.type_expr()?;
        let body = self.block()?;
        Ok(FnDecl {
            kind,
            span: start.to(body.span),
            name,
            generics,
            params,
            ret,
            body,
        })
    }

    fn block(&mut self) -> PResult<Block> {
        let start = self.expect(&TokenKind::LBrace, "`{`")?;
        let mut stmts = Vec::new();
        self.skip_newlines();
        while !self.at(&TokenKind::RBrace) && !self.at_eof() {
            match self.stmt() {
                Ok(s) => {
                    stmts.push(s);
                    self.end_of_statement(true);
                }
                Err(()) => self.recover(true),
            }
            self.skip_newlines();
        }
        let end = self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(Block {
            stmts,
            span: start.to(end),
        })
    }

    fn stmt(&mut self) -> PResult<Stmt> {
        let start = self.span();
        let kind = match self.peek() {
            TokenKind::Let => {
                self.bump();
                let pat = self.pattern()?;
                let ty = if self.eat(&TokenKind::Colon) {
                    Some(self.type_expr()?)
                } else {
                    None
                };
                self.expect(&TokenKind::Eq, "`=`")?;
                let value = self.expr()?;
                StmtKind::Let { pat, ty, value }
            }
            TokenKind::For => {
                self.bump();
                let pat = self.pattern()?;
                self.expect(&TokenKind::In, "`in`")?;
                let iter = self.expr()?;
                let body = self.block()?;
                StmtKind::For { pat, iter, body }
            }
            _ => StmtKind::Expr(self.expr()?),
        };
        Ok(Stmt {
            kind,
            span: start.to(self.prev_span()),
        })
    }
}
