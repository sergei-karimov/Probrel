//! Diagnostic codes of the type checker (plan-2 spec § 9).

pub const UNKNOWN_NAME: &str = "K0101";
pub const DUPLICATE_NAME: &str = "K0102";
pub const UNKNOWN_TYPE: &str = "K0103";
pub const TYPE_ARITY: &str = "K0104";
pub const TOP_LEVEL_LET_IN_BODY: &str = "K0105";
pub const NOT_IN_CALL_POSITION: &str = "K0106";
pub const TYPE_MISMATCH: &str = "K0201";
pub const ARG_COUNT: &str = "K0202";
pub const NOT_A_FUNCTION: &str = "K0203";
pub const INFINITE_TYPE: &str = "K0204";
pub const NOT_NUMERIC: &str = "K0205";
pub const EFFECT_OUTSIDE_MODEL: &str = "K0301";
pub const NON_EXHAUSTIVE: &str = "K0401";
pub const UNREACHABLE_ARM: &str = "K0402";
pub const REFUTABLE_PATTERN: &str = "K0403";
