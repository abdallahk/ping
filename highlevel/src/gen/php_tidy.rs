//! What Highlevel writes in PHP, tidied as Laravel's Pint tidies it, so that
//! `pint --test` passes on a generated app and Pint changes nothing in it.
//!
//! The emitters write whole class names where they are used
//! (`\App\Domains\Sales\Models\Order::class`) and do not keep track of their
//! imports. This pass does what Pint's Laravel preset would: it imports each
//! class it can (`use App\Domains\Sales\Models\Order;`, then `Order::class`),
//! in code and in the types of doc comments; drops imports nothing uses, and
//! those of the file's own namespace; sorts the imports and groups them, constants,
//! classes then functions; joins strings with `.` and no spaces; writes an
//! empty body as `{}`; and leaves a blank line before a `return` or a
//! `continue` that follows another statement.
//!
//! It reads PHP as far as it needs to: strings, comments, doc comments and
//! heredocs are told apart from code, and only code and doc types change.

use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Code,
    Text,
    Comment,
    Doc,
}

/// The source in runs: code, a string, a comment, a doc comment.
fn runs(src: &str) -> Vec<(Kind, String)> {
    let b = src.as_bytes();
    let mut out: Vec<(Kind, String)> = Vec::new();
    let mut code = String::new();
    let mut i = 0;
    let flush = |code: &mut String, out: &mut Vec<(Kind, String)>| {
        if !code.is_empty() {
            out.push((Kind::Code, std::mem::take(code)));
        }
    };
    while i < b.len() {
        let c = b[i];
        let rest = &src[i..];
        if c == b'\'' || c == b'"' || c == b'`' {
            flush(&mut code, &mut out);
            let mut j = i + 1;
            while j < b.len() && b[j] != c {
                j += if b[j] == b'\\' { 2 } else { 1 };
            }
            let end = (j + 1).min(b.len());
            out.push((Kind::Text, src[i..end].to_string()));
            i = end;
        } else if rest.starts_with("/**") && !rest.starts_with("/**/") {
            flush(&mut code, &mut out);
            let end = rest.find("*/").map(|e| i + e + 2).unwrap_or(b.len());
            out.push((Kind::Doc, src[i..end].to_string()));
            i = end;
        } else if rest.starts_with("/*") {
            flush(&mut code, &mut out);
            let end = rest.find("*/").map(|e| i + e + 2).unwrap_or(b.len());
            out.push((Kind::Comment, src[i..end].to_string()));
            i = end;
        } else if rest.starts_with("//") || (c == b'#' && !rest.starts_with("#[")) {
            flush(&mut code, &mut out);
            let end = rest.find('\n').map(|e| i + e).unwrap_or(b.len());
            out.push((Kind::Comment, src[i..end].to_string()));
            i = end;
        } else if rest.starts_with("<<<") {
            flush(&mut code, &mut out);
            let head_end = rest.find('\n').map(|e| i + e + 1).unwrap_or(b.len());
            let label: String = src[i + 3..head_end].trim().trim_matches(|c| c == '\'' || c == '"').to_string();
            let mut end = b.len();
            let mut at = head_end;
            while at < b.len() {
                let line_end = src[at..].find('\n').map(|e| at + e).unwrap_or(b.len());
                let line = src[at..line_end].trim_start();
                if !label.is_empty() && line.starts_with(&label) && !line[label.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_') {
                    end = at + (src[at..line_end].len() - line.len()) + label.len();
                    break;
                }
                at = line_end + 1;
            }
            out.push((Kind::Text, src[i..end].to_string()));
            i = end;
        } else {
            let ch = rest.chars().next().unwrap();
            code.push(ch);
            i += ch.len_utf8();
        }
    }
    flush(&mut code, &mut out);
    out
}

