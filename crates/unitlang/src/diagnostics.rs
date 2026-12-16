//! Errors from every stage, in one shape, rendered with ariadne.

use ariadne::{Config, IndexType, Label, Report, ReportKind, Source};

use crate::lexer::{LexError, LexErrorKind, Span};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// The headline, e.g. "expected `;` after the expression".
    pub message: String,
    pub span: Span,
    /// Text placed under the underlined span.
    pub label: String,
    pub note: Option<String>,
}

impl Diagnostic {
    #[must_use]
    pub fn new(message: impl Into<String>, span: Span, label: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            span,
            label: label.into(),
            note: None,
        }
    }

    #[must_use]
    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// Renders the diagnostic as plain text (no colour) with the source line underlined.
    ///
    /// # Panics
    ///
    /// Never in practice: the report is written to an in-memory buffer.
    #[must_use]
    pub fn render(&self, source_name: &str, source: &str) -> String {
        // Spans are byte offsets from logos; ariadne counts chars unless told otherwise.
        let config = Config::default()
            .with_color(false)
            .with_index_type(IndexType::Byte);
        let mut report = Report::build(ReportKind::Error, (source_name, self.span.clone()))
            .with_config(config)
            .with_message(&self.message)
            .with_label(Label::new((source_name, self.span.clone())).with_message(&self.label));
        if let Some(note) = &self.note {
            report = report.with_note(note);
        }
        let mut out = Vec::new();
        report
            .finish()
            .write((source_name, Source::from(source)), &mut out)
            .expect("writing to a Vec cannot fail");
        String::from_utf8(out).expect("ariadne writes UTF-8")
    }
}

impl From<LexError> for Diagnostic {
    fn from(error: LexError) -> Self {
        let (message, label) = match error.kind {
            LexErrorKind::UnexpectedCharacter => ("unexpected character", "not part of any token"),
            LexErrorKind::UnterminatedString => {
                ("unterminated string", "no closing `\"` on this line")
            }
            LexErrorKind::UnknownEscape => (
                "unknown escape in string",
                "only \\n, \\t, \\\\ and \\\" are allowed",
            ),
            LexErrorKind::NumberTooLarge => ("number too large", "does not fit in a 64-bit float"),
        };
        Diagnostic::new(message, error.span, label)
    }
}
