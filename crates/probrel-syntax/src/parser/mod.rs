//! Hand-written recursive-descent parser (spec § 4.3). Expressions use Pratt
//! parsing (`expr.rs`). Errors are recorded as diagnostics and the parser
//! recovers at the next statement boundary (spec § 8).

mod expr;
mod pattern;
mod types;

use std::mem::discriminant;

use crate::ast::*;
use crate::token::{Token, TokenKind};
use crate::{Diagnostic, Span, codes, lex, with_big_stack};

pub struct ParseResult {
    pub program: Program,
    pub diagnostics: Vec<Diagnostic>,
}

/// Lexes and parses a whole source file. Lexer and parser diagnostics are
/// returned together, in source order of discovery.
///
/// Runs through `with_big_stack`: the nesting bound (P0012, `MAX_NESTING`)
/// keeps recursion finite, but that many real stack frames of recursive
/// descent must not depend on the caller's own stack budget.
///
/// The tree that comes back, with or without diagnostics, is at most
/// `MAX_NESTING` levels deep (see `Parser::height` for what a level is), so a
/// pass that recurses over it, its destructor included, needs a bounded stack.
pub fn parse(src: &str) -> ParseResult {
    with_big_stack(|| {
        let (tokens, mut diagnostics) = lex(src);
        let mut parser = Parser::new(tokens);
        let program = parser.program();
        diagnostics.extend(parser.diags);
        ParseResult {
            program,
            diagnostics,
        }
    })
}

/// Parses a single type, e.g. `(List<A>, (A) -> B) -> List<B>` (used for the
/// prelude's built-in signatures). The whole input must be one type.
pub fn parse_type(src: &str) -> Result<TypeExpr, Vec<Diagnostic>> {
    let (tokens, mut diagnostics) = lex(src);
    let mut parser = Parser::new(tokens);
    let ty = parser.type_expr();
    if ty.is_ok() {
        parser.skip_newlines();
        if !parser.at_eof() {
            let _ = parser.error_expected::<()>("конец типа");
        }
    }
    diagnostics.extend(parser.diags);
    match ty {
        Ok(ty) if diagnostics.is_empty() => Ok(ty),
        _ => Err(diagnostics),
    }
}

/// `Err(())` means a diagnostic has already been recorded.
type PResult<T> = Result<T, ()>;

/// The nesting bound (spec § 8). Past it we report P0012 instead of building a
/// tree too deep to parse, print or check recursively. It limits two counts:
///
/// - `Parser::depth`, the recursion of the parser itself: nested calls to
///   `expr`, `block`, `pattern`, `type_expr`, unary and `else if`
///   self-recursion, plus one per link of the operator, call or field chain
///   being parsed. Parsing that deep fits `with_big_stack`'s stack.
/// - `Parser::height`, the tree: nothing the parser builds is more than
///   `MAX_NESTING` levels tall.
///
/// One count does not give the other. A chain is built from its first operand
/// upwards, in a loop: the operand parsed first ends up deepest, under links
/// the recursion count had not seen when the operand was parsed. And a pair
/// of parentheses is a call to `expr` that leaves no node in the tree.
///
/// High enough for a thousand-term sum.
const MAX_NESTING: usize = 1024;

/// A bracket kind tracked by `recover` (see `Parser::unclosed_delims`).
#[derive(Clone, Copy, PartialEq)]
enum Delim {
    Paren,
    Bracket,
    Brace,
}

