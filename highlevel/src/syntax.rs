//! Lexing. The spec language is line-based and indentation-structured:
//! each line becomes a list of tokens, and deeper-indented lines become
//! children of the line above them.

use crate::diag::{Diagnostic, Span};

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Ident(String),
    Num(String),
    Str(String),
    Arrow,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Comma,
    Colon,
    Eq,
    EqEq,
    Question,
    Dot,
    Other(char),
}

impl Tok {
    pub fn describe(&self) -> String {
        match self {
            Tok::Ident(s) => format!("`{s}`"),
            Tok::Num(s) => format!("`{s}`"),
            Tok::Str(s) => format!("\"{s}\""),
            Tok::Arrow => "`->`".into(),
            Tok::LParen => "`(`".into(),
            Tok::RParen => "`)`".into(),
            Tok::LBracket => "`[`".into(),
            Tok::RBracket => "`]`".into(),
            Tok::Comma => "`,`".into(),
            Tok::Colon => "`:`".into(),
            Tok::Eq => "`=`".into(),
            Tok::EqEq => "`==`".into(),
            Tok::Question => "`?`".into(),
            Tok::Dot => "`.`".into(),
            Tok::Other(c) => format!("`{c}`"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Token {
    pub tok: Tok,
    pub col: usize,
    pub len: usize,
}

#[derive(Debug, Clone)]
pub struct Line {
    pub file: String,
    pub no: usize,
    pub indent: usize,
    pub toks: Vec<Token>,
    pub raw: String,
}

impl Line {
    pub fn tok_span(&self, i: usize) -> Span {
        let t = &self.toks[i];
        Span { file: self.file.clone(), line: self.no, col: t.col, len: t.len }
    }

    /// The whole content of the line.
    pub fn span(&self) -> Span {
        let len = self.raw.trim_end().chars().count().saturating_sub(self.indent);
        Span { file: self.file.clone(), line: self.no, col: self.indent + 1, len: len.max(1) }
    }

    /// The position just past the last token.
    pub fn end_span(&self) -> Span {
        let col = self.toks.last().map(|t| t.col + t.len).unwrap_or(self.indent + 1);
        Span { file: self.file.clone(), line: self.no, col, len: 1 }
    }
}

#[derive(Debug, Clone)]
pub struct Node {
    pub line: Line,
    pub children: Vec<Node>,
}

/// Turn a file into a tree of lines.
pub fn lex(file: &str, text: &str, diags: &mut Vec<Diagnostic>) -> Vec<Node> {
    let mut lines = Vec::new();
    for (idx, raw) in text.lines().enumerate() {
        let no = idx + 1;
        let chars: Vec<char> = raw.chars().collect();
        let mut indent = 0;
        while indent < chars.len() && chars[indent] == ' ' {
            indent += 1;
        }
        if indent < chars.len() && chars[indent] == '\t' {
            diags.push(
                Diagnostic::new(
                    "syntax",
                    &Span { file: file.into(), line: no, col: indent + 1, len: 1 },
                    "tabs are not allowed for indentation",
                )
                .help("indent with spaces"),
            );
            continue;
        }
        let toks = lex_line(file, no, &chars, indent, diags);
        if toks.is_empty() {
            continue;
        }
        lines.push(Line { file: file.into(), no, indent, toks, raw: raw.to_string() });
    }

    let mut roots: Vec<Node> = Vec::new();
    let mut stack: Vec<Node> = Vec::new();
    for line in lines {
        while stack.last().is_some_and(|top| top.line.indent >= line.indent) {
            let done = stack.pop().unwrap();
            attach(&mut stack, &mut roots, done);
        }
        if stack.is_empty() && line.indent > 0 {
            diags.push(
                Diagnostic::new("syntax", &line.span(), "unexpected indentation")
                    .help("top-level declarations start in the first column"),
            );
        }
        stack.push(Node { line, children: Vec::new() });
    }
    while let Some(done) = stack.pop() {
        attach(&mut stack, &mut roots, done);
    }
    roots
}

fn attach(stack: &mut [Node], roots: &mut Vec<Node>, node: Node) {
    match stack.last_mut() {
        Some(parent) => parent.children.push(node),
        None => roots.push(node),
    }
}

fn lex_line(
    file: &str,
    no: usize,
    chars: &[char],
    start: usize,
    diags: &mut Vec<Diagnostic>,
) -> Vec<Token> {
    let mut toks = Vec::new();
    let mut i = start;
    while i < chars.len() {
        let c = chars[i];
        let col = i + 1;
        if c == ' ' || c == '\t' {
            i += 1;
            continue;
        }
        if c == '#' {
            break;
        }
        if c.is_ascii_alphabetic() || c == '_' {
            let s = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            toks.push(Token { tok: Tok::Ident(chars[s..i].iter().collect()), col, len: i - s });
            continue;
        }
        if c.is_ascii_digit() {
            let s = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            if i + 1 < chars.len() && chars[i] == '.' && chars[i + 1].is_ascii_digit() {
                i += 1;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
            }
            toks.push(Token { tok: Tok::Num(chars[s..i].iter().collect()), col, len: i - s });
            continue;
        }
        if c == '"' {
            let s = i;
            i += 1;
            let mut value = String::new();
            let mut closed = false;
            while i < chars.len() {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    value.push(chars[i + 1]);
                    i += 2;
                    continue;
                }
                if chars[i] == '"' {
                    closed = true;
                    i += 1;
                    break;
                }
                value.push(chars[i]);
                i += 1;
            }
            if !closed {
                diags.push(Diagnostic::new(
                    "syntax",
                    &Span { file: file.into(), line: no, col, len: i - s },
                    "this string is never closed",
                ));
            }
            toks.push(Token { tok: Tok::Str(value), col, len: i - s });
            continue;
        }
        let two = if i + 1 < chars.len() { Some(chars[i + 1]) } else { None };
        let (tok, len) = match (c, two) {
            ('-', Some('>')) => (Tok::Arrow, 2),
            ('=', Some('=')) => (Tok::EqEq, 2),
            ('(', _) => (Tok::LParen, 1),
            (')', _) => (Tok::RParen, 1),
            ('[', _) => (Tok::LBracket, 1),
            (']', _) => (Tok::RBracket, 1),
            (',', _) => (Tok::Comma, 1),
            (':', _) => (Tok::Colon, 1),
            ('=', _) => (Tok::Eq, 1),
            ('?', _) => (Tok::Question, 1),
            ('.', _) => (Tok::Dot, 1),
            (other, _) => (Tok::Other(other), 1),
        };
        toks.push(Token { tok, col, len });
        i += len;
    }
    toks
}

/// A cursor over the tokens of one line.
pub struct Cur<'a> {
    pub line: &'a Line,
    pub i: usize,
}

impl<'a> Cur<'a> {
    pub fn new(line: &'a Line) -> Self {
        Cur { line, i: 0 }
    }

    pub fn peek(&self) -> Option<&'a Tok> {
        self.line.toks.get(self.i).map(|t| &t.tok)
    }

    pub fn at_end(&self) -> bool {
        self.i >= self.line.toks.len()
    }

    /// Span of the current token, or the end of the line when there is none.
    pub fn span(&self) -> Span {
        if self.at_end() {
            self.line.end_span()
        } else {
            self.line.tok_span(self.i)
        }
    }

    pub fn bump(&mut self) {
        self.i += 1;
    }

    pub fn eat(&mut self, tok: &Tok) -> bool {
        if self.peek() == Some(tok) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    pub fn eat_kw(&mut self, kw: &str) -> bool {
        if matches!(self.peek(), Some(Tok::Ident(s)) if s == kw) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    pub fn err(&self, expected: &str) -> Diagnostic {
        let found = match self.peek() {
            Some(t) => t.describe(),
            None => "the end of the line".into(),
        };
        Diagnostic::new("syntax", &self.span(), format!("expected {expected}, found {found}"))
    }

    pub fn ident(&mut self, what: &str) -> Result<(String, Span), Diagnostic> {
        match self.peek() {
            Some(Tok::Ident(s)) => {
                let span = self.span();
                self.i += 1;
                Ok((s.clone(), span))
            }
            _ => Err(self.err(what)),
        }
    }

    pub fn expect(&mut self, tok: &Tok, what: &str) -> Result<Span, Diagnostic> {
        if self.peek() == Some(tok) {
            let span = self.span();
            self.i += 1;
            Ok(span)
        } else {
            Err(self.err(what))
        }
    }

    pub fn expect_kw(&mut self, kw: &str) -> Result<Span, Diagnostic> {
        let span = self.span();
        if self.eat_kw(kw) {
            Ok(span)
        } else {
            Err(self.err(&format!("`{kw}`")))
        }
    }

    /// Fail if anything is left on the line.
    pub fn done(&self) -> Result<(), Diagnostic> {
        if self.at_end() {
            Ok(())
        } else {
            Err(self.err("the end of the line"))
        }
    }

    /// The raw text from the current token to the end of the line, without comments.
    pub fn rest_raw(&self) -> String {
        match self.line.toks.get(self.i) {
            Some(t) => {
                let rest: String = self.line.raw.chars().skip(t.col - 1).collect();
                let rest = match rest.find(" #") {
                    Some(pos) => rest[..pos].to_string(),
                    None => rest,
                };
                rest.trim().to_string()
            }
            None => String::new(),
        }
    }
}
