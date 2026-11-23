//! Runtime errors (plan-3 spec § 8). The CLI exits with code 2 on any of them.

use probrel_syntax::{Diagnostic, Span};

/// Stable runtime error codes.
pub mod codes {
    probrel_syntax::codes! {
        /// Division by zero, remainder of zero, `Int` overflow.
        ARITHMETIC = "P0501";
        /// `head`/`tail` of an empty list, `get` out of bounds.
        LIST = "P0502";
        /// Comparing values that cannot be compared (functions, models).
        NOT_COMPARABLE = "P0503";
        /// The step limit (`--fuel`) is exhausted.
        OUT_OF_FUEL = "P0504";
        /// A probabilistic construct that is still missing.
        PROBABILISTIC = "P0505";
        /// An invalid parameter of a distribution or of a strategy, `+∞` in a
        /// weight, a quantile outside `[0, 1]`. (`NaN` cannot reach these checks from
        /// a program any more: it is P0514 where it would arise.)
        BAD_PARAMETER = "P0506";
        /// `Enumerate` met a `sample` of a distribution without a finite support.
        NO_SUPPORT = "P0507";
        /// A materialization budget is exceeded. Two of them share this code: the
        /// paths and the support `Enumerate` may expand (`--max-paths`, checked by
        /// the driver) and the size of a table `table`/`samples` may build (a fixed
        /// limit, checked here in the machine). The message names which.
        TOO_MANY_PATHS = "P0508";
        /// Nested `infer` went deeper than the limit.
        TOO_DEEP = "P0509";
        /// The query does not apply to this kind of distribution.
        NOT_APPLICABLE = "P0510";
        // P0511 is retired, not renumbered: it meant "this strategy is not
        // implemented yet", and with `MH` and `SMC` in place nothing can raise it.
        // The number stays reserved so the codes already written down — in tests, in
        // messages, in the specs — keep meaning what they meant. It is absent from
        // this registry deliberately: the conformance matrix requires a witness for
        // every code it lists, and a retired code has none.
        /// Every execution got zero weight, so there is no posterior.
        ZERO_LIKELIHOOD = "P0512";
        /// `observe` against a distribution of samples, at a continuous value.
        OBSERVE_EMPIRICAL_CONTINUOUS = "P0513";
        /// A computation did not produce an admissible number: the IEEE 754 result
        /// would be `NaN` — `0.0 / 0.0`, `log(-1.0)`, `inf - inf`, a sampler or a
        /// statistic at extreme parameters (stage 2 spec § 3.5).
        UNDEFINED = "P0514";
    }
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

/// A computation whose result would be `NaN` (P0514), before it has a place in the
/// program: the machine's numerics do not know spans, so the caller that does adds
/// one with [`Undefined::at`]. The message names the operation and its arguments
/// (stage 2 spec § 3.1 p. 2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Undefined(pub String);

impl Undefined {
    pub fn at(self, span: Span) -> RuntimeError {
        RuntimeError::new(codes::UNDEFINED, self.0, span)
    }
}

/// A runtime error with its code but not yet its place: what a constructor of the
/// machine refuses with when the code depends on why it refused. The caller that knows
/// the span places it with [`Fault::at`]. Building the result of `infer` is the case
/// that needs it: an unusable weight, values that cannot be compared and an undefined
/// number are three different diagnoses, and one code for all of them would turn a
/// numeric failure into "not comparable" (stage 2 spec § 3.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    pub code: &'static str,
    pub message: String,
}

impl Fault {
    pub fn new(code: &'static str, message: impl Into<String>) -> Fault {
        Fault {
            code,
            message: message.into(),
        }
    }

    pub fn at(self, span: Span) -> RuntimeError {
        RuntimeError::new(self.code, self.message, span)
    }
}

impl From<Undefined> for Fault {
    fn from(e: Undefined) -> Fault {
        Fault::new(codes::UNDEFINED, e.0)
    }
}
