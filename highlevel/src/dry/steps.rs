//! The steps of a job or an action, played against the pretend database.
//!
//! Each step does here what the PHP written for it does in the app: a query
//! reads the records that match, `update` changes one, `fail` ends the work
//! and undoes the writes of the transaction it is in, `dispatch` hands a job
//! to the queue once the writes are kept. Nothing leaves the run: no mail is
//! sent, no job is queued, no file is touched. What would have happened is
//! written down instead.

use super::letter::{kept_line, letter_html, letter_text, MailLines, Sender};
use super::values::*;
use super::world::{id_of, stored, Row, World, USER};
use crate::app::{AppManifest, FieldInfo, ParamInfo, TypeInfo};
use crate::logic::{Arg, Call, Cond, Does, Part, Set, Sort, Step};
use serde_json::{json, Map, Value};
use std::cmp::Ordering;
use std::collections::{BTreeMap, VecDeque};

/// More steps than this in one run is a loop that does not end.
pub const MAX_STEPS: usize = 20_000;
const MAX_DEPTH: usize = 40;
const MAX_QUEUED: usize = 100;

#[derive(Debug, Clone, PartialEq)]
pub enum Why {
    /// A `fail` step said no.
    Refused,
    /// A record that was asked for by id is not there.
    NotFound,
    /// The code would have thrown: the database refused a write, a number was divided by zero.
    Broken,
}

/// What ends the work early.
#[derive(Debug, Clone)]
pub struct Failure {
    pub status: u16,
    pub message: String,
    pub why: Why,
}

impl Failure {
    pub fn broken(message: impl Into<String>) -> Failure {
        Failure { status: 500, message: message.into(), why: Why::Broken }
    }

    pub fn not_found(message: impl Into<String>) -> Failure {
        Failure { status: 404, message: message.into(), why: Why::NotFound }
    }
}

pub type Res<T> = Result<T, Failure>;
pub type Vars = BTreeMap<String, V>;

pub enum Flow {
    Next,
    Return(V),
    Stop,
}

/// Whose steps are running, and where they are drawn.
pub struct Frame<'f> {
    /// The job or the action.
    pub owner: &'f str,
    /// What led here: `PayOrder:6>` for a job that step 6 of PayOrder starts.
    pub pre: &'f str,
    /// The steps run inside a transaction of their own.
    pub held: bool,
}

struct Queued {
    job: String,
    args: Vec<V>,
    pre: String,
    delay: Option<u64>,
}

/// A notification for one recipient: what the report says of it, the mail
/// it sends and the row it keeps, each once it is sent.
struct Told {
    entry: Value,
    mail: Option<Value>,
    kept: Option<Row>,
}

/// What waits for the writes to be kept.
enum Held {
    Job(Queued),
    Told(Told, String),
    /// A write announced inside a transaction: its model, its id, which write, and where.
    Announced(String, u64, String, String),
}

pub struct Run<'a> {
    pub app: &'a AppManifest,
    pub world: World,
    pub now: i64,
    /// The user the work is done for.
    pub caller: Option<u64>,
    /// What a function that cannot run here is taken to return.
    pub pretend: Map<String, Value>,
    pub trace: Vec<Value>,
    pub writes: Vec<Value>,
    pub jobs: Vec<Value>,
    pub told: Vec<Value>,
    pub logs: Vec<Value>,
    pub other: Vec<Value>,
    pub pretended: Vec<Value>,
    /// Jobs handed to the queue run as they are handed over, as on Laravel's
    /// `sync` connection, which the conformance host runs the app on.
    pub sync_queue: bool,
    /// What the work set off, as the conformance suite holds it: each mail
    /// sent (or the place where a native function that sends mail of its own
    /// ran), each job as it starts, and each event as it is announced.
    pub mail: Vec<Value>,
    pub started: Vec<Value>,
    pub announced: Vec<Value>,
    tx: usize,
    snapshot: Option<World>,
    writes_mark: usize,
    held: Vec<Held>,
    queue: VecDeque<Queued>,
    rounds: Vec<usize>,
    steps: usize,
    depth: usize,
    counter: u64,
}

// ------------------------------------------------------------- in words

pub fn describe_arg(arg: &Arg) -> String {
    match arg {
        Arg::Ref(path) => path.clone(),
        Arg::Value(Value::String(text)) => format!("“{text}”"),
        Arg::Value(Value::Null) => "nothing".to_string(),
        Arg::Value(value) => value.to_string(),
        Arg::Call(call) => describe_call(call),
        Arg::Text(parts) => {
            let text: String = parts
                .iter()
                .map(|part| match part {
                    Part::Lit(text) => text.clone(),
                    Part::Ref(path) => format!("{{{path}}}"),
                })
                .collect();
            format!("“{text}”")
        }
        Arg::Map(entries) => format!("{{{}}}", entries.iter().map(|(key, value)| format!("{key}: {}", describe_arg(value))).collect::<Vec<_>>().join(", ")),
        Arg::List(items) => format!("[{}]", items.iter().map(describe_arg).collect::<Vec<_>>().join(", ")),
    }
}

fn describe_call(call: &Call) -> String {
    let args: Vec<String> = call.args.iter().map(describe_arg).collect();
    let pair = |sign: &str| format!("{} {sign} {}", args[0], args[1]);
    match (call.function.as_str(), args.len()) {
        ("is.equal", 2) => pair("="),
        ("is.greater", 2) => pair(">"),
        ("is.less", 2) => pair("<"),
        ("is.at_least", 2) => pair("≥"),
        ("is.at_most", 2) => pair("≤"),
        ("is.both", 2) => pair("and"),
        ("is.either", 2) => pair("or"),
        ("is.empty", 1) => format!("{} is empty", args[0]),
        ("is.present", 1) => format!("{} is there", args[0]),
        ("is.not", 1) => match call.args.first() {
            Some(Arg::Call(inner)) if inner.function == "is.equal" && inner.args.len() == 2 => {
                format!("{} ≠ {}", describe_arg(&inner.args[0]), describe_arg(&inner.args[1]))
            }
            _ => format!("not ({})", args[0]),
        },
        _ => format!("{}({})", call.function, args.join(", ")),
    }
}

fn describe_conds(conds: &[Cond]) -> String {
    if conds.is_empty() {
        return String::new();
    }
    let one = |cond: &Cond| {
        let args: Vec<String> = cond.args.iter().map(describe_arg).collect();
        let first = args.first().cloned().unwrap_or_default();
        match cond.op.as_str() {
            "is" => format!("{} = {first}", cond.field),
            "not" => format!("{} ≠ {first}", cond.field),
            "gt" => format!("{} > {first}", cond.field),
            "gte" => format!("{} ≥ {first}", cond.field),
            "lt" => format!("{} < {first}", cond.field),
            "lte" => format!("{} ≤ {first}", cond.field),
            "in" => format!("{} one of {}", cond.field, args.join(", ")),
            "contains" => format!("{} contains {first}", cond.field),
            "starts_with" => format!("{} starts with {first}", cond.field),
            _ => format!("{} ends with {first}", cond.field),
        }
    };
    format!(" where {}", conds.iter().map(one).collect::<Vec<_>>().join(" and "))
}

fn describe_sorts(sorts: &[Sort]) -> String {
    if sorts.is_empty() {
        return String::new();
    }
    let one = |sort: &Sort| if sort.desc { format!("{} descending", sort.field) } else { sort.field.clone() };
    format!(" by {}", sorts.iter().map(one).collect::<Vec<_>>().join(", "))
}

fn describe_sets(sets: &[Set]) -> String {
    sets.iter().map(|set| format!("{} = {}", set.field, describe_arg(&set.value))).collect::<Vec<_>>().join(", ")
}

