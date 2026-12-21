use super::{PResult, Parser};
use crate::ast::{Ident, Lit, Pattern, PatternKind};
use crate::codes;
use crate::token::TokenKind;

impl Parser {
    pub(super) fn pattern(&mut self) -> PResult<Pattern> {
        self.guard_nesting(Self::pattern_impl)
    }

    fn pattern_impl(&mut self) -> PResult<Pattern> {
        let start = self.span();
        let kind = match self.peek().clone() {
            TokenKind::Underscore => {
                self.bump();
                PatternKind::Wildcard
            }
            TokenKind::Ident(name) => {
                self.bump();
                PatternKind::Var(name)
            }
            TokenKind::Int(_)
            | TokenKind::Float(_)
            | TokenKind::Str(_)
            | TokenKind::True
            | TokenKind::False => PatternKind::Lit(self.literal()?),
            TokenKind::Minus => {
                self.bump();
                match self.peek().clone() {
                    TokenKind::Int(n) => {
                        self.bump();
                        PatternKind::Lit(Lit::Int(-n))
                    }
                    TokenKind::Float(x) => {
                        self.bump();
                        PatternKind::Lit(Lit::Float(-x))
                    }
                    _ => return self.error_expected("число после `-`"),
                }
            }
            TokenKind::UIdent(name) => {
                let name = Ident {
                    name,
                    span: self.bump().span,
                };
                let mut args = Vec::new();
                if self.eat(&TokenKind::LParen) {
                    loop {
                        args.push(self.pattern()?);
                        if !self.eat(&TokenKind::Comma) || self.at(&TokenKind::RParen) {
                            break;
                        }
                    }
                    self.expect(&TokenKind::RParen, "`,` или `)`")?;
                }
                self.grow(start)?;
                PatternKind::Ctor { name, args }
            }
            TokenKind::LParen => {
                self.bump();
                let mut elems = Vec::new();
                let mut trailing_comma = false;
                while !self.at(&TokenKind::RParen) {
                    elems.push(self.pattern()?);
                    trailing_comma = self.eat(&TokenKind::Comma);
                    if !trailing_comma {
                        break;
                    }
                }
                let end = self.expect(&TokenKind::RParen, "`,` или `)`")?;
                match elems.len() {
                    0 => PatternKind::Lit(Lit::Unit),
                    1 if trailing_comma => {
                        self.error_at(
                            codes::ONE_TUPLE,
                            "кортежей из одного элемента нет",
                            start.to(end),
                        );
                        return Err(());
                    }
                    // Parentheses leave no node.
                    1 => return Ok(elems.pop().expect("one element")),
                    _ => {
                        self.grow(start)?;
                        PatternKind::Tuple(elems)
                    }
                }
            }
            _ => return self.error_expected("образец"),
        };
        // A pattern without sub-patterns is a level; the others have counted
        // themselves already, and are at least that tall.
        self.leaf();
        Ok(Pattern {
            kind,
            span: start.to(self.prev_span()),
        })
    }

    /// Consumes one literal token (not `()`).
    pub(super) fn literal(&mut self) -> PResult<Lit> {
        let lit = match self.peek().clone() {
            TokenKind::Int(n) => Lit::Int(n),
            TokenKind::Float(x) => Lit::Float(x),
            TokenKind::Str(s) => Lit::Str(s),
            TokenKind::True => Lit::Bool(true),
            TokenKind::False => Lit::Bool(false),
            _ => return self.error_expected("литерал"),
        };
        self.bump();
        Ok(lit)
    }
}
