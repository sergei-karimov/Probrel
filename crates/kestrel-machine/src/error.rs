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
    /// A probabilistic construct that is still missing.
    pub const PROBABILISTIC: &str = "K0505";
    /// An invalid parameter of a distribution or of a strategy, `NaN` in an
    /// observation, `NaN`/`+∞` in a weight, a quantile outside `[0, 1]`.
    pub const BAD_PARAMETER: &str = "K0506";
    /// `Enumerate` met a `sample` of a distribution without a finite support.
    pub const NO_SUPPORT: &str = "K0507";
    /// A materialization budget is exceeded. Two of them share this code: the paths
    /// and the support `Enumerate` may expand (`--max-paths`, checked by the driver)
    /// and the size of a table `table`/`samples` may build (a fixed limit, checked
    /// here in the machine). The message names which.
    pub const TOO_MANY_PATHS: &str = "K0508";
    /// Nested `infer` went deeper than the limit.
    pub const TOO_DEEP: &str = "K0509";
    /// The query does not apply to this kind of distribution.
    pub const NOT_APPLICABLE: &str = "K0510";
    // K0511 is retired, not renumbered: it meant "this strategy is not implemented
    // yet", and with `MH` and `SMC` in place nothing can raise it. The number stays
    // reserved so the codes already written down — in tests, in messages, in the
    // specs — keep meaning what they meant.
    /// Every execution got zero weight, so there is no posterior.
    pub const ZERO_LIKELIHOOD: &str = "K0512";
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