/// A step in words, as the console writes it on its card.
pub fn describe(step: &Step) -> String {
    let args = |args: &[Arg]| args.iter().map(describe_arg).collect::<Vec<_>>().join(", ");
    let line = match &step.does {
        Does::Call { call, result: Some(name) } => format!("{name} = {}", describe_call(call)),
        Does::Call { call, result: None } => describe_call(call),
        Does::If { cond, .. } => format!("if {}", describe_arg(cond)),
        Does::Each { list, item, .. } => format!("for each {item} in {}", describe_arg(list)),
        Does::Find { model, id, result } => format!("{result} = the {model} with id {}", describe_arg(id)),
        Does::First { model, conds, sorts, result } => format!("{result} = first {model}{}{}", describe_conds(conds), describe_sorts(sorts)),
        Does::Query { model, conds, sorts, limit, result } => {
            let most = limit.map(|n| format!(", at most {n}")).unwrap_or_default();
            format!("{result} = all {model}{}{}{most}", describe_conds(conds), describe_sorts(sorts))
        }
        Does::Count { model, conds, result } => format!("{result} = count {model}{}", describe_conds(conds)),
        Does::Aggregate { function, model, field, conds, result } => format!("{result} = {function} of {model}.{field}{}", describe_conds(conds)),
        Does::Create { model, set, result } => {
            let start = result.as_ref().map(|name| format!("{name} = ")).unwrap_or_default();
            format!("{start}create {model} with {}", describe_sets(set))
        }
        Does::Update { record, set } => format!("change {record}: {}", describe_sets(set)),
        Does::Delete { record } => format!("delete {record}"),
        Does::Dispatch { job, args: given, .. } => format!("start {job}({})", args(given)),
        Does::Notify { to, notification, args: given } => format!("tell {}: {notification}({})", describe_arg(to), args(given)),
        Does::Return { value } => format!("give back {}", describe_arg(value)),
        Does::Stop => "stop".to_string(),
        Does::Fail { message, status } => format!("refuse {} ({status})", describe_arg(message)),
    };
    match &step.when {
        Some(when) => format!("{line}, only if {}", describe_arg(when)),
        None => line,
    }
}

fn lower(v: &V) -> String {
    as_text(v).to_lowercase()
}

/// A record or a plain value as the JSON a field stores.
fn plain(v: &V) -> Value {
    match v {
        V::J(value) => value.clone(),
        V::Rec(_, id) => json!(id),
        V::List(items) => Value::Array(items.iter().map(plain).collect()),
    }
}

/// The app a run's email is from, as the conformance hosts set it: its name
/// (`APP_NAME`) and its address (`APP_URL`).
pub const MAIL_FROM: (&str, &str) = ("Laravel", "http://localhost");

/// What a run gives for text made at random (`str.random`), as many of
/// these letters and digits as are asked for, the same each time.
pub const RANDOM_TEXT: &str = "k7f2q9x4m1b8";

/// The lines of a plain email's text, as it is sent.
fn text_lines(text: &str) -> Vec<String> {
    text.split('\n').map(str::to_string).collect()
}

