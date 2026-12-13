//! The Probrel facade: the v1 diagnostic model, the code registries and the engine.

pub mod cancel;
pub mod diagnostic;
pub mod engine;
pub mod host_codes;
pub(crate) mod native;
pub mod output;
pub mod protocol;
pub mod registry;
pub mod report;
pub mod run;

pub use cancel::CancelToken;
pub use diagnostic::{Diagnostic, Label, Phase, Position, Primary, Severity, SourceRange, Span};
pub use engine::{CompiledProgram, Engine, MAX_SOURCE_BYTES, Source};
pub use protocol::{CliDocument, SourceInfo};
pub use registry::Status;
pub use report::{CheckReport, CompileReport, DumpReport, DumpStage};
pub use run::{
    ExecutionMetadata, Limits, MAX_OUTPUT_BYTES, MAX_OUTPUT_LINES, RunOptions, RunReport,
};
