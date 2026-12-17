//! `Engine`: check, compile and dump a source (spec § 5).

use std::sync::Arc;

use probrel_core::{lower, program_to_text};
use probrel_syntax::{TokenKind, lex, parse, program_to_sexpr};
use probrel_types::{check, hir, hir_print};
use sha2::{Digest, Sha256};

use crate::diagnostic::Diagnostic;
use crate::host_codes;
use crate::output::split_output;
use crate::registry::{self, Status};
use crate::report::{CheckReport, CompileReport, DumpReport, DumpStage};

/// The largest accepted source, in bytes.
pub const MAX_SOURCE_BYTES: usize = 4 * 1024 * 1024;

/// A named program text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub name: String,
    pub text: String,
}

impl Source {
    /// An empty name becomes `<memory>`.
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Source {
        let name = name.into();
        Source {
            name: if name.is_empty() {
                "<memory>".to_owned()
            } else {
                name
            },
            text: text.into(),
        }
    }
}

struct Inner {
    source: Source,
    program: probrel_core::Program,
}

/// A checked and lowered program; cheap to clone and shareable between threads.
#[derive(Clone)]
pub struct CompiledProgram {
    inner: Arc<Inner>,
    source_sha256: String,
}

/// Names the program instead of printing it: the lowered tree is as deep as
/// the program is long, and the text of the source may be megabytes.
impl std::fmt::Debug for CompiledProgram {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CompiledProgram")
            .field("source", &self.inner.source.name)
            .field("source_sha256", &self.source_sha256)
            .finish_non_exhaustive()
    }
}

impl CompiledProgram {
    pub fn source(&self) -> &Source {
        &self.inner.source
    }

    /// The sha256 of the source text, lowercase hex.
    pub fn source_sha256(&self) -> &str {
        &self.source_sha256
    }

    pub(crate) fn core(&self) -> &probrel_core::Program {
        &self.inner.program
    }
}

#[derive(Clone, Debug, Default)]
pub struct Engine {}

pub(crate) struct Analysis {
    pub(crate) status: Status,
    pub(crate) diagnostics: Vec<Diagnostic>,
    pub(crate) hir: Option<hir::Program>,
}

impl Engine {
    pub fn new() -> Engine {
        Engine {}
    }

    pub fn check(&self, source: Source) -> CheckReport {
        let a = analyze(&source);
        CheckReport {
            status: a.status,
            diagnostics: a.diagnostics,
        }
    }

    pub fn compile(&self, source: Source) -> CompileReport {
        let a = analyze(&source);
        let program = match (&a.hir, a.status) {
            (Some(hir), Status::Ok) => {
                let source_sha256 = sha256_hex(source.text.as_bytes());
                Some(CompiledProgram {
                    inner: Arc::new(Inner {
                        program: lower(hir),
                        source,
                    }),
                    source_sha256,
                })
            }
            _ => None,
        };
        CompileReport {
            status: a.status,
            diagnostics: a.diagnostics,
            program,
        }
    }

    pub fn dump(&self, source: Source, stage: DumpStage) -> DumpReport {
        if let Some(d) = size_error(&source) {
            return dump_report(host_status(&d), vec![d], stage, "");
        }
        let (diagnostics, text) = match stage {
            DumpStage::Tokens => {
                let (tokens, diags) = lex(&source.text);
                let mut text = String::new();
                for t in tokens.iter().filter(|t| t.kind != TokenKind::Eof) {
                    text.push_str(&format!("{}..{} {:?}\n", t.span.start, t.span.end, t.kind));
                }
                (convert(&diags, &source), text)
            }
            DumpStage::Ast => {
                let parsed = parse(&source.text);
                let text = if parsed.diagnostics.is_empty() {
                    format!("{}\n", program_to_sexpr(&parsed.program))
                } else {
                    String::new()
                };
                (convert(&parsed.diagnostics, &source), text)
            }
            DumpStage::Hir | DumpStage::Core => {
                let a = analyze(&source);
                let text = match (&a.hir, stage) {
                    (Some(hir), DumpStage::Hir) => {
                        format!("{}\n", hir_print::program_to_sexpr(hir))
                    }
                    (Some(hir), _) => program_to_text(&lower(hir)),
                    (None, _) => String::new(),
                };
                (a.diagnostics, text)
            }
        };
        dump_report(status_of(&diagnostics), diagnostics, stage, &text)
    }
}

fn dump_report(
    status: Status,
    diagnostics: Vec<Diagnostic>,
    stage: DumpStage,
    text: &str,
) -> DumpReport {
    DumpReport {
        status,
        diagnostics,
        stage,
        output: split_output(text),
    }
}

pub(crate) fn size_error(source: &Source) -> Option<Diagnostic> {
    (source.text.len() > MAX_SOURCE_BYTES).then(|| {
        Diagnostic::host(
            host_codes::SOURCE_TOO_LARGE,
            format!(
                "исходник занимает {} байт, предел {MAX_SOURCE_BYTES}",
                source.text.len()
            ),
            &source.name,
        )
    })
}

pub(crate) fn host_status(d: &Diagnostic) -> Status {
    registry::HOST
        .iter()
        .find(|(c, _, _)| *c == d.code)
        .map_or(Status::UsageError, |(_, _, s)| *s)
}

fn status_of(diagnostics: &[Diagnostic]) -> Status {
    if diagnostics
        .iter()
        .any(|d| d.severity == crate::diagnostic::Severity::Error)
    {
        Status::CompileError
    } else {
        Status::Ok
    }
}

fn convert(diags: &[probrel_syntax::Diagnostic], source: &Source) -> Vec<Diagnostic> {
    diags
        .iter()
        .map(|d| Diagnostic::from_internal(d, &source.name))
        .collect()
}

/// Parses, then, only if parsing succeeded, checks types and effects.
pub(crate) fn analyze(source: &Source) -> Analysis {
    if let Some(d) = size_error(source) {
        return Analysis {
            status: host_status(&d),
            diagnostics: vec![d],
            hir: None,
        };
    }
    analyze_unchecked(source)
}

/// `analyze` without the source size limit, for text the engine built itself.
pub(crate) fn analyze_unchecked(source: &Source) -> Analysis {
    let parsed = parse(&source.text);
    let (hir, internal) = if parsed.diagnostics.is_empty() {
        let checked = check(&parsed.program);
        (checked.hir, checked.diagnostics)
    } else {
        (None, parsed.diagnostics)
    };
    let diagnostics = convert(&internal, source);
    Analysis {
        status: status_of(&diagnostics),
        diagnostics,
        hir,
    }
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