/// What each line of the source starts in, at its first character that
/// is not a space.
fn line_kinds(src: &str) -> Vec<Kind> {
    let mut bounds: Vec<(usize, usize, Kind)> = Vec::new();
    let mut offset = 0;
    for (kind, text) in runs(src) {
        bounds.push((offset, offset + text.len(), kind));
        offset += text.len();
    }
    // Lines start further on each time, so the run each is in is found
    // by moving on from the last one's.
    let mut out = Vec::new();
    let mut at = 0;
    let mut k = 0;
    for line in src.split('\n') {
        let pos = at + (line.len() - line.trim_start().len());
        while k < bounds.len() && bounds[k].1 <= pos {
            k += 1;
        }
        out.push(bounds.get(k).filter(|(s, e, _)| pos >= *s && pos < *e).map(|b| b.2).unwrap_or(Kind::Code));
        at += line.len() + 1;
    }
    out
}

fn ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || !c.is_ascii()
}

fn ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || !c.is_ascii()
}

/// A name in code: where it starts and ends, and whether it is qualified.
struct Name {
    start: usize,
    end: usize,
    text: String,
}

/// Every name in a run of code, with what comes before and after it.
fn names(code: &str) -> Vec<Name> {
    let chars: Vec<(usize, char)> = code.char_indices().collect();
    let mut out = Vec::new();
    let mut k = 0;
    while k < chars.len() {
        let (at, c) = chars[k];
        let before = if k > 0 { Some(chars[k - 1].1) } else { None };
        let starts = (c == '\\' && chars.get(k + 1).is_some_and(|&(_, n)| ident_start(n))) || ident_start(c);
        if starts && !before.is_some_and(|p| ident_char(p) || p == '\\' || p == '$') {
            let mut m = k;
            if chars[m].1 == '\\' {
                m += 1;
            }
            loop {
                while m < chars.len() && ident_char(chars[m].1) {
                    m += 1;
                }
                if m + 1 < chars.len() && chars[m].1 == '\\' && ident_start(chars[m + 1].1) {
                    m += 1;
                    continue;
                }
                break;
            }
            let end = chars.get(m).map(|&(i, _)| i).unwrap_or(code.len());
            out.push(Name { start: at, end, text: code[at..end].to_string() });
            k = m;
            continue;
        }
        k += 1;
    }
    out
}

/// An import: `use App\Models\User;`, `use X as Y;`, `use function X;`.
#[derive(Clone, Debug)]
struct Import {
    kind: u8, // 0 const, 1 class, 2 function
    name: String,
    alias: String,
    explicit: bool,
}

impl Import {
    fn line(&self) -> String {
        let kind = match self.kind {
            0 => "const ",
            2 => "function ",
            _ => "",
        };
        if self.explicit {
            format!("use {kind}{} as {};", self.name, self.alias)
        } else {
            format!("use {kind}{};", self.name)
        }
    }
}

fn parse_import(line: &str) -> Option<Import> {
    let body = line.strip_prefix("use ")?.strip_suffix(';')?.trim();
    if body.contains('{') || body.contains(',') || body.contains('(') {
        return None;
    }
    let (kind, body) = if let Some(r) = body.strip_prefix("function ") {
        (2, r.trim())
    } else if let Some(r) = body.strip_prefix("const ") {
        (0, r.trim())
    } else {
        (1, body)
    };
    let (name, alias, explicit) = match body.split_once(" as ") {
        Some((n, a)) => (n.trim(), a.trim().to_string(), true),
        None => (body, last(body).to_string(), false),
    };
    Some(Import { kind, name: name.trim_start_matches('\\').to_string(), alias, explicit })
}

fn last(name: &str) -> &str {
    name.rsplit('\\').next().unwrap_or(name)
}

fn namespace_of(name: &str) -> &str {
    name.rsplit_once('\\').map(|(n, _)| n).unwrap_or("")
}

/// The words of code a name is not used as a class by: `$x->name`, `X::name`.
fn member(code: &str, start: usize) -> bool {
    let before = code[..start].trim_end();
    before.ends_with("->") || before.ends_with("::") || before.ends_with('$')
}

