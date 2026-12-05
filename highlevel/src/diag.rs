//! Diagnostics: every problem Highlevel reports points at a file, line and column.

use serde::Serialize;
use std::collections::BTreeMap;

/// Source files keyed by their path relative to the project root.
pub type Sources = BTreeMap<String, String>;

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct Span {
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub len: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Diagnostic {
    pub code: &'static str,
    pub message: String,
    pub span: Span,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
}

impl Diagnostic {
    pub fn new(code: &'static str, span: &Span, message: impl Into<String>) -> Self {
        Diagnostic { code, message: message.into(), span: span.clone(), help: None }
    }

    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }
}

/// Render a diagnostic with the offending source line and a caret under it.
pub fn render(d: &Diagnostic, sources: &Sources) -> String {
    let mut out = format!("error[{}]: {}\n", d.code, d.message);
    out.push_str(&format!("  --> {}:{}:{}\n", d.span.file, d.span.line, d.span.col));
    let line = sources
        .get(&d.span.file)
        .and_then(|text| text.lines().nth(d.span.line.saturating_sub(1)));
    if let Some(line) = line {
        let gutter = d.span.line.to_string();
        let pad = " ".repeat(gutter.len());
        out.push_str(&format!(" {pad} |\n"));
        out.push_str(&format!(" {gutter} | {line}\n"));
        out.push_str(&format!(
            " {pad} | {}{}\n",
            " ".repeat(d.span.col.saturating_sub(1)),
            "^".repeat(d.span.len.max(1))
        ));
    }
    if let Some(help) = &d.help {
        out.push_str(&format!("  = help: {help}\n"));
    }
    out
}
