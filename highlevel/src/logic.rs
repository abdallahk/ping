//! The logic API: what a list of steps can say.
//!
//! A job, an action and a notification's text are all made of the same
//! things. A step is a JSON object that does one thing, named by its verb:
//!
//! | Verb | Does |
//! | --- | --- |
//! | `call` | calls a function: standard (`str.upper`), native (`send_receipt`) or an action (`PlaceOrder`) |
//! | `if` | runs `then` or `else` |
//! | `each` | runs `do` once for every item of a list |
//! | `find`, `first`, `query` | read one record by id, the first match, or every match |
//! | `count`, `sum`, `avg`, `min`, `max` | read one number from the matches |
//! | `create`, `update`, `delete` | write a record |
//! | `dispatch` | starts a job |
//! | `notify` | sends a notification |
//! | `return`, `stop`, `fail` | end the steps: with a value, quietly, or with an error |
//!
//! Wherever a value goes, an argument can be the value itself, a `$reference`,
//! a nested call (`{"call": …}`), a text with references in braces
//! (`{"text": "Order {order.number}"}`), or an object or a list whose values
//! are any of these (`{"amount": "$order.total", "currency": "usd"}`). An
//! object whose only key is `text`, `call` or `object` is written inside
//! `{"object": …}`, so that it is not read as one of those.
//!
//! This module reads steps from the entries and holds them as the manifest
//! stores them. What they mean is checked in `check::logic`, and each emitter
//! writes them out in its own language.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A value passed to a function, compared in a `where`, or stored by a `set`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Arg {
    /// A parameter or an earlier result, and the fields reached into: `order.customer.email`.
    Ref(String),
    /// The value itself.
    Value(Value),
    /// What another call returns.
    Call(Box<Call>),
    /// A text put together from fixed parts and references.
    Text(Vec<Part>),
    /// An object put together from values, references, calls and texts, in
    /// the order it is written. An object of values alone is a `Value`.
    Map(Vec<(String, Arg)>),
    /// A list put together the same way.
    List(Vec<Arg>),
}

