//! The serializable v1 diagnostic (spec § 6).

use serde::Serialize;

use crate::registry;

/// Half-open byte range `[start_byte, end_byte)` in the text the user passed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Span {
    pub start_byte: usize,
    pub end_byte: usize,
}

/// A zero-based line/character position (filled from stage 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Position {
    pub line: u32,
    pub character: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct SourceRange {
    pub start: Position,
    pub end: Position,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Lex,
    Parse,
    Name,
    Type,
    Effect,
    Pattern,
    Runtime,
    Host,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Primary {
    pub source: String,
    pub span: Option<Span>,
    pub range: Option<SourceRange>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Label {
    pub message: String,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Diagnostic {
    pub code: &'static str,
    pub severity: Severity,
    pub phase: Phase,
    pub message_key: &'static str,
    pub message: String,
    pub primary: Primary,
    pub labels: Vec<Label>,
    pub notes: Vec<String>,
}

fn span(s: probrel_syntax::Span) -> Span {
    Span {
        start_byte: s.start as usize,
        end_byte: s.end as usize,
    }
}

impl Diagnostic {
    /// Converts an internal diagnostic; `source` is the name shown as `primary.source`.
    ///
    /// Panics on a code with no registry row; the registry test rules that out.
    pub fn from_internal(d: &probrel_syntax::Diagnostic, source: &str) -> Diagnostic {
        let (phase, message_key) = registry::describe(d.code)
            .unwrap_or_else(|| panic!("diagnostic code {} has no registry row", d.code));
        Diagnostic {
            code: d.code,
            severity: match d.severity {
                probrel_syntax::Severity::Error => Severity::Error,
                probrel_syntax::Severity::Warning => Severity::Warning,
            },
            phase,
            message_key,
            message: d.message.clone(),
            primary: Primary {
                source: source.to_owned(),
                span: Some(span(d.span)),
                range: None,
            },
            labels: d
                .labels
                .iter()
                .map(|(s, m)| Label {
                    message: m.clone(),
                    span: span(*s),
                })
                .collect(),
            notes: d.notes.clone(),
        }
    }

    /// A host diagnostic: no position in the source, always an error.
    ///
    /// Panics on a code with no registry row.
    pub fn host(code: &'static str, message: impl Into<String>, source: &str) -> Diagnostic {
        let (phase, message_key) = registry::describe(code)
            .unwrap_or_else(|| panic!("diagnostic code {code} has no registry row"));
        Diagnostic {
            code,
            severity: Severity::Error,
            phase,
            message_key,
            message: message.into(),
            primary: Primary {
                source: source.to_owned(),
                span: None,
                range: None,
            },
            labels: Vec::new(),
            notes: Vec::new(),
        }
    }

    /// Human rendering: ariadne with a span, `[code] probrel: message` without.
    pub fn render(&self, src: &str, color: bool) -> String {
        match self.primary.span {
            Some(primary) => {
                let internal = probrel_syntax::Diagnostic {
                    code: self.code,
                    severity: match self.severity {
                        Severity::Error => probrel_syntax::Severity::Error,
                        Severity::Warning => probrel_syntax::Severity::Warning,
                    },
                    message: self.message.clone(),
                    span: probrel_syntax::Span::new(primary.start_byte, primary.end_byte),
                    labels: self
                        .labels
                        .iter()
                        .map(|l| {
                            (
                                probrel_syntax::Span::new(l.span.start_byte, l.span.end_byte),
                                l.message.clone(),
                            )
                        })
                        .collect(),
                    notes: self.notes.clone(),
                };
                internal.render(&self.primary.source, src, color)
            }
            None => format!("[{}] probrel: {}\n", self.code, self.message),
        }
    }
}
