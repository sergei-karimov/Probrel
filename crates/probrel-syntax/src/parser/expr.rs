use super::{PResult, Parser};
use crate::ast::*;
use crate::codes;
use crate::token::TokenKind;

/// Binding power of binary operators (spec § 4.3); all are left-associative.
fn binary_op(kind: &TokenKind) -> Option<(BinOp, u8)> {
    let op = match kind {
        TokenKind::OrOr => (BinOp::Or, 1),
        TokenKind::AndAnd => (BinOp::And, 2),
        TokenKind::EqEq => (BinOp::Eq, 3),
        TokenKind::NotEq => (BinOp::Ne, 3),
        TokenKind::Lt => (BinOp::Lt, 4),
        TokenKind::Le => (BinOp::Le, 4),
        TokenKind::Gt => (BinOp::Gt, 4),
        TokenKind::Ge => (BinOp::Ge, 4),
        TokenKind::Plus => (BinOp::Add, 5),
        TokenKind::Minus => (BinOp::Sub, 5),
        TokenKind::Star => (BinOp::Mul, 6),
        TokenKind::Slash => (BinOp::Div, 6),
        TokenKind::Percent => (BinOp::Rem, 6),
        _ => return None,
    };
    Some(op)
}

impl Parser {
    /// The token `n` positions ahead (`Eof` past the end).
    fn peek_at(&self, n: usize) -> &TokenKind {
        let i = (self.pos + n).min(self.tokens.len() - 1);
        &self.tokens[i].kind
    }

    /// expr ::= lambda | binary. A leading `|` or `||` starts a lambda.
    pub(super) fn expr(&mut self) -> PResult<Expr> {
        self.guard_nesting(Self::expr_impl)
    }

    fn expr_impl(&mut self) -> PResult<Expr> {
        if self.at(&TokenKind::Pipe) || self.at(&TokenKind::OrOr) {
            return self.lambda();
        }
        self.binary(0)
    }

    fn binary(&mut self, min_bp: u8) -> PResult<Expr> {
        let saved = self.depth;
        let result = self.subtree(|p| p.binary_chain(min_bp));
        self.depth = saved;
        result
    }