impl Arg {
    /// The arguments inside this one: the values of an object or a list put
    /// together, and the arguments of a call.
    pub fn inner(&self) -> Vec<&Arg> {
        match self {
            Arg::Map(entries) => entries.iter().map(|(_, arg)| arg).collect(),
            Arg::List(items) => items.iter().collect(),
            Arg::Call(call) => call.args.iter().collect(),
            Arg::Value(_) | Arg::Ref(_) | Arg::Text(_) => Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Lit(String),
    Ref(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Call {
    pub function: String,
    /// `standard`: built into Highlevel. `native`: one of the app's services.
    /// `action`: one of the app's actions.
    pub kind: String,
    #[serde(default)]
    pub args: Vec<Arg>,
}

/// One condition of a `where`. Every condition must hold.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Cond {
    pub field: String,
    /// `is`, `not`, `gt`, `gte`, `lt`, `lte`, `in`, `contains`, `starts_with`, `ends_with`.
    pub op: String,
    /// One value; several for `in`.
    pub args: Vec<Arg>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Sort {
    pub field: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub desc: bool,
}

/// The sorts of a step that reads records in order (`first`, `query`), a tie
/// broken by id, as the dry run reads them: without it a database gives them
/// in whatever order its indexes hold, and a loop over them would send its
/// mail, or change its records, in another order in each language.
pub fn by_id_last(sorts: &[Sort]) -> Vec<Sort> {
    let mut all = sorts.to_vec();
    if !all.iter().any(|sort| sort.field == "id") {
        all.push(Sort { field: "id".into(), desc: false });
    }
    all
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Set {
    pub field: String,
    pub value: Arg,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Step {
    /// Where the step is in its entry: `2`, or `2.then.1` inside a branch.
    pub at: String,
    /// The step runs only when this is true.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub when: Option<Arg>,
    #[serde(flatten)]
    pub does: Does,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum Does {
    Call {
        call: Call,
        /// The name later steps use for what the call returns.
        #[serde(rename = "as", skip_serializing_if = "Option::is_none", default)]
        result: Option<String>,
    },
    If {
        cond: Arg,
        then: Vec<Step>,
        #[serde(rename = "else", skip_serializing_if = "Vec::is_empty", default)]
        otherwise: Vec<Step>,
    },
    Each {
        list: Arg,
        item: String,
        #[serde(rename = "do")]
        steps: Vec<Step>,
    },
    Find {
        model: String,
        id: Arg,
        #[serde(rename = "as")]
        result: String,
    },
    First {
        model: String,
        #[serde(rename = "where", skip_serializing_if = "Vec::is_empty", default)]
        conds: Vec<Cond>,
        #[serde(rename = "sort", skip_serializing_if = "Vec::is_empty", default)]
        sorts: Vec<Sort>,
        #[serde(rename = "as")]
        result: String,
    },
    Query {
        model: String,
        #[serde(rename = "where", skip_serializing_if = "Vec::is_empty", default)]
        conds: Vec<Cond>,
        #[serde(rename = "sort", skip_serializing_if = "Vec::is_empty", default)]
        sorts: Vec<Sort>,
        #[serde(skip_serializing_if = "Option::is_none", default)]
        limit: Option<u64>,
        #[serde(rename = "as")]
        result: String,
    },
    Count {
        model: String,
        #[serde(rename = "where", skip_serializing_if = "Vec::is_empty", default)]
        conds: Vec<Cond>,
        #[serde(rename = "as")]
        result: String,
    },
    Aggregate {
        /// `sum`, `avg`, `min` or `max`.
        function: String,
        model: String,
        field: String,
        #[serde(rename = "where", skip_serializing_if = "Vec::is_empty", default)]
        conds: Vec<Cond>,
        #[serde(rename = "as")]
        result: String,
    },
    Create {
        model: String,
        set: Vec<Set>,
        #[serde(rename = "as", skip_serializing_if = "Option::is_none", default)]
        result: Option<String>,
    },
    Update {
        record: String,
        set: Vec<Set>,
    },
    Delete {
        record: String,
    },
    Dispatch {
        job: String,
        #[serde(default)]
        args: Vec<Arg>,
        /// `sync` or `async`; the job's own mode when absent.
        #[serde(skip_serializing_if = "Option::is_none", default)]
        run: Option<String>,
        /// Seconds to wait before the job starts.
        #[serde(skip_serializing_if = "Option::is_none", default)]
        delay: Option<u64>,
    },
    Notify {
        to: Arg,
        notification: String,
        #[serde(default)]
        args: Vec<Arg>,
    },
    Return {
        value: Arg,
    },
    Stop,
    Fail {
        message: Arg,
        status: u16,
    },
}

pub const OPS: [&str; 10] = ["is", "not", "gt", "gte", "lt", "lte", "in", "contains", "starts_with", "ends_with"];

/// Each verb, and the other keys a step with that verb may have.
const VERBS: &[(&str, &[&str])] = &[
    ("call", &["args", "as", "when"]),
    ("if", &["then", "else"]),
    ("each", &["as", "do", "when"]),
    ("find", &["id", "as", "when"]),
    ("first", &["where", "sort", "as", "when"]),
    ("query", &["where", "sort", "limit", "as", "when"]),
    ("count", &["where", "as", "when"]),
    ("sum", &["where", "as", "when"]),
    ("avg", &["where", "as", "when"]),
    ("min", &["where", "as", "when"]),
    ("max", &["where", "as", "when"]),
    ("create", &["set", "as", "when"]),
    ("update", &["set", "when"]),
    ("delete", &["when"]),
    ("dispatch", &["args", "run", "delay", "when"]),
    ("notify", &["with", "args", "when"]),
    ("return", &["when"]),
    ("stop", &["when"]),
    ("fail", &["status", "when"]),
];

pub fn verbs() -> Vec<&'static str> {
    VERBS.iter().map(|(verb, _)| *verb).collect()
}

/// Something wrong with how a step is written, and where.
#[derive(Debug, PartialEq)]
pub struct Problem {
    /// The step: `2`, `2.then.1`.
    pub at: String,
    pub msg: String,
    pub help: Option<String>,
}

/// What a function name is, by its shape: `str.upper` is standard,
/// `PlaceOrder` is an action, `send_receipt` is native.
pub fn call_kind(name: &str) -> &'static str {
    if name.contains('.') {
        "standard"
    } else if name.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
        "action"
    } else {
        "native"
    }
}

fn is_lower(name: &str) -> bool {
    name.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// `order`, `order.customer.email`.
fn is_path(path: &str) -> bool {
    !path.is_empty() && path.split('.').all(is_lower)
}

/// The comparisons people write in other languages, longest first, and the
/// standard function each one is.
const COMPARISONS: [(&str, &str); 8] = [
    ("!==", "!="),
    ("===", "is.equal"),
    ("!=", "!="),
    ("==", "is.equal"),
    (">=", "is.at_least"),
    ("<=", "is.at_most"),
    (">", "is.greater"),
    ("<", "is.less"),
];

/// A test written as an expression: what is compared, the function, and what with.
fn expression(text: &str) -> Option<(&str, &'static str, &str)> {
    (0..text.len()).filter(|i| text.is_char_boundary(*i)).find_map(|i| {
        let (op, function) = COMPARISONS.iter().find(|(op, _)| text[i..].starts_with(op))?;
        let (left, right) = (text[..i].trim(), text[i + op.len()..].trim());
        (!left.is_empty() && !right.is_empty()).then_some((left, *function, right))
    })
}

/// The test an expression means, written as calls: `$order.status != 'draft'`
/// is `is.not` of `is.equal` of the status and the text. One that cannot be
/// read gives an example of the same shape.
fn condition_example(text: &str) -> Value {
    let side = |part: &str, left: bool| -> Value {
        let unquoted = ['\'', '"'].iter().find_map(|q| part.strip_prefix(*q).and_then(|p| p.strip_suffix(*q)));
        match unquoted {
            Some(inner) => Value::from(inner),
            None if part.starts_with('$') => Value::from(part),
            None => match serde_json::from_str::<Value>(part) {
                Ok(literal @ (Value::Number(_) | Value::Bool(_) | Value::Null)) => literal,
                // What is tested is read; what it is tested against is a text.
                _ if left && is_path(part) => Value::from(format!("${part}")),
                _ => Value::from(part),
            },
        }
    };
    let plain = !text.contains("&&") && !text.contains("||");
    match expression(text).filter(|_| plain) {
        Some((left, "!=", right)) => {
            serde_json::json!({"call": "is.not", "args": [{"call": "is.equal", "args": [side(left, true), side(right, false)]}]})
        }
        Some((left, function, right)) => serde_json::json!({"call": function, "args": [side(left, true), side(right, false)]}),
        None => {
            let reference = text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '$')).find(|w| w.starts_with('$') && is_path(&w[1..]));
            serde_json::json!({"call": "is.equal", "args": [reference.unwrap_or("$order.status"), "paid"]})
        }
    }
}

struct Parser {
    problems: Vec<Problem>,
}

/// Read a list of steps as written in an entry. Whatever cannot be read is
/// reported and left out.
pub fn parse(steps: &[Value]) -> (Vec<Step>, Vec<Problem>) {
    let mut parser = Parser { problems: Vec::new() };
    let steps = parser.steps(steps, "");
    (steps, parser.problems)
}

/// Read one argument, as `parse` reads the arguments of a step.
pub fn parse_arg(value: &Value) -> (Arg, Vec<Problem>) {
    let mut parser = Parser { problems: Vec::new() };
    let arg = parser.arg(value, "");
    (arg, parser.problems)
}

/// Read a text with `{references}`, as `{"text": …}` is read.
pub fn parse_text(text: &str) -> (Vec<Part>, Vec<Problem>) {
    let mut parser = Parser { problems: Vec::new() };
    let parts = parser.text(text, "");
    (parts, parser.problems)
}

impl Parser {
    fn bad(&mut self, at: &str, msg: impl Into<String>) {
        self.problems.push(Problem { at: at.to_string(), msg: msg.into(), help: None });
    }

    fn bad_help(&mut self, at: &str, msg: impl Into<String>, help: impl Into<String>) {
        self.problems.push(Problem { at: at.to_string(), msg: msg.into(), help: Some(help.into()) });
    }

    fn steps(&mut self, steps: &[Value], prefix: &str) -> Vec<Step> {
        steps
            .iter()
            .enumerate()
            .filter_map(|(i, value)| self.step(value, &format!("{prefix}{}", i + 1)))
            .collect()
    }

    fn block(&mut self, step: &Map<String, Value>, key: &str, verb: &str, at: &str, required: bool) -> Vec<Step> {
        match step.get(key) {
            Some(Value::Array(steps)) => {
                if steps.is_empty() && required {
                    self.bad(at, format!("`{key}` is empty, so this `{verb}` does nothing"));
                }
                self.steps(steps, &format!("{at}.{key}."))
            }
            Some(_) => {
                self.bad(at, format!("`{key}` is a list of steps"));
                Vec::new()
            }
            None => {
                if required {
                    self.bad_help(at, format!("`{verb}` needs `{key}`"), format!("add `\"{key}\": [ …steps… ]`"));
                }
                Vec::new()
            }
        }
    }

    fn word(&mut self, step: &Map<String, Value>, key: &str, at: &str, what: &str) -> Option<String> {
        match step.get(key) {
            Some(Value::String(text)) if !text.is_empty() => Some(text.clone()),
            Some(_) => {
                self.bad(at, format!("`{key}` takes {what}"));
                None
            }
            None => None,
        }
    }

    /// The `as` name, when the verb must give one.
    fn named(&mut self, step: &Map<String, Value>, verb: &str, at: &str) -> Option<String> {
        let name = self.word(step, "as", at, "a name for the result");
        if name.is_none() && !step.contains_key("as") {
            self.bad_help(at, format!("`{verb}` reads something, so it needs a name for it"), "add `\"as\": \"name\"`");
        }
        name
    }

    /// What `when` and `if` test. A test written as an expression,
    /// `$order.status != 'draft'`, is refused with the same test written as
    /// calls, and left out.
    fn condition(&mut self, value: &Value, key: &str, at: &str) -> Option<Arg> {
        if let Value::String(text) = value {
            let reference = text.strip_prefix('$').is_some_and(|path| is_path(path));
            let dollar = text.starts_with('$') && !text.starts_with("$$");
            if !reference && (dollar || expression(text).is_some()) {
                let example = crate::source::inline(&condition_example(text));
                let what = if dollar { "is not a reference" } else { "is an expression, which steps do not read" };
                self.bad_help(at, format!("`{text}` {what}"), format!("`{key}` takes a reference or a call; this test is written `\"{key}\": {example}`"));
                return None;
            }
        }
        Some(self.arg(value, at))
    }

    fn args(&mut self, step: &Map<String, Value>, at: &str) -> Vec<Arg> {
        match step.get("args") {
            Some(Value::Array(items)) => items.iter().map(|item| self.arg(item, at)).collect(),
            Some(_) => {
                self.bad(at, "`args` is a list");
                Vec::new()
            }
            None => Vec::new(),
        }
    }

    fn reference(&mut self, value: &Value, key: &str, at: &str) -> Option<String> {
        match value {
            Value::String(text) if text.starts_with('$') && !text.starts_with("$$") && is_path(&text[1..]) => {
                Some(text[1..].to_string())
            }
            _ => {
                self.bad_help(at, format!("`{key}` takes a reference to a record"), format!("for example `\"{key}\": \"$order\"`"));
                None
            }
        }
    }

    fn text(&mut self, text: &str, at: &str) -> Vec<Part> {
        let mut parts = Vec::new();
        let mut lit = String::new();
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '{' if chars.peek() == Some(&'{') => {
                    chars.next();
                    lit.push('{');
                }
                '}' if chars.peek() == Some(&'}') => {
                    chars.next();
                    lit.push('}');
                }
                '{' => {
                    let mut path = String::new();
                    let mut closed = false;
                    for c in chars.by_ref() {
                        if c == '}' {
                            closed = true;
                            break;
                        }
                        path.push(c);
                    }
                    let path = path.trim().trim_start_matches('$').to_string();
                    if !closed || !is_path(&path) {
                        self.bad_help(
                            at,
                            format!("`{{{path}` in a text is not a reference"),
                            "write a reference as `{order.number}`, and a real brace as `{{`",
                        );
                        continue;
                    }
                    if !lit.is_empty() {
                        parts.push(Part::Lit(std::mem::take(&mut lit)));
                    }
                    parts.push(Part::Ref(path));
                }
                '}' => self.bad_help(at, "a `}` in a text closes nothing", "write a real brace as `}}`"),
                other => lit.push(other),
            }
        }
        if !lit.is_empty() || parts.is_empty() {
            parts.push(Part::Lit(lit));
        }
        parts
    }

    fn arg(&mut self, value: &Value, at: &str) -> Arg {
        match value {
            Value::String(text) if text.starts_with("$$") => Arg::Value(Value::from(&text[1..])),
            Value::String(text) if text.starts_with('$') => {
                if !is_path(&text[1..]) {
                    self.bad_help(at, format!("`{text}` is not a reference"), "a reference is `$name` or `$name.field`; a text that starts with a dollar sign is written `$$…`");
                }
                Arg::Ref(text[1..].to_string())
            }
            Value::Object(map) if map.contains_key("call") => {
                for key in map.keys().filter(|key| !["call", "args"].contains(&key.as_str())) {
                    self.bad_help(at, format!("unknown key `{key}` in a call used as a value"), "a call used as a value has `call` and `args`");
                }
                let function = self.word(map, "call", at, "a function name").unwrap_or_default();
                let args = self.args(map, at);
                Arg::Call(Box::new(Call { kind: call_kind(&function).to_string(), function, args }))
            }
            Value::Object(map) if map.len() == 1 && map.contains_key("text") => match &map["text"] {
                // `{"text": "$message"}` reads as an object, but it is the text
                // `$message` with no value in it: a text says its values in braces.
                Value::String(text) if text.starts_with('$') && !text.starts_with("$$") && is_path(&text[1..]) => {
                    self.bad_help(
                        at,
                        format!("`{{\"text\": \"{text}\"}}` is the text `{text}` itself, not the value of `{}`", &text[1..]),
                        format!("to send an object whose only key is `text`, write it inside `object`: `{{\"object\": {{\"text\": \"{text}\"}}}}`; for the value as text, write `\"{text}\"`"),
                    );
                    Arg::Value(Value::Null)
                }
                Value::String(text) => Arg::Text(self.text(text, at)),
                _ => {
                    self.bad_help(at, "`text` takes a text", "to send an object whose only key is `text`, write it inside `object`: `{\"object\": {\"text\": …}}`");
                    Arg::Value(Value::Null)
                }
            },
            Value::Object(map) if map.len() == 1 && map.contains_key("object") => match &map["object"] {
                Value::Object(inner) => self.object(inner, at),
                _ => {
                    self.bad_help(at, "`object` takes an object", "for example `{\"object\": {\"text\": \"$message\"}}`");
                    Arg::Value(Value::Null)
                }
            },
            Value::Object(map) => self.object(map, at),
            Value::Array(items) => {
                let items: Vec<Arg> = items.iter().map(|item| self.arg(item, at)).collect();
                match items.iter().map(|item| if let Arg::Value(v) = item { Some(v.clone()) } else { None }).collect::<Option<Vec<Value>>>() {
                    Some(values) => Arg::Value(Value::Array(values)),
                    None => Arg::List(items),
                }
            }
            other => Arg::Value(other.clone()),
        }
    }

    /// An object whose values are read as arguments: a value when every one is
    /// a value, and put together when any is not.
    fn object(&mut self, map: &Map<String, Value>, at: &str) -> Arg {
        let entries: Vec<(String, Arg)> = map.iter().map(|(key, value)| (key.clone(), self.arg(value, at))).collect();
        let plain = entries.iter().map(|(key, arg)| if let Arg::Value(v) = arg { Some((key.clone(), v.clone())) } else { None }).collect::<Option<Map<String, Value>>>();
        match plain {
            Some(values) => Arg::Value(Value::Object(values)),
            None => Arg::Map(entries),
        }
    }

    fn conds(&mut self, step: &Map<String, Value>, at: &str) -> Vec<Cond> {
        let map = match step.get("where") {
            Some(Value::Object(map)) => map,
            Some(_) => {
                self.bad_help(at, "`where` is an object of field and value", "for example `\"where\": {\"status\": \"paid\", \"total\": {\"gt\": 100}}`");
                return Vec::new();
            }
            None => return Vec::new(),
        };
        let mut conds = Vec::new();
        for (field, value) in map {
            let is_arg = |m: &Map<String, Value>| m.contains_key("call") || (m.len() == 1 && m.contains_key("text"));
            match value {
                Value::Object(test) if !is_arg(test) => {
                    let Some((op, value)) = test.iter().next().filter(|_| test.len() == 1) else {
                        self.bad_help(at, format!("the condition on `{field}` needs one test"), format!("for example `{{\"gt\": 100}}`; tests: {}", OPS.join(", ")));
                        continue;
                    };
                    if !OPS.contains(&op.as_str()) {
                        self.bad_help(at, format!("unknown test `{op}` on `{field}`"), format!("tests: {}", OPS.join(", ")));
                        continue;
                    }
                    let args = match (op.as_str(), value) {
                        ("in", Value::Array(items)) if !items.is_empty() => items.iter().map(|item| self.arg(item, at)).collect(),
                        ("in", _) => {
                            self.bad(at, format!("`in` on `{field}` takes a list of values"));
                            continue;
                        }
                        (_, value) => vec![self.arg(value, at)],
                    };
                    conds.push(Cond { field: field.clone(), op: op.clone(), args });
                }
                value => conds.push(Cond { field: field.clone(), op: "is".into(), args: vec![self.arg(value, at)] }),
            }
        }
        conds
    }

    fn sorts(&mut self, step: &Map<String, Value>, at: &str) -> Vec<Sort> {
        let names: Vec<&Value> = match step.get("sort") {
            Some(Value::Array(items)) => items.iter().collect(),
            Some(one) => vec![one],
            None => Vec::new(),
        };
        let mut sorts = Vec::new();
        for name in names {
            match name {
                Value::String(text) if !text.trim_start_matches('-').is_empty() => {
                    sorts.push(Sort { field: text.trim_start_matches('-').to_string(), desc: text.starts_with('-') })
                }
                _ => self.bad_help(at, "`sort` takes field names", "for example `\"sort\": \"-created_at\"`; a minus sign sorts downwards"),
            }
        }
        sorts
    }

    fn sets(&mut self, step: &Map<String, Value>, verb: &str, at: &str) -> Vec<Set> {
        match step.get("set") {
            Some(Value::Object(map)) => {
                map.iter().map(|(field, value)| Set { field: field.clone(), value: self.arg(value, at) }).collect()
            }
            Some(_) => {
                self.bad_help(at, "`set` is an object of field and value", "for example `\"set\": {\"status\": \"paid\"}`");
                Vec::new()
            }
            None => {
                if verb == "update" {
                    self.bad_help(at, "`update` needs `set`", "add `\"set\": {\"field\": value}`");
                }
                Vec::new()
            }
        }
    }

    fn count(&mut self, step: &Map<String, Value>, key: &str, at: &str, least: u64) -> Option<u64> {
        match step.get(key) {
            Some(value) => match value.as_u64().filter(|n| *n >= least) {
                Some(n) => Some(n),
                None => {
                    self.bad(at, format!("`{key}` takes a whole number, {least} or more"));
                    None
                }
            },
            None => None,
        }
    }

    fn step(&mut self, value: &Value, at: &str) -> Option<Step> {
        let Some(step) = value.as_object() else {
            self.bad_help(at, "a step is an object", "for example `{\"call\": \"log.info\", \"args\": [\"Done\"]}`");
            return None;
        };
        let found: Vec<&(&str, &[&str])> = VERBS.iter().filter(|(verb, _)| step.contains_key(*verb)).collect();
        let (verb, keys) = match found.as_slice() {
            [one] => **one,
            [] => {
                self.bad_help(at, "this step does not say what to do", format!("a step has one of: {}", verbs().join(", ")));
                return None;
            }
            [first, second, ..] => {
                self.bad_help(at, format!("a step does one thing; this one has both `{}` and `{}`", first.0, second.0), "split it into two steps");
                return None;
            }
        };
        for key in step.keys().filter(|key| key.as_str() != verb && !keys.contains(&key.as_str())) {
            let hint = if key == "when" && verb == "if" {
                "an `if` already has its condition".to_string()
            } else {
                format!("a `{verb}` step has: {}", std::iter::once(verb).chain(keys.iter().copied()).collect::<Vec<_>>().join(", "))
            };
            self.bad_help(at, format!("unknown key `{key}` in a `{verb}` step"), hint);
        }
        let when = step.get("when").and_then(|value| self.condition(value, "when", at));
        let subject = &step[verb];
        let model = |parser: &mut Parser| match subject {
            Value::String(name) if !name.is_empty() => Some(name.clone()),
            _ => {
                parser.bad_help(at, format!("`{verb}` takes a model's name"), format!("for example `\"{verb}\": \"Order\"`"));
                None
            }
        };
        let does = match verb {
            "call" => {
                let function = self.word(step, "call", at, "a function name")?;
                let args = self.args(step, at);
                let result = self.word(step, "as", at, "a name for the result");
                Does::Call { call: Call { kind: call_kind(&function).to_string(), function, args }, result }
            }
            "if" => {
                let cond = self.condition(subject, "if", at)?;
                let then = self.block(step, "then", verb, at, true);
                let otherwise = self.block(step, "else", verb, at, false);
                Does::If { cond, then, otherwise }
            }
            "each" => {
                let list = self.arg(subject, at);
                let item = self.word(step, "as", at, "a name for each item");
                if item.is_none() && !step.contains_key("as") {
                    self.bad_help(at, "`each` needs a name for each item", "add `\"as\": \"item\"`");
                }
                let steps = self.block(step, "do", verb, at, true);
                Does::Each { list, item: item?, steps }
            }
            "find" => {
                let id = match step.get("id") {
                    Some(value) => Some(self.arg(value, at)),
                    None => {
                        self.bad_help(at, "`find` needs the record's `id`", "add `\"id\": \"$order_id\"`; to search by anything else use `first`");
                        None
                    }
                };
                let result = self.named(step, verb, at);
                Does::Find { model: model(self)?, id: id?, result: result? }
            }
            "first" => {
                let (conds, sorts, result) = (self.conds(step, at), self.sorts(step, at), self.named(step, verb, at));
                Does::First { model: model(self)?, conds, sorts, result: result? }
            }
            "query" => {
                let (conds, sorts, result) = (self.conds(step, at), self.sorts(step, at), self.named(step, verb, at));
                let limit = self.count(step, "limit", at, 1);
                Does::Query { model: model(self)?, conds, sorts, limit, result: result? }
            }
            "count" => {
                let (conds, result) = (self.conds(step, at), self.named(step, verb, at));
                Does::Count { model: model(self)?, conds, result: result? }
            }
            "sum" | "avg" | "min" | "max" => {
                let (conds, result) = (self.conds(step, at), self.named(step, verb, at));
                let Some((model, field)) = subject.as_str().and_then(|text| text.split_once('.')) else {
                    self.bad_help(at, format!("`{verb}` takes a model and a field"), format!("for example `\"{verb}\": \"Order.total\"`"));
                    return None;
                };
                Does::Aggregate { function: verb.to_string(), model: model.to_string(), field: field.to_string(), conds, result: result? }
            }
            "create" => {
                let set = self.sets(step, verb, at);
                let result = self.word(step, "as", at, "a name for the new record");
                Does::Create { model: model(self)?, set, result }
            }
            "update" => {
                let record = self.reference(subject, verb, at);
                let set = self.sets(step, verb, at);
                Does::Update { record: record?, set }
            }
            "delete" => Does::Delete { record: self.reference(subject, verb, at)? },
            "dispatch" => {
                let args = self.args(step, at);
                let run = self.word(step, "run", at, "`sync` or `async`");
                let delay = self.count(step, "delay", at, 0);
                let Some(job) = subject.as_str().filter(|name| !name.is_empty()) else {
                    self.bad_help(at, "`dispatch` takes a job's name", "for example `\"dispatch\": \"SendReceipt\"`");
                    return None;
                };
                Does::Dispatch { job: job.to_string(), args, run, delay }
            }
            "notify" => {
                let to = self.arg(subject, at);
                let args = self.args(step, at);
                let notification = self.word(step, "with", at, "a notification's name");
                if notification.is_none() && !step.contains_key("with") {
                    self.bad_help(at, "`notify` needs the notification to send", "add `\"with\": \"OrderShipped\"`");
                }
                Does::Notify { to, notification: notification?, args }
            }
            "return" => Does::Return { value: self.arg(subject, at) },
            "stop" => {
                if subject != &Value::Bool(true) {
                    self.bad_help(at, "`stop` is written `\"stop\": true`", "add `\"when\"` to stop only in some cases");
                }
                Does::Stop
            }
            _ => {
                let message = self.arg(subject, at);
                let status = match step.get("status") {
                    None => 422,
                    Some(value) => match value.as_u64().filter(|n| (400..600).contains(n)) {
                        Some(n) => n as u16,
                        None => {
                            self.bad(at, "`status` is an HTTP error status, from 400 to 599");
                            422
                        }
                    },
                };
                Does::Fail { message, status }
            }
        };
        Some(Step { at: at.to_string(), when, does })
    }
}

impl Step {
    /// The steps nested in this one, with the key they are under.
    pub fn blocks(&self) -> Vec<(&'static str, &[Step])> {
        match &self.does {
            Does::If { then, otherwise, .. } => vec![("then", then.as_slice()), ("else", otherwise.as_slice())],
            Does::Each { steps, .. } => vec![("do", steps.as_slice())],
            _ => Vec::new(),
        }
    }

