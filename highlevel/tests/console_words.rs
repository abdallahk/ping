//! The console's words in every language it speaks: each catalogue says every
//! sentence the console's scripts put through `t()`, with the same names to
//! fill in and the same code, and nothing the scripts no longer say.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;

/// The languages the console speaks besides English, and the plural forms
/// each has, as `Intl.PluralRules` names them.
const LANGUAGES: [(&str, &[&str]); 9] = [
    ("zh", &["other"]),
    ("hi", &["one", "other"]),
    ("es", &["one", "many", "other"]),
    ("ar", &["zero", "one", "two", "few", "many", "other"]),
    ("fr", &["one", "many", "other"]),
    ("bn", &["one", "other"]),
    ("pt", &["one", "many", "other"]),
    ("ru", &["one", "few", "many", "other"]),
    ("id", &["other"]),
];

#[derive(Debug, PartialEq)]
enum Token {
    Name(String),
    Punct(char),
    Text(String),
    /// A template literal's text, or anything else whose value does not matter.
    Other,
}

/// The script as tokens: enough of JavaScript to find its calls to `t()`
/// whatever strings, comments, templates and patterns surround them.
fn tokens(src: &str) -> Vec<(Token, usize)> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let mut braces: Vec<bool> = Vec::new(); // true where a `${` opened the brace
    let line = |at: usize| chars[..at].iter().filter(|c| **c == '\n').count() + 1;
    let regex_may_start = |out: &Vec<(Token, usize)>| match out.last() {
        None => true,
        Some((Token::Punct(c), _)) => !matches!(c, ')' | ']' | '}'),
        Some((Token::Name(n), _)) => matches!(n.as_str(), "return" | "typeof" | "case" | "in" | "of" | "else" | "void" | "delete" | "new" | "instanceof"),
        _ => false,
    };
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i += 2;
        } else if c == '\'' || c == '"' {
            let at = i;
            let mut text = String::new();
            i += 1;
            while i < chars.len() && chars[i] != c {
                if chars[i] == '\\' {
                    i += 1;
                    let e = chars[i];
                    match e {
                        'n' => text.push('\n'),
                        't' => text.push('\t'),
                        'u' => {
                            let hex: String = chars[i + 1..i + 5].iter().collect();
                            text.push(char::from_u32(u32::from_str_radix(&hex, 16).unwrap()).unwrap());
                            i += 4;
                        }
                        other => text.push(other),
                    }
                } else {
                    text.push(chars[i]);
                }
                i += 1;
            }
            i += 1;
            out.push((Token::Text(text), line(at)));
        } else if c == '`' {
            i = template(&chars, i + 1, &mut out, &mut braces, line(i));
        } else if c == '}' && braces.last() == Some(&true) {
            // The end of a template's `${…}`: the template carries on.
            braces.pop();
            i = template(&chars, i + 1, &mut out, &mut braces, line(i));
        } else if c == '/' && regex_may_start(&out) {
            let mut class = false;
            i += 1;
            while i < chars.len() && (chars[i] != '/' || class) {
                if chars[i] == '\\' {
                    i += 1;
                } else if chars[i] == '[' {
                    class = true;
                } else if chars[i] == ']' {
                    class = false;
                }
                i += 1;
            }
            i += 1;
            while i < chars.len() && chars[i].is_ascii_alphabetic() {
                i += 1;
            }
            out.push((Token::Other, line(i)));
        } else if c.is_alphanumeric() || c == '_' || c == '$' {
            let at = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '$') {
                i += 1;
            }
            out.push((Token::Name(chars[at..i].iter().collect()), line(at)));
        } else {
            if c == '{' {
                braces.push(false);
            } else if c == '}' {
                braces.pop();
            }
            out.push((Token::Punct(c), line(i)));
            i += 1;
        }
    }
    out
}

/// A template literal from just after its backtick (or a `${…}`'s brace) to
/// its end or its next `${`.
fn template(chars: &[char], mut i: usize, out: &mut Vec<(Token, usize)>, braces: &mut Vec<bool>, line: usize) -> usize {
    while i < chars.len() {
        match chars[i] {
            '\\' => i += 2,
            '`' => {
                out.push((Token::Other, line));
                return i + 1;
            }
            '$' if chars.get(i + 1) == Some(&'{') => {
                out.push((Token::Other, line));
                braces.push(true);
                return i + 2;
            }
            _ => i += 1,
        }
    }
    i
}

