use ariadne::{Config, IndexType, Label, Report, ReportKind, Source};

use crate::Span;

/// Stable error codes (spec § 8). Syntax errors use K00xx.
pub mod codes {
    pub const UNEXPECTED_CHAR: &str = "K0001";
    pub const UNTERMINATED_COMMENT: &str = "K0002";
    pub const INT_OVERFLOW: &str = "K0003";
    pub const BAD_ESCAPE: &str = "K0004";
    pub const EXPECTED: &str = "K0010";
    pub const ONE_TUPLE: &str = "K0011";
    pub const TOO_DEEP: &str = "K0012";
}

#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
    pub code: &'static str,
    pub message: String,
    pub span: Span,
    pub notes: Vec<String>,
}

impl Diagnostic {
    pub fn new(code: &'static str, message: impl Into<String>, span: Span) -> Diagnostic {
        Diagnostic {
            code,
            message: message.into(),
            span,
            notes: Vec::new(),
        }
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Diagnostic {
        self.notes.push(note.into());
        self
    }

    /// Renders the diagnostic with a source excerpt. Spans are byte offsets.
    pub fn render(&self, file: &str, src: &str, color: bool) -> String {
        let config = Config::default()
            .with_color(color)
            .with_index_type(IndexType::Byte);
        let mut report = Report::build(ReportKind::Error, (file, self.span.range()))
            .with_config(config)
            .with_code(self.code)
            .with_message(&self.message)
            .with_label(Label::new((file, self.span.range())).with_message(&self.message));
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