    /// The arguments written directly in this step, not in nested steps.
    pub fn args(&self) -> Vec<&Arg> {
        let mut args: Vec<&Arg> = self.when.iter().collect();
        fn conds(conds: &[Cond]) -> Vec<&Arg> {
            conds.iter().flat_map(|c| c.args.iter()).collect()
        }
        match &self.does {
            Does::Call { call, .. } => args.extend(&call.args),
            Does::If { cond, .. } => args.push(cond),
            Does::Each { list, .. } => args.push(list),
            Does::Find { id, .. } => args.push(id),
            Does::First { conds: c, .. } | Does::Query { conds: c, .. } | Does::Count { conds: c, .. } | Does::Aggregate { conds: c, .. } => {
                args.extend(conds(c))
            }
            Does::Create { set, .. } | Does::Update { set, .. } => args.extend(set.iter().map(|s| &s.value)),
            Does::Dispatch { args: a, .. } => args.extend(a),
            Does::Notify { to, args: a, .. } => {
                args.push(to);
                args.extend(a);
            }
            Does::Return { value } => args.push(value),
            Does::Fail { message, .. } => args.push(message),
            Does::Delete { .. } | Does::Stop => {}
        }
        args
    }

    /// Whether the step itself writes a record.
    pub fn writes(&self) -> bool {
        matches!(self.does, Does::Create { .. } | Does::Update { .. } | Does::Delete { .. })
    }