/// What a script asks `t()` for: each sentence, with its singular where it
/// is counted (`t.n`), and every call whose words are not written out.
fn keys(file: &str, src: &str, found: &mut BTreeMap<String, Option<String>>, problems: &mut Vec<String>) {
    let toks = tokens(src);
    let name = |i: usize, n: &str| matches!(toks.get(i), Some((Token::Name(x), _)) if x == n);
    let punct = |i: usize, p: char| matches!(toks.get(i), Some((Token::Punct(x), _)) if *x == p);
    let text = |i: usize| match toks.get(i) {
        Some((Token::Text(t), _)) => Some(t.clone()),
        _ => None,
    };
    for i in 0..toks.len() {
        if !name(i, "t") || (i > 0 && (punct(i - 1, '.') || matches!(toks[i - 1].0, Token::Name(ref n) if n == "function"))) {
            continue;
        }
        let at = format!("{file}:{}", toks[i].1);
        if punct(i + 1, '(') {
            match text(i + 2) {
                Some(key) if punct(i + 3, ',') || punct(i + 3, ')') => {
                    if found.get(&key).is_some_and(|one| one.is_some()) {
                        problems.push(format!("{at}: {key:?} is both counted and not"));
                    }
                    found.entry(key).or_insert(None);
                }
                _ => problems.push(format!("{at}: t() is not given its sentence written out")),
            }
        } else if punct(i + 1, '.') && name(i + 2, "n") && punct(i + 3, '(') {
            // Past the count, to the first comma at its own depth.
            let (mut j, mut depth) = (i + 4, 0);
            while j < toks.len() && !(depth == 0 && punct(j, ',')) {
                match toks[j].0 {
                    Token::Punct('(' | '[' | '{') => depth += 1,
                    Token::Punct(')' | ']' | '}') => depth -= 1,
                    _ => {}
                }
                j += 1;
            }
            match (text(j + 1), punct(j + 2, ','), text(j + 3)) {
                (Some(one), true, Some(other)) => {
                    if found.get(&other).is_some_and(|o| o.is_none()) {
                        problems.push(format!("{at}: {other:?} is both counted and not"));
                    }
                    found.insert(other, Some(one));
                }
                _ => problems.push(format!("{at}: t.n() is not given both its forms written out")),
            }
        }
    }
}

/// The `{names}` a sentence fills in.
fn names(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        rest = &rest[open + 1..];
        let Some(close) = rest.find('}') else { break };
        let name = &rest[..close];
        if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !name.starts_with(|c: char| c.is_ascii_digit()) {
            out.insert(name.to_string());
        }
    }
    out
}

/// The code a sentence quotes in backticks: never translated.
fn quoted(text: &str) -> Vec<String> {
    let mut out: Vec<String> = text.split('`').skip(1).step_by(2).map(str::to_string).collect();
    out.sort();
    out
}

/// The sentences the server writes for the console, marked `said!` where
/// they are written: the page says them in its language as they arrive.
fn server_sentences(file: &str, src: &str, found: &mut BTreeMap<String, Option<String>>, problems: &mut Vec<String>) {
    for (n, line) in src.lines().enumerate() {
        if line.trim_start().starts_with("//") {
            continue;
        }
        let mut rest = line;
        while let Some(at) = rest.find("said!(") {
            rest = &rest[at + "said!(".len()..];
            if rest.trim_start().starts_with("$text") {
                break; // the macro's own definition
            }
            let Some(body) = rest.trim_start().strip_prefix('"') else {
                problems.push(format!("{file}:{}: said! is not given its sentence written out", n + 1));
                break;
            };
            let mut text = String::new();
            let mut chars = body.chars();
            let mut closed = false;
            while let Some(c) = chars.next() {
                match c {
                    '"' => {
                        closed = true;
                        break;
                    }
                    '\\' => match chars.next() {
                        Some('n') => text.push('\n'),
                        Some('t') => text.push('\t'),
                        Some(other) => text.push(other),
                        None => break,
                    },
                    other => text.push(other),
                }
            }
            if !closed {
                problems.push(format!("{file}:{}: said!'s sentence is written on one line", n + 1));
            }
            found.entry(text).or_insert(None);
            rest = chars.as_str();
        }
    }
}

fn console_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/console")
}

fn english() -> BTreeMap<String, Option<String>> {
    let mut found = BTreeMap::new();
    let mut problems = Vec::new();
    let mut files: Vec<_> = std::fs::read_dir(console_dir()).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "js")).collect();
    files.sort();
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if name == "i18n.js" {
            continue;
        }
        keys(&name, &std::fs::read_to_string(&path).unwrap(), &mut found, &mut problems);
    }
    let mut sources: Vec<_> = std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("src")).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "rs")).collect();
    sources.sort();
    for path in sources {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        server_sentences(&name, &std::fs::read_to_string(&path).unwrap(), &mut found, &mut problems);
    }
    assert!(problems.is_empty(), "the console's words, as the scripts ask for them:\n{}", problems.join("\n"));
    found
}

#[test]
fn every_sentence_is_asked_for_written_out() {
    let found = english();
    assert!(found.len() > 100, "only {} sentences go through t()", found.len());
    for (key, one) in &found {
        assert!(!key.trim().is_empty(), "an empty sentence");
        if let Some(one) = one {
            assert!(names(one).iter().all(|n| n == "n" || names(key).contains(n)), "{one:?} fills in names {key:?} does not");
        }
    }
}

