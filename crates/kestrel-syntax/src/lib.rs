mod diagnostic;
mod lexer;
mod span;
mod token;

pub use diagnostic::{Diagnostic, codes};
pub use lexer::lex;
pub use span::Span;
pub use token::{Token, TokenKind};
