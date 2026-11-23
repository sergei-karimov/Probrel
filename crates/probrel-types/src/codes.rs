//! Diagnostic codes of the type checker (plan-2 spec § 9).
//!
//! Declared through `probrel_syntax::codes!`, which generates the constants and the
//! `ALL` registry the conformance matrix walks (plan-6 spec § 3.1).

probrel_syntax::codes! {
    /// A name that resolves to nothing in scope.
    UNKNOWN_NAME = "K0101";
    /// A name declared twice in the same namespace.
    DUPLICATE_NAME = "K0102";
    /// A type that does not exist.
    UNKNOWN_TYPE = "K0103";
    /// A type constructor applied to the wrong number of arguments.
    TYPE_ARITY = "K0104";
    /// A `fn`/`model` body reaching a top-level `let`.
    TOP_LEVEL_LET_IN_BODY = "K0105";
    /// A name usable only as a call, used as a value.
    NOT_IN_CALL_POSITION = "K0106";
    /// An unknown field on a record.
    UNKNOWN_FIELD = "K0107";
    /// A record literal is missing one or more fields.
    MISSING_FIELD = "K0108";
    /// A record field is specified more than once.
    DUPLICATE_FIELD = "K0109";
    /// A record has no positional constructor or pattern.
    RECORD_POSITIONAL = "K0110";
    /// Two types that cannot be made equal.
    TYPE_MISMATCH = "K0201";
    /// A call with the wrong number of arguments.
    ARG_COUNT = "K0202";
    /// A call of something that is not a function.
    NOT_A_FUNCTION = "K0203";
    /// A type that would have to contain itself.
    INFINITE_TYPE = "K0204";
    /// A numeric operation on a type that is not `Int` or `Float`.
    NOT_NUMERIC = "K0205";
    /// An unknown or duplicate named argument.
    BAD_NAMED_ARGUMENT = "K0206";
    /// `sample`, `observe`, `factor` or `condition` outside a `model`.
    EFFECT_OUTSIDE_MODEL = "K0301";
    /// A `match` that does not cover its scrutinee.
    NON_EXHAUSTIVE = "K0401";
    /// A `match` arm no value can reach.
    UNREACHABLE_ARM = "K0402";
    /// A pattern that can fail where only an irrefutable one is allowed.
    REFUTABLE_PATTERN = "K0403";
}
