//! Built-in operations of the machine (plan-3 spec § 7). Arithmetic and
//! comparisons are chosen by lowering from the operand types, so the machine
//! never dispatches on a value's type.

/// A primitive operation. `cons` has no name in the language: only the
/// synthetic `map`/`filter`/`fold` of § 4.3 use it, and user code that writes
/// `cons` gets K0101 from the type checker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimOp {
    // Int arithmetic and order.
    IntAdd,
    IntSub,
    IntMul,
    IntDiv,
    IntRem,
    IntNeg,
    IntLt,
    IntLe,
    IntGt,
    IntGe,
    // Float arithmetic and order.
    FloatAdd,
    FloatSub,
    FloatMul,
    FloatDiv,
    FloatRem,
    FloatNeg,
    FloatLt,
    FloatLe,
    FloatGt,
    FloatGe,
    // Any type.
    Eq,
    Ne,
    Not,
    // Numbers.
    ToFloat,
    Floor,
    Round,
    IntAbs,
    FloatAbs,
    IntMin,
    IntMax,
    FloatMin,
    FloatMax,
    Exp,
    Log,
    Sqrt,
    Pow,
    // Lists.
    Len,
    Range,
    IntSum,
    FloatSum,
    Zip,
    Head,
    Tail,
    Reverse,
    Get,
    Append,
    IsEmpty,
    Cons,
    // Strings and output.
    Concat,
    ToString,
    Print,
    // Distributions and their queries: plan 4 (K0505 until then).
    Bernoulli,
    Categorical,
    UniformInt,
    Binomial,
    Poisson,
    Normal,
    Uniform,
    Beta,
    Gamma,
    Exponential,
    Prob,
    LogProb,
    Mean,
    Variance,
    Quantile,
    Table,
    Samples,
    LogEvidence,
    Ess,
}

impl PrimOp {
    /// Name used by `dump --stage core` and by diagnostics.
    pub fn name(self) -> &'static str {
        use PrimOp::*;
        match self {
            IntAdd => "int_add",
            IntSub => "int_sub",
            IntMul => "int_mul",
            IntDiv => "int_div",
            IntRem => "int_rem",
            IntNeg => "int_neg",
            IntLt => "int_lt",
            IntLe => "int_le",
            IntGt => "int_gt",
            IntGe => "int_ge",
            FloatAdd => "float_add",
            FloatSub => "float_sub",
            FloatMul => "float_mul",
            FloatDiv => "float_div",
            FloatRem => "float_rem",
            FloatNeg => "float_neg",
            FloatLt => "float_lt",
            FloatLe => "float_le",
            FloatGt => "float_gt",
            FloatGe => "float_ge",
            Eq => "eq",
            Ne => "ne",
            Not => "not",
            ToFloat => "to_float",
            Floor => "floor",
            Round => "round",
            IntAbs => "int_abs",
            FloatAbs => "float_abs",
            IntMin => "int_min",
            IntMax => "int_max",
            FloatMin => "float_min",
            FloatMax => "float_max",
            Exp => "exp",
            Log => "log",
            Sqrt => "sqrt",
            Pow => "pow",
            Len => "len",
            Range => "range",
            IntSum => "int_sum",
            FloatSum => "float_sum",
            Zip => "zip",
            Head => "head",
            Tail => "tail",
            Reverse => "reverse",
            Get => "get",
            Append => "append",
            IsEmpty => "is_empty",
            Cons => "cons",
            Concat => "concat",
            ToString => "to_string",
            Print => "print",
            Bernoulli => "Bernoulli",
            Categorical => "Categorical",
            UniformInt => "UniformInt",
            Binomial => "Binomial",
            Poisson => "Poisson",
            Normal => "Normal",
            Uniform => "Uniform",
            Beta => "Beta",
            Gamma => "Gamma",
            Exponential => "Exponential",
            Prob => "prob",
            LogProb => "log_prob",
            Mean => "mean",
            Variance => "variance",
            Quantile => "quantile",
            Table => "table",
            Samples => "samples",
            LogEvidence => "log_evidence",
            Ess => "ess",
        }
    }

    /// Whether the operation needs distributions, which arrive in plan 4.
    pub fn needs_distributions(self) -> bool {
        use PrimOp::*;
        matches!(
            self,
            Bernoulli
                | Categorical
                | UniformInt
                | Binomial
                | Poisson
                | Normal
                | Uniform
                | Beta
                | Gamma
                | Exponential
                | Prob
                | LogProb
                | Mean
                | Variance
                | Quantile
                | Table
                | Samples
                | LogEvidence
                | Ess
        )
    }
}
