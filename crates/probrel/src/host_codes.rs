//! Host codes (spec § 6.3): errors of the environment around a program, not of the
//! program. `P9003` is reserved for stage 4 and `P9019` is unused; neither is emitted.

probrel_syntax::codes! {
    /// Source larger than 4 MiB.
    SOURCE_TOO_LARGE = "P9001";
    /// Output over 10 000 lines or 8 MiB.
    OUTPUT_LIMIT = "P9002";
    /// Reserved for stage 4.
    PATH_ESCAPE = "P9003";
    /// The source file could not be read.
    SOURCE_UNREADABLE = "P9004";
    /// The source is not UTF-8.
    SOURCE_NOT_UTF8 = "P9005";
    /// The extension is not `.probrel`.
    SOURCE_EXTENSION = "P9006";
    /// The legacy source extension of the previous product name.
    LEGACY_EXTENSION = "P9007";
    /// A limit equal to `0`.
    BAD_LIMIT = "P9008";
    /// CLI arguments failed to parse.
    BAD_ARGUMENTS = "P9009";
    /// The `--input` file could not be read.
    INPUT_UNREADABLE = "P9010";
    /// Input larger than 4 MiB.
    INPUT_TOO_LARGE = "P9011";
    /// Input is not JSON.
    INPUT_INVALID_JSON = "P9012";
    /// The input root is not an object.
    INPUT_NOT_OBJECT = "P9013";
    /// No valid `// native-input` marker in the source.
    INPUT_MARKER = "P9014";
    /// A record field is missing from the input.
    INPUT_MISSING_FIELD = "P9015";
    /// The input has an extra field.
    INPUT_EXTRA_FIELD = "P9016";
    /// A field has the wrong type.
    INPUT_WRONG_TYPE = "P9017";
    /// A number is not representable as a valid `Int`/`Float`.
    INPUT_UNREPRESENTABLE = "P9018";
    /// The run was cancelled through `CancelToken`.
    CANCELLED = "P9020";
}
