//! What the commands say, in an agent's terms.
//!
//! A refusal, a help or a note names the command that would put things
//! right, as a person types it: `highlevel add policy Order list=authenticated`.
//! An agent has tools, not a command line, so over MCP each such command is
//! told as the tool call that does the same:
//! `add_policy {"model": "Order", "rules": ["list=authenticated"]}`.
//! A command no tool serves (`highlevel new`, `highlevel apply --force`)
//! is left as the person types it, and where the text says to run it, an
//! agent is told to ask the person to: that one is for them.

use super::{Arg, Tool, TOOLS};
use serde_json::{Map, Value};

/// Every command line in backticks in a text, told as a tool call where a tool makes it.
pub fn in_tool_terms(text: &str) -> String {
    in_terms_of(text, None)
}

/// The same, in the answer of a tool: its command's flags, where the text
/// names them, are told as its arguments too. `pass --no-app` is `pass no_app`.
pub fn in_terms_of(text: &str, tool: Option<&Tool>) -> String {
    const START: &str = "`highlevel ";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(START) {
        out.push_str(&flags(&rest[..at], tool));
        let inner = &rest[at + 1..];
        match inner.find('`') {
            Some(end) => {
                let command = &inner[..end];
                match as_call(command.trim_start_matches("highlevel ")) {
                    Some(call) => out.push_str(&format!("`{call}`")),
                    // A command for the person is left as they would type it,
                    // and the agent is told to ask them.
                    None => {
                        for_the_person(&mut out);
                        out.push_str(&format!("`{command}`"));
                    }
                }
                rest = &inner[end + 1..];
            }
            None => {
                out.push_str(&flags(&rest[at..], tool));
                rest = "";
            }
        }
    }
    out.push_str(&flags(rest, tool));
    out
}

/// Before a command no tool runs, where the text tells the reader to run it
/// ("Run `…`", "then run `…`", "overwrite it: `…`"): an agent asks the
/// person to. Anywhere else the command is only named, and stays so.
fn for_the_person(out: &mut String) {
    // Told so already: a text is told in tool terms once in the data, and again in a result's text.
    if out.ends_with("the person to run ") {
        return;
    }
    let word_ends = |before: &str| !before.chars().next_back().is_some_and(char::is_alphanumeric);
    for (said, told) in [("Run ", "Ask the person to run "), ("run ", "ask the person to run ")] {
        if let Some(before) = out.strip_suffix(said).filter(|b| word_ends(b)) {
            let at = before.len();
            out.replace_range(at.., told);
            return;
        }
    }
    if out.ends_with(": ") {
        out.push_str("ask the person to run ");
    }
}

/// Where in an answer a text speaks to the reader, and so may name a
/// flag. Anywhere else (a diff, a design token's CSS) `--` is the data's own.
const PROSE: [&str; 10] = ["error", "message", "help", "notes", "note", "fix", "next", "why", "hint", "more"];

/// The same for every text in an answer: commands everywhere, flags where it speaks.
pub fn translate(value: &mut Value, tool: Option<&Tool>) {
    walk(value, tool, false);
}

/// Where an answer holds a file's own lines, which are kept as they are:
/// a generated file says "run `highlevel apply`" to the person reading it.
const VERBATIM: [&str; 1] = ["diff"];

fn walk(value: &mut Value, tool: Option<&Tool>, prose: bool) {
    match value {
        Value::String(text) if prose && text.contains("--") => *text = in_terms_of(text, tool),
        Value::String(text) if text.contains("`highlevel ") => *text = in_tool_terms(text),
        Value::Array(items) => items.iter_mut().for_each(|v| walk(v, tool, prose)),
        Value::Object(map) => {
            map.iter_mut().filter(|(k, _)| !VERBATIM.contains(&k.as_str())).for_each(|(k, v)| walk(v, tool, prose || PROSE.contains(&k.as_str())))
        }
        _ => {}
    }
}