impl<'a> Run<'a> {
    pub fn new(app: &'a AppManifest, world: World, now: i64, caller: Option<u64>, pretend: Map<String, Value>) -> Run<'a> {
        Run {
            app,
            world,
            now,
            caller,
            pretend,
            trace: Vec::new(),
            writes: Vec::new(),
            jobs: Vec::new(),
            told: Vec::new(),
            logs: Vec::new(),
            other: Vec::new(),
            pretended: Vec::new(),
            sync_queue: false,
            mail: Vec::new(),
            started: Vec::new(),
            announced: Vec::new(),
            tx: 0,
            snapshot: None,
            writes_mark: 0,
            held: Vec::new(),
            queue: VecDeque::new(),
            rounds: Vec::new(),
            steps: 0,
            depth: 0,
            counter: 0,
        }
    }

    /// Write down that something happened at a place of the workflow.
    pub fn say(&mut self, at: &str, state: &str, more: Value) {
        let mut event = Map::new();
        event.insert("at".into(), json!(at));
        event.insert("state".into(), json!(state));
        if !self.rounds.is_empty() {
            event.insert("round".into(), json!(self.rounds.iter().map(usize::to_string).collect::<Vec<_>>().join(".")));
        }
        if let Value::Object(more) = more {
            event.extend(more);
        }
        self.trace.push(Value::Object(event));
    }

    // -------------------------------------------------------- values

    /// A record with what it holds, as a person would name it: `Order #2 (A-1002)`.
    pub fn name_of(&self, v: &V) -> String {
        let V::Rec(model, id) = v else { return show(v) };
        let Some(row) = self.world.get(model, *id) else { return format!("{model} #{id}") };
        let named = ["name", "title", "number", "code", "email"].iter().find_map(|key| row.get(*key).and_then(Value::as_str));
        match named {
            Some(name) => format!("{model} #{id} ({name})"),
            None => format!("{model} #{id}"),
        }
    }

    pub fn show(&self, v: &V) -> String {
        match v {
            V::Rec(..) => self.name_of(v),
            V::List(items) if !items.is_empty() => {
                let mut shown: Vec<String> = items.iter().take(4).map(|item| self.show(item)).collect();
                if items.len() > 4 {
                    shown.push(format!("… {} in all", items.len()));
                }
                shown.join(", ")
            }
            other => show(other),
        }
    }

    fn read(&self, model: &str, id: u64, name: &str) -> V {
        let Some(row) = self.world.get(model, id) else { return V::nothing() };
        let raw = row.get(name).cloned().unwrap_or(Value::Null);
        let Some(field) = self.app.entity(model).and_then(|e| e.field(name)) else { return V::J(raw) };
        let target = field.target.as_deref().unwrap_or_default();
        match field.kind.as_str() {
            "belongs_to" => match raw.as_u64().filter(|other| self.world.get(target, *other).is_some()) {
                Some(other) => V::Rec(target.to_string(), other),
                None => V::nothing(),
            },
            "has_many" => {
                // The other side's field that points back here.
                let key = self.app.entity(target).and_then(|t| t.fields.iter().find(|f| f.kind == "belongs_to" && f.target.as_deref() == Some(model))).map(|f| f.name.as_str());
                let Some(key) = key else { return V::List(Vec::new()) };
                V::List(self.world.rows(target).iter().filter(|row| row.get(key).and_then(Value::as_u64) == Some(id)).map(|row| V::Rec(target.to_string(), id_of(row))).collect())
            }
            // Laravel reads a decimal column as text with all its places: "48.50".
            "money" => raw.as_f64().map(|n| V::text(at_places(n, 2))).unwrap_or(V::J(raw)),
            "decimal" => raw.as_f64().map(|n| V::text(at_places(n, 4))).unwrap_or(V::J(raw)),
            _ => V::J(raw),
        }
    }

    pub fn field(&self, v: &V, name: &str) -> V {
        match v {
            V::Rec(model, id) => self.read(model, *id, name),
            V::J(Value::Object(map)) => V::J(map.get(name).cloned().unwrap_or(Value::Null)),
            _ => V::nothing(),
        }
    }

    pub fn reference(&self, path: &str, vars: &Vars) -> V {
        let mut parts = path.split('.');
        let mut v = vars.get(parts.next().unwrap_or_default()).cloned().unwrap_or_else(V::nothing);
        for part in parts {
            v = self.field(&v, part);
        }
        v
    }

    pub fn text(&self, parts: &[Part], vars: &Vars) -> String {
        parts
            .iter()
            .map(|part| match part {
                Part::Lit(text) => text.clone(),
                Part::Ref(path) => as_text(&self.reference(path, vars)),
            })
            .collect()
    }

    pub fn eval(&mut self, arg: &Arg, vars: &Vars, at: &str) -> Res<V> {
        match arg {
            Arg::Value(value) => Ok(V::J(value.clone())),
            Arg::Ref(path) => Ok(self.reference(path, vars)),
            Arg::Call(call) => self.call(call, vars, at),
            Arg::Text(parts) => Ok(V::text(self.text(parts, vars))),
            Arg::Map(entries) => {
                let mut object = serde_json::Map::new();
                for (key, value) in entries {
                    object.insert(key.clone(), plain(&self.eval(value, vars, at)?));
                }
                Ok(V::J(Value::Object(object)))
            }
            Arg::List(items) => {
                let mut list = Vec::new();
                for item in items {
                    list.push(plain(&self.eval(item, vars, at)?));
                }
                Ok(V::J(Value::Array(list)))
            }
        }
    }

    fn args(&mut self, args: &[Arg], takes: usize, vars: &Vars, at: &str) -> Res<Vec<V>> {
        let mut out = Vec::new();
        for arg in args {
            out.push(self.eval(arg, vars, at)?);
        }
        while out.len() < takes {
            out.push(V::nothing());
        }
        Ok(out)
    }

    /// A value of a declared type, from the JSON it was given as.
    pub fn typed(&self, kind: &str, list: bool, value: &Value) -> V {
        let one = |value: &Value| {
            if kind == USER || self.app.entity(kind).is_some() {
                return match value.as_u64().filter(|id| self.world.get(kind, *id).is_some()) {
                    Some(id) => V::Rec(kind.to_string(), id),
                    None => V::nothing(),
                };
            }
            match (kind, value) {
                ("date", Value::String(text)) => parse_date(text).map(|at| V::text(day_text(at))).unwrap_or_else(|| V::J(value.clone())),
                ("datetime", Value::String(text)) => parse_date(text).map(|at| V::text(date_text(at))).unwrap_or_else(|| V::J(value.clone())),
                _ => V::J(value.clone()),
            }
        };
        match (list, value) {
            (true, Value::Array(items)) => V::List(items.iter().map(one).collect()),
            (true, Value::Null) => V::List(Vec::new()),
            _ => one(value),
        }
    }

    /// What a function that cannot run in a dry run is taken to return.
    fn stand_in(&mut self, function: &str, returns: Option<&TypeInfo>, fallback: Value, why: &str) -> V {
        let Some(returns) = returns else {
            self.note_stand_in(function, None, why);
            return V::nothing();
        };
        let value = self.pretend.get(function).cloned().unwrap_or(fallback);
        self.note_stand_in(function, Some(&value), why);
        self.typed(&returns.kind, returns.list, &value)
    }

    fn note_stand_in(&mut self, function: &str, value: Option<&Value>, why: &str) {
        if let Some(seen) = self.pretended.iter_mut().find(|p| p["function"] == function) {
            seen["times"] = json!(seen["times"].as_u64().unwrap_or(1) + 1);
            return;
        }
        let mut entry = json!({ "function": function, "why": why, "times": 1 });
        if let Some(value) = value {
            entry["returns"] = value.clone();
        }
        self.pretended.push(entry);
    }

    /// A value a native function could plausibly return, by its type.
    fn plausible(&self, ty: &TypeInfo) -> Value {
        if ty.list {
            return json!([]);
        }
        if ty.kind == USER || self.app.entity(&ty.kind).is_some() {
            return self.world.rows(&ty.kind).first().map(|row| json!(id_of(row))).unwrap_or(Value::Null);
        }
        match ty.kind.as_str() {
            "integer" => json!(1),
            "decimal" | "money" => json!(1.5),
            "boolean" => json!(true),
            "date" => json!(day_text(self.now)),
            "datetime" => json!(date_text(self.now)),
            "any" => Value::Null,
            _ => json!("text"),
        }
    }

    // --------------------------------------------------------- calls

    fn call(&mut self, call: &Call, vars: &Vars, at: &str) -> Res<V> {
        let app = self.app;
        match call.kind.as_str() {
            "standard" => {
                let args = self.args(&call.args, 0, vars, at)?;
                self.standard(&call.function, args, at)
            }
            "action" => {
                let Some(action) = app.action(&call.function) else { return Err(Failure::broken(format!("there is no action `{}`", call.function))) };
                let args = self.args(&call.args, action.params.len(), vars, at)?;
                let pre = format!("{at}>");
                self.frame("action", &action.name, &action.steps, &action.params, args, action.transaction, &pre)
            }
            _ => {
                let Some(native) = app.service(&call.function) else { return Err(Failure::broken(format!("there is no function `{}`", call.function))) };
                let args = self.args(&call.args, native.params.len(), vars, at)?;
                self.native(&call.function, args, at)
            }
        }
    }

    /// A native function is written by hand, so its place is taken by a value.
    fn native(&mut self, name: &str, args: Vec<V>, at: &str) -> Res<V> {
        let app = self.app;
        let Some(native) = app.service(name) else { return Err(Failure::broken(format!("there is no function `{name}`"))) };
        let shown: Vec<String> = args.iter().map(|arg| self.show(arg)).collect();
        self.other.push(json!({ "function": native.name, "args": shown, "at": at, "native": true }));
        // What mail it sends is its own: the suite takes whatever the app sent while it ran.
        if native.uses.iter().any(|uses| uses == "mail") {
            self.mail.push(json!({ "native": native.name }));
        }
        let fallback = native.returns.as_ref().map(|ty| self.plausible(ty)).unwrap_or(Value::Null);
        Ok(self.stand_in(&native.name, native.returns.as_ref(), fallback, "It is written by hand in PHP, which a dry run does not run."))
    }

    /// Call a standard or a native function by name, with values that are already worked out.
    pub fn call_with(&mut self, name: &str, args: Vec<V>) -> Res<V> {
        match crate::stdlib::find(name) {
            Some(_) => self.standard(name, args, "call"),
            None => self.native(name, args, "call"),
        }
    }

    fn standard(&mut self, name: &str, a: Vec<V>, at: &str) -> Res<V> {
        let arg = |i: usize| a.get(i).cloned().unwrap_or_else(V::nothing);
        let text = |i: usize| as_text(&arg(i));
        let num = |i: usize| number(&arg(i)).ok_or_else(|| Failure::broken(format!("{name} was given {} where a number goes", show(&arg(i)))));
        let when = |i: usize| match &arg(i) {
            V::J(Value::String(s)) => parse_date(s).ok_or_else(|| Failure::broken(format!("{name} was given {}, which is not a date", show(&arg(i))))),
            other => Err(Failure::broken(format!("{name} was given {} where a date goes", show(other)))),
        };
        let order = |want: &[Ordering]| V::bool(compare(&arg(0), &arg(1)).is_some_and(|found| want.contains(&found)));
        let shown = |run: &Run| a.iter().map(|v| run.show(v)).collect::<Vec<String>>();
        Ok(match name {
            "str.upper" => V::text(text(0).to_uppercase()),
            "str.lower" => V::text(text(0).to_lowercase()),
            "str.title" => V::text(title(&text(0))),
            "str.slug" => V::text(slug(&text(0))),
            "str.trim" => V::text(text(0).trim()),
            "str.length" => V::num(text(0).chars().count() as f64),
            "str.limit" => {
                let (whole, most) = (text(0), num(1)?.max(0.0) as usize);
                if whole.chars().count() <= most {
                    V::text(whole)
                } else {
                    V::text(format!("{}...", whole.chars().take(most).collect::<String>().trim_end()))
                }
            }
            "str.contains" => V::bool(text(0).contains(&text(1))),
            "str.starts_with" => V::bool(text(0).starts_with(&text(1))),
            "str.ends_with" => V::bool(text(0).ends_with(&text(1))),
            "str.replace" => V::text(if text(1).is_empty() { text(0) } else { text(0).replace(&text(1), &text(2)) }),
            "str.join" => V::text(text(0) + &text(1)),
            "str.uuid" => {
                self.counter += 1;
                let made = format!("00000000-0000-4000-8000-{:012}", self.counter);
                self.note_stand_in(name, Some(&json!(made)), "A real one is random; a dry run counts instead, so that it plays the same each time.");
                V::text(made)
            }
            "str.random" => {
                let length = num(0)?.max(0.0) as usize;
                let made: String = RANDOM_TEXT.chars().cycle().take(length).collect();
                self.note_stand_in(name, Some(&json!(made)), "A real one is random; a dry run gives the same letters each time.");
                V::text(made)
            }
            "num.add" => V::num(num(0)? + num(1)?),
            "num.subtract" => V::num(num(0)? - num(1)?),
            "num.multiply" => V::num(num(0)? * num(1)?),
            "num.divide" => {
                let by = num(1)?;
                if by == 0.0 {
                    return Err(Failure::broken("num.divide was asked to divide by zero"));
                }
                V::num(num(0)? / by)
            }
            "num.round" => V::num(round(num(0)?, num(1)? as i32)),
            "num.min" => V::num(num(0)?.min(num(1)?)),
            "num.max" => V::num(num(0)?.max(num(1)?)),
            "num.abs" => V::num(num(0)?.abs()),
            "num.format" => V::text(number_format(num(0)?, num(1)?.max(0.0) as usize)),
            "is.equal" => V::bool(loose_eq(&arg(0), &arg(1))),
            "is.empty" => V::bool(blank(&arg(0))),
            "is.present" => V::bool(!blank(&arg(0))),
            "is.greater" => order(&[Ordering::Greater]),
            "is.less" => order(&[Ordering::Less]),
            "is.at_least" => order(&[Ordering::Greater, Ordering::Equal]),
            "is.at_most" => order(&[Ordering::Less, Ordering::Equal]),
            "is.not" => V::bool(!truthy(&arg(0))),
            "is.both" => V::bool(truthy(&arg(0)) && truthy(&arg(1))),
            "is.either" => V::bool(truthy(&arg(0)) || truthy(&arg(1))),
            "list.count" | "list.is_empty" => {
                let count = match arg(0) {
                    V::List(items) => items.len(),
                    V::J(Value::Array(items)) => items.len(),
                    V::J(Value::Null) => 0,
                    _ => 1,
                };
                if name == "list.count" {
                    V::num(count as f64)
                } else {
                    V::bool(count == 0)
                }
            }
            "auth.user" => match self.caller {
                Some(id) => V::Rec(USER.to_string(), id),
                None => V::nothing(),
            },
            "date.now" => V::text(date_text(self.now)),
            "date.today" => V::text(date_text(self.now - self.now.rem_euclid(86_400))),
            "date.add_days" => V::text(date_text(when(0)? + num(1)? as i64 * 86_400)),
            "date.format" => V::text(php_format(when(0)?, &text(1))),
            "date.diff_days" => V::num(((when(1)? - when(0)?) / 86_400) as f64),
            "log.info" | "log.warning" | "log.error" => {
                self.logs.push(json!({ "level": &name[4..], "message": text(0), "at": at }));
                V::nothing()
            }
            "mail.send" => {
                // Sent straight away: it does not wait for the writes to be kept.
                self.told.push(json!({ "mail": true, "to": text(0), "via": ["mail"], "subject": text(1), "lines": [text(2)], "state": "sent", "at": at }));
                self.mail.push(json!({ "to": [text(0)], "subject": text(1), "lines": text_lines(&text(2)), "action": null, "text": text(2), "html": null }));
                V::nothing()
            }
            "str.split" => {
                let (whole, by) = (text(0), text(1));
                let parts: Vec<Value> = if by.is_empty() {
                    whole.chars().map(|c| json!(c.to_string())).collect()
                } else {
                    whole.split(by.as_str()).map(|part| json!(part)).collect()
                };
                V::J(Value::Array(parts))
            }
            "str.pad_left" => {
                let (whole, pad) = (text(0), text(2).chars().collect::<Vec<char>>());
                let short = (num(1)?.max(0.0) as usize).saturating_sub(whole.chars().count());
                if pad.is_empty() {
                    V::text(whole)
                } else {
                    V::text(pad.iter().cycle().take(short).collect::<String>() + &whole)
                }
            }
            "str.base64_encode" => V::text(base64_encode(text(0).as_bytes())),
            "str.base64_decode" => V::text(base64_decode(&text(0)).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default()),
            "str.url_encode" => V::text(url_encode(&text(0))),
            "num.floor" => V::num(num(0)?.floor()),
            "num.ceil" => V::num(num(0)?.ceil()),
            "list.first" | "list.last" | "list.contains" | "list.join" | "list.pluck" | "list.sum" => {
                let items: Vec<V> = match arg(0) {
                    V::List(items) => items,
                    V::J(Value::Array(items)) => items.into_iter().map(V::J).collect(),
                    V::J(Value::Object(map)) => map.into_iter().map(|(_, v)| V::J(v)).collect(),
                    V::J(Value::Null) => Vec::new(),
                    other => vec![other],
                };
                match name {
                    "list.first" => items.first().cloned().unwrap_or_else(V::nothing),
                    "list.last" => items.last().cloned().unwrap_or_else(V::nothing),
                    "list.contains" => V::bool(items.iter().any(|item| loose_eq(item, &arg(1)))),
                    "list.join" => V::text(items.iter().map(as_text).collect::<Vec<_>>().join(&text(1))),
                    "list.pluck" => V::J(Value::Array(items.iter().map(|item| plain(&self.field(item, &text(1)))).collect())),
                    _ => {
                        let mut sum = 0.0;
                        for item in &items {
                            sum += number(item).ok_or_else(|| Failure::broken(format!("list.sum was given {}, which is not a number", show(item))))?;
                        }
                        V::num(sum)
                    }
                }
            }
            "date.add_hours" => V::text(date_text(when(0)? + num(1)? as i64 * 3_600)),
            "date.add_months" => V::text(date_text(add_months(when(0)?, num(1)? as i64))),
            "date.start_of_month" => V::text(date_text(start_of_month(when(0)?))),
            "date.is_past" => V::bool(when(0)? < self.now),
            "date.timestamp" => V::num(when(0)? as f64),
            "json.encode" => V::text(json_text(&plain(&arg(0)))),
            "json.decode" => V::J(serde_json::from_str(&text(0)).unwrap_or(Value::Null)),
            "json.get" => V::J(data_get(&plain(&arg(0)), &text(1))),
            "hash.sha256" => V::text(sha256_hex(&text(0))),
            "hash.hmac_sha256" => V::text(hmac_sha256_hex(&text(0), &text(1))),
            "secret.get" => {
                // A test may give a secret a value of its own; otherwise its name stands in for it.
                let secret = text(0);
                let made = self.pretend.get(name).and_then(|given| given.get(&secret)).and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| format!("<{secret}>"));
                self.note_stand_in(name, Some(&json!(made)), "A dry run never reads a secret: it stands its name in for it.");
                V::text(made)
            }
            "http.send" => {
                let args = shown(self);
                let request = json!({ "method": text(0).to_uppercase(), "url": text(1), "headers": plain(&arg(2)), "body": plain(&arg(3)) });
                // The replies a test gives answer the requests in order, the last any after it.
                let sent = self.other.iter().filter(|o| o["function"] == name).count();
                let given = match self.pretend.get(name) {
                    Some(Value::Array(replies)) => replies.get(sent).or(replies.last()).cloned(),
                    other => other.cloned(),
                };
                self.other.push(json!({ "function": name, "args": args, "at": at, "request": request }));
                let reply = http_reply(given.as_ref());
                self.note_stand_in(name, Some(&reply), "A dry run reaches no other server: it stands in a reply that went well, with nothing in it.");
                V::J(reply)
            }
            "cache.get" | "http.get" | "http.post" | "storage.get" | "storage.exists" => {
                let args = shown(self);
                self.other.push(json!({ "function": name, "args": args, "at": at }));
                let (kind, fallback) = match name {
                    "cache.get" => ("any", Value::Null),
                    "storage.exists" => ("boolean", json!(false)),
                    _ => ("text", json!("")),
                };
                let returns = TypeInfo { kind: kind.to_string(), optional: false, list: false };
                self.stand_in(name, Some(&returns), fallback, "A dry run reaches nothing outside itself: no cache, no file, no other server.")
            }
            "cache.put" | "cache.forget" | "storage.put" | "storage.delete" => {
                let args = shown(self);
                self.other.push(json!({ "function": name, "args": args, "at": at }));
                V::nothing()
            }
            _ => return Err(Failure::broken(format!("`{name}` is not a function a dry run knows"))),
        })
    }