    /// The step in a word or two, for listings.
    pub fn summary(&self) -> String {
        match &self.does {
            Does::Call { call, .. } => call.function.clone(),
            Does::If { .. } => "if".into(),
            Does::Each { .. } => "each".into(),
            Does::Find { model, .. } => format!("find {model}"),
            Does::First { model, .. } => format!("first {model}"),
            Does::Query { model, .. } => format!("query {model}"),
            Does::Count { model, .. } => format!("count {model}"),
            Does::Aggregate { function, model, field, .. } => format!("{function} {model}.{field}"),
            Does::Create { model, .. } => format!("create {model}"),
            Does::Update { record, .. } => format!("update ${record}"),
            Does::Delete { record } => format!("delete ${record}"),
            Does::Dispatch { job, .. } => format!("dispatch {job}"),
            Does::Notify { notification, .. } => format!("notify {notification}"),
            Does::Return { .. } => "return".into(),
            Does::Stop => "stop".into(),
            Does::Fail { .. } => "fail".into(),
        }
    }
}

/// Every step, nested ones included, in the order they are written.
pub fn all(steps: &[Step]) -> Vec<&Step> {
    let mut out = Vec::new();
    for step in steps {
        out.push(step);
        for (_, block) in step.blocks() {
            out.extend(all(block));
        }
    }
    out
}

fn calls_in<'a>(arg: &'a Arg, out: &mut Vec<&'a Call>) {
    if let Arg::Call(call) = arg {
        out.push(call);
    }
    for arg in arg.inner() {
        calls_in(arg, out);
    }
}