/// The argument a flag of a tool's command is, as the text should name it.
fn argument(tool: &Tool, flag: &str) -> Option<String> {
    if flag == "--verbose" && super::brief::BRIEF.contains(&tool.name) {
        return Some(super::VERBOSE.to_string());
    }
    tool.args.iter().find_map(|a| match a {
        Arg::Opt(n, f, _) | Arg::Joined(n, f, _) | Arg::Repeated(n, f, _) | Arg::Steps(n, f, _) | Arg::Json(n, f, _) | Arg::Flag(n, f, _) if *f == flag => {
            Some(n.to_string())
        }
        Arg::Switch(n, on, _, _) if *on == flag => Some(n.to_string()),
        Arg::Switch(n, _, off, _) if *off == flag => Some(format!("{n}: false")),
        Arg::Piped(n, _) if flag.trim_start_matches("--").replace('-', "_") == *n => Some(n.to_string()),
        _ => None,
    })
}

/// Each `--flag` of the tool's command in a text, as its argument.
fn flags(text: &str, tool: Option<&Tool>) -> String {
    let Some(tool) = tool.filter(|_| text.contains("--")) else { return text.to_string() };
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("--") {
        let before = rest[..at].chars().next_back();
        let word: String = rest[at + 2..].chars().take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '-').collect();
        let flag = format!("--{}", word.trim_end_matches('-'));
        let starts = before.is_none_or(|c| !(c.is_alphanumeric() || c == '-' || c == '_'));
        let told = (starts && word.starts_with(|c: char| c.is_ascii_lowercase())).then(|| argument(tool, &flag)).flatten();
        out.push_str(&rest[..at]);
        match told {
            Some(name) => {
                out.push_str(&name);
                rest = &rest[at + flag.len()..];
            }
            None => {
                out.push_str("--");
                rest = &rest[at + 2..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Words as a shell splits them, with quotes kept together.
fn words(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut quote: Option<char> = None;
    let mut any = false;
    for c in line.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => word.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                any = true;
            }
            (None, c) if c.is_whitespace() => {
                if any || !word.is_empty() {
                    out.push(std::mem::take(&mut word));
                }
                any = false;
            }
            (None, c) => word.push(c),
        }
    }
    if any || !word.is_empty() {
        out.push(word);
    }
    out
}

fn name(arg: &Arg) -> &'static str {
    match arg {
        Arg::Pos(n, _) | Arg::PosList(n, _) | Arg::PosJson(n, _) | Arg::Opt(n, _, _) | Arg::Joined(n, _, _) | Arg::Repeated(n, _, _) | Arg::Steps(n, _, _) | Arg::Json(n, _, _) | Arg::Flag(n, _, _) | Arg::Switch(n, _, _, _) | Arg::Choice(n, _, _) | Arg::Sub(n, _, _) | Arg::Piped(n, _) => n,
    }
}

