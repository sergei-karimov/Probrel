//! The JSON CLI envelope `probrel.cli/v1` (spec § 7). Every field is always
//! present; one that does not apply is `null` or an empty array.

use serde::Serialize;

use crate::diagnostic::Diagnostic;
use crate::engine::{Source, sha256_hex};
use crate::registry::Status;
use crate::report::{CheckReport, DumpReport, DumpStage};
use crate::run::{ExecutionMetadata, RunReport};

/// The value of `protocol`.
pub const PROTOCOL: &str = "probrel.cli/v1";

/// The source a command worked on. `sha256` is `null` when its text was not read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct SourceInfo {
    pub name: String,
    pub sha256: Option<String>,
}

impl SourceInfo {
    /// A source whose text is known.
    pub fn of(source: &Source) -> SourceInfo {
        SourceInfo {
            name: source.name.clone(),
            sha256: Some(sha256_hex(source.text.as_bytes())),
        }
    }

    /// A source that could not be read.
    pub fn unread(name: impl Into<String>) -> SourceInfo {
        SourceInfo {
            name: name.into(),
            sha256: None,
        }
    }
}

/// The one document a JSON-mode command prints.
#[derive(Clone, Debug, Serialize)]
#[non_exhaustive]
pub struct CliDocument {
    pub protocol: &'static str,
    pub command: Option<&'static str>,
    pub status: Status,
    pub engine_version: &'static str,
    pub source: Option<SourceInfo>,
    pub stage: Option<DumpStage>,
    pub diagnostics: Vec<Diagnostic>,
    pub output: Vec<String>,
    pub execution: Option<ExecutionMetadata>,
}

impl CliDocument {
    fn new(command: Option<&'static str>, status: Status) -> CliDocument {
        CliDocument {
            protocol: PROTOCOL,
            command,
            status,
            engine_version: env!("CARGO_PKG_VERSION"),
            source: None,
            stage: None,
            diagnostics: Vec::new(),
            output: Vec::new(),
            execution: None,
        }
    }

    pub fn from_check(source: &Source, report: CheckReport) -> CliDocument {
        CliDocument {
            source: Some(SourceInfo::of(source)),
            diagnostics: report.diagnostics,
            ..CliDocument::new(Some("check"), report.status)
        }
    }

    pub fn from_run(source: &Source, report: RunReport) -> CliDocument {
        CliDocument {
            source: Some(SourceInfo::of(source)),
            diagnostics: report.diagnostics,
            output: report.output,
            execution: report.execution,
            ..CliDocument::new(Some("run"), report.status)
        }
    }

    pub fn from_dump(source: &Source, report: DumpReport) -> CliDocument {
        CliDocument {
            source: Some(SourceInfo::of(source)),
            stage: Some(report.stage),
            diagnostics: report.diagnostics,
            output: report.output,
            ..CliDocument::new(Some("dump"), report.status)
        }
    }

    /// A usage error with no source: bad arguments.
    pub fn usage(command: Option<&'static str>, diagnostic: Diagnostic) -> CliDocument {
        CliDocument {
            diagnostics: vec![diagnostic],
            ..CliDocument::new(command, Status::UsageError)
        }
    }

    /// A usage error of the host around a known source: it could not be read, its
    /// extension is wrong, or the input file is bad.
    pub fn host_failure(
        command: &'static str,
        source: SourceInfo,
        diagnostic: Diagnostic,
    ) -> CliDocument {
        CliDocument {
            source: Some(source),
            diagnostics: vec![diagnostic],
            ..CliDocument::new(Some(command), Status::UsageError)
        }
    }

    /// The document as one line of JSON with a trailing newline.
    pub fn to_line(&self) -> String {
        let mut line = serde_json::to_string(self).expect("a document serializes");
        line.push('\n');
        line
    }
}
