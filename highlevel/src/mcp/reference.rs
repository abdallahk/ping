//! The entry reference, for agents.
//!
//! `highlevel/skills/spec.md` is about 12,000 words: too much to read at
//! once, and a file an agent with only this server cannot open. So it is
//! served as resources, one per section, and through the `reference` tool,
//! which gives one kind of entry, one step or one standard function. The
//! text is the binary's own copy, the one its checks hold entries to, with
//! each command told as the tool call that does the same.

use super::words::in_tool_terms;
use crate::stdlib;
use serde_json::{json, Value};

/// Where the reference is, as a resource; a section is under it.
pub const URI: &str = "highlevel://reference";

pub struct Section {
    pub level: usize,
    pub title: String,
    pub slug: String,
    /// The section up to its first subsection.
    pub own: String,
    /// The section with its subsections.
    pub whole: String,
}

fn slug(title: &str) -> String {
    let mut out = String::new();
    for c in title.to_lowercase().chars() {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

/// The reference, cut at its headings.
pub fn sections() -> Vec<Section> {
    let lines: Vec<&str> = crate::SPEC_GUIDE.lines().collect();
    let mut heads: Vec<(usize, &str, usize)> = Vec::new();
    let mut code = false;
    for (i, line) in lines.iter().enumerate() {
        if line.trim_start().starts_with("```") {
            code = !code;
            continue;
        }
        let level = line.chars().take_while(|c| *c == '#').count();
        if !code && (1..=3).contains(&level) && line[level..].starts_with(' ') {
            heads.push((level, line[level + 1..].trim(), i));
        }
    }
    let text = |from: usize, to: usize| format!("{}\n", lines[from..to].join("\n").trim_end());
    heads
        .iter()
        .enumerate()
        .map(|(n, &(level, title, start))| {
            let own_end = heads.get(n + 1).map_or(lines.len(), |h| h.2);
            let whole_end = heads[n + 1..].iter().find(|h| h.0 <= level).map_or(lines.len(), |h| h.2);
            // The title's own section is the introduction, not the whole file.
            let (title, whole_end) = if level == 1 { ("Overview".to_string(), own_end) } else { (title.to_string(), whole_end) };
            Section { level, slug: slug(&title), title, own: text(start, own_end), whole: text(start, whole_end) }
        })
        .collect()
}

/// Each kind of entry, and the section that says what it is.
const KINDS: &[(&str, &str)] = &[
    ("app", "app"),
    ("model", "model"),
    ("policy", "policy"),
    ("event", "event-and-listener"),
    ("listener", "event-and-listener"),
    ("job", "job"),
    ("command", "command"),
    ("action", "action"),
    ("notification", "notification"),
    ("service", "native-functions-the-service-entry"),
    ("request", "request-resource-and-controller"),
    ("resource", "request-resource-and-controller"),
    ("controller", "request-resource-and-controller"),
    ("schedule", "schedule"),
    ("glossary", "glossary"),
    ("ui", "ui"),
    ("page", "page"),
    ("form", "form"),
    ("module", "module"),
];

/// Other words an agent reaches for, and the section that answers them.
const ALIASES: &[(&str, &str)] = &[
    ("field", "model"),
    ("fields", "model"),
    ("types", "model"),
    ("domain", "domains"),
    ("native", "native-functions-the-service-entry"),
    ("endpoint", "endpoints-of-your-own"),
    ("endpoints", "endpoints-of-your-own"),
    ("openapi", "the-openapi-document"),
    ("rules", "rules-that-always-hold"),
    ("where", "matching-records"),
    ("sort", "matching-records"),
    ("value", "values"),
    ("block", "page"),
    ("blocks", "page"),
    ("table", "tables"),
    ("tokens", "ui"),
];

const VERBS: &[&str] =
    &["call", "if", "each", "find", "first", "query", "count", "sum", "avg", "min", "max", "create", "update", "delete", "dispatch", "notify", "return", "stop", "fail"];

/// What reads a set of records with `where` and `sort`.
const MATCHING: &[&str] = &["first", "query", "count", "sum", "avg", "min", "max"];

fn namespaces() -> Vec<&'static str> {
    let mut out: Vec<&str> = Vec::new();
    for f in stdlib::FUNCTIONS {
        let ns = f.name.split('.').next().unwrap_or_default();
        if !out.contains(&ns) {
            out.push(ns);
        }
    }
    out
}

fn section<'a>(all: &'a [Section], slug: &str) -> Option<&'a Section> {
    all.iter().find(|s| s.slug == slug)
}