    fn binary_chain(&mut self, min_bp: u8) -> PResult<Expr> {
        let mut lhs = self.unary()?;
        while let Some((op, bp)) = binary_op(self.peek()) {
            if bp < min_bp {
                break;
            }
            let at = self.span();
            // Each operator nests the chain built so far one level deeper
            // (left associativity); `binary` restores the depth afterwards.
            self.enter_level()?;
            self.bump();
            let rhs = self.binary(bp + 1)?;
            // The tally holds the taller of `lhs` and `rhs`: `lhs` may be any
            // height, it was finished before this link was seen.
            self.grow(at)?;
            let span = lhs.span.to(rhs.span);
            lhs = Expr {
                kind: ExprKind::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                span,
            };
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> PResult<Expr> {
        let op = match self.peek() {
            TokenKind::Minus => UnOp::Neg,
            TokenKind::Bang => UnOp::Not,
            _ => return self.postfix(),
        };
        let start = self.bump().span;
        // Self-recursion bypasses `expr`, so it must count toward the nesting bound.
        let inner = self.guard_nesting(Self::unary)?;
        self.grow(start)?;
        let span = start.to(inner.span);
        Ok(Expr {
            kind: ExprKind::Unary {
                op,
                expr: Box::new(inner),
            },
            span,
        })
    }

    fn postfix(&mut self) -> PResult<Expr> {
        let saved = self.depth;
        let result = self.subtree(Self::postfix_chain);
        self.depth = saved;
        result
    }

    fn postfix_chain(&mut self) -> PResult<Expr> {
        let mut e = self.primary()?;
        loop {
            let at = self.span();
            let is_call = self.at(&TokenKind::LParen);
            if is_call || self.at(&TokenKind::Dot) {
                // Each call or method nests the chain built so far one level
                // deeper; `postfix` restores the depth afterwards.
                self.enter_level()?;
            }
            // In both branches the tally holds the taller of `e`, finished
            // before this link was seen, and the arguments of the link.
            if is_call {
                let args = self.args()?;
                self.grow(at)?;
                let span = e.span.to(self.prev_span());
                e = Expr {
                    kind: ExprKind::Call {
                        callee: Box::new(e),
                        args,
                    },
                    span,
                };
            } else if self.eat(&TokenKind::Dot) {
                let name = self.ident()?;
                let args = if self.at(&TokenKind::LParen) {
                    Some(self.args()?)
                } else {
                    None
                };
                self.grow(at)?;
                let span = e.span.to(self.prev_span());
                e = Expr {
                    kind: ExprKind::Method {
                        receiver: Box::new(e),
                        name,
                        args,
                    },
                    span,
                };
            } else {
                return Ok(e);
            }
        }
    }

    /// `(` expr,* `)` with an optional trailing comma.
    fn args(&mut self) -> PResult<Vec<Arg>> {
        self.expect(&TokenKind::LParen, "`(`")?;
        let mut args = Vec::new();
        while !self.at(&TokenKind::RParen) {
            let start = self.span();
            let (name, value) = if matches!(self.peek(), TokenKind::Ident(_))
                && matches!(self.peek_at(1), TokenKind::Colon)
            {
                let name = self.ident()?;
                self.expect(&TokenKind::Colon, "`:`")?;
                (Some(name), self.expr()?)
            } else {
                (None, self.expr()?)
            };
            args.push(Arg {
                name,
                span: start.to(value.span),
                value,
            });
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
                let ident = Ident {
                    name,
                    span: self.bump().span,
                };
                if self.record_literals && self.at(&TokenKind::LBrace) {
                    return self.record_literal(ident);
                }
                ExprKind::UName(ident.name)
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
                self.grow(start)?;
                ExprKind::List(elems)
            }
            // Calls `block_impl` directly, not the guarded `block`: a block
            // used as a bare expression recurses back into `expr` (already
            // guarded) on every nesting level, so guarding it again here
            // would count each level twice against the nesting bound.
            TokenKind::LBrace => ExprKind::Block(self.block_impl()?),
            TokenKind::If => return self.if_expr(),
            TokenKind::Match => return self.match_expr(),
            _ => return self.error_expected("выражение"),
        };
        // A literal or a name is a level; a list and a block have counted
        // themselves already, and are at least that tall.
        self.leaf();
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
            self.leaf();
            return Ok(Expr {
                kind: ExprKind::Lit(Lit::Unit),
                span: start.to(end),
            });
        }
        let saved = self.record_literals;
        self.record_literals = true;
        let first = self.expr()?;
        self.record_literals = saved;
        if !self.eat(&TokenKind::Comma) {
            self.expect(&TokenKind::RParen, "`,` или `)`")?;
            // Parentheses leave no node: the tree is as tall as `first`.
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
        self.grow(start)?;
        Ok(Expr {
            kind: ExprKind::Tuple(elems),
            span,
        })
    }

    fn record_literal(&mut self, name: Ident) -> PResult<Expr> {
        let start = name.span;
        self.expect(&TokenKind::LBrace, "`{`")?;
        self.skip_newlines();
        let mut fields = Vec::new();
        let mut base = None;
        while !self.at(&TokenKind::RBrace) {
            if self.eat(&TokenKind::DotDot) {
                base = Some(Box::new(self.expr()?));
            } else {
                let field_name = self.ident()?;
                self.expect(&TokenKind::Colon, "`:` и значение поля")?;
                let value = self.expr()?;
                fields.push(RecordExprField {
                    span: field_name.span.to(value.span),
                    name: field_name,
                    value,
                });
            }
            self.skip_newlines();
            if !self.eat(&TokenKind::Comma) {
                break;
            }
            self.skip_newlines();
        }
        let end = self.expect(&TokenKind::RBrace, "`,` или `}`")?;
        self.grow(start)?;
        Ok(Expr {
            kind: ExprKind::RecordLit { name, fields, base },
            span: start.to(end),
        })
    }

    fn lambda(&mut self) -> PResult<Expr> {
        let start = self.span();
        let mut params = Vec::new();
        if !self.eat(&TokenKind::OrOr) {
            self.expect(&TokenKind::Pipe, "`|`")?;
            while !self.at(&TokenKind::Pipe) {
                let name = self.ident()?;
                let ty = if self.eat(&TokenKind::Colon) {
                    Some(self.type_expr()?)
                } else {
                    None
                };
                params.push(LambdaParam { name, ty });
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            self.expect(&TokenKind::Pipe, "`,` или `|`")?;
        }
        let body = self.expr()?;
        self.grow(start)?;
        let span = start.to(body.span);
        Ok(Expr {
            kind: ExprKind::Lambda {
                params,
                body: Box::new(body),
            },
            span,
        })
    }

    fn if_expr(&mut self) -> PResult<Expr> {
        let start = self.bump().span; // `if`
        let cond = self.scrutinee(Self::expr)?;
        let then = self.block()?;
        // `}` and `else` may be on different lines (spec § 4.2).
        if self.at(&TokenKind::Newline) && matches!(self.peek_at(1), TokenKind::Else) {
            self.bump();
        }
        let else_ = if self.eat(&TokenKind::Else) {
            if self.at(&TokenKind::If) {
                // `else if` chains nest without passing through `expr`.
                Some(Box::new(self.guard_nesting(Self::if_expr)?))
            } else {
                let b = self.block()?;
                let span = b.span;
                // No level of its own: a block expression is as tall as its block.
                Some(Box::new(Expr {
                    kind: ExprKind::Block(b),
                    span,
                }))
            }
        } else {
            None
        };
        self.grow(start)?;
        let span = start.to(self.prev_span());
        Ok(Expr {
            kind: ExprKind::If {
                cond: Box::new(cond),
                then,
                else_,
            },
            span,
        })
    }

    fn match_expr(&mut self) -> PResult<Expr> {
        let start = self.bump().span; // `match`
        let scrutinee = self.scrutinee(Self::expr)?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        self.skip_newlines();
        let mut arms = Vec::new();
        while !self.at(&TokenKind::RBrace) {
            let pat = self.pattern()?;
            self.expect(&TokenKind::FatArrow, "`=>`")?;
            let body = self.expr()?;
            arms.push(Arm {
                span: pat.span.to(body.span),
                pat,
                body,
            });
            // Arms are separated by a newline or a comma (spec § 4.2).
            let comma = self.eat(&TokenKind::Comma);
            let newline = self.at(&TokenKind::Newline);
            self.skip_newlines();
            if !comma && !newline && !self.at(&TokenKind::RBrace) {
                return self.error_expected("`,`, перевод строки или `}`");
            }
        }
        let end = self.expect(&TokenKind::RBrace, "`}`")?;
        self.grow(start)?;
        Ok(Expr {
            kind: ExprKind::Match {
                scrutinee: Box::new(scrutinee),
                arms,
            },
            span: start.to(end),
        })
    }
}