    // ------------------------------------------------------- records

    fn holds(&self, model: &str, row: &Row, field: &str, op: &str, args: &[V]) -> bool {
        let raw = V::J(row.get(field).cloned().unwrap_or(Value::Null));
        let relation = self.app.entity(model).and_then(|e| e.field(field)).is_some_and(|f| f.kind == "belongs_to");
        // Tags and pairs: empty when there is nothing in them, and a tag is one of the list.
        let json = |v: &Value| match v {
            Value::Array(items) => Some(items.iter().filter_map(|i| i.as_str().map(str::to_lowercase)).collect::<Vec<_>>()),
            Value::Object(map) => Some(map.keys().map(|k| k.to_lowercase()).collect()),
            _ => None,
        };
        if let Some(items) = row.get(field).and_then(json).or_else(|| {
            let kind = self.app.entity(model).and_then(|e| e.field(field)).map(|f| f.kind.as_str());
            matches!(kind, Some("tags" | "keyvalue")).then(Vec::new)
        }) {
            let first = args.first().cloned().unwrap_or_else(V::nothing);
            return match op {
                "is" => items.is_empty(),
                "not" => !items.is_empty(),
                _ => items.contains(&lower(&first)),
            };
        }
        let of = |v: &V| match v {
            V::Rec(_, id) if relation || field == "id" => V::num(*id as f64),
            other => other.clone(),
        };
        let first = args.first().map(of).unwrap_or_else(V::nothing);
        // As in SQL, a field with nothing in it is neither equal nor unequal to a value.
        let there = !raw.is_nothing();
        let order = |want: &[Ordering]| there && !first.is_nothing() && compare(&raw, &first).is_some_and(|found| want.contains(&found));
        match op {
            "is" if first.is_nothing() => !there,
            "not" if first.is_nothing() => there,
            "is" => there && loose_eq(&raw, &first),
            "not" => there && !loose_eq(&raw, &first),
            "gt" => order(&[Ordering::Greater]),
            "gte" => order(&[Ordering::Greater, Ordering::Equal]),
            "lt" => order(&[Ordering::Less]),
            "lte" => order(&[Ordering::Less, Ordering::Equal]),
            "in" => there && args.iter().any(|arg| loose_eq(&raw, &of(arg))),
            "contains" => there && lower(&raw).contains(&lower(&first)),
            "starts_with" => there && lower(&raw).starts_with(&lower(&first)),
            _ => there && lower(&raw).ends_with(&lower(&first)),
        }
    }