/// The subsections of a section, as topics to ask for.
fn inside(all: &[Section], of: &Section) -> Vec<String> {
    let at = all.iter().position(|s| s.slug == of.slug).unwrap_or(all.len());
    all[at + 1..].iter().take_while(|s| s.level > of.level).map(|s| format!("`{}`", s.slug)).collect()
}

/// A section's own text, and where to read on.
fn own(all: &[Section], s: &Section) -> String {
    let mut out = s.own.clone();
    let more = inside(all, s);
    if !more.is_empty() {
        out.push_str(&format!("\nMore on this: `reference` with the topic {}.\n", more.join(", ")));
    }
    out
}

/// One line that says what a section is about.
fn about(all: &[Section], s: &Section) -> String {
    // A kind's line in the layout table says it best.
    let layout = section(all, "layout").map(|l| l.own.as_str()).unwrap_or_default();
    let what = |kind: &str| {
        let row = layout.lines().find(|l| l.starts_with(&format!("| `{kind}` |")))?;
        row.split(" | ").nth(1).map(str::to_string)
    };
    let kinds: Vec<(&str, String)> = KINDS.iter().filter(|(_, slug)| *slug == s.slug).filter_map(|(k, _)| Some((*k, what(k)?))).collect();
    match kinds.as_slice() {
        [] => {}
        [(kind, what)] => return format!("The `{kind}` entry: {what}."),
        [rest @ .., (kind, what)] => {
            let rest: Vec<String> = rest.iter().map(|(k, w)| format!("`{k}` ({w})")).collect();
            return format!("The {} and `{kind}` ({what}) entries.", rest.join(", "));
        }
    }
    let mut code = false;
    for line in s.own.lines().skip(1) {
        let line = line.trim();
        if line.starts_with("```") {
            code = !code;
            continue;
        }
        // The introduction's first line is about the file, not the app.
        if code || line.is_empty() || line.starts_with('|') || line.starts_with('#') || line.starts_with("This file is copied") {
            continue;
        }
        let line = line.trim_start_matches("- ");
        let sentence = line.split(". ").next().unwrap_or(line).trim_end_matches('.');
        let mut out: String = sentence.chars().take(160).collect();
        if sentence.chars().count() > 160 {
            out.push('…');
        }
        return format!("{out}.");
    }
    s.title.clone()
}

/// The reference as MCP resources: the whole of it, then each section.
pub fn resources() -> Vec<Value> {
    let all = sections();
    let whole = in_tool_terms(crate::SPEC_GUIDE);
    let mut out = vec![json!({
        "uri": URI,
        "name": "reference",
        "title": "Entry reference: all of it",
        "description": format!("Every section below in one document ({} KB). The `reference` tool gives one kind, step or standard function.", whole.len() / 1000),
        "mimeType": "text/markdown",
        "size": whole.len(),
    })];
    for s in all.iter().filter(|s| s.level <= 2) {
        let text = served(&s.whole);
        out.push(json!({
            "uri": format!("{URI}/{}", s.slug),
            "name": s.slug,
            "title": format!("Entry reference: {}", s.title),
            "description": in_tool_terms(&about(&all, s)),
            "mimeType": "text/markdown",
            "size": text.len(),
        }));
    }
    out
}

