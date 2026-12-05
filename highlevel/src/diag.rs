//! Diagnostics: every problem Highlevel reports names the file it is in and
//! the place inside that file.

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct Span {
    pub file: String,
    /// Where in the file: the entry and the key, such as `Order: fields.total.default`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub at: String,
    /// Known only for JSON that could not be read at all.
    #[serde(skip_serializing_if = "is_zero")]
    pub line: usize,
    #[serde(skip_serializing_if = "is_zero")]
    pub col: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl Span {
    pub fn new(file: &str, at: impl Into<String>) -> Span {
        Span { file: file.to_string(), at: at.into(), line: 0, col: 0 }
    }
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

pub fn render(d: &Diagnostic) -> String {
    let mut out = format!("error[{}]: {}\n", d.code, d.message);
    let place = match (d.span.line, d.span.at.is_empty()) {
        (0, true) => d.span.file.clone(),
        (0, false) => format!("{}: {}", d.span.file, d.span.at),
        (line, _) => format!("{}:{}:{}", d.span.file, line, d.span.col),
    };
    out.push_str(&format!("  --> {place}\n"));
    if let Some(help) = &d.help {
        out.push_str(&format!("  = help: {help}\n"));
    }
    out
}
