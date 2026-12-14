//! The serializable v1 diagnostic (spec § 6).

use serde::Serialize;

use crate::registry;

/// Half-open byte range `[start_byte, end_byte)` in the text the user passed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Span {
    pub start_byte: usize,
    pub end_byte: usize,
}

/// A zero-based line/character position (filled from stage 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Position {
    pub line: u32,
    pub character: u32,
}

/// A line/character range (filled from stage 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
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

/// Where a diagnostic points: the source name and, unless it is a host
/// diagnostic, a span.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Primary {
    pub source: String,
    pub span: Option<Span>,
    pub range: Option<SourceRange>,
}

/// A secondary span with its own message.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Label {
    pub message: String,
    pub span: Span,
}

/// A diagnostic in the v1 shape.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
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
    pub(crate) fn from_internal(d: &probrel_syntax::Diagnostic, source: &str) -> Diagnostic {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diagnostic_serializes_to_the_v1_shape() {
        let mut internal = probrel_syntax::Diagnostic::new(
            probrel_types::codes::TYPE_MISMATCH,
            "ожидался Int, получен String",
            probrel_syntax::Span::new(41, 44),
        );
        internal.labels.push((
            probrel_syntax::Span::new(41, 44),
            "это выражение имеет тип String".to_owned(),
        ));
        let d = Diagnostic::from_internal(&internal, "model.probrel");
        assert_eq!(
            serde_json::to_value(&d).unwrap(),
            serde_json::json!({
                "code": "P0201",
                "severity": "error",
                "phase": "type",
                "message_key": "type.mismatch",
                "message": "ожидался Int, получен String",
                "primary": {
                    "source": "model.probrel",
                    "span": { "start_byte": 41, "end_byte": 44 },
                    "range": null
                },
                "labels": [
                    { "message": "это выражение имеет тип String",
                      "span": { "start_byte": 41, "end_byte": 44 } }
                ],
                "notes": []
            })
        );
    }
}
