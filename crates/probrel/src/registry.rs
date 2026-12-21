//! The code registries: the one source of `phase` and `message_key` (spec § 6.1-6.3).
//! A test compares both tables with the codes the crates declare, in both directions.

use crate::diagnostic::Phase;

/// The outcome class a host code belongs to (spec § 4, § 6.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Ok,
    CompileError,
    RuntimeError,
    UsageError,
}

impl Status {
    /// The CLI exit code of this status (spec § 4).
    pub fn exit_code(self) -> u8 {
        match self {
            Status::Ok => 0,
            Status::CompileError => 1,
            Status::RuntimeError => 2,
            Status::UsageError => 64,
        }
    }
}

/// Language codes (spec § 6.2). `P0511` is retired and has no row.
pub const LANGUAGE: &[(&str, Phase, &str)] = &[
    ("P0001", Phase::Lex, "lex.unexpected_char"),
    ("P0002", Phase::Lex, "lex.unterminated_comment"),
    ("P0003", Phase::Lex, "lex.int_overflow"),
    ("P0004", Phase::Lex, "lex.bad_escape"),
    ("P0010", Phase::Parse, "parse.expected"),
    ("P0011", Phase::Parse, "parse.one_tuple"),
    ("P0012", Phase::Parse, "parse.too_deep"),
    ("P0101", Phase::Name, "name.unknown"),
    ("P0102", Phase::Name, "name.duplicate"),
    ("P0103", Phase::Name, "name.unknown_type"),
    ("P0104", Phase::Name, "name.type_arity"),
    ("P0105", Phase::Name, "name.top_level_let_in_body"),
    ("P0106", Phase::Name, "name.not_in_call_position"),
    ("P0107", Phase::Name, "name.unknown_field"),
    ("P0108", Phase::Name, "name.missing_field"),
    ("P0109", Phase::Name, "name.duplicate_field"),
    ("P0110", Phase::Name, "name.record_positional"),
    ("P0201", Phase::Type, "type.mismatch"),
    ("P0202", Phase::Type, "type.arg_count"),
    ("P0203", Phase::Type, "type.not_a_function"),
    ("P0204", Phase::Type, "type.infinite"),
    ("P0205", Phase::Type, "type.not_numeric"),
    ("P0206", Phase::Type, "type.bad_named_argument"),
    ("P0207", Phase::Type, "type.too_deep"),
    ("P0208", Phase::Type, "type.too_large"),
    ("P0301", Phase::Effect, "effect.outside_model"),
    ("P0401", Phase::Pattern, "pattern.non_exhaustive"),
    ("P0402", Phase::Pattern, "pattern.unreachable_arm"),
    ("P0403", Phase::Pattern, "pattern.refutable"),
    ("P0404", Phase::Pattern, "pattern.too_large"),
    ("P0501", Phase::Runtime, "runtime.arithmetic"),
    ("P0502", Phase::Runtime, "runtime.list"),
    ("P0503", Phase::Runtime, "runtime.not_comparable"),
    ("P0504", Phase::Runtime, "runtime.out_of_fuel"),
    ("P0505", Phase::Runtime, "runtime.probabilistic"),
    ("P0506", Phase::Runtime, "runtime.bad_parameter"),
    ("P0507", Phase::Runtime, "runtime.no_support"),
    ("P0508", Phase::Runtime, "runtime.too_many_paths"),
    ("P0509", Phase::Runtime, "runtime.too_deep"),
    ("P0510", Phase::Runtime, "runtime.not_applicable"),
    ("P0512", Phase::Runtime, "runtime.zero_likelihood"),
    (
        "P0513",
        Phase::Runtime,
        "runtime.observe_empirical_continuous",
    ),
    ("P0514", Phase::Runtime, "runtime.undefined"),
];

/// Host codes (spec § 6.3). All have phase `host`.
pub const HOST: &[(&str, &str, Status)] = &[
    ("P9001", "host.source_too_large", Status::UsageError),
    ("P9002", "host.output_limit", Status::RuntimeError),
    ("P9003", "host.path_escape", Status::UsageError),
    ("P9004", "host.source_unreadable", Status::UsageError),
    ("P9005", "host.source_not_utf8", Status::UsageError),
    ("P9006", "host.source_extension", Status::UsageError),
    ("P9007", "host.legacy_extension", Status::UsageError),
    ("P9008", "host.bad_limit", Status::UsageError),
    ("P9009", "host.bad_arguments", Status::UsageError),
    ("P9010", "host.input_unreadable", Status::UsageError),
    ("P9011", "host.input_too_large", Status::UsageError),
    ("P9012", "host.input_invalid_json", Status::UsageError),
    ("P9013", "host.input_not_object", Status::UsageError),
    ("P9014", "host.input_marker", Status::UsageError),
    ("P9015", "host.input_missing_field", Status::UsageError),
    ("P9016", "host.input_extra_field", Status::UsageError),
    ("P9017", "host.input_wrong_type", Status::UsageError),
    ("P9018", "host.input_unrepresentable", Status::UsageError),
    ("P9020", "host.cancelled", Status::RuntimeError),
];

/// The phase and `message_key` of a code, or `None` for a code with no row.
pub fn describe(code: &str) -> Option<(Phase, &'static str)> {
    if let Some((_, phase, key)) = LANGUAGE.iter().find(|(c, _, _)| *c == code) {
        return Some((*phase, key));
    }
    HOST.iter()
        .find(|(c, _, _)| *c == code)
        .map(|(_, key, _)| (Phase::Host, *key))
}