/// What a reference URI holds: the whole, a section with its subsections,
/// or any topic the `reference` tool knows.
pub fn read(uri: &str) -> Option<String> {
    if uri == URI {
        return Some(in_tool_terms(crate::SPEC_GUIDE));
    }
    let topic = uri.strip_prefix(URI)?.strip_prefix('/')?;
    let all = sections();
    match section(&all, topic).filter(|s| s.level <= 2) {
        Some(s) => Some(served(&s.whole)),
        None => lookup(topic).ok(),
    }
}

/// One topic: a kind, a step, a standard function or a section. Nothing
/// asked for, the topics there are.
pub fn lookup(topic: &str) -> Result<String, String> {
    let topic = topic.trim().trim_matches(|c| c == '`' || c == '"' || c == '\'').trim().to_lowercase();
    let topic = topic.strip_prefix(URI).map(|t| t.trim_start_matches('/').to_string()).unwrap_or(topic);
    let all = sections();
    let text = if topic.is_empty() {
        index(&all)
    } else if let Some(f) = stdlib::find(&topic) {
        function(&all, f)
    } else if namespaces().contains(&topic.trim_end_matches(['.', '*'])) {
        namespace(topic.trim_end_matches(['.', '*']))
    } else if VERBS.contains(&topic.as_str()) {
        step(&all, &topic)
    } else if matches!(topic.as_str(), "when" | "condition" | "conditions") {
        condition(&all)
    } else if let Some(s) = KINDS.iter().chain(ALIASES).find(|(k, _)| *k == topic).and_then(|(_, slug)| section(&all, slug)) {
        own(&all, s)
    } else if let Some(s) = all.iter().find(|s| s.slug == topic || s.title.to_lowercase() == topic || s.slug == slug(&topic)) {
        own(&all, s)
    } else {
        let mut names: Vec<String> = KINDS.iter().chain(ALIASES).map(|(k, _)| k.to_string()).collect();
        names.extend(VERBS.iter().map(|v| v.to_string()));
        names.extend(stdlib::FUNCTIONS.iter().map(|f| f.name.to_string()));
        names.extend(all.iter().map(|s| s.slug.clone()));
        names.push("when".into());
        let hint = crate::check::suggest(&topic, names.iter().map(String::as_str)).map(|s| format!(" ({s})")).unwrap_or_default();
        return Err(format!("The reference has no topic `{topic}`{hint}. `reference` with no topic lists them."));
    };
    Ok(served(&text))
}

/// A part of the reference as served: commands in tool terms, and a link to
/// another section (`[Search](#search)`) as that section's resource, which
/// the `reference` tool also takes as a topic.
fn served(text: &str) -> String {
    in_tool_terms(text).replace("](#", &format!("]({URI}/"))
}

fn index(all: &[Section]) -> String {
    let kinds: Vec<&str> = KINDS.iter().map(|(k, _)| *k).collect();
    let spaces: Vec<String> = namespaces().iter().map(|n| format!("{n}.")).collect();
    let slugs: Vec<&str> = all.iter().map(|s| s.slug.as_str()).collect();
    format!(
        "# The entry reference\n\n\
`reference` with a topic gives one part of it:\n\n\
- An entry: {}; and `field` for a model's fields and their types.\n\
- A step: {}; `when` for conditions, `where` for matching records, `values` for what `$order.total` and `{{\"call\": …}}` mean.\n\
- A standard function by name (`str.slug`), or a prefix for a family: {}.\n\
- A section: {}.\n\n\
The same text is served as resources: `{URI}` for all of it, `{URI}/<section>` for one section.\n",
        kinds.join(", "),
        VERBS.join(", "),
        spaces.join(", "),
        slugs.join(", ")
    )
}

/// A row of the steps' table: the step as JSON, and what it does.
fn row(steps: &Section, verb: &str) -> Option<(String, String)> {
    let verb = if ["avg", "min", "max"].contains(&verb) { "sum" } else { verb };
    let line = steps.own.lines().find(|l| l.starts_with(&format!("| `{{\"{verb}\"")))?;
    let (code, rest) = line.strip_prefix("| `")?.split_once("` | ")?;
    Some((code.to_string(), rest.trim_end_matches(" |").trim().to_string()))
}