/// A command line, without `highlevel`, as the tool call that runs it.
pub fn as_call(line: &str) -> Option<String> {
    let words = words(line);
    // The tool whose command is the longest start of the line.
    let tool: &Tool = TOOLS
        .iter()
        .filter(|t| !t.command.is_empty() && t.command.len() <= words.len() && t.command.iter().zip(&words).all(|(a, b)| a == b))
        .max_by_key(|t| t.command.len())?;
    let mut input = Map::new();
    let mut placed: Vec<String> = Vec::new();
    let mut rest = words[tool.command.len()..].iter();
    let mut options_end = false;
    while let Some(word) = rest.next() {
        if !options_end && word == "--" {
            options_end = true;
            continue;
        }
        if options_end || !word.starts_with("--") {
            placed.push(word.clone());
            continue;
        }
        let flag = word.as_str();
        if flag == "--verbose" && super::brief::BRIEF.contains(&tool.name) {
            input.insert(super::VERBOSE.to_string(), Value::Bool(true));
            continue;
        }
        let arg = tool.args.iter().find(|a| match a {
            Arg::Opt(_, f, _) | Arg::Joined(_, f, _) | Arg::Repeated(_, f, _) | Arg::Steps(_, f, _) | Arg::Json(_, f, _) | Arg::Flag(_, f, _) => *f == flag,
            Arg::Switch(_, on, off, _) => *on == flag || *off == flag,
            Arg::Piped(n, _) => flag.trim_start_matches("--").replace('-', "_") == *n,
            _ => false,
        })?;
        let key = name(arg).to_string();
        match arg {
            Arg::Flag(..) => drop(input.insert(key, Value::Bool(true))),
            Arg::Switch(_, on, _, _) => drop(input.insert(key, Value::Bool(*on == flag))),
            Arg::Joined(..) => {
                let items = rest.next()?.split(',').map(|s| Value::String(s.to_string())).collect();
                input.insert(key, Value::Array(items));
            }
            Arg::Repeated(..) | Arg::Steps(..) => {
                let item = Value::String(rest.next()?.clone());
                match input.entry(key).or_insert_with(|| Value::Array(Vec::new())) {
                    Value::Array(items) => items.push(item),
                    _ => return None,
                }
            }
            Arg::Json(..) => {
                let text = rest.next()?;
                input.insert(key, serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.clone())));
            }
            _ => drop(input.insert(key, Value::String(rest.next()?.clone()))),
        }
    }
    // What is in place fills the tool's places in order; a list takes the rest.
    let mut placed = placed.into_iter().peekable();
    let slots: Vec<&Arg> = tool.args.iter().filter(|a| matches!(a, Arg::Pos(..) | Arg::PosList(..) | Arg::PosJson(..) | Arg::Choice(..) | Arg::Sub(..))).collect();
    for (i, arg) in slots.iter().enumerate() {
        if placed.peek().is_none() {
            break;
        }
        let key = name(arg).to_string();
        let last = i + 1 == slots.len();
        match arg {
            Arg::PosList(..) => drop(input.insert(key, Value::Array(placed.by_ref().map(Value::String).collect()))),
            Arg::PosJson(..) => {
                let text = placed.next()?;
                input.insert(key, serde_json::from_str(&text).unwrap_or(Value::String(text)));
            }
            // The last place takes every word left: `try job <Name>` is one entry.
            Arg::Pos(..) if last => drop(input.insert(key, Value::String(placed.by_ref().collect::<Vec<_>>().join(" ")))),
            Arg::Choice(_, _, values) | Arg::Sub(_, _, values) => {
                let word = placed.next()?;
                // A place to fill in, `<lang>`, stands for any of them.
                let blank = word.starts_with('<') && word.ends_with('>');
                if !values.contains(&word.as_str()) && !blank {
                    return None;
                }
                input.insert(key, Value::String(word));
            }
            _ => drop(input.insert(key, Value::String(placed.next()?))),
        }
    }
    if placed.next().is_some() {
        return None;
    }
    let mut out: Map<String, Value> = Map::new();
    // In the order the tool lists its arguments, as its schema shows them.
    for arg in tool.args {
        if let Some(value) = input.remove(name(arg)) {
            out.insert(name(arg).to_string(), value);
        }
    }
    out.extend(input);
    Some(if out.is_empty() { tool.name.to_string() } else { format!("{} {}", tool.name, inline(&Value::Object(out))) })
}