/// A name used as a function rather than a class: `\Foo\bar(…)`, not after `new`.
fn called(code: &str, name: &Name) -> bool {
    let after = code[name.end..].trim_start();
    if !after.starts_with('(') {
        return false;
    }
    let before = code[..name.start].trim_end();
    !(before.ends_with("new") && !before[..before.len() - 3].ends_with(|c: char| ident_char(c)))
}

fn keyword_before(code: &str, start: usize, word: &str) -> bool {
    let before = code[..start].trim_end();
    before.ends_with(word) && !before[..before.len() - word.len()].ends_with(|c: char| ident_char(c) || c == '\\')
}

/// The doc tags whose types Pint imports classes from.
const DOC_TAGS: &[&str] = &[
    "param", "return", "var", "property", "property-read", "property-write", "see", "throws", "extends", "implements", "use", "mixin", "param-out",
    "phpstan-param", "phpstan-return", "phpstan-var", "phpstan-property", "phpstan-property-read", "phpstan-property-write", "phpstan-extends",
    "phpstan-implements", "phpstan-use", "psalm-param", "psalm-return", "psalm-var", "psalm-property", "psalm-property-read", "psalm-property-write",
    "psalm-extends", "psalm-implements", "psalm-use",
];

/// The types of a doc comment's tags, as ranges of it.
fn doc_types(doc: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(found) = doc[from..].find('@') {
        let at = from + found;
        from = at + 1;
        let tag_end = doc[at + 1..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).map(|e| at + 1 + e).unwrap_or(doc.len());
        let tag = &doc[at + 1..tag_end];
        if !DOC_TAGS.contains(&tag) {
            continue;
        }
        let rest = &doc[tag_end..];
        let skip = rest.len() - rest.trim_start_matches([' ', '\t']).len();
        let start = tag_end + skip;
        let mut depth = 0i32;
        let mut end = doc.len();
        for (i, c) in doc[start..].char_indices() {
            match c {
                '<' | '{' | '(' | '[' => depth += 1,
                '>' | '}' | ')' | ']' => depth -= 1,
                c if c.is_whitespace() && depth <= 0 => {
                    end = start + i;
                    break;
                }
                _ => {}
            }
            if depth < 0 {
                end = start + i;
                break;
            }
        }
        if end > start {
            out.push((start, end));
        }
        from = end.max(from);
    }
    out
}

