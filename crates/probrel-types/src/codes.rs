//! Diagnostic codes of the type checker (plan-2 spec § 9).
//!
//! Declared through `probrel_syntax::codes!`, which generates the constants and the
//! `ALL` registry the conformance matrix walks (plan-6 spec § 3.1).

probrel_syntax::codes! {
    /// A name that resolves to nothing in scope.
    UNKNOWN_NAME = "P0101";
    /// A name declared twice in the same namespace.
    DUPLICATE_NAME = "P0102";
    /// A type that does not exist.
    UNKNOWN_TYPE = "P0103";
    /// A type constructor applied to the wrong number of arguments.
    TYPE_ARITY = "P0104";
    /// A `fn`/`model` body reaching a top-level `let`.
    TOP_LEVEL_LET_IN_BODY = "P0105";
    /// A name usable only as a call, used as a value.
    NOT_IN_CALL_POSITION = "P0106";
    /// An unknown field on a record.
    UNKNOWN_FIELD = "P0107";
    /// A record literal is missing one or more fields.
    MISSING_FIELD = "P0108";
    /// A record field is specified more than once.
    DUPLICATE_FIELD = "P0109";
    /// A record has no positional constructor or pattern.
    RECORD_POSITIONAL = "P0110";
    /// Two types that cannot be made equal.
    TYPE_MISMATCH = "P0201";
    /// A call with the wrong number of arguments.
    ARG_COUNT = "P0202";
    /// A call of something that is not a function.
    NOT_A_FUNCTION = "P0203";
    /// A type that would have to contain itself.
    INFINITE_TYPE = "P0204";
    /// A numeric operation on a type that is not `Int` or `Float`.
    NOT_NUMERIC = "P0205";
    /// An unknown or duplicate named argument.
    BAD_NAMED_ARGUMENT = "P0206";
    /// A type nested deeper than `limits::MAX_TYPE_DEPTH`.
    TYPE_TOO_DEEP = "P0207";
    /// A type larger than `limits::MAX_TYPE_SIZE`.
    TYPE_TOO_LARGE = "P0208";
    /// `sample`, `observe`, `factor` or `condition` outside a `model`.
    EFFECT_OUTSIDE_MODEL = "P0301";
    /// A `match` that does not cover its scrutinee.
    NON_EXHAUSTIVE = "P0401";
    /// A `match` arm no value can reach.
    UNREACHABLE_ARM = "P0402";
    /// A pattern that can fail where only an irrefutable one is allowed.
    REFUTABLE_PATTERN = "P0403";
    /// A pattern, or a `match` checked as a whole, larger than
    /// `limits::MAX_SUBPATTERNS`.
    PATTERN_TOO_LARGE = "P0404";
}