/// Every function call the steps make, nested steps and nested calls included.
pub fn calls(steps: &[Step]) -> Vec<&Call> {
    let mut out = Vec::new();
    for step in all(steps) {
        if let Does::Call { call, .. } = &step.does {
            out.push(call);
        }
        for arg in step.args() {
            calls_in(arg, &mut out);
        }
    }
    out
}

/// The steps in a line, for listings.
pub fn summary(steps: &[Step]) -> String {
    steps.iter().map(Step::summary).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(steps: Value) -> (Vec<Step>, Vec<String>) {
        let (steps, problems) = parse(steps.as_array().unwrap());
        (steps, problems.into_iter().map(|p| format!("{}: {}", p.at, p.msg)).collect())
    }

    #[test]
    fn every_kind_of_step_is_read_and_stored() {
        let (steps, problems) = read(json!([
            {"find": "Order", "id": "$order_id", "as": "order"},
            {"if": {"call": "is.equal", "args": ["$order.status", "paid"]}, "then": [
                {"fail": {"text": "Order {order.number} is paid already"}, "status": 409}
            ], "else": [
                {"update": "$order", "set": {"status": "paid", "note": null}}
            ]},
            {"query": "OrderItem", "where": {"order": "$order", "quantity": {"gt": 0}, "sku": {"in": ["a", "b"]}}, "sort": ["-unit_price", "id"], "limit": 5, "as": "items"},
            {"each": "$items", "as": "item", "do": [
                {"call": "log.info", "args": [{"text": "Item {item.sku}"}], "when": "$item.taxable"}
            ]},
            {"sum": "OrderItem.unit_price", "where": {"order": "$order"}, "as": "total"},
            {"create": "Receipt", "set": {"order": "$order", "total": "$total"}, "as": "receipt"},
            {"dispatch": "SendReceipt", "args": ["$order"], "delay": 60},
            {"notify": "$order.customer", "with": "OrderPaid", "args": ["$order"]},
            {"stop": true, "when": "$order.archived"},
            {"return": "$receipt"}
        ]));
        assert_eq!(problems, Vec::<String>::new());
        assert_eq!(steps.len(), 10);
        assert_eq!(summary(&steps), "find Order, if, query OrderItem, each, sum OrderItem.unit_price, create Receipt, dispatch SendReceipt, notify OrderPaid, stop, return");
        let Does::If { then, otherwise, .. } = &steps[1].does else { panic!() };
        assert_eq!((then[0].at.as_str(), otherwise[0].at.as_str()), ("2.then.1", "2.else.1"));
        let Does::Query { conds, sorts, limit, .. } = &steps[2].does else { panic!() };
        assert_eq!(conds.iter().map(|c| c.op.as_str()).collect::<Vec<_>>(), ["is", "gt", "in"]);
        assert_eq!(conds[2].args.len(), 2);
        assert_eq!((sorts[0].desc, sorts[1].desc, *limit), (true, false, Some(5)));
        assert_eq!(all(&steps).len(), 13);
        assert_eq!(calls(&steps).iter().map(|c| c.function.as_str()).collect::<Vec<_>>(), ["is.equal", "log.info"]);
        // The manifest holds them as they were read.
        let stored = serde_json::to_string_pretty(&steps).unwrap();
        assert_eq!(serde_json::from_str::<Vec<Step>>(&stored).unwrap(), steps);
        assert!(stored.contains("\"step\": \"find\""), "{stored}");
    }

    #[test]
    fn arguments_are_values_references_calls_or_texts() {
        let read = |value: Value| parse_arg(&value).0;
        assert_eq!(read(json!("$order.number")), Arg::Ref("order.number".into()));
        assert_eq!(read(json!("$$5 off")), Arg::Value(json!("$5 off")));
        assert_eq!(read(json!(30)), Arg::Value(json!(30)));
        assert_eq!(
            read(json!({"text": "Order {order.number}: {{draft}}"})),
            Arg::Text(vec![Part::Lit("Order ".into()), Part::Ref("order.number".into()), Part::Lit(": {draft}".into())])
        );
        let Arg::Call(call) = read(json!({"call": "PlaceOrder", "args": ["$cart", {"call": "date.now"}]})) else { panic!() };
        assert_eq!((call.kind.as_str(), call.args.len()), ("action", 2));
        // An object or a list of values alone is a value; one with a reference in it is put together.
        assert_eq!(read(json!({"currency": "usd", "tags": ["a", "$$b"]})), Arg::Value(json!({"currency": "usd", "tags": ["a", "$b"]})));
        assert_eq!(
            read(json!({"amount": "$order.total", "lines": [{"call": "date.now"}, 2]})),
            Arg::Map(vec![
                ("amount".into(), Arg::Ref("order.total".into())),
                ("lines".into(), Arg::List(vec![Arg::Call(Box::new(Call { function: "date.now".into(), kind: "standard".into(), args: vec![] })), Arg::Value(json!(2))])),
            ])
        );
        // `object` keeps an object whose only key is `text` an object.
        assert_eq!(
            read(json!({"object": {"text": {"text": "Order {order.number}"}}})),
            Arg::Map(vec![("text".into(), Arg::Text(vec![Part::Lit("Order ".into()), Part::Ref("order.number".into())]))])
        );
        assert_eq!(read(json!({"object": {"text": "Hello"}})), Arg::Value(json!({"text": "Hello"})));
        // The manifest holds them as they were read.
        let put = read(json!({"to": "$user.email", "n": [1, "$n"]}));
        assert_eq!(serde_json::from_str::<Arg>(&serde_json::to_string(&put).unwrap()).unwrap(), put);
        assert_eq!((call_kind("str.upper"), call_kind("send_receipt")), ("standard", "native"));
    }

    #[test]
    fn a_step_that_cannot_be_read_says_why() {
        let (steps, problems) = read(json!([
            {"args": [1]},
            {"call": "a", "delete": "$b"},
            {"call": "log.info", "arg": ["x"]},
            {"if": "$x", "then": [{"each": "$list", "do": [{"stop": false}]}]},
            {"query": "Order", "where": {"total": {"above": 3}}},
            {"update": "order", "set": {"a": 1}},
            {"fail": "No", "status": 200},
            {"call": "log.info", "args": [{"text": "Hello {Name}"}]},
            "log",
            {"call": "http.send", "args": ["POST", "$hook", {}, {"text": "$message"}]}
        ]));
        assert_eq!(
            problems,
            [
                "1: this step does not say what to do",
                "2: a step does one thing; this one has both `call` and `delete`",
                "3: unknown key `arg` in a `call` step",
                "4.then.1: `each` needs a name for each item",
                "4.then.1.do.1: `stop` is written `\"stop\": true`",
                "5: unknown test `above` on `total`",
                "5: `query` reads something, so it needs a name for it",
                "6: `update` takes a reference to a record",
                "7: `status` is an HTTP error status, from 400 to 599",
                "8: `{Name` in a text is not a reference",
                "9: a step is an object",
                "10: `{\"text\": \"$message\"}` is the text `$message` itself, not the value of `message`",
            ]
        );
        // What could be read is kept, so the rest of the entry is still checked.
        assert_eq!(steps.iter().map(|s| s.at.as_str()).collect::<Vec<_>>(), ["3", "4", "7", "8", "10"]);
    }
}