/// Tidy one PHP file as Pint's Laravel preset would.
pub fn tidy(src: &str) -> String {
    let imported = imports(src);
    let spaced = statements(&imported);
    empty_bodies(&useless_returns(&spaced))
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// Whether a line opens the body of a function or a closure, its `{` at
/// the end: `$f = function () {`, or a lone `{` under a declaration.
fn opens_function(lines: &[&str], at: usize) -> bool {
    let line = lines[at].trim();
    // `{` alone under a declaration, or `): void {` ending one over several lines.
    if line == "{" || (line.starts_with(')') && line.ends_with('{')) {
        // The declaration may run over several lines: `) : void` closes it.
        let indent = indent_of(lines[at]);
        let mut j = at;
        while j > 0 {
            j -= 1;
            let prev = lines[j];
            if prev.trim().is_empty() || indent_of(prev) > indent {
                continue;
            }
            if indent_of(prev) < indent {
                return false;
            }
            if prev.trim_start().starts_with(')') {
                continue;
            }
            return prev.contains("function ") || prev.contains("function(");
        }
        return false;
    }
    let control = ["if ", "if(", "elseif", "else", "foreach", "for ", "for(", "while", "switch", "catch", "try", "do "];
    line.ends_with('{') && (line.contains("function (") || line.contains("function(")) && !control.iter().any(|c| line.starts_with(c))
}

/// A bare `return;` that ends a function says nothing: Pint takes it out,
/// with the blank line put before it.
fn useless_returns(src: &str) -> String {
    let lines: Vec<&str> = src.split('\n').collect();
    let kinds = line_kinds(src);
    let mut drop = vec![false; lines.len()];
    for i in 0..lines.len() {
        if lines[i].trim() != "return;" || kinds[i] != Kind::Code {
            continue;
        }
        let indent = indent_of(lines[i]);
        // What closes the block comes next.
        let Some(next) = lines.get(i + 1) else { continue };
        if !next.trim_start().starts_with('}') || indent_of(next) + 4 != indent {
            continue;
        }
        // The block opens at the nearest line before, indented less.
        let Some(open) = (0..i).rev().find(|j| !lines[*j].trim().is_empty() && indent_of(lines[*j]) < indent) else { continue };
        if indent_of(lines[open]) + 4 != indent || !opens_function(&lines, open) {
            continue;
        }
        drop[i] = true;
        if i > open + 1 && lines[i - 1].trim().is_empty() {
            drop[i - 1] = true;
        }
    }
    lines.iter().zip(drop).filter(|(_, d)| !d).map(|(l, _)| *l).collect::<Vec<_>>().join("\n")
}

/// Imports: whole names in code and doc types become imports where they can.
fn imports(src: &str) -> String {
    // The file's imports, taken out; and where they go back.
    let mut lines: Vec<String> = src.split('\n').map(str::to_string).collect();
    let mut taken: Vec<Import> = Vec::new();
    let mut place: Option<usize> = None;
    let mut namespace = String::new();
    let mut namespace_line: Option<usize> = None;
    let kinds = line_kinds(src);
    let mut kept: Vec<String> = Vec::new();
    for (i, line) in lines.drain(..).enumerate() {
        // Only lines that start in code: not inside a comment or a string.
        if kinds[i] == Kind::Code {
            if let Some(ns) = line.strip_prefix("namespace ").and_then(|r| r.strip_suffix(';')) {
                namespace = ns.trim().to_string();
                namespace_line = Some(kept.len());
            }
            if line.starts_with("use ") {
                if let Some(import) = parse_import(&line) {
                    if place.is_none() {
                        place = Some(kept.len());
                    }
                    if !taken.iter().any(|t| t.kind == import.kind && t.name.eq_ignore_ascii_case(&import.name) && t.alias == import.alias) {
                        taken.push(import);
                    }
                    continue;
                }
            }
        }
        kept.push(line);
    }
    let body = kept.join("\n");

    // What each short name already means: an import, a class of the file,
    // or a class of the file's namespace named as it is.
    let segments = runs(&body);
    let mut claims: HashMap<String, String> = HashMap::new();
    for t in taken.iter().filter(|t| t.kind == 1) {
        claims.insert(t.alias.to_ascii_lowercase(), t.name.clone());
    }
    let qualify = |short: &str| if namespace.is_empty() { short.to_string() } else { format!("{namespace}\\{short}") };
    for (kind, text) in &segments {
        if *kind != Kind::Code {
            continue;
        }
        for n in names(text) {
            if n.text.contains('\\') || member(text, n.start) || !n.text.starts_with(|c: char| c.is_ascii_uppercase()) {
                continue;
            }
            if n.text == n.text.to_ascii_uppercase() && n.text.len() > 1 {
                continue; // A constant.
            }
            claims.entry(n.text.to_ascii_lowercase()).or_insert_with(|| qualify(&n.text));
        }
    }

    // Each whole name, in order, takes its short name if it is free.
    let mut added: Vec<Import> = Vec::new();
    let mut decide = |full: &str, claims: &mut HashMap<String, String>| -> Option<String> {
        let name = full.trim_start_matches('\\');
        let short = last(name);
        if let Some(t) = taken.iter().find(|t| t.kind == 1 && t.name.eq_ignore_ascii_case(name)) {
            return Some(t.alias.clone());
        }
        match claims.get(&short.to_ascii_lowercase()) {
            Some(meant) if meant.eq_ignore_ascii_case(name) => Some(short.to_string()),
            Some(_) => None,
            None => {
                claims.insert(short.to_ascii_lowercase(), name.to_string());
                if !namespace_of(name).eq_ignore_ascii_case(&namespace) {
                    added.push(Import { kind: 1, name: name.to_string(), alias: short.to_string(), explicit: false });
                }
                Some(short.to_string())
            }
        }
    };
    let whole = |text: &str| -> bool {
        let parts = text.trim_start_matches('\\').split('\\').count();
        parts >= 2 && (text.starts_with('\\') || namespace.is_empty())
    };
    let mut out = String::new();
    for (kind, text) in &segments {
        match kind {
            Kind::Code => {
                let mut done = String::new();
                let mut at = 0;
                for n in names(text) {
                    if !whole(&n.text) || member(text, n.start) || called(text, &n) || keyword_before(text, n.start, "namespace") {
                        continue;
                    }
                    if let Some(short) = decide(&n.text, &mut claims) {
                        done.push_str(&text[at..n.start]);
                        done.push_str(&short);
                        at = n.end;
                    }
                }
                done.push_str(&text[at..]);
                out.push_str(&done);
            }
            Kind::Doc => {
                let mut done = String::new();
                let mut at = 0;
                for (start, end) in doc_types(text) {
                    let ty = &text[start..end];
                    let mut changed = String::new();
                    let mut from = 0;
                    for n in names(ty) {
                        if !n.text.starts_with('\\') || n.text.matches('\\').count() < 2 {
                            continue;
                        }
                        if let Some(short) = decide(&n.text, &mut claims) {
                            changed.push_str(&ty[from..n.start]);
                            changed.push_str(&short);
                            from = n.end;
                        }
                    }
                    changed.push_str(&ty[from..]);
                    done.push_str(&text[at..start]);
                    done.push_str(&changed);
                    at = end;
                }
                done.push_str(&text[at..]);
                out.push_str(&done);
            }
            _ => out.push_str(text),
        }
    }

    // Which imports are used: by name in code, or in a comment.
    let after = runs(&out);
    let used = |alias: &str, kind: u8| -> bool {
        after.iter().any(|(k, text)| match k {
            Kind::Code => names(text).iter().any(|n| {
                let first = n.text.split('\\').next().unwrap_or("");
                !n.text.starts_with('\\')
                    && first.eq_ignore_ascii_case(alias)
                    && (kind != 1 || !member(text, n.start))
                    && !(kind == 1 && n.text == first && keyword_before(text, n.start, "function"))
            }),
            Kind::Doc | Kind::Comment => {
                let lower = text.to_ascii_lowercase();
                let want = alias.to_ascii_lowercase();
                lower.match_indices(&want).any(|(i, _)| {
                    let before = lower[..i].chars().last();
                    let next = lower[i + want.len()..].chars().next();
                    !before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '$' || c == '\\') && !next.is_some_and(|c| c.is_ascii_alphanumeric())
                })
            }
            Kind::Text => false,
        })
    };
    let mut all: Vec<Import> = taken.into_iter().chain(added).collect();
    all.retain(|t| {
        let same_namespace = t.kind == 1 && !t.explicit && namespace_of(&t.name).eq_ignore_ascii_case(&namespace) && !namespace.is_empty();
        !same_namespace && used(&t.alias, t.kind)
    });
    let key = |t: &Import| t.name.replace('\\', " ").to_ascii_lowercase();
    all.sort_by(|a, b| a.kind.cmp(&b.kind).then_with(|| key(a).cmp(&key(b))));
    all.dedup_by(|a, b| a.kind == b.kind && a.name.eq_ignore_ascii_case(&b.name) && a.alias == b.alias);
    let mut block: Vec<String> = Vec::new();
    for (i, t) in all.iter().enumerate() {
        if i > 0 && all[i - 1].kind != t.kind {
            block.push(String::new());
        }
        block.push(t.line());
    }

    // Put them back: where they were, after the namespace, or after the
    // file's opening comments.
    let mut lines: Vec<String> = out.split('\n').map(str::to_string).collect();
    let at = match (place, namespace_line) {
        (Some(p), _) => p,
        (None, Some(n)) => n + 1,
        (None, None) => {
            let mut i = 1;
            while i < lines.len() && (lines[i].trim().is_empty() || lines[i].starts_with("//")) {
                i += 1;
            }
            // Back over the blank lines before what follows the comments.
            while i > 1 && lines[i - 1].trim().is_empty() {
                i -= 1;
            }
            i
        }
    };
    // The blank lines around the block are the block's to set.
    let mut start = at;
    while start > 0 && lines[start - 1].trim().is_empty() {
        start -= 1;
    }
    let mut end = at;
    while end < lines.len() && lines[end].trim().is_empty() {
        end += 1;
    }
    let mut middle: Vec<String> = vec![String::new()];
    if !block.is_empty() {
        middle.extend(block);
        middle.push(String::new());
    }
    lines.splice(start..end, middle);
    // One blank line after the namespace.
    if let Some(n) = lines.iter().position(|l| l.starts_with("namespace ") && l.ends_with(';')) {
        let mut next = n + 1;
        while next < lines.len() && lines[next].trim().is_empty() {
            next += 1;
        }
        lines.splice(n + 1..next, [String::new()]);
    }
    lines.join("\n")
}