    /// The ids of a model's records that meet every condition, in the order asked for.
    pub fn matching(&mut self, model: &str, conds: &[Cond], sorts: &[Sort], vars: &Vars, at: &str) -> Res<Vec<u64>> {
        let mut tests: Vec<(&str, &str, Vec<V>)> = Vec::new();
        for cond in conds {
            let mut args = Vec::new();
            for arg in &cond.args {
                args.push(self.eval(arg, vars, at)?);
            }
            tests.push((cond.field.as_str(), cond.op.as_str(), args));
        }
        let mut rows: Vec<&Row> = self.world.rows(model).iter().filter(|row| tests.iter().all(|(field, op, args)| self.holds(model, row, field, op, args))).collect();
        // By id where nothing else orders them, as the database reads a table, whatever order they were kept in.
        rows.sort_by_key(|row| id_of(row));
        for sort in sorts.iter().rev() {
            rows.sort_by(|a, b| {
                let value = |row: &Row| V::J(row.get(&sort.field).cloned().unwrap_or(Value::Null));
                let found = compare(&value(a), &value(b)).unwrap_or(Ordering::Equal);
                if sort.desc {
                    found.reverse()
                } else {
                    found
                }
            });
        }
        Ok(rows.into_iter().map(id_of).collect())
    }

    /// What the database itself would refuse about a record.
    fn refuse_row(&self, model: &str, row: &Row) -> Res<()> {
        let Some(entity) = self.app.entity(model) else { return Ok(()) };
        let id = id_of(row);
        for field in entity.fields.iter().filter(|f| f.column.is_some()) {
            let value = row.get(&field.name).cloned().unwrap_or(Value::Null);
            if value.is_null() && !field.optional {
                return Err(Failure::broken(format!(
                    "{model}.{} would be left empty: nothing sets it and it has no default, so the database refuses the record",
                    field.name
                )));
            }
            if field.unique && !value.is_null() {
                let taken = self.world.rows(model).iter().find(|other| id_of(other) != id && other.get(&field.name).is_some_and(|theirs| loose_eq(&V::J(theirs.clone()), &V::J(value.clone()))));
                if let Some(other) = taken {
                    return Err(Failure::broken(format!(
                        "{model}.{} must be unique, and {model} #{} already has {}, so the database refuses the record",
                        field.name,
                        id_of(other),
                        show(&V::J(value))
                    )));
                }
            }
            if field.kind == "belongs_to" && !value.is_null() {
                let target = field.target.as_deref().unwrap_or_default();
                if value.as_u64().and_then(|other| self.world.get(target, other)).is_none() {
                    return Err(Failure::broken(format!("{model}.{} points to {target} #{value}, which does not exist, so the database refuses the record", field.name)));
                }
            }
        }
        Ok(())
    }

