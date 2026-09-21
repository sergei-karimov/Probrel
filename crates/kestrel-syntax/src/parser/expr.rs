use super::{PResult, Parser};
use crate::ast::*;
use crate::codes;
use crate::token::TokenKind;

impl Parser {
    /// Basic expressions only: literals, names, calls, tuples, lists, blocks.
    /// Operators, methods, lambdas, `if` and `match` arrive in the next task.
    pub(super) fn expr(&mut self) -> PResult<Expr> {
        self.postfix()
    }

    fn postfix(&mut self) -> PResult<Expr> {
        let mut e = self.primary()?;
        while self.at(&TokenKind::LParen) {
            let args = self.args()?;
            let span = e.span.to(self.prev_span());
            e = Expr {
                kind: ExprKind::Call {
                    callee: Box::new(e),
                    args,
                },
                span,
            };
        }
        Ok(e)
    }

    /// `(` expr,* `)` with an optional trailing comma.
    fn args(&mut self) -> PResult<Vec<Expr>> {
        self.expect(&TokenKind::LParen, "`(`")?;
        let mut args = Vec::new();
        while !self.at(&TokenKind::RParen) {
            args.push(self.expr()?);
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RParen, "`,` или `)`")?;
        Ok(args)
    }

    fn primary(&mut self) -> PResult<Expr> {
        let start = self.span();
        let kind = match self.peek().clone() {
            TokenKind::Int(_)
            | TokenKind::Float(_)
            | TokenKind::Str(_)
            | TokenKind::True
            | TokenKind::False => ExprKind::Lit(self.literal()?),
            TokenKind::Ident(name) => {
                self.bump();
                ExprKind::Var(name)
            }
            TokenKind::UIdent(name) => {
                self.bump();
                ExprKind::UName(name)
            }
            TokenKind::LParen => return self.paren_or_tuple(),
            TokenKind::LBracket => {
                self.bump();
                let mut elems = Vec::new();
                while !self.at(&TokenKind::RBracket) {
                    elems.push(self.expr()?);
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokenKind::RBracket, "`,` или `]`")?;
                ExprKind::List(elems)
            }
            TokenKind::LBrace => ExprKind::Block(self.block()?),
            _ => return self.error_expected("выражение"),
        };
        Ok(Expr {
            kind,
            span: start.to(self.prev_span()),
        })
    }

    /// `()` unit, `(e)` grouping, `(a, b, ...)` tuple; `(e,)` is an error.
    fn paren_or_tuple(&mut self) -> PResult<Expr> {
        let start = self.bump().span; // `(`
        if self.at(&TokenKind::RParen) {
            let end = self.bump().span;
            return Ok(Expr {
                kind: ExprKind::Lit(Lit::Unit),
                span: start.to(end),
            });
        }
        let first = self.expr()?;
        if !self.eat(&TokenKind::Comma) {
            self.expect(&TokenKind::RParen, "`,` или `)`")?;
            return Ok(first);
        }
        let mut elems = vec![first];
        while !self.at(&TokenKind::RParen) {
            elems.push(self.expr()?);
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        let end = self.expect(&TokenKind::RParen, "`,` или `)`")?;
        let span = start.to(end);
        if elems.len() == 1 {
            self.error_at(codes::ONE_TUPLE, "кортежей из одного элемента нет", span);
            return Err(());
        }
        Ok(Expr {
            kind: ExprKind::Tuple(elems),
            span,
        })
    }
}