/// Strings joined with `.` and no spaces, and a blank line before a
/// `return` or `continue` that follows another statement.
fn statements(src: &str) -> String {
    let mut joined = String::new();
    for (kind, text) in runs(src) {
        if kind == Kind::Code {
            let after_token = !joined.is_empty() && !joined.ends_with('\n');
            joined.push_str(&concat(&text, after_token));
        } else {
            joined.push_str(&text);
        }
    }
    // Which lines start inside code, so a `return` in a string is left be.
    let starts_in_code: Vec<bool> = line_kinds(&joined).into_iter().map(|k| k == Kind::Code).collect();
    let lines: Vec<&str> = joined.split('\n').collect();
    let mut out: Vec<String> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let t = line.trim_start();
        let statement = ["return", "continue"].iter().any(|w| t.starts_with(w) && !t[w.len()..].starts_with(|c: char| ident_char(c)));
        if statement && starts_in_code[i] {
            if let Some(prev) = out.last() {
                let p = code_end(prev);
                if !prev.trim().is_empty() && (p.ends_with(';') || p.ends_with('}')) && !prev.trim_start().starts_with("//") && !prev.trim_start().starts_with('*') {
                    out.push(String::new());
                }
            }
        }
        out.push(line.to_string());
    }
    out.join("\n")
}

