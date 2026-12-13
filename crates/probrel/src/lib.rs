//! The Probrel facade: the v1 diagnostic model and the code registries.

pub mod diagnostic;
pub mod host_codes;
pub mod registry;

pub use diagnostic::{Diagnostic, Label, Phase, Position, Primary, Severity, SourceRange, Span};
pub use registry::Status;