fn when_line(steps: &Section) -> String {
    steps.own.lines().find(|l| l.starts_with("Every step except `if`")).unwrap_or_default().to_string()
}

const SHORT: &str = "In a tool's `steps`, a step is given as this JSON object. A call can also be written short: `fn(arg)`, `result = fn(arg)`, `fn(arg) when result`, with names written without `$`.";

fn step(all: &[Section], verb: &str) -> String {
    let Some(steps) = section(all, "steps") else { return String::new() };
    let mut out = format!("## The `{verb}` step\n\n");
    if let Some((code, does)) = row(steps, verb) {
        out.push_str(&format!("`{code}`\n\n{}{}\n\n", does[..1].to_uppercase(), &does[1..]));
    }
    if verb != "if" {
        out.push_str(&format!("{}\n\n", when_line(steps)));
    }
    if MATCHING.contains(&verb) {
        if let Some(matching) = section(all, "matching-records") {
            out.push_str(&format!("{}\n", matching.own.trim_start_matches("### ").trim_end()));
            out.push('\n');
        }
    }
    out.push_str(SHORT);
    out.push_str("\n\nMore: `reference` with the topic `values` (what a value can be), `when` (conditions) or `steps` (every verb).\n");
    out
}

fn condition(all: &[Section]) -> String {
    let when = section(all, "steps").map(when_line).unwrap_or_default();
    let tests: Vec<String> = stdlib::FUNCTIONS.iter().filter(|f| f.returns == Some("boolean")).map(|f| format!("- {}", signature(f))).collect();
    format!(
        "## Conditions: `when` and `if`\n\n{when}\n\n\
A comparison is a call, never an expression written in a text: `$order.status != 'draft'` is not a condition. \
For example, a step that runs only when an order is not a draft:\n\n\
`{{\"fail\": \"Only a draft can be paid.\", \"status\": 409, \"when\": {{\"call\": \"is.not\", \"args\": [{{\"call\": \"is.equal\", \"args\": [\"$order.status\", \"draft\"]}}]}}}}`\n\n\
Short, in a tool's `steps`: `paid = is.equal(order.status, \"paid\")`, then a step with `\"when\": \"$paid\"`.\n\n\
What gives true or false:\n\n{}\n",
        tests.join("\n")
    )
}

fn signature(f: &stdlib::StdFn) -> String {
    let params: Vec<String> = f.params.iter().map(|(n, t)| format!("{n}: {t}")).collect();
    let returns = f.returns.map(|r| format!(" → {r}")).unwrap_or_default();
    let uses = f.uses.map(|u| format!(" (needs the `{u}` primitive)")).unwrap_or_default();
    format!("`{}({})`{returns}: {}{uses}", f.name, params.join(", "), f.about)
}

fn namespace(ns: &str) -> String {
    let list: Vec<String> = stdlib::FUNCTIONS.iter().filter(|f| f.name.split('.').next() == Some(ns)).map(|f| format!("- {}", signature(f))).collect();
    format!("## The `{ns}.` functions\n\n{}\n\nOne by name, with an example: `reference` with the topic `{ns}.…`.\n", list.join("\n"))
}

