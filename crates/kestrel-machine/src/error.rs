//! Runtime errors (plan-3 spec § 8). The CLI exits with code 2 on any of them.

use kestrel_syntax::{Diagnostic, Span};

/// Stable runtime error codes.
pub mod codes {
    /// Division by zero, remainder of zero, `Int` overflow.
    pub const ARITHMETIC: &str = "K0501";
    /// `head`/`tail` of an empty list, `get` out of bounds.
    pub const LIST: &str = "K0502";
    /// Comparing values that cannot be compared (functions, models).
    pub const NOT_COMPARABLE: &str = "K0503";
    /// The step limit (`--fuel`) is exhausted.
    pub const OUT_OF_FUEL: &str = "K0504";
    /// A probabilistic construct: distributions and inference arrive in plan 4.
    pub const PROBABILISTIC: &str = "K0505";
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeError {
    pub code: &'static str,
    pub message: String,
    pub span: Span,
}

impl RuntimeError {
    pub fn new(code: &'static str, message: impl Into<String>, span: Span) -> RuntimeError {
        RuntimeError {
            code,
            message: message.into(),
            span,
        }
    }

    /// Rendered by the CLI the same way a compile error is.
    pub fn diagnostic(&self) -> Diagnostic {
        Diagnostic::new(self.code, self.message.clone(), self.span)
    }
}