/// A line without a comment at its end.
fn code_end(line: &str) -> String {
    let mut code = String::new();
    for (kind, text) in runs(&format!("{line}\n")) {
        if kind != Kind::Comment && kind != Kind::Doc {
            code.push_str(&text);
        }
    }
    code.trim_end().to_string()
}

/// `'a' . $b` as `'a'.$b`. `after_token`: the run follows a string or a
/// comment on the same line, so spaces it starts with are between tokens.
fn concat(code: &str, after_token: bool) -> String {
    let mut out = String::with_capacity(code.len());
    let chars: Vec<char> = code.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let number = chars.get(i + 1).is_some_and(|c| c.is_ascii_digit()) || (i > 0 && chars[i - 1].is_ascii_digit());
        if chars[i] == '.' && !number && chars.get(i + 1) != Some(&'.') && chars.get(i + 1) != Some(&'=') && (i == 0 || chars[i - 1] != '.') {
            let prev_digit = out.trim_end_matches(' ').ends_with(|c: char| c.is_ascii_digit());
            let next_digit = chars[i + 1..].iter().find(|c| **c != ' ').is_some_and(|c| c.is_ascii_digit());
            // Not a number's point, nor the end of a line or the start of one.
            let before = out.trim_end_matches(' ');
            let spaced_before = out.ends_with(' ') && !before.ends_with('\n') && (!before.is_empty() || after_token);
            if spaced_before && !(prev_digit && next_digit) {
                let trimmed = out.trim_end_matches(' ').len();
                out.truncate(trimmed);
            }
            out.push('.');
            let mut j = i + 1;
            let spaces = chars[j..].iter().take_while(|c| **c == ' ').count();
            if spaces > 0 && chars.get(j + spaces).is_none_or(|c| *c != '\n') && !(prev_digit && next_digit) {
                j += spaces;
            }
            i = j;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// A body with nothing in it is `{}` on the line of what it belongs to.
fn empty_bodies(src: &str) -> String {
    let lines: Vec<&str> = src.split('\n').collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        // A closure's: `function () {` and its `}` close up as `function () {}`.
        if line.trim_end().ends_with('{') && line.trim() != "{" && i + 1 < lines.len() {
            let close = lines[i + 1];
            let body = vec![line];
            if close.trim_start().starts_with('}') && indent_of(close) == indent_of(line) && opens_function(&body, 0) {
                out.push(format!("{}{}", line.trim_end(), close.trim_start()));
                i += 2;
                continue;
            }
        }
        if line.trim() == "{" && i + 1 < lines.len() && lines[i + 1].trim() == "}" {
            let indent = &line[..line.len() - line.trim_start().len()];
            let close = lines[i + 1];
            let same = &close[..close.len() - close.trim_start().len()] == indent;
            if let Some(prev) = out.last_mut() {
                let p = prev.trim_start();
                let declares = p.contains("function ") || p.contains("class ") || p.contains("interface ") || p.contains("trait ") || p.contains("enum ");
                if same && declares && !prev.trim_end().ends_with(['{', ';', ',']) {
                    prev.push_str(" {}");
                    i += 2;
                    continue;
                }
            }
        }
        out.push(line.to_string());
        i += 1;
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shop's code, tidied once, is left alone the second time; and its
    /// migrations, which are written once and never again, were tidy before
    /// this pass existed, so it must not change them.
    #[test]
    fn tidying_settles_and_leaves_migrations_as_they_were() {
        use crate::project::Project;
        use std::path::Path;
        let project = Project::locate(Some(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/shop")))).unwrap();
        let (source, diags) = crate::source::load(&project.sources().unwrap());
        assert!(diags.is_empty(), "{diags:?}");
        let app = crate::app::from_source(&source).unwrap();
        for file in crate::gen::php::generate(&app) {
            if file.path.ends_with(".php") && !file.path.ends_with(".blade.php") {
                let once = tidy(&file.content);
                assert_eq!(tidy(&once), once, "{}", file.path);
            }
        }
        use crate::schema;
        let changes = schema::diff(&schema::State::default(), &schema::from_app(&app), app.uses_roles(), &schema::renames(&app, &Default::default())).unwrap();
        let migrations = crate::gen::php::migrations(&changes, 1);
        assert!(migrations.len() > 1);
        for file in migrations {
            assert_eq!(tidy(&file.content), file.content, "{}", file.path);
        }
    }

    #[test]
    fn whole_names_are_imported_and_imports_sorted() {
        let src = "<?php\n\n// Generated.\n\nnamespace App\\Domains\\Sales\\Models;\n\nuse Illuminate\\Support\\Str;\nuse App\\Http\\Controllers\\Controller;\nuse App\\Domains\\Sales\\Models\\Unused;\nuse Illuminate\\Database\\Eloquent\\Model;\n\n/**\n * @property \\App\\Models\\User $owner Who took it.\n * @return array{value: \\App\\Domains\\Sales\\Models\\Order}\n */\nclass Order extends Model\n{\n    public function owner()\n    {\n        $x = Str::of('\\App\\Not\\This');\n        // \\App\\Not\\That either.\n        \\App\\Highlevel\\helper(1);\n        return $this->belongsTo(\\App\\Models\\User::class, 'owner_id');\n    }\n\n    public function customer()\n    {\n        return $this->belongsTo(\\App\\Domains\\Sales\\Models\\Customer::class);\n    }\n}\n";
        let out = tidy(src);
        assert!(out.contains("namespace App\\Domains\\Sales\\Models;\n\nuse App\\Models\\User;\nuse Illuminate\\Database\\Eloquent\\Model;\nuse Illuminate\\Support\\Str;\n\n/**"), "{out}");
        assert!(out.contains("@property User $owner"), "{out}");
        assert!(out.contains("@return array{value: Order}"), "{out}");
        assert!(out.contains("belongsTo(User::class, 'owner_id')"), "{out}");
        assert!(out.contains("belongsTo(Customer::class)"), "{out}");
        assert!(out.contains("'\\App\\Not\\This'") && out.contains("// \\App\\Not\\That"), "{out}");
        assert!(out.contains("\\App\\Highlevel\\helper(1);\n\n        return"), "{out}");
        assert!(!out.contains("Controller") && !out.contains("Unused"), "{out}");
        assert_eq!(tidy(&out), out);
    }

    #[test]
    fn a_short_name_that_is_taken_stays_whole() {
        let src = "<?php\n\nnamespace App\\Models;\n\nuse App\\Highlevel\\Generated\\Models\\User as Generated;\n\nclass User extends Generated\n{\n    public function a()\n    {\n        return \\Illuminate\\Foundation\\Auth\\User::class;\n    }\n}\n";
        let out = tidy(src);
        assert!(out.contains("return \\Illuminate\\Foundation\\Auth\\User::class;"), "{out}");
        assert!(out.contains("use App\\Highlevel\\Generated\\Models\\User as Generated;"), "{out}");
    }

    #[test]
    fn a_return_that_ends_a_function_goes() {
        let src = "<?php\n\nnamespace App\\Jobs;\n\nclass A\n{\n    public function one(): void\n    {\n        return;\n    }\n\n    public function two(\n        int $a,\n    ): void {\n        $x = 1;\n\n        return;\n    }\n\n    public function three(bool $y): void\n    {\n        if ($y) {\n            return;\n        }\n        $f = function () {\n            return;\n        };\n        $this->x(function () {\n        });\n        foreach ([1] as $i) {\n            return;\n        }\n    }\n}\n";
        let want = "<?php\n\nnamespace App\\Jobs;\n\nclass A\n{\n    public function one(): void {}\n\n    public function two(\n        int $a,\n    ): void {\n        $x = 1;\n    }\n\n    public function three(bool $y): void\n    {\n        if ($y) {\n            return;\n        }\n        $f = function () {};\n        $this->x(function () {});\n        foreach ([1] as $i) {\n            return;\n        }\n    }\n}\n";
        assert_eq!(tidy(src), want);
    }

    #[test]
    fn strings_join_without_spaces_and_empty_bodies_close() {
        let src = "<?php\n\nnamespace App;\n\nfinal class Paid\n{\n    public function __construct(public int $id)\n    {\n    }\n\n    public function line(): string\n    {\n        $a = 'Order ' . $this->id . ' is paid. 1 . 2';\n        $b = 1.5 + .5;\n        $c = [...$x];\n        $d .= 'x';\n        return $a . $b;\n    }\n}\n\nfinal class Nothing extends \\RuntimeException\n{\n}\n";
        let out = tidy(src);
        assert!(out.contains("public function __construct(public int $id) {}"), "{out}");
        assert!(out.contains("$a = 'Order '.$this->id.' is paid. 1 . 2';"), "{out}");
        assert!(out.contains("$b = 1.5 + .5;") && out.contains("[...$x]") && out.contains("$d .= 'x';"), "{out}");
        assert!(out.contains("$d .= 'x';\n\n        return $a.$b;"), "{out}");
        assert!(out.contains("final class Nothing extends \\RuntimeException {}"), "{out}");
    }

    #[test]
    fn a_file_without_a_namespace_imports_after_its_comments() {
        let src = "<?php\n\n// Generated by Highlevel.\n\nreturn [\n    'search' => [\n        \\App\\Models\\Customer::class => [],\n    ],\n];\n";
        let out = tidy(src);
        assert_eq!(out, "<?php\n\n// Generated by Highlevel.\n\nuse App\\Models\\Customer;\n\nreturn [\n    'search' => [\n        Customer::class => [],\n    ],\n];\n");
    }
}