fn function(all: &[Section], f: &stdlib::StdFn) -> String {
    let names: Vec<&str> = f.params.iter().map(|(n, _)| *n).collect();
    let args: Vec<String> = names.iter().map(|n| format!("\"${n}\"")).collect();
    let mut out = format!("## `{}`\n\n{}\n\n", f.name, signature(f));
    let call = if f.returns.is_some() {
        format!("{{\"call\": \"{}\", \"args\": [{}], \"as\": \"result\"}}", f.name, args.join(", "))
    } else {
        format!("{{\"call\": \"{}\", \"args\": [{}]}}", f.name, args.join(", "))
    };
    out.push_str(&format!("As a step: `{call}`\n\n"));
    let short = format!("{}({})", f.name, names.join(", "));
    out.push_str(&format!("Short, in a tool's `steps`: `{}{short}`\n\n", if f.returns.is_some() { "result = " } else { "" }));
    if f.returns.is_some() {
        out.push_str(&format!("As a value inside another step: `{{\"call\": \"{}\", \"args\": [{}]}}`\n\n", f.name, args.join(", ")));
    }
    if let Some(uses) = f.uses {
        out.push_str(&format!("The app must list `{uses}` among its `primitives` in highlevel/app.json.\n\n"));
    }
    // What a number of one kind is taken for where another is asked.
    if f.params.iter().any(|(_, t)| matches!(*t, "decimal" | "integer" | "any")) {
        if let Some(standard) = section(all, "standard-functions") {
            if let Some(note) = standard.own.lines().find(|l| l.starts_with("A number of any kind")) {
                out.push_str(&format!("{note}\n\n"));
            }
        }
    }
    out.push_str("Every function a step can call, the app's own too: the `functions` tool. Try one: `fn_call`.\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reference_is_cut_at_its_headings() {
        let all = sections();
        assert_eq!(all[0].slug, "overview");
        let model = section(&all, "model").unwrap();
        assert!(model.own.starts_with("## model\n") && !model.own.contains("### Search"));
        assert!(model.whole.contains("### Search") && !model.whole.contains("## policy"));
        assert!(section(&all, "native-functions-the-service-entry").is_some());
        // Every kind and alias leads somewhere.
        for (word, slug) in KINDS.iter().chain(ALIASES) {
            assert!(section(&all, slug).is_some(), "{word} → {slug}");
        }
        // Every verb has its row in the table.
        let steps = section(&all, "steps").unwrap();
        for verb in VERBS {
            assert!(row(steps, verb).is_some(), "{verb}");
        }
    }

    #[test]
    fn one_kind_one_step_or_one_function() {
        let policy = lookup("policy").unwrap();
        assert!(policy.starts_with("## policy") && policy.contains("owner:field"), "{policy}");
        let find = lookup("find").unwrap();
        assert!(find.contains(r#"`{"find": "Order", "id": "$id", "as": "order"}`"#), "{find}");
        assert!(lookup("query").unwrap().contains("Matching records"));
        let slug = lookup("str.slug").unwrap();
        assert!(slug.contains(r#"`{"call": "str.slug", "args": ["$text"], "as": "result"}`"#), "{slug}");
        assert!(slug.contains("`result = str.slug(text)`"), "{slug}");
        let when = lookup("when").unwrap();
        assert!(when.contains("is.not") && when.contains("is.greater"), "{when}");
        assert!(lookup("is.").unwrap().contains("is.at_least"));
        assert!(lookup("").unwrap().contains("str.slug"));
        // The reference's own commands are told as tool calls.
        assert!(lookup("event").unwrap().contains(r#"`add_hook {"model": "Order", "on": "created", "job": "SendReceipt"}` writes both entries"#));
        assert_eq!(lookup("polcy").unwrap_err(), "The reference has no topic `polcy` (did you mean `policy`?). `reference` with no topic lists them.");
    }

    #[test]
    fn the_sections_are_resources() {
        let list = resources();
        assert_eq!(list[0]["uri"], URI);
        let model = list.iter().find(|r| r["uri"] == "highlevel://reference/model").unwrap();
        assert_eq!(model["description"], "The `model` entry: a table and its fields.");
        assert!(read("highlevel://reference/model").unwrap().contains("### Search"));
        assert!(read("highlevel://reference/str.slug").unwrap().contains("hello-world"));
        assert!(read("highlevel://reference/nothing-here").is_none());
        // A link to another section leads to its resource, which the tool also takes.
        assert!(lookup("request").unwrap().contains("See [Search](highlevel://reference/search)."));
        assert!(lookup("highlevel://reference/search").unwrap().starts_with("### Search"));
        let request = list.iter().find(|r| r["uri"] == "highlevel://reference/request-resource-and-controller").unwrap();
        assert!(request["description"].as_str().unwrap().starts_with("The `request` ("), "{request}");
    }
}
