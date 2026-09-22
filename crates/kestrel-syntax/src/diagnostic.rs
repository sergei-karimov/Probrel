use ariadne::{Config, IndexType, Label, Report, ReportKind, Source};

use crate::Span;

/// Stable error codes (spec § 8). Syntax errors use K00xx; the type checker's
/// codes (K01xx–K04xx) live in `kestrel-types`.
pub mod codes {
    pub const UNEXPECTED_CHAR: &str = "K0001";
    pub const UNTERMINATED_COMMENT: &str = "K0002";
    pub const INT_OVERFLOW: &str = "K0003";
    pub const BAD_ESCAPE: &str = "K0004";
    pub const EXPECTED: &str = "K0010";
    pub const ONE_TUPLE: &str = "K0011";
    pub const TOO_DEEP: &str = "K0012";
}

/// Errors make a check fail; warnings are reported but do not (spec § 8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Severity {
    #[default]
    Error,
    Warning,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
    pub code: &'static str,
    pub severity: Severity,
    pub message: String,
    pub span: Span,
    /// Secondary spans with their own messages, e.g. where an expected type came from.
    pub labels: Vec<(Span, String)>,
    pub notes: Vec<String>,
}

impl Diagnostic {
    pub fn new(code: &'static str, message: impl Into<String>, span: Span) -> Diagnostic {
        Diagnostic {
            code,
            severity: Severity::Error,
            message: message.into(),
            span,
            labels: Vec::new(),
            notes: Vec::new(),
        }
    }

    pub fn warning(code: &'static str, message: impl Into<String>, span: Span) -> Diagnostic {
        Diagnostic {
            severity: Severity::Warning,
            ..Diagnostic::new(code, message, span)
        }
    }

    pub fn with_label(mut self, span: Span, message: impl Into<String>) -> Diagnostic {
        self.labels.push((span, message.into()));
        self
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Diagnostic {
        self.notes.push(note.into());
        self
    }

    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }

    /// Renders the diagnostic with a source excerpt. Spans are byte offsets.
    pub fn render(&self, file: &str, src: &str, color: bool) -> String {
        let config = Config::default()
            .with_color(color)
            .with_index_type(IndexType::Byte);
        let kind = match self.severity {
            Severity::Error => ReportKind::Error,
            Severity::Warning => ReportKind::Warning,
        };
        let mut report = Report::build(kind, (file, self.span.range()))
            .with_config(config)
            .with_code(self.code)
            .with_message(&self.message)
            .with_label(Label::new((file, self.span.range())).with_message(&self.message));
        for (span, message) in &self.labels {
            report = report.with_label(Label::new((file, span.range())).with_message(message));
        }
        for note in &self.notes {
            report = report.with_note(note);
        }
        let mut out = Vec::new();
        report
            .finish()
            .write((file, Source::from(src)), &mut out)
            .expect("writing to a Vec cannot fail");
        String::from_utf8(out).expect("ariadne emits UTF-8")
    }
}