/// JSON on one line, spaced to be read.
pub fn inline(value: &Value) -> String {
    match value {
        Value::Array(items) => format!("[{}]", items.iter().map(inline).collect::<Vec<_>>().join(", ")),
        Value::Object(map) => {
            format!("{{{}}}", map.iter().map(|(k, v)| format!("{}: {}", Value::String(k.clone()), inline(v))).collect::<Vec<_>>().join(", "))
        }
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_is_told_as_the_tool_call_that_makes_it() {
        let told = in_tool_terms("add a policy: `highlevel add policy Order list=authenticated`");
        assert_eq!(told, r#"add a policy: `add_policy {"model": "Order", "rules": ["list=authenticated"]}`"#);
        assert_eq!(as_call("add field Order customer:Customer").unwrap(), r#"add_field {"model": "Order", "field": "customer:Customer"}"#);
        assert_eq!(as_call("add resource Order --api v2").unwrap(), r#"add_resource {"model": "Order", "api": "v2"}"#);
        assert_eq!(as_call("add resource Order --only list,show").unwrap(), r#"add_resource {"model": "Order", "only": ["list", "show"]}"#);
        assert_eq!(as_call("add resource Order --fields +gift,+customer.id").unwrap(), r#"add_resource {"model": "Order", "fields": ["+gift", "+customer.id"]}"#);
        assert_eq!(as_call("add search Order name email").unwrap(), r#"add_search {"model": "Order", "fields": ["name", "email"]}"#);
        assert_eq!(as_call("remove schedule PruneDrafts \"daily at 02:00\"").unwrap(), r#"remove {"what": "schedule", "names": ["PruneDrafts", "daily at 02:00"]}"#);
        assert_eq!(as_call("try job <Name>").unwrap(), r#"try {"entry": "job <Name>"}"#);
        assert_eq!(as_call("plan").unwrap(), "plan");
        assert_eq!(as_call("add api v1").unwrap(), r#"add_api {"version": "v1"}"#);
        assert_eq!(as_call("ui brand --image <file>").unwrap(), r#"ui_brand {"image": "<file>"}"#);
        assert_eq!(as_call("target add <lang>").unwrap(), r#"target {"do": "add", "lang": "<lang>"}"#);
        assert_eq!(as_call("target add cobol"), None);
        // What no tool does is left to the person, in their words: where it is to be run, the agent asks them.
        assert_eq!(in_tool_terms("or use `highlevel new <name>`."), "or use `highlevel new <name>`.");
        assert_eq!(in_tool_terms("run `highlevel state --repair`"), "ask the person to run `highlevel state --repair`");
        assert_eq!(in_tool_terms("Run `highlevel apply --force` first"), "Ask the person to run `highlevel apply --force` first");
        assert_eq!(in_tool_terms("overwrite it: `highlevel apply --force`."), "overwrite it: ask the person to run `highlevel apply --force`.");
        assert_eq!(in_tool_terms("Rerun `highlevel new x`; `highlevel dev` asks first"), "Rerun `highlevel new x`; `highlevel dev` asks first");
        // Told once, however often a text is told in tool terms.
        let once = in_tool_terms("then run `highlevel new x`");
        assert_eq!(in_tool_terms(&once), "then ask the person to run `highlevel new x`");
        assert_eq!(in_tool_terms("Run `highlevel apply --lang go` first"), r#"Run `apply {"lang": "go"}` first"#);
        assert_eq!(in_tool_terms("`highlevel routes` lists them; `highlevel functions` too"), "`routes` lists them; `functions` too");
        assert_eq!(as_call("apply --verbose").unwrap(), r#"apply {"verbose": true}"#);
        assert_eq!(as_call("target add go").unwrap(), r#"target {"do": "add", "lang": "go"}"#);
    }

    #[test]
    fn a_flag_of_the_tool_is_told_as_its_argument() {
        let tool = |name: &str| TOOLS.iter().find(|t| t.name == name).unwrap();
        let apply = Some(tool("apply"));
        assert_eq!(in_terms_of("Or pass --no-app to write the code here.", apply), "Or pass no_app to write the code here.");
        assert_eq!(in_terms_of("Pass --allow-destructive to go ahead.", apply), "Pass allow_destructive to go ahead.");
        // A flag the tool does not take is the person's, as is a command no tool runs.
        assert_eq!(in_terms_of("or `highlevel apply --force`, or --force", apply), "or `highlevel apply --force`, or --force");
        assert_eq!(in_terms_of("leave out --no-dark", Some(tool("ui_appearance"))), "leave out dark: false");
        assert_eq!(in_terms_of("say what: --fields, --ask and --only", Some(tool("add_resource"))), "say what: fields, ask and only");
        // Not a flag: a decrement, a CSS property, a line of dashes.
        assert_eq!(in_terms_of("$i-- and x--no-app and ---- and --radius", Some(tool("ui_shape"))), "$i-- and x--no-app and ---- and radius");
        assert_eq!(in_terms_of("pass --no-app", None), "pass --no-app");
        let header = " // Change the entries in highlevel/ and run `highlevel apply`.";
        let mut data = serde_json::json!({ "error": "pass --no-app", "diff": ["+ --no-app", header], "notes": ["`highlevel plan --lang go` and --verbose"] });
        translate(&mut data, apply);
        assert_eq!(data, serde_json::json!({ "error": "pass no_app", "diff": ["+ --no-app", header], "notes": [r#"`plan {"lang": "go"}` and verbose"#] }));
    }
}