#[test]
fn every_language_says_every_sentence_and_only_those() {
    let found = english();
    let mut report = Vec::new();
    for (lang, forms) in LANGUAGES {
        let path = console_dir().join(format!("i18n/{lang}.json"));
        let catalogue: BTreeMap<String, Value> = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap_or_else(|e| panic!("{lang}.json: {e}"));
        let missing: Vec<&String> = found.keys().filter(|k| !catalogue.contains_key(*k)).collect();
        if !missing.is_empty() {
            report.push(format!("{lang}: {} sentences not said, such as {:?}", missing.len(), missing.iter().take(5).collect::<Vec<_>>()));
        }
        for (key, said) in &catalogue {
            let Some(one) = found.get(key) else {
                report.push(format!("{lang}: {key:?} is no longer in the console"));
                continue;
            };
            match (one, said) {
                (None, Value::String(text)) => {
                    if text.trim().is_empty() {
                        report.push(format!("{lang}: {key:?} is said as nothing"));
                    }
                    if names(text) != names(key) {
                        report.push(format!("{lang}: {key:?} fills in {:?}, not {:?}", names(text), names(key)));
                    }
                    if quoted(text) != quoted(key) {
                        report.push(format!("{lang}: {key:?} changes the code it quotes: {text:?}"));
                    }
                }
                (Some(one), Value::Object(said)) => {
                    let allowed: BTreeSet<String> = names(key).union(&names(one)).cloned().chain(["n".to_string()]).collect();
                    for form in forms.iter() {
                        match said.get(*form).and_then(Value::as_str) {
                            Some(text) if !text.trim().is_empty() => {
                                if !names(text).is_subset(&allowed) {
                                    report.push(format!("{lang}: {key:?} ({form}) fills in {:?}", names(text)));
                                }
                                if *form == "other" && !names(key).is_subset(&names(text)) {
                                    report.push(format!("{lang}: {key:?} (other) leaves out some of {:?}", names(key)));
                                }
                                if quoted(text) != quoted(key) {
                                    report.push(format!("{lang}: {key:?} ({form}) changes the code it quotes"));
                                }
                            }
                            _ => report.push(format!("{lang}: {key:?} has no {form} form")),
                        }
                    }
                    for form in said.keys() {
                        if !forms.contains(&form.as_str()) {
                            report.push(format!("{lang}: {key:?} has a {form} form the language does not use"));
                        }
                    }
                }
                (None, _) => report.push(format!("{lang}: {key:?} is a sentence, said as a set of forms")),
                (Some(_), _) => report.push(format!("{lang}: {key:?} is counted: it is said as its forms, {forms:?}")),
            }
        }
    }
    assert!(report.is_empty(), "the catalogues:\n{}", report.join("\n"));
}

#[test]
fn the_servers_sentences_are_found_where_they_are_written() {
    let src = "    about: said!(\"runs Laravel apps\"),\n    /// said!(\"a comment\")\n    x = said!(\"{name} is \\\"here\\\".\", name = n); y = said!(\"two\");\nmacro_rules! said { ($text:literal) => { $text }; }\n";
    let mut found = BTreeMap::new();
    let mut problems = Vec::new();
    server_sentences("x.rs", src, &mut found, &mut problems);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(found.keys().collect::<Vec<_>>(), ["runs Laravel apps", "two", "{name} is \"here\"."]);
    let found = english();
    assert!(found.contains_key("{name} is not found on this computer."));
    assert!(found.contains_key("runs Laravel apps"));
}

#[test]
fn the_scanner_finds_calls_wherever_they_are() {
    let src = r#"
        const A = { a: t('One'), b: `x ${t("Two {n}", { n })} y`, c: /t\('no'\)/ };
        // t('a comment')
        /* t('another') */
        const d = 'it\'s t(\'quoted\')';
        h('p', {}, t.n(list.filter((x) => x.ok).length, '{n} thing', '{n} things'), t('Done.'));
        x = y / 2; z = t('After a division');
        function t(text) {}
        obj.t('a method of something else');
    "#;
    let mut found = BTreeMap::new();
    let mut problems = Vec::new();
    keys("x.js", src, &mut found, &mut problems);
    assert!(problems.is_empty(), "{problems:?}");
    let got: Vec<_> = found.iter().map(|(k, v)| (k.as_str(), v.as_deref())).collect();
    assert_eq!(got, [("After a division", None), ("Done.", None), ("One", None), ("Two {n}", None), ("{n} things", Some("{n} thing"))]);
    let mut problems = Vec::new();
    keys("x.js", "t(name); t(`Hi ${x}`); t.n(k, one, 'x');", &mut BTreeMap::new(), &mut problems);
    assert_eq!(problems.len(), 3, "{problems:?}");
}
