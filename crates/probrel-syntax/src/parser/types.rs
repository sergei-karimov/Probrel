use super::{PResult, Parser};
use crate::ast::{TypeExpr, TypeKind};
use crate::codes;
use crate::token::TokenKind;

impl Parser {
    /// type ::= atom ("->" type)?  where a parenthesized list before `->` is the
    /// parameter list: `(A, B) -> C` takes two arguments, `((A, B)) -> C` one tuple.
    pub(super) fn type_expr(&mut self) -> PResult<TypeExpr> {
        self.guard_nesting(Self::type_expr_impl)
    }

    fn type_expr_impl(&mut self) -> PResult<TypeExpr> {
        let start = self.span();
        if self.eat(&TokenKind::LParen) {
            let mut elems = Vec::new();
            let mut trailing_comma = false;
            while !self.at(&TokenKind::RParen) {
                elems.push(self.type_expr()?);
                trailing_comma = self.eat(&TokenKind::Comma);
                if !trailing_comma {
                    break;
                }
            }
            let end = self.expect(&TokenKind::RParen, "`,` или `)`")?;
            let arrow = self.span();
            if self.eat(&TokenKind::Arrow) {
                let ret = self.type_expr()?;
                self.grow(arrow)?;
                let span = start.to(ret.span);
                return Ok(TypeExpr {
                    kind: TypeKind::Fn {
                        params: elems,
                        ret: Box::new(ret),
                    },
                    span,
                });
            }
            let span = start.to(end);
            return match elems.len() {
                0 => {
                    self.leaf();
                    Ok(TypeExpr {
                        kind: TypeKind::Unit,
                        span,
                    })
                }
                1 if trailing_comma => {
                    self.error_at(codes::ONE_TUPLE, "кортежей из одного элемента нет", span);
                    Err(())
                }
                // Parentheses leave no node.
                1 => Ok(elems.pop().expect("one element")),
                _ => {
                    self.grow(start)?;
                    Ok(TypeExpr {
                        kind: TypeKind::Tuple(elems),
                        span,
                    })
                }
            };
        }
        let name = self.uident()?;
        let mut args = Vec::new();
        if self.eat(&TokenKind::Lt) {
            loop {
                args.push(self.type_expr()?);
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            self.expect(&TokenKind::Gt, "`,` или `>`")?;
        }
        self.grow(start)?;
        let named = TypeExpr {
            kind: TypeKind::Named { name, args },
            span: start.to(self.prev_span()),
        };
        let arrow = self.span();
        if self.eat(&TokenKind::Arrow) {
            let ret = self.type_expr()?;
            // `named` becomes the parameter of a function type: a level is
            // added above a type that is already built, as in a chain.
            self.grow(arrow)?;
            let span = start.to(ret.span);
            return Ok(TypeExpr {
                kind: TypeKind::Fn {
                    params: vec![named],
                    ret: Box::new(ret),
                },
                span,
            });
        }
        Ok(named)
    }
}