/// Handles a `)` or `]` during recovery: pops down to the nearest open
/// delimiter of the same kind, unless an open `{` lies in between — then the
/// closer is stray and the stack is left untouched (see `Parser::recover`).
fn close_within_braces(stack: &mut Vec<Delim>, kind: Delim) {
    let braces_start = stack
        .iter()
        .rposition(|d| *d == Delim::Brace)
        .map_or(0, |i| i + 1);
    if let Some(i) = stack[braces_start..].iter().rposition(|d| *d == kind) {
        stack.truncate(braces_start + i);
    }
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    diags: Vec<Diagnostic>,
    /// Count of currently active `expr`/`block`/`pattern`/`type_expr` calls;
    /// see `guard_nesting`.
    depth: usize,
    /// Height, in levels, of the tallest subtree finished so far in the scope
    /// being parsed (see `subtree`); `grow` turns it into the height of the
    /// node built over those subtrees.
    ///
    /// A level is an expression, a pattern, a type expression or a block. A
    /// block used as an expression is one level, not two. Statements,
    /// arguments and match arms are no levels: they never nest in themselves.
    ///
    /// Every function that builds a node finds the tally empty: it runs first
    /// in the scope of `guard_nesting`, `binary` or `postfix`. A new node kind
    /// must keep that, or it would count its elder siblings as children.
    height: usize,
    /// Set once P0012 has been reported, so a deep cascade of unwinding
    /// `Err`s never produces more than one diagnostic.
    too_deep_reported: bool,
    record_literals: bool,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Parser {
        Parser {
            tokens,
            pos: 0,
            diags: Vec::new(),
            depth: 0,
            height: 0,
            too_deep_reported: false,
            record_literals: true,
        }
    }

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

    /// Wraps a call to one of the four recursive entry points (`expr`,
    /// `block`, `pattern`, `type_expr`) with a shared nesting bound, so that
    /// pathologically deep input reports one P0012 and unwinds instead of
    /// overflowing the stack. The counter is restored on every return path,
    /// including the early `Err` below, because it never uses `?` itself.
    ///
    /// What an entry point parses is one subtree, so it also gets a height
    /// tally of its own.
    fn guard_nesting<T>(&mut self, f: impl FnOnce(&mut Self) -> PResult<T>) -> PResult<T> {
        let saved = self.depth;
        let result = self.subtree(|p| p.enter_level().and_then(|()| f(p)));
        self.depth = saved;
        result
    }

    /// Adds one level of parser recursion, reporting P0012 (once) past the
    /// bound. The caller restores `depth` to its saved value when the level ends.
    fn enter_level(&mut self) -> PResult<()> {
        self.depth += 1;
        if self.depth <= MAX_NESTING {
            return Ok(());
        }
        let span = self.span();
        self.too_deep(span);
        Err(())
    }

    /// Runs `f` with an empty height tally and afterwards raises the
    /// enclosing tally to the height of what `f` built. Without it a node
    /// would count the subtrees parsed before it, its elder siblings, among
    /// its children.
    fn subtree<T>(&mut self, f: impl FnOnce(&mut Self) -> PResult<T>) -> PResult<T> {
        let enclosing = std::mem::take(&mut self.height);
        let result = f(self);
        self.height = match result {
            Ok(_) => enclosing.max(self.height),
            // Whatever a failed parse built is dropped: it is in no tree.
            Err(()) => enclosing,
        };
        result
    }

    /// Counts the node about to be built over everything parsed in this scope,
    /// or reports P0012 at `at`, the token that makes it a node, if the node
    /// would be taller than the bound. Called before the node exists: a tree
    /// too deep to walk is too deep to drop as well.
    fn grow(&mut self, at: Span) -> PResult<()> {
        if self.height >= MAX_NESTING {
            self.too_deep(at);
            return Err(());
        }
        self.height += 1;
        Ok(())
    }

    /// Counts a node that has no children.
    fn leaf(&mut self) {
        self.height = self.height.max(1);
    }

    /// Reports P0012, once per file: every level of an unwinding recursion
    /// would repeat it.
    fn too_deep(&mut self, span: Span) {
        if !self.too_deep_reported {
            self.too_deep_reported = true;
            self.error_at(
                codes::TOO_DEEP,
                format!("слишком глубокая вложенность (больше {MAX_NESTING} уровней)"),
                span,
            );
        }
    }

    /// The delimiters opened (by kind) in `tokens[start..self.pos]` that are
    /// still unclosed at the current position: the broken statement's own
    /// open brackets, which `recover` must consume through their matching
    /// closers before it may sync on a bare `Newline` or the enclosing
    /// block's `}` (spec § 8) — otherwise a `}` that actually belongs to an
    /// already-open `match`/call inside the statement (e.g. `f(|x| match x
    /// { ... })`) would be mistaken for the enclosing block's own closer.
    fn unclosed_delims(&self, start: usize) -> Vec<Delim> {
        let mut stack = Vec::new();
        for tok in &self.tokens[start..self.pos] {
            match tok.kind {
                TokenKind::LParen => stack.push(Delim::Paren),
                TokenKind::LBracket => stack.push(Delim::Bracket),
                TokenKind::LBrace => stack.push(Delim::Brace),
                TokenKind::RParen if stack.last() == Some(&Delim::Paren) => {
                    stack.pop();
                }
                TokenKind::RBracket if stack.last() == Some(&Delim::Bracket) => {
                    stack.pop();
                }
                TokenKind::RBrace if stack.last() == Some(&Delim::Brace) => {
                    stack.pop();
                }
                _ => {}
            }
        }
        stack
    }

    /// Skips to the end of the current statement: past the next `Newline`
    /// once every delimiter opened since `start` (the token position where
    /// the failed statement began) has been closed again, or up to (not
    /// past) a `}` closing the enclosing block when `in_block`. Always makes
    /// progress unless already at such a `}` or `Eof`.
    ///
    /// Mismatched closers are resolved with braces dominating: a `}` closes
    /// every paren/bracket still open inside it (so a missing `)` cannot make
    /// recovery swallow the enclosing block's `}` and the rest of the file),
    /// while a `)`/`]` never closes across an open `{` — there it is a stray
    /// token and is skipped.
    fn recover(&mut self, start: usize, in_block: bool) {
        let mut stack = self.unclosed_delims(start);
        loop {
            match self.peek() {
                TokenKind::Eof => return,
                TokenKind::Newline if stack.is_empty() => {
                    self.bump();
                    return;
                }
                TokenKind::LParen => stack.push(Delim::Paren),
                TokenKind::LBracket => stack.push(Delim::Bracket),
                TokenKind::LBrace => stack.push(Delim::Brace),
                TokenKind::RParen => close_within_braces(&mut stack, Delim::Paren),
                TokenKind::RBracket => close_within_braces(&mut stack, Delim::Bracket),
                TokenKind::RBrace => {
                    while matches!(stack.last(), Some(Delim::Paren | Delim::Bracket)) {
                        stack.pop();
                    }
                    if stack.pop().is_none() && in_block {
                        // No brace of this statement is open: this `}` closes
                        // the enclosing block, which must see it.
                        return;
                    }
                }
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
            let start = self.pos;
            // Items do not nest in one another: each is a tree of its own.
            self.height = 0;
            match self.top_level() {
                Ok(item) => {
                    items.push(item);
                    self.end_of_statement(start, false);
                }
                Err(()) => self.recover(start, false),
            }
            self.skip_newlines();
        }
        Program { items }
    }

    /// After a statement starting at token `start`: require `Newline`,
    /// `Eof`, or (in a block) `}`.
    fn end_of_statement(&mut self, start: usize, in_block: bool) {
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
                self.recover(start, in_block);
            }
        }
    }

    fn top_level(&mut self) -> PResult<TopLevel> {
        match self.peek() {
            TokenKind::Enum => self.enum_decl().map(TopLevel::Enum),
            TokenKind::Record => self.record_decl().map(TopLevel::Record),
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

    fn record_decl(&mut self) -> PResult<RecordDecl> {
        let start = self.bump().span; // `record`
        let name = self.uident()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        self.skip_newlines();
        let mut fields = Vec::new();
        while !self.at(&TokenKind::RBrace) {
            let field_name = self.ident()?;
            self.expect(&TokenKind::Colon, "`:` и тип поля")?;
            let ty = self.type_expr()?;
            fields.push(RecordField {
                span: field_name.span.to(ty.span),
                name: field_name,
                ty,
            });
            self.skip_newlines();
            if !self.eat(&TokenKind::Comma) {
                break;
            }
            self.skip_newlines();
        }
        let end = self.expect(&TokenKind::RBrace, "`,` или `}`")?;
        Ok(RecordDecl {
            name,
            fields,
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
        self.guard_nesting(Self::block_impl)
    }

    fn block_impl(&mut self) -> PResult<Block> {
        let start = self.expect(&TokenKind::LBrace, "`{`")?;
        let mut stmts = Vec::new();
        self.skip_newlines();
        while !self.at(&TokenKind::RBrace) && !self.at_eof() {
            let stmt_start = self.pos;
            // A statement that fails leaves nothing in the block, so it must
            // leave nothing in the block's height either.
            match self.subtree(Self::stmt) {
                Ok(s) => {
                    stmts.push(s);
                    self.end_of_statement(stmt_start, true);
                }
                Err(()) => self.recover(stmt_start, true),
            }
            self.skip_newlines();
        }
        let end = self.expect(&TokenKind::RBrace, "`}`")?;
        self.grow(start)?;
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
                let iter = self.scrutinee(Self::expr)?;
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

    fn scrutinee<T>(&mut self, parse: fn(&mut Self) -> PResult<T>) -> PResult<T> {
        let saved = self.record_literals;
        self.record_literals = false;
        let result = parse(self);
        self.record_literals = saved;
        result
    }
}