    fn field_of(&self, model: &str, name: &str) -> Option<&'a FieldInfo> {
        // A field is named by itself or by its column: `customer` or `customer_id`.
        self.app.entity(model)?.fields.iter().find(|f| f.name == name || f.column.as_deref() == Some(name))
    }

    /// Store a new record. `values` are (field, value) as they were given.
    pub fn create(&mut self, model: &str, values: Vec<(String, Value)>, at: &str) -> Res<u64> {
        let id = self.world.next_id(model);
        let mut row = Row::new();
        row.insert("id".into(), json!(id));
        match self.app.entity(model) {
            Some(entity) => {
                for field in entity.fields.iter().filter(|f| f.column.is_some()) {
                    let given = values.iter().find(|(name, _)| *name == field.name || field.column.as_deref() == Some(name.as_str()));
                    let value = match given {
                        Some((_, value)) => stored(field, value),
                        None => super::world::unsaid(field).unwrap_or(Value::Null),
                    };
                    row.insert(field.name.clone(), value);
                }
                row.insert("created_at".into(), json!(date_text(self.now)));
                row.insert("updated_at".into(), json!(date_text(self.now)));
            }
            None => row.extend(values),
        }
        self.refuse_row(model, &row)?;
        self.writes.push(json!({ "what": "created", "model": model, "id": id, "record": row.clone(), "at": at }));
        self.world.insert(model, row);
        self.announce(model, id, "created", at)?;
        Ok(id)
    }

    /// Change a record. Gives back what changed, as field: [before, after].
    pub fn update(&mut self, model: &str, id: u64, values: Vec<(String, Value)>, at: &str) -> Res<Map<String, Value>> {
        let Some(before) = self.world.get(model, id).cloned() else { return Err(Failure::broken(format!("{model} #{id} is not there to change"))) };
        let mut after = before.clone();
        let mut changes = Map::new();
        for (name, value) in values {
            let (key, value) = match self.field_of(model, &name) {
                Some(field) => (field.name.clone(), stored(field, &value)),
                None => (name, value),
            };
            let old = after.get(&key).cloned().unwrap_or(Value::Null);
            if !loose_eq(&V::J(old.clone()), &V::J(value.clone())) || old.is_null() != value.is_null() {
                changes.insert(key.clone(), json!([old, value]));
                after.insert(key, value);
            }
        }
        // Nothing changed is nothing written: Laravel saves, and announces, only what differs.
        if changes.is_empty() {
            return Ok(changes);
        }
        if after.contains_key("updated_at") {
            after.insert("updated_at".into(), json!(date_text(self.now)));
        }
        self.refuse_row(model, &after)?;
        self.writes.push(json!({ "what": "updated", "model": model, "id": id, "changes": changes.clone(), "at": at }));
        if let Some(row) = self.world.get_mut(model, id) {
            *row = after;
        }
        self.announce(model, id, "updated", at)?;
        Ok(changes)
    }

    pub fn delete(&mut self, model: &str, id: u64, at: &str) -> Res<()> {
        if self.world.get(model, id).is_none() {
            return Err(Failure::broken(format!("{model} #{id} is not there to delete")));
        }
        // A record that others point to cannot go: the foreign key holds it.
        // There is none between two databases: a key into another is only a number.
        let connection = self.app.entity(model).map(|e| e.connection.as_str());
        for entity in self.app.entities.iter().filter(|e| connection.is_none_or(|c| e.connection == c)) {
            for field in entity.fields.iter().filter(|f| f.kind == "belongs_to" && f.target.as_deref() == Some(model)) {
                // A record that points only to itself goes with what it points to, as the database lets it.
                let itself = |row: &Row| entity.name == model && id_of(row) == id;
                if let Some(holder) = self.world.rows(&entity.name).iter().find(|row| row.get(&field.name).and_then(Value::as_u64) == Some(id) && !itself(row)) {
                    return Err(Failure::broken(format!(
                        "{model} #{id} cannot be deleted while {} #{} points to it through `{}`: the database refuses",
                        entity.name,
                        id_of(holder),
                        field.name
                    )));
                }
            }
        }
        let record = self.world.get(model, id).cloned();
        self.writes.push(json!({ "what": "deleted", "model": model, "id": id, "record": record, "at": at }));
        self.announce(model, id, "deleted", at)?;
        self.world.remove(model, id);
        Ok(())
    }

    /// What a write sets off: the model's observer announces it, and each
    /// listener starts its job, in place or on the queue. A write inside a
    /// transaction is announced once the writes are kept, and not at all if
    /// they are undone, as in every language Highlevel writes.
    fn announce(&mut self, model: &str, id: u64, moment: &str, at: &str) -> Res<()> {
        if self.app.observer_of(model).and_then(|o| o.announces.get(moment)).is_none() {
            return Ok(());
        }
        if self.tx > 0 {
            self.held.push(Held::Announced(model.to_string(), id, moment.to_string(), at.to_string()));
            return Ok(());
        }
        self.announced(model, id, moment, at, "")
    }

    fn announced(&mut self, model: &str, id: u64, moment: &str, at: &str, when: &str) -> Res<()> {
        let app = self.app;
        let Some(event) = app.observer_of(model).and_then(|o| o.announces.get(moment)) else { return Ok(()) };
        self.announced.push(json!({ "event": event, "record": id }));
        let key = format!("{at}>{event}");
        self.say(&key, "done", json!({ "kind": "event", "step": format!("{model} {moment}"), "result": format!("{when}{model} #{id}") }));
        let pre = format!("{key}>");
        for listener in app.listeners.iter().filter(|l| l.event == *event) {
            let args = vec![V::Rec(model.to_string(), id)];
            if listener.run == "sync" {
                self.job(&listener.job, args, &pre, "in place")?;
            } else {
                // A listener hands its job over at once: it does not wait for the writes to be kept.
                self.say(&format!("{pre}{}", listener.job), "queued", json!({ "kind": "job", "result": "handed to the queue" }));
                self.hand_over(Queued { job: listener.job.clone(), args, pre: pre.clone(), delay: None })?;
            }
        }
        Ok(())
    }

    // -------------------------------------------------- transactions

    fn begin(&mut self) {
        if self.tx == 0 {
            self.snapshot = Some(self.world.clone());
            self.writes_mark = self.writes.len();
        }
        self.tx += 1;
    }

    fn commit(&mut self) -> Res<()> {
        self.tx -= 1;
        if self.tx > 0 {
            return Ok(());
        }
        self.snapshot = None;
        let mut held = std::mem::take(&mut self.held).into_iter();
        while let Some(next) = held.next() {
            let done = match next {
                // What a listener does in place happens once the writes are kept: if it fails, they stay kept.
                Held::Announced(model, id, moment, at) => self.announced(&model, id, &moment, &at, "the writes are kept: "),
                // A queue that runs the job at once throws its failure to the transaction, as Laravel's
                // sync queue throws it again: the work fails, and its writes stay kept.
                Held::Job(queued) => {
                    self.say(&format!("{}{}", queued.pre, queued.job), "queued", json!({ "kind": "job", "result": "the writes are kept: handed to the queue" }));
                    self.hand_over(queued)
                }
                Held::Told(told, key) => {
                    self.tell(told, &key, "the writes are kept: sent");
                    Ok(())
                }
            };
            if let Err(failure) = done {
                // Laravel runs what waits for the commit in turn, and stops at the first that throws.
                for rest in held {
                    self.cut_off(rest);
                }
                return Err(failure);
            }
        }
        Ok(())
    }

    /// What waited for the writes to be kept and never happens, as what
    /// ran before it once they were kept failed.
    fn cut_off(&mut self, held: Held) {
        const WHY: &str = "what ran before it once the writes were kept failed";
        match held {
            Held::Job(queued) => self.say(&format!("{}{}", queued.pre, queued.job), "dropped", json!({ "kind": "job", "result": format!("never started: {WHY}") })),
            Held::Told(_, key) => self.say(&key, "dropped", json!({ "kind": "notification", "result": format!("never sent: {WHY}") })),
            Held::Announced(model, _, moment, at) => {
                let event = self.app.observer_of(&model).and_then(|o| o.announces.get(&moment)).cloned().unwrap_or_default();
                self.say(&format!("{at}>{event}"), "dropped", json!({ "kind": "event", "step": format!("{model} {moment}"), "result": format!("never announced: {WHY}") }));
            }
        }
    }

    /// A notification sent to one recipient: told, its mail sent and its row kept.
    fn tell(&mut self, told: Told, key: &str, result: &str) {
        let Told { mut entry, mail, kept } = told;
        entry["state"] = json!("sent");
        self.told.push(entry);
        self.mail.extend(mail);
        if let Some(row) = kept {
            self.world.insert(super::bell::STORED, row);
        }
        self.say(key, "sent", json!({ "kind": "notification", "result": result }));
    }

    /// The address a record is sent mail at: its email, as Laravel's
    /// `Notifiable` reads it.
    fn address_of(&self, recipient: &V) -> Option<String> {
        let V::Rec(model, id) = recipient else { return None };
        self.world.get(model, *id)?.get("email")?.as_str().filter(|email| !email.is_empty()).map(str::to_string)
    }

    /// What the bell in the app's header lists of a stored notification, as
    /// the PHP notification's `toArray` gives it: its title, its line, where
    /// it leads (the page of the first record it is given, where none is
    /// said) and its tone.
    fn notice(&self, note: &crate::app::NotificationInfo, notice: &crate::app::NoticeInfo, vars: &Vars) -> Value {
        let mut out = Map::new();
        out.insert("title".into(), json!(self.text(&notice.title, vars)));
        if !notice.body.is_empty() {
            out.insert("body".into(), json!(self.text(&notice.body, vars)));
        }
        if !notice.url.is_empty() {
            out.insert("url".into(), json!(self.text(&notice.url, vars)));
        } else if let Some((param, path)) = note.params.iter().filter(|p| !p.optional && !p.list).find_map(|p| crate::gen::screens::record_path(self.app, &p.kind).map(|path| (&p.name, path))) {
            if let Some(V::Rec(_, id)) = vars.get(param) {
                out.insert("url".into(), json!(format!("{path}{id}")));
            }
        }
        if let Some(tone) = &notice.tone {
            out.insert("tone".into(), json!(tone));
        }
        Value::Object(out)
    }

    /// The row Laravel's database channel keeps for a notification to a
    /// record: a new id, the classes PHP names the notification and its
    /// recipient by, what it holds, unread, made now.
    fn kept_row(&self, note: &crate::app::NotificationInfo, recipient: &V, data: Map<String, Value>) -> Option<Row> {
        let V::Rec(model, id) = recipient else { return None };
        let now = date_text(self.now);
        let row = json!({
            "id": super::UUID,
            "type": crate::gen::php::notification_class_name(note),
            "notifiable_type": crate::gen::php::model_class(self.app, model),
            "notifiable_id": id,
            "data": data,
            "read_at": null,
            "created_at": now,
            "updated_at": now,
        });
        row.as_object().cloned()
    }

    /// What the work set off, as the conformance suite holds it.
    pub fn set_off(&self) -> Value {
        json!({ "mail": self.mail, "jobs": self.started, "events": self.announced })
    }

    fn rollback(&mut self) {
        self.tx -= 1;
        if self.tx > 0 {
            return;
        }
        if let Some(before) = self.snapshot.take() {
            self.world = before;
        }
        for write in self.writes.iter_mut().skip(self.writes_mark) {
            write["undone"] = json!(true);
        }
        for held in std::mem::take(&mut self.held) {
            match held {
                Held::Job(queued) => {
                    let key = format!("{}{}", queued.pre, queued.job);
                    self.jobs.push(json!({ "job": queued.job, "state": "dropped", "message": "The writes were undone, so it was never started.", "at": key }));
                    self.say(&key, "dropped", json!({ "kind": "job", "result": "never started: the writes were undone" }));
                }
                Held::Told(Told { mut entry, .. }, key) => {
                    entry["state"] = json!("dropped");
                    self.told.push(entry);
                    self.say(&key, "dropped", json!({ "kind": "notification", "result": "never sent: the writes were undone" }));
                }
                Held::Announced(model, _, moment, at) => {
                    let event = self.app.observer_of(&model).and_then(|o| o.announces.get(&moment)).cloned().unwrap_or_default();
                    self.say(&format!("{at}>{event}"), "dropped", json!({ "kind": "event", "step": format!("{model} {moment}"), "result": "never announced: the writes were undone" }));
                }
            }
        }
    }

    // --------------------------------------------------------- steps

    /// Run the steps of a job or an action as one call of it.
    #[allow(clippy::too_many_arguments)]
    pub fn frame(&mut self, kind: &str, name: &str, steps: &[Step], params: &[ParamInfo], args: Vec<V>, transaction: bool, pre: &str) -> Res<V> {
        self.frame_as(kind, name, steps, params, args, transaction, pre, "")
    }

    #[allow(clippy::too_many_arguments)]
    fn frame_as(&mut self, kind: &str, name: &str, steps: &[Step], params: &[ParamInfo], args: Vec<V>, transaction: bool, pre: &str, how: &str) -> Res<V> {
        if self.depth >= MAX_DEPTH {
            return Err(Failure::broken(format!("{name} was called more than {MAX_DEPTH} levels deep: it calls itself without end")));
        }
        let region = format!("{pre}{name}");
        let given: Vec<String> = args.iter().map(|arg| self.show(arg)).collect();
        self.say(&region, "entered", json!({ "kind": kind, "step": name, "given": given, "how": how }));
        let mut vars = Vars::new();
        let mut args = args.into_iter();
        for param in params {
            vars.insert(param.name.clone(), args.next().unwrap_or_else(V::nothing));
        }
        if transaction {
            self.begin();
        }
        self.depth += 1;
        let rounds = std::mem::take(&mut self.rounds);
        let frame = Frame { owner: name, pre, held: transaction };
        let out = self.block(steps, &mut vars, &frame);
        self.rounds = rounds;
        self.depth -= 1;
        match out {
            Ok(flow) => {
                if transaction {
                    self.commit()?;
                }
                self.say(&region, "done", json!({ "kind": kind }));
                Ok(match flow {
                    Flow::Return(value) => value,
                    _ => V::nothing(),
                })
            }
            Err(failure) => {
                if transaction {
                    self.rollback();
                    self.say(&region, "undone", json!({ "kind": kind, "result": "its writes are undone" }));
                } else {
                    self.say(&region, "failed", json!({ "kind": kind }));
                }
                Err(failure)
            }
        }
    }

    fn block(&mut self, steps: &[Step], vars: &mut Vars, frame: &Frame) -> Res<Flow> {
        for step in steps {
            match self.step(step, vars, frame)? {
                Flow::Next => {}
                other => return Ok(other),
            }
        }
        Ok(Flow::Next)
    }

    fn step(&mut self, step: &Step, vars: &mut Vars, frame: &Frame) -> Res<Flow> {
        self.steps += 1;
        if self.steps > MAX_STEPS {
            return Err(Failure::broken(format!("more than {MAX_STEPS} steps were run: something loops without end")));
        }
        let at = format!("{}{}:{}", frame.pre, frame.owner, step.at);
        let line = describe(step);
        let out = self.do_step(step, vars, frame, &at, &line);
        if let Err(failure) = &out {
            // The step that threw is marked once, where it happened.
            let marked = self.trace.last().is_some_and(|last| last["at"] == at.as_str() && matches!(last["state"].as_str(), Some("refused" | "failed")));
            if !marked && failure.why != Why::Refused {
                self.say(&at, "failed", json!({ "step": line, "result": failure.message }));
            }
        }
        out
    }

    fn do_step(&mut self, step: &Step, vars: &mut Vars, frame: &Frame, at: &str, line: &str) -> Res<Flow> {
        let app = self.app;
        if let Some(when) = &step.when {
            if !truthy(&self.eval(when, vars, at)?) {
                self.say(at, "skipped", json!({ "step": line, "result": format!("skipped: {} is not so", describe_arg(when)) }));
                return Ok(Flow::Next);
            }
        }
        let done = |run: &mut Run, result: String| run.say(at, "done", json!({ "step": line, "result": result }));
        match &step.does {
            Does::Call { call, result } => {
                let value = self.call(call, vars, at)?;
                let shown = self.show(&value);
                match result {
                    Some(name) => {
                        vars.insert(name.clone(), value);
                        done(self, format!("{name} = {shown}"));
                    }
                    None if call.kind == "standard" && call.function.starts_with("log.") => {
                        let said = self.logs.last().and_then(|log| log["message"].as_str()).unwrap_or_default().to_string();
                        done(self, format!("logged “{said}”"));
                    }
                    None => done(self, if value.is_nothing() { "done".to_string() } else { shown }),
                }
            }
            Does::If { cond, then, otherwise } => {
                let yes = truthy(&self.eval(cond, vars, at)?);
                let branch = if yes { "then" } else { "else" };
                self.say(at, "done", json!({ "step": line, "result": if yes { "yes" } else { "no" }, "branch": branch }));
                return self.block(if yes { then } else { otherwise }, vars, frame);
            }
            Does::Each { list, item, steps } => {
                let items = match self.eval(list, vars, at)? {
                    V::List(items) => items,
                    V::J(Value::Array(items)) => items.into_iter().map(V::J).collect(),
                    V::J(Value::Null) => Vec::new(),
                    other => vec![other],
                };
                done(self, match items.len() {
                    0 => "nothing to go through".to_string(),
                    1 => "once".to_string(),
                    n => format!("{n} times"),
                });
                for (i, value) in items.into_iter().enumerate() {
                    vars.insert(item.clone(), value);
                    self.rounds.push(i + 1);
                    let flow = self.block(steps, vars, frame);
                    self.rounds.pop();
                    match flow? {
                        Flow::Next => {}
                        other => return Ok(other),
                    }
                }
            }
            Does::Find { model, id, result } => {
                let wanted = self.eval(id, vars, at)?;
                let found = match &wanted {
                    V::Rec(of, id) if of == model => Some(*id),
                    other => number(other).map(|n| n as u64),
                }
                .filter(|id| self.world.get(model, *id).is_some());
                let Some(found) = found else {
                    let message = format!("No {model} has the id {}", as_text(&wanted));
                    self.say(at, "refused", json!({ "step": line, "result": message, "status": 404 }));
                    return Err(Failure::not_found(message));
                };
                let value = V::Rec(model.clone(), found);
                done(self, format!("{result} = {}", self.name_of(&value)));
                vars.insert(result.clone(), value);
            }
            Does::First { model, conds, sorts, result } => {
                let ids = self.matching(model, conds, sorts, vars, at)?;
                let value = ids.first().map(|id| V::Rec(model.clone(), *id)).unwrap_or_else(V::nothing);
                done(self, format!("{result} = {}", self.show(&value)));
                vars.insert(result.clone(), value);
            }
            Does::Query { model, conds, sorts, limit, result } => {
                let mut ids = self.matching(model, conds, sorts, vars, at)?;
                if let Some(limit) = limit {
                    ids.truncate(*limit as usize);
                }
                let value = V::List(ids.into_iter().map(|id| V::Rec(model.clone(), id)).collect());
                done(self, format!("{result} = {}", self.show(&value)));
                vars.insert(result.clone(), value);
            }
            Does::Count { model, conds, result } => {
                let count = self.matching(model, conds, &[], vars, at)?.len();
                done(self, format!("{result} = {count}"));
                vars.insert(result.clone(), V::num(count as f64));
            }
            Does::Aggregate { function, model, field, conds, result } => {
                let ids = self.matching(model, conds, &[], vars, at)?;
                let numbers: Vec<f64> = ids.iter().filter_map(|id| self.world.get(model, *id)?.get(field)?.as_f64()).collect();
                let found = match (function.as_str(), numbers.is_empty()) {
                    ("sum", _) => Some(numbers.iter().sum()),
                    (_, true) => None,
                    ("avg", _) => Some(numbers.iter().sum::<f64>() / numbers.len() as f64),
                    ("min", _) => Some(numbers.iter().copied().fold(f64::INFINITY, f64::min)),
                    _ => Some(numbers.iter().copied().fold(f64::NEG_INFINITY, f64::max)),
                };
                // A decimal is written at its places, as every language writes it: a sum
                // or a bound of a decimal column at the column's, an average at a decimal's.
                let kind = self.app.entity(model).and_then(|e| e.field(field)).map(|f| f.kind.as_str()).unwrap_or_default();
                let places = match (function.as_str(), kind) {
                    ("avg", _) | (_, "decimal") => Some(4),
                    (_, "money") => Some(2),
                    _ => None,
                };
                let value = match (found, places) {
                    (None, _) => V::nothing(),
                    (Some(n), Some(places)) => V::text(at_places(n, places)),
                    (Some(n), None) => V::num(n),
                };
                done(self, format!("{result} = {} (over {} {})", show(&value), ids.len(), if ids.len() == 1 { "record" } else { "records" }));
                vars.insert(result.clone(), value);
            }
            Does::Create { model, set, result } => {
                let mut values = Vec::new();
                for one in set {
                    values.push((one.field.clone(), plain(&self.eval(&one.value, vars, at)?)));
                }
                let id = self.create(model, values, at)?;
                let value = V::Rec(model.clone(), id);
                done(self, format!("{} is stored", self.name_of(&value)));
                if let Some(name) = result {
                    vars.insert(name.clone(), value);
                }
            }
            Does::Update { record, set } => {
                let V::Rec(model, id) = self.reference(record, vars) else {
                    return Err(Failure::broken(format!("`{record}` holds no record to change")));
                };
                let mut values = Vec::new();
                for one in set {
                    values.push((one.field.clone(), plain(&self.eval(&one.value, vars, at)?)));
                }
                let changes = self.update(&model, id, values, at)?;
                let named = self.name_of(&V::Rec(model, id));
                if changes.is_empty() {
                    done(self, format!("{named} already was so: nothing is written"));
                } else {
                    let what: Vec<String> = changes.iter().map(|(field, pair)| format!("{field} {} → {}", show(&V::J(pair[0].clone())), show(&V::J(pair[1].clone())))).collect();
                    done(self, format!("{named}: {}", what.join(", ")));
                }
            }
            Does::Delete { record } => {
                let target = self.reference(record, vars);
                let V::Rec(model, id) = &target else {
                    return Err(Failure::broken(format!("`{record}` holds no record to delete")));
                };
                let named = self.name_of(&target);
                self.delete(model, *id, at)?;
                done(self, format!("{named} is deleted"));
            }
            Does::Dispatch { job, args, run, delay } => {
                let Some(target) = app.job(job) else { return Err(Failure::broken(format!("there is no job `{job}`"))) };
                let args = self.args(args, target.params.len(), vars, at)?;
                let pre = format!("{at}>");
                let mode = run.clone().unwrap_or_else(|| target.run.clone());
                if mode == "sync" {
                    done(self, "run in place".to_string());
                    self.job(job, args, &pre, "in place")?;
                } else {
                    let queued = Queued { job: job.clone(), args, pre, delay: delay.filter(|seconds| *seconds > 0) };
                    if frame.held {
                        done(self, "waits for the writes to be kept".to_string());
                        self.held.push(Held::Job(queued));
                    } else {
                        done(self, "handed to the queue".to_string());
                        self.hand_over(queued)?;
                    }
                }
            }
            Does::Notify { to, notification, args } => {
                let Some(note) = app.notification(notification) else { return Err(Failure::broken(format!("there is no notification `{notification}`"))) };
                let recipients = match self.eval(to, vars, at)? {
                    V::List(items) => items,
                    V::J(Value::Null) => Vec::new(),
                    other => vec![other],
                };
                let args = self.args(args, note.params.len(), vars, at)?;
                if recipients.is_empty() {
                    done(self, "there is nobody to tell".to_string());
                    return Ok(Flow::Next);
                }
                let key = format!("{at}>{notification}");
                let mut names = Vec::new();
                for recipient in recipients {
                    let mut inner = Vars::new();
                    for (param, value) in note.params.iter().zip(args.iter()) {
                        inner.insert(param.name.clone(), value.clone());
                    }
                    inner.insert("recipient".into(), recipient.clone());
                    let mut entry = json!({
                        "notification": note.name,
                        "to": self.name_of(&recipient),
                        "via": note.via,
                        "queued": note.queued,
                        "at": key,
                    });
                    let mut mail = None;
                    if note.via.iter().any(|via| via == "mail") {
                        let subject = self.text(&note.subject, &inner);
                        let lines: Vec<String> = note.lines.iter().map(|line| self.text(line, &inner)).collect();
                        let action = note.action.as_ref().map(|link| json!({ "text": self.text(&link.text, &inner), "url": self.text(&link.url, &inner) }));
                        entry["subject"] = json!(subject);
                        entry["lines"] = json!(lines);
                        if let Some(action) = &action {
                            entry["action"] = action.clone();
                        }
                        // To the address the recipient is reached at, as Laravel's `routeNotificationForMail`
                        // finds it (with none, no mail is sent), each line as `MailMessage::line` keeps it, and
                        // the whole email as Laravel writes it, dated on the run's clock.
                        let lines: Vec<String> = lines.iter().map(|line| kept_line(line)).collect();
                        let button = note.action.as_ref().map(|link| (self.text(&link.text, &inner), self.text(&link.url, &inner)));
                        let from = Sender { name: MAIL_FROM.0, url: MAIL_FROM.1, year: civil(self.now.div_euclid(86_400)).0 as i32 };
                        let said = MailLines { intro: &lines, action: button.as_ref().map(|(text, url)| (text.as_str(), url.as_str())), outro: &[] };
                        let (text, html) = (letter_text(&from, &said), letter_html(&from, &said));
                        mail = self.address_of(&recipient).map(|to| json!({ "to": [to], "subject": subject, "lines": lines, "action": action, "text": text, "html": html }));
                    }
                    let mut kept = None;
                    if note.via.iter().any(|via| via == "database") {
                        let mut data = Map::new();
                        for set in &note.data {
                            let value = self.eval(&set.value, &inner, at)?;
                            data.insert(set.field.clone(), plain(&value));
                        }
                        if let Some(notice) = &note.notice {
                            data.insert("notice".into(), self.notice(note, notice, &inner));
                        }
                        entry["data"] = Value::Object(data.clone());
                        kept = self.kept_row(note, &recipient, data);
                    }
                    names.push(self.name_of(&recipient));
                    let told = Told { entry, mail, kept };
                    // A message waits for the writes to be kept, so that nothing is said about what is then undone.
                    let waits = if note.queued { self.tx > 0 } else { frame.held };
                    if waits {
                        self.held.push(Held::Told(told, key.clone()));
                    } else {
                        self.tell(told, &key, "sent");
                    }
                }
                let waits = if note.queued { self.tx > 0 } else { frame.held };
                done(self, format!("{} for {}{}", note.name, names.join(", "), if waits { ", once the writes are kept" } else { "" }));
            }
            Does::Return { value } => {
                let value = self.eval(value, vars, at)?;
                self.say(at, "returned", json!({ "step": line, "result": format!("gives back {}", self.show(&value)) }));
                return Ok(Flow::Return(value));
            }
            Does::Stop => {
                self.say(at, "stopped", json!({ "step": line, "result": "stops here" }));
                return Ok(Flow::Stop);
            }
            Does::Fail { message, status } => {
                let message = as_text(&self.eval(message, vars, at)?);
                self.say(at, "refused", json!({ "step": line, "result": message, "status": status }));
                return Err(Failure { status: *status, message, why: Why::Refused });
            }
        }
        Ok(Flow::Next)
    }

    // ---------------------------------------------------------- jobs

    /// Run a job now. `how` says where: in place, or on a queue worker.
    pub fn job(&mut self, name: &str, args: Vec<V>, pre: &str, how: &str) -> Res<V> {
        let app = self.app;
        let Some(job) = app.job(name) else { return Err(Failure::broken(format!("there is no job `{name}`"))) };
        let key = format!("{pre}{name}");
        let given: Vec<String> = args.iter().map(|arg| self.show(arg)).collect();
        self.started.push(json!({ "job": name, "args": args.iter().map(plain).collect::<Vec<_>>(), "queued": how != "in place" }));
        let out = self.frame_as("job", name, &job.steps, &job.params, args, job.transaction, pre, how);
        let mut entry = json!({ "job": name, "how": how, "given": given, "at": key, "state": "done" });
        if let Err(failure) = &out {
            entry["state"] = json!("failed");
            entry["message"] = json!(failure.message);
            if how != "in place" && job.retries > 0 {
                entry["retries"] = json!(job.retries);
            }
        }
        self.jobs.push(entry);
        out
    }

    /// Hand a job to the queue. On the `sync` queue it runs there and then,
    /// and what it fails with comes back to whoever handed it over.
    pub fn enqueue(&mut self, job: &str, args: Vec<V>, pre: &str) -> Res<()> {
        self.hand_over(Queued { job: job.to_string(), args, pre: pre.to_string(), delay: None })
    }

    /// Give a job to the queue. A queue that runs what it is given at once
    /// (Laravel's `sync`, as the conformance hosts run) runs it there and
    /// then, and throws what the job throws to whoever handed it over, as
    /// Laravel's sync queue throws it again once it has failed the job.
    fn hand_over(&mut self, queued: Queued) -> Res<()> {
        if self.sync_queue {
            return self.run_queued(queued);
        }
        self.queue.push_back(queued);
        Ok(())
    }

    /// Run what was handed to the queue, in the order it was handed over.
    /// A job that fails there fails by itself: whoever started it has moved on.
    pub fn drain(&mut self) {
        let mut ran = 0;
        while let Some(queued) = self.queue.pop_front() {
            ran += 1;
            if ran > MAX_QUEUED {
                let key = format!("{}{}", queued.pre, queued.job);
                self.jobs.push(json!({ "job": queued.job, "state": "left", "message": format!("More than {MAX_QUEUED} jobs were queued; the rest are not played."), "at": key }));
                self.queue.clear();
                break;
            }
            let _ = self.run_queued(queued);
        }
    }

    /// Run a job a queue worker took. A record it is given that is gone
    /// fails it, as Laravel's queue fails it, without throwing.
    fn run_queued(&mut self, queued: Queued) -> Res<()> {
        let key = format!("{}{}", queued.pre, queued.job);
        // A queued job is given its records by id, and looks them up again when it starts.
        let gone = queued.args.iter().find(|arg| matches!(arg, V::Rec(model, id) if self.world.get(model, *id).is_none())).cloned();
        if let Some(gone) = gone {
            let message = format!("{} is gone by the time the job starts, so it fails before its first step", show(&gone));
            self.say(&key, "failed", json!({ "kind": "job", "step": queued.job, "result": message }));
            self.jobs.push(json!({ "job": queued.job, "how": "on a queue worker", "state": "failed", "message": message, "at": key }));
            return Ok(());
        }
        let how = match queued.delay {
            Some(seconds) => format!("on a queue worker, {seconds} s later"),
            None => "on a queue worker".to_string(),
        };
        self.job(&queued.job, queued.args, &queued.pre, &how).map(drop)
    }
}
