//! The reports `Engine` returns.

use serde::{Deserialize, Serialize};

use crate::diagnostic::Diagnostic;
use crate::engine::CompiledProgram;
use crate::registry::Status;

/// The stage `Engine::dump` prints.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DumpStage {
    Tokens,
    Ast,
    Hir,
    Core,
}

#[derive(Clone, Debug, Serialize)]
pub struct CheckReport {
    pub status: Status,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CompileReport {
    pub status: Status,
    pub diagnostics: Vec<Diagnostic>,
    #[serde(skip)]
    pub program: Option<CompiledProgram>,
}

#[derive(Clone, Debug, Serialize)]
pub struct DumpReport {
    pub status: Status,
    pub diagnostics: Vec<Diagnostic>,
    pub stage: DumpStage,
    pub output: Vec<String>,
}
