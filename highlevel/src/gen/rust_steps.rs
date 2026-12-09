//! Steps as Rust: the body of an action, and of a job's `handle`, in the
//! app's `logic` module (`src/logic/`), as the Go emitter writes them in its
//! `logic` package.
//!
//! Every step becomes the statement a Rust developer writes by hand on
//! laravel-rust: a query is the model's `query()` with its `filter`s, an
//! update is the record's `update()` with a setter a field, `each` is a `for`
//! over the records, and what can fail ends with `?`. A value is held as the
//! models hold it. Where PHP's rules for a value are not Rust's (what is
//! equal, what counts as true, how a number reads in a text), a bridge of
//! `crate::highlevel::steps` reads it as PHP does, so the app answers alike
//! in every language. Expressions are printed as rustfmt prints them
//! (`rust_expr`).
//!
//! An action takes a record it changes as `&mut`, the other values as its
//! own; it gives back what it gives as its own. Its writes share one
//! transaction where the entry asks for one (`db::transaction`), and jobs
//! and notifications are announced once it is kept (`db::after_commit`).

use super::go::HEADER;
use super::go_steps::{ends, job_type, mentions, notification_type, result_of};
use super::php::term;
use super::rust_api::{comment, field_name, lit, uses};
use super::rust_expr::{assigned, opening, statement, R};
use super::GenFile;
use crate::app::{AppManifest, FieldInfo, ServiceInfo, TypeInfo};
use crate::logic::{Arg, Call, Cond, Does, Part, Set, Sort, Step};
use crate::names::snake;
use serde_json::Value as Json;
use std::collections::{BTreeMap, BTreeSet};

const USER: &str = "User";

// ---------------------------------------------------------------- types

/// A value's Rust type, as the models and the native functions hold it.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Ty {
    Text,
    MaybeText,
    Int,
    MaybeInt,
    /// A record's id, or a column that holds one: `u64`.
    Key,
    MaybeKey,
    Float,
    Bool,
    MaybeBool,
    Decimal,
    Money,
    Moment,
    Day,
    Tags,
    Pairs,
    Record(String),
    MaybeRecord(String),
    Records(String),
    List(Box<Ty>),
    /// A number written out, whole or not: Rust gives it the type of where it goes.
    Number(bool),
    Nothing,
    Any,
}

impl Ty {
    /// The type of a parameter or of what a function gives back.
    pub fn of(info: &TypeInfo) -> Ty {
        if info.list {
            let item = Ty::of(&TypeInfo { list: false, optional: false, ..info.clone() });
            return match item {
                Ty::Record(model) => Ty::Records(model),
                other => Ty::List(Box::new(other)),
            };
        }
        let maybe = info.optional;
        match info.kind.as_str() {
            "integer" if maybe => Ty::MaybeInt,
            "integer" => Ty::Int,
            "boolean" if maybe => Ty::MaybeBool,
            "boolean" => Ty::Bool,
            "text" | "longtext" | "email" if maybe => Ty::MaybeText,
            "text" | "longtext" | "email" => Ty::Text,
            "decimal" => Ty::Decimal,
            "money" => Ty::Money,
            "date" => Ty::Day,
            "datetime" => Ty::Moment,
            "any" => Ty::Any,
            model if maybe => Ty::MaybeRecord(model.to_string()),
            model => Ty::Record(model.to_string()),
        }
    }

    /// The type a stored field is read as, as the model's struct holds it.
    fn field(f: &FieldInfo) -> Ty {
        let maybe = f.optional;
        match f.kind.as_str() {
            "integer" if maybe => Ty::MaybeInt,
            "integer" => Ty::Int,
            "belongs_to" if maybe => Ty::MaybeKey,
            "belongs_to" => Ty::Key,
            "boolean" if maybe => Ty::MaybeBool,
            "boolean" => Ty::Bool,
            "decimal" => Ty::Decimal,
            "money" => Ty::Money,
            "date" => Ty::Day,
            "datetime" => Ty::Moment,
            "tags" => Ty::Tags,
            "keyvalue" => Ty::Pairs,
            "file" | "image" => Ty::MaybeText,
            _ if maybe => Ty::MaybeText,
            _ => Ty::Text,
        }
    }

    pub fn rust(&self) -> String {
        match self {
            Ty::Text => "String".into(),
            Ty::MaybeText => "Option<String>".into(),
            Ty::Int | Ty::Number(true) => "i64".into(),
            Ty::MaybeInt => "Option<i64>".into(),
            Ty::Key => "u64".into(),
            Ty::MaybeKey => "Option<u64>".into(),
            Ty::Float | Ty::Number(false) => "f64".into(),
            Ty::Bool => "bool".into(),
            Ty::MaybeBool => "Option<bool>".into(),
            Ty::Decimal => "Decimal".into(),
            Ty::Money => "Money".into(),
            Ty::Moment => "Moment".into(),
            Ty::Day => "Day".into(),
            Ty::Tags => "Tags".into(),
            Ty::Pairs => "Pairs".into(),
            Ty::Record(model) => model.clone(),
            Ty::MaybeRecord(model) => format!("Option<{model}>"),
            Ty::Records(model) => format!("Vec<{model}>"),
            Ty::List(item) => format!("Vec<{}>", item.rust()),
            Ty::Nothing | Ty::Any => "Value".into(),
        }
    }

    /// A native function's parameter: borrowed where it is not a number.
    fn borrowed(&self) -> String {
        match self {
            Ty::Text => "&str".into(),
            Ty::MaybeText => "Option<&str>".into(),
            Ty::Decimal | Ty::Money | Ty::Tags | Ty::Pairs | Ty::Record(_) | Ty::Nothing | Ty::Any => format!("&{}", self.rust()),
            Ty::MaybeRecord(model) => format!("Option<&{model}>"),
            Ty::Records(model) => format!("&[{model}]"),
            Ty::List(item) => format!("&[{}]", item.rust()),
            _ => self.rust(),
        }
    }

    /// An action's parameter: a record it may change is lent to it.
    fn lent(&self) -> String {
        match self {
            Ty::Record(model) => format!("&mut {model}"),
            Ty::MaybeRecord(model) => format!("Option<&mut {model}>"),
            Ty::Records(model) => format!("&[{model}]"),
            _ => self.rust(),
        }
    }

    /// Whether a copy of it is made where it is read.
    fn copied(&self) -> bool {
        matches!(
            self,
            Ty::Int | Ty::MaybeInt | Ty::Key | Ty::MaybeKey | Ty::Float | Ty::Bool | Ty::MaybeBool | Ty::Moment | Ty::Day | Ty::Number(_)
        )
    }

    /// Nothing of the type, as Rust writes it; none for a record.
    fn zero(&self) -> Option<String> {
        Some(match self {
            Ty::Text => "String::new()".into(),
            Ty::Int | Ty::Key | Ty::Number(true) => "0".into(),
            Ty::Float | Ty::Number(false) => "0.0".into(),
            Ty::Bool => "false".into(),
            Ty::Decimal | Ty::Money | Ty::Moment | Ty::Day | Ty::Tags | Ty::Pairs => format!("{}::default()", self.rust()),
            Ty::Records(_) | Ty::List(_) => "Vec::new()".into(),
            Ty::Nothing | Ty::Any => "Value::Null".into(),
            Ty::Record(_) => return None,
            _ => "None".into(),
        })
    }

    fn numeric(&self) -> bool {
        matches!(self, Ty::Int | Ty::Float | Ty::Number(_))
    }

    fn whole(&self) -> bool {
        matches!(self, Ty::Int | Ty::Number(true))
    }

    fn record(&self) -> Option<&str> {
        match self {
            Ty::Record(model) | Ty::MaybeRecord(model) => Some(model),
            _ => None,
        }
    }
}

/// How an expression holds its value, which says how it is passed on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Hold {
    /// Made where it is read: a call, a literal number.
    Made,
    /// A variable of the function's own, which it may give away when it ends.
    Local,
    /// A field, or what another holds: cloned to be given away.
    Place,
    /// A reference already: a record lent to the action, a text written out.
    Lent,
}

/// A value, its type and how it is held.
#[derive(Clone, Debug)]
pub(super) struct Expr {
    r: R,
    ty: Ty,
    hold: Hold,
}

impl Expr {
    fn new(r: R, ty: Ty, hold: Hold) -> Expr {
        Expr { r, ty, hold }
    }

    fn made(r: R, ty: Ty) -> Expr {
        Expr::new(r, ty, Hold::Made)
    }

    fn nothing() -> Expr {
        Expr::made(R::atom("Value::Null"), Ty::Nothing)
    }

    /// A text written out.
    fn word(&self) -> Option<String> {
        match (&self.r, &self.ty, self.hold) {
            (R::Atom(text), Ty::Text, Hold::Lent) if text.starts_with('"') => serde_json::from_str::<String>(text).ok(),
            _ => None,
        }
    }

    /// A text written out that PHP never reads as a number.
    fn is_word(&self) -> bool {
        self.word().is_some_and(|text| text.trim().parse::<f64>().is_err())
    }

    /// Where a bridge reads it: `&x`, or `x` where it is a reference already.
    fn by_ref(&self) -> R {
        match self.hold {
            Hold::Lent => self.r.clone(),
            _ => R::borrow(self.r.clone()),
        }
    }

    /// Lent to a bridge function, whose numbers are `impl Plain`: a number
    /// written in the steps says its type, which Rust would otherwise take
    /// for an `i32`, which is not one.
    fn bridged(&self) -> R {
        match (&self.ty, &self.r) {
            (Ty::Number(whole), R::Atom(text)) if text.parse::<f64>().is_ok() => {
                R::borrow(R::atom(format!("{text}_{}", if *whole { "i64" } else { "f64" })))
            }
            _ => self.by_ref(),
        }
    }

    /// As a value of its own: cloned where another holds it.
    fn owned(&self) -> R {
        match self.hold {
            Hold::Made => self.r.clone(),
            _ if self.ty.copied() => self.r.clone(),
            Hold::Lent if self.word().is_some() => self.r.clone().method("to_string", vec![]),
            _ => self.r.clone().method("clone", vec![]),
        }
    }

    /// Given back as the function ends: a variable of its own is given away.
    fn given(&self) -> R {
        match self.hold {
            Hold::Local => self.r.clone(),
            _ => self.owned(),
        }
    }
}

/// How a value is put where a type is asked for.
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    /// Into a column: a decimal at the column's places.
    Store,
    /// To a function: as PHP passes it, a decimal as the text it is.
    Pass,
}

// ---------------------------------------------------------------- names

/// Names the code Highlevel writes uses for itself, or that Rust has
/// already: a step's name that is one of them is given another.
const RESERVED: &[&str] = &[
    "as", "abstract", "become", "do", "final", "macro", "override", "priv", "typeof", "unsized", "virtual", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in",
    "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "gen", "try", "yield", "box", "db", "col", "fail", "log", "native", "laravel", "logic", "result",
    "error", "value", "num", "truthy", "blank", "text_of", "same", "compare", "count", "items", "text_or_nothing", "as_fixed", "stored",
    "upper", "lower", "title", "slug", "trim", "length", "limit", "replace", "uuid", "random", "divide", "round", "number_format", "now",
    "today", "add_days", "diff_days", "format_date", "related", "find_or_fail", "count_of", "sum_at", "sum_whole", "average",
    "without_items", "with_items", "current_user", "integer", "key", "text", "day_from", "moment_from",
];

/// Whether a name is one the code Highlevel writes uses for itself.
pub(super) fn is_reserved(name: &str) -> bool {
    RESERVED.contains(&name)
}

/// A Rust name for a step's name: `unit_price`.
fn local(name: &str) -> String {
    let name = snake(name);
    if RESERVED.contains(&name.as_str()) {
        format!("{name}_value")
    } else {
        name
    }
}

/// The function an action is written as: `pay_order`.
pub(super) fn action_fn(name: &str) -> String {
    snake(name)
}

/// The names steps change: the records they update, and the lists those
/// are gone through in.
fn changed(steps: &[Step], out: &mut BTreeSet<String>) {
    for step in steps {
        match &step.does {
            Does::Update { record, .. } => {
                out.insert(record.split('.').next().unwrap_or_default().to_string());
            }
            Does::If { then, otherwise, .. } => {
                changed(then, out);
                changed(otherwise, out);
            }
            Does::Each { list, item, steps: inner } => {
                changed(inner, out);
                if let Arg::Ref(path) = list {
                    if out.contains(item) && !path.contains('.') {
                        out.insert(path.clone());
                    }
                }
            }
            _ => {}
        }
    }
}

/// The names steps hand whole to another action: a record lent to it to
/// change, so its binding must be one that can be. Each says whether some
/// action takes it as a record that may be missing, which is lent as the
/// binding itself; one taken where a record must be is lent as the record
/// found in it. A list whose items are lent is gone through as one that can
/// be changed too.
fn lent(app: &AppManifest, steps: &[Step], out: &mut BTreeMap<String, bool>) {
    fn call(app: &AppManifest, c: &Call, out: &mut BTreeMap<String, bool>) {
        if let Some(action) = app.action(&c.function).filter(|_| c.kind == "action") {
            for (arg, param) in c.args.iter().zip(&action.params) {
                if let Arg::Ref(path) = arg {
                    if !path.contains('.') {
                        let maybe = matches!(Ty::of(&param.ty()), Ty::MaybeRecord(_));
                        *out.entry(path.clone()).or_default() |= maybe;
                    }
                }
            }
        }
        c.args.iter().for_each(|a| nested(app, a, out));
    }
    fn nested(app: &AppManifest, arg: &Arg, out: &mut BTreeMap<String, bool>) {
        match arg {
            Arg::Call(c) => call(app, c, out),
            _ => arg.inner().into_iter().for_each(|a| nested(app, a, out)),
        }
    }
    for step in steps {
        if let Does::Call { call: c, .. } = &step.does {
            call(app, c, out);
        }
        step.args().into_iter().for_each(|a| nested(app, a, out));
        for (_, inner) in step.blocks() {
            lent(app, inner, out);
        }
        if let Does::Each { list: Arg::Ref(path), item, .. } = &step.does {
            if out.contains_key(item) && !path.contains('.') {
                out.entry(path.clone()).or_default();
            }
        }
    }
}

/// Whether steps ask who the user is.
pub(super) fn asks_user(steps: &[Step]) -> bool {
    fn arg(a: &Arg) -> bool {
        match a {
            Arg::Call(call) => call.function == "auth.user" || call.args.iter().any(arg),
            _ => false,
        }
    }
    steps.iter().any(|step| {
        step.when.as_ref().is_some_and(arg)
            || match &step.does {
                Does::Call { call, .. } => call.function == "auth.user" || call.args.iter().any(arg),
                Does::If { cond, then, otherwise } => arg(cond) || asks_user(then) || asks_user(otherwise),
                Does::Each { list, steps, .. } => arg(list) || asks_user(steps),
                Does::Find { id, .. } => arg(id),
                Does::First { conds, .. } | Does::Query { conds, .. } | Does::Count { conds, .. } | Does::Aggregate { conds, .. } => {
                    conds.iter().any(|c| c.args.iter().any(arg))
                }
                Does::Create { set, .. } | Does::Update { set, .. } => set.iter().any(|s| arg(&s.value)),
                Does::Dispatch { args, .. } => args.iter().any(arg),
                Does::Notify { to, args, .. } => arg(to) || args.iter().any(arg),
                Does::Return { value } => arg(value),
                Does::Fail { message, .. } => arg(message),
                Does::Delete { .. } | Does::Stop => false,
            }
    })
}

/// A text in a format string: its braces doubled.
fn escaped(text: &str) -> String {
    text.replace('{', "{{").replace('}', "}}")
}

/// A number written out where a float goes: `10000.0`.
fn float_literal(text: &str) -> String {
    if text.contains(['.', 'e', 'E']) {
        text.to_string()
    } else {
        format!("{text}.0")
    }
}

// ---------------------------------------------------------------- the writer

#[derive(Clone, Default)]
struct Scope {
    /// The names steps use, with their Rust expressions, types and holds.
    names: Vec<(String, R, Ty, Hold)>,
    /// The relations read in this block, by the path that reads them.
    loaded: Vec<(String, String, Ty)>,
    /// The Rust names declared in this block.
    taken: BTreeSet<String>,
}

/// How a step's result is named.
#[derive(Clone)]
enum Bind {
    /// `let name = …`, declared here.
    Declare,
    /// `name = …`, declared before the `if` its step runs under.
    Assign(String, Ty),
}

pub(super) struct Writer<'a> {
    app: &'a AppManifest,
    /// The entry being written, by whose name the glossary explains a step.
    own: &'a str,
    scopes: Vec<Scope>,
    /// What the code uses, by where it comes from: `crate::highlevel` and
    /// the rest, each with its names.
    pub uses: Vec<(String, BTreeSet<String>)>,
    /// What the function gives back.
    returns: Option<Ty>,
    /// The names its steps change: declared `mut`.
    changed: BTreeSet<String>,
    /// The records its steps hand whole to another action, and whether one
    /// takes it as one that may be missing: declared `mut`.
    lent: BTreeMap<String, bool>,
    /// The depth of the block being written.
    depth: usize,
    /// Lines that come before the statement being written: the relations it reads.
    before: String,
}

impl<'a> Writer<'a> {
    pub fn new(app: &'a AppManifest, own: &'a str, returns: Option<Ty>, steps: &[Step], depth: usize) -> Writer<'a> {
        let mut names = BTreeSet::new();
        changed(steps, &mut names);
        let mut handed = BTreeMap::new();
        lent(app, steps, &mut handed);
        Writer { app, own, scopes: vec![Scope::default()], uses: Vec::new(), returns, changed: names, lent: handed, depth, before: String::new() }
    }

    fn indent(&self) -> usize {
        self.depth * 4
    }

    /// A name used from a path: `use path::name;`.
    pub fn uses(&mut self, path: &str, name: &str) {
        match self.uses.iter_mut().find(|(p, _)| p == path) {
            Some((_, names)) => {
                names.insert(name.to_string());
            }
            None => self.uses.push((path.to_string(), BTreeSet::from([name.to_string()]))),
        }
    }

    /// A bridge of the steps: `crate::highlevel::steps::name`.
    fn step(&mut self, name: &str) -> String {
        self.uses("crate::highlevel::steps", name);
        name.to_string()
    }

    /// A part of the kit: `crate::highlevel::name`.
    fn kit(&mut self, name: &str) -> String {
        self.uses("crate::highlevel", name);
        name.to_string()
    }

    fn model(&mut self, model: &str) -> String {
        self.uses("crate::models", model);
        model.to_string()
    }

    /// Import what a type names.
    pub fn types(&mut self, ty: &Ty) {
        match ty {
            Ty::Decimal | Ty::Money | Ty::Moment | Ty::Day | Ty::Tags | Ty::Pairs => {
                let name = ty.rust();
                self.kit(&name);
            }
            Ty::Record(model) | Ty::MaybeRecord(model) | Ty::Records(model) => {
                self.model(model);
            }
            Ty::List(item) => self.types(item),
            Ty::Nothing | Ty::Any => self.uses("serde_json", "Value"),
            _ => {}
        }
    }

    /// A name the steps read, held by the Rust code given: a parameter, or a
    /// field of the job.
    pub fn bind(&mut self, name: &str, r: R, ty: Ty, hold: Hold) {
        let scope = self.scopes.last_mut().expect("a scope");
        if let R::Atom(text) = &r {
            scope.taken.insert(text.clone());
        }
        scope.names.push((name.to_string(), r, ty, hold));
    }

    /// A parameter of the function: its Rust name.
    pub fn param(&mut self, name: &str, ty: Ty, hold: Hold) -> String {
        let rust = self.fresh(name);
        self.types(&ty);
        self.bind(name, R::atom(&rust), ty, hold);
        rust
    }

    fn lookup(&self, name: &str) -> Option<Expr> {
        self.scopes
            .iter()
            .rev()
            .flat_map(|s| s.names.iter().rev())
            .find(|(n, ..)| n == name)
            .map(|(_, r, ty, hold)| Expr::new(r.clone(), ty.clone(), *hold))
    }

    fn loaded(&self, path: &str) -> Option<(String, Ty)> {
        self.scopes.iter().rev().flat_map(|s| s.loaded.iter()).find(|(p, ..)| p == path).map(|(_, rust, ty)| (rust.clone(), ty.clone()))
    }

    /// A Rust name no other in reach has.
    fn fresh(&mut self, base: &str) -> String {
        let base = local(base);
        let taken = |name: &str, scopes: &[Scope]| scopes.iter().any(|s| s.taken.contains(name));
        let mut name = base.clone();
        let mut n = 2;
        while taken(&name, &self.scopes) {
            name = format!("{base}{n}");
            n += 1;
        }
        self.scopes.last_mut().expect("a scope").taken.insert(name.clone());
        name
    }

    fn open(&mut self) {
        self.scopes.push(Scope::default());
        self.depth += 1;
    }

    fn close(&mut self) {
        self.scopes.pop();
        self.depth -= 1;
    }

    /// A model's query, on its connection.
    fn query_of(&mut self, model: &str) -> R {
        let model_type = self.model(model);
        let query = R::call(format!("{model_type}::query"), vec![]);
        match self.app.connection_of(model) {
            Some(connection) => {
                let on = self.kit("on");
                R::call(on, vec![query, R::text(connection)])
            }
            None => query,
        }
    }

    // ------------------------------------------------------------ lines

    fn line(&self, text: &str) -> String {
        format!("{}{text}\n", " ".repeat(self.indent()))
    }

    /// `let name = value;`.
    fn declare(&self, name: &str, mutable: bool, ty: Option<&str>, value: &R) -> String {
        let ty = ty.map(|t| format!(": {t}")).unwrap_or_default();
        let head = format!("let {}{name}{ty} =", if mutable { "mut " } else { "" });
        assigned(&head, value, ";", self.indent())
    }

    fn stmt(&self, value: &R) -> String {
        statement(value, ";", self.indent())
    }

    /// Ending with an error made here.
    fn end_with(&mut self, error: R, tail: bool) -> String {
        let err = R::call("Err", vec![error]);
        if tail {
            statement(&err, "", self.indent())
        } else {
            statement(&R::Prefix("return ", Box::new(err)), ";", self.indent())
        }
    }

    /// Ending well, with what the work gives back.
    fn give(&mut self, value: Option<R>, tail: bool) -> String {
        let value = match (value, &self.returns) {
            (Some(value), _) => value,
            (None, None) => R::atom("()"),
            (None, Some(ty)) => match ty.zero() {
                Some(zero) => R::atom(zero),
                None => {
                    // A record that is not there cannot be given back: the work fails as PHP's would.
                    let fail = self.kit("fail");
                    return self.end_with(R::call(fail, vec![R::atom("500"), R::text("Server Error")]), tail);
                }
            },
        };
        // `Ok(found.ok_or_else(..)?)` is the result itself.
        let ok = match value {
            R::Try(result) if matches!(result.as_ref(), R::Method(_, name, _) if name == "ok_or_else") => *result,
            value => R::call("Ok", vec![value]),
        };
        if tail {
            statement(&ok, "", self.indent())
        } else {
            statement(&R::Prefix("return ", Box::new(ok)), ";", self.indent())
        }
    }

    // ------------------------------------------------------------ values

    pub fn expr(&mut self, arg: &Arg) -> Expr {
        match arg {
            Arg::Value(value) => self.literal(value),
            Arg::Ref(path) => self.reference(path),
            Arg::Text(parts) => self.text(parts),
            Arg::Call(call) => self.call_value(call),
            // Each value as a column is given it, in the order written.
            Arg::Map(map) => {
                let keys = map.iter().map(|(key, _)| R::text(key)).collect();
                let values = map.iter().map(|(_, value)| self.expr(value)).collect::<Vec<_>>().iter().map(|e| self.stored_value(e)).collect();
                let object = self.step("object");
                Expr::made(R::call(object, vec![R::borrow(R::Array(keys)), R::Array(values)]), Ty::Any)
            }
            Arg::List(items) => {
                let values = items.iter().map(|item| self.expr(item)).collect::<Vec<_>>().iter().map(|e| self.stored_value(e)).collect();
                let list = self.step("list");
                Expr::made(R::call(list, vec![R::Array(values)]), Ty::Any)
            }
        }
    }

    /// `null` written in the steps, `Value::Null`, with `Value` brought in.
    fn nothing(&mut self) -> Expr {
        self.uses("serde_json", "Value");
        Expr::nothing()
    }

    fn literal(&mut self, value: &Json) -> Expr {
        match value {
            Json::Null => self.nothing(),
            Json::Bool(b) => Expr::made(R::atom(b.to_string()), Ty::Bool),
            Json::String(s) => Expr::new(R::text(s), Ty::Text, Hold::Lent),
            Json::Number(n) => Expr::made(R::atom(n.to_string()), Ty::Number(n.is_i64() || n.is_u64())),
            Json::Array(_) | Json::Object(_) => {
                self.uses("serde_json", "json");
                Expr::made(R::Macro("json".into(), vec![R::atom(value.to_string())]), Ty::Any)
            }
        }
    }

    /// A reference: a name, then each field read from it. A relation is read
    /// once a block, before the statement that reads it.
    pub fn reference(&mut self, path: &str) -> Expr {
        let mut parts = path.split('.');
        let head = parts.next().unwrap_or_default();
        let Some(mut value) = self.lookup(head) else { return Expr::nothing() };
        let mut reached = head.to_string();
        for part in parts {
            reached = format!("{reached}.{part}");
            value = self.field_of(value, part, &reached);
        }
        value
    }

    /// A field read from a record. From a record that may not be there it is
    /// nothing, as PHP reads `$order?->customer`.
    fn field_of(&mut self, base: Expr, part: &str, path: &str) -> Expr {
        let (model, maybe) = match &base.ty {
            Ty::Record(model) => (model.clone(), false),
            Ty::MaybeRecord(model) => (model.clone(), true),
            // What a value from outside holds, read by name.
            Ty::Any => {
                let get = self.step("get");
                return Expr::made(R::call(get, vec![base.by_ref(), R::text(part)]), Ty::Any);
            }
            _ => return Expr::nothing(),
        };
        if let Some((rust, ty)) = self.loaded(path) {
            return Expr::new(R::atom(rust), ty, Hold::Local);
        }
        let read = |w: &mut Self, field: &str, ty: Ty| -> Expr {
            if maybe {
                // What a record that is not there holds is nothing.
                let plain = w.step("stored");
                let closure = R::Closure("|m|".into(), Box::new(R::call(plain, vec![R::atom(format!("&m.{field}"))])));
                let read = base.r.clone().method("as_ref", vec![]).method("map", vec![closure]).method("unwrap_or_default", vec![]);
                Expr::made(read, Ty::Any)
            } else {
                Expr::new(base.r.clone().field(field), ty, Hold::Place)
            }
        };
        if model == USER {
            return match part {
                "id" => read(self, "id", Ty::Key),
                "name" => read(self, "name", Ty::Text),
                "email" => read(self, "email", Ty::Text),
                // The kit's user has a role when a policy asks for one.
                "role" if self.app.uses_roles() => read(self, "role", Ty::MaybeText),
                _ => Expr::nothing(),
            };
        }
        let app = self.app;
        let Some(field) = app.entity(&model).and_then(|e| e.field(part)) else {
            return match part {
                "id" => read(self, "id", Ty::Key),
                "created_at" => read(self, "created_at", Ty::Moment),
                "updated_at" => read(self, "updated_at", Ty::Moment),
                _ => Expr::nothing(),
            };
        };
        let target = field.target.clone().unwrap_or_default();
        match field.kind.as_str() {
            "belongs_to" => {
                let column = field_name(field.column.as_deref().unwrap_or_default());
                let key = if maybe {
                    let closure = R::Closure("|m|".into(), Box::new(R::atom(format!("m.{column}"))));
                    let mapped = base.r.clone().method("as_ref", vec![]).method("and_then", vec![closure]);
                    if field.optional {
                        mapped
                    } else {
                        let closure = R::Closure("|m|".into(), Box::new(R::atom(format!("m.{column}"))));
                        base.r.clone().method("as_ref", vec![]).method("map", vec![closure])
                    }
                } else {
                    base.r.clone().field(column)
                };
                let query = self.query_of(&target);
                let related = self.step("related");
                let name = self.fresh(part);
                let load = R::call(related, vec![query, key]).awaited();
                self.before.push_str(&self.declare(&name, false, None, &load));
                let ty = Ty::MaybeRecord(target);
                self.scopes.last_mut().expect("a scope").loaded.push((path.to_string(), name.clone(), ty.clone()));
                Expr::new(R::atom(name), ty, Hold::Local)
            }
            "has_many" => {
                let column = self.back_key(&model, &target);
                let id = if maybe {
                    let closure = R::Closure("|m|".into(), Box::new(R::atom("m.id")));
                    base.r.clone().method("as_ref", vec![]).method("map", vec![closure])
                } else {
                    base.r.clone().field("id")
                };
                let query = self.query_of(&target);
                self.uses("laravel::db", "col");
                let query = query
                    .method("filter", vec![R::call("col", vec![R::text(&column)]).method("eq", vec![id])])
                    .method("order_by", vec![R::call("col", vec![R::text("id")]).method("asc", vec![])])
                    .method("get", vec![])
                    .awaited();
                let name = self.fresh(part);
                self.before.push_str(&self.declare(&name, false, Some(&format!("Vec<{target}>")), &query));
                let ty = Ty::Records(target);
                self.scopes.last_mut().expect("a scope").loaded.push((path.to_string(), name.clone(), ty.clone()));
                Expr::new(R::atom(name), ty, Hold::Local)
            }
            _ => {
                let ty = Ty::field(field);
                read(self, &field_name(field.column.as_deref().unwrap_or(part)), ty)
            }
        }
    }

    /// The column of a model's children that holds its id, as PHP's `hasMany` reads it.
    fn back_key(&self, model: &str, child: &str) -> String {
        self.app
            .entity(child)
            .and_then(|c| c.fields.iter().find(|f| f.kind == "belongs_to" && f.target.as_deref() == Some(model)))
            .and_then(|f| f.column.clone())
            .unwrap_or_else(|| format!("{}_id", snake(model)))
    }

    /// A text put together from its pieces: written out, a value of its own,
    /// or `format!`.
    fn joined(&mut self, pieces: Vec<Result<String, Expr>>) -> Expr {
        let mut format = String::new();
        let mut args = Vec::new();
        for piece in &pieces {
            match piece {
                Ok(text) => format.push_str(&escaped(text)),
                Err(value) => {
                    format.push_str("{}");
                    args.push(match value.ty {
                        Ty::Text | Ty::Int | Ty::Key | Ty::Number(true) => value.r.clone(),
                        _ => {
                            let text_of = self.step("text_of");
                            R::call(text_of, vec![value.by_ref()])
                        }
                    });
                }
            }
        }
        match pieces.as_slice() {
            [] => Expr::new(R::text(""), Ty::Text, Hold::Lent),
            [Err(value)] => match value.ty {
                Ty::Text => value.clone(),
                _ => Expr::made(args.remove(0), Ty::Text),
            },
            _ if args.is_empty() => {
                let text: String = pieces.into_iter().filter_map(Result::ok).collect();
                Expr::new(R::text(&text), Ty::Text, Hold::Lent)
            }
            _ => {
                let mut items = vec![R::text(&format)];
                items.extend(args);
                // The format is written as it reads: `{` and `}` doubled.
                if let R::Atom(text) = &mut items[0] {
                    *text = format!("{format:?}");
                }
                Expr::made(R::Macro("format".into(), items), Ty::Text)
            }
        }
    }

    /// A text put together from its parts.
    pub fn text(&mut self, parts: &[Part]) -> Expr {
        let pieces = parts
            .iter()
            .map(|part| match part {
                Part::Lit(text) => Ok(text.clone()),
                Part::Ref(path) => match self.reference(path) {
                    value if value.ty == Ty::Nothing => Ok(String::new()),
                    value => Err(value),
                },
            })
            .collect();
        self.joined(pieces)
    }

    /// A value as a text of its own.
    fn text_of(&mut self, e: Expr) -> R {
        match e.ty {
            Ty::Text => e.owned(),
            _ => {
                let text_of = self.step("text_of");
                R::call(text_of, vec![e.by_ref()])
            }
        }
    }

    /// A value as a number goes into a sum.
    fn num(&mut self, e: Expr) -> R {
        match (&e.ty, &e.r) {
            (Ty::Number(_), R::Atom(text)) => R::atom(float_literal(text)),
            (Ty::Float | Ty::Number(_), _) => e.r,
            (Ty::Int | Ty::Key, _) => e.r.cast("f64"),
            (Ty::Decimal | Ty::Money, _) => e.r.method("float", vec![]),
            _ => {
                let num = self.step("num");
                R::call(num, vec![e.by_ref()]).tried()
            }
        }
    }

    fn truthy(&mut self, e: Expr) -> R {
        match e.ty {
            Ty::Bool => e.r,
            _ => {
                let truthy = self.step("truthy");
                R::call(truthy, vec![e.by_ref()])
            }
        }
    }

    /// A condition, as `if` and `when` read it.
    pub fn condition(&mut self, arg: &Arg) -> R {
        let value = self.expr(arg);
        self.truthy(value)
    }

    /// A value as a column is given it, for the values' own readers.
    fn stored(&mut self, e: &Expr) -> R {
        R::borrow(self.stored_value(e))
    }

    /// A value as a column is given it, as a value of its own.
    fn stored_value(&mut self, e: &Expr) -> R {
        let stored = self.step("stored");
        R::call(stored, vec![e.bridged()])
    }

    /// A value put where a type is asked for, as a value of its own.
    fn convert(&mut self, e: Expr, target: &Ty, mode: Mode) -> R {
        if &e.ty == target {
            return e.owned();
        }
        if e.ty == Ty::Nothing {
            self.types(target);
            return match target.zero() {
                Some(zero) => R::atom(zero),
                None => R::atom("Default::default()"),
            };
        }
        match target {
            Ty::Text => self.text_of(e),
            Ty::MaybeText => match e.ty {
                Ty::Text => R::call("Some", vec![e.owned()]),
                _ => {
                    let f = self.step("text_or_nothing");
                    R::call(f, vec![e.by_ref()])
                }
            },
            Ty::Int | Ty::Key => match (&e.ty, &e.r) {
                (Ty::Number(true), _) => e.r,
                (Ty::Number(false), R::Atom(text)) => R::atom(text.parse::<f64>().map(|f| (f.trunc() as i64).to_string()).unwrap_or_else(|_| "0".into())),
                (Ty::Float | Ty::Int | Ty::Key, _) => e.r.cast(if *target == Ty::Int { "i64" } else { "u64" }),
                (Ty::Record(_), _) if *target == Ty::Key => e.r.field("id"),
                _ => {
                    let value = self.stored(&e);
                    let f = self.kit(if *target == Ty::Int { "integer" } else { "key" });
                    R::call(f, vec![value])
                }
            },
            Ty::MaybeInt | Ty::MaybeKey => match &e.ty {
                Ty::Int | Ty::Key | Ty::Number(true) => {
                    let whole = self.convert(e, if *target == Ty::MaybeInt { &Ty::Int } else { &Ty::Key }, mode);
                    R::call("Some", vec![whole])
                }
                Ty::Record(_) if *target == Ty::MaybeKey => R::call("Some", vec![e.r.field("id")]),
                Ty::MaybeRecord(_) if *target == Ty::MaybeKey => {
                    let closure = R::Closure("|m|".into(), Box::new(R::atom("m.id")));
                    e.r.method("as_ref", vec![]).method("map", vec![closure])
                }
                _ => {
                    let value = self.stored(&e);
                    let f = self.kit(if *target == Ty::MaybeInt { "integer_or_nil" } else { "key_or_nil" });
                    R::call(f, vec![value])
                }
            },
            Ty::Float => self.num(e),
            Ty::Bool => self.truthy(e),
            Ty::MaybeBool => match e.ty {
                Ty::Bool => R::call("Some", vec![e.r]),
                _ => {
                    let value = self.stored(&e);
                    let f = self.kit("boolean_or_nil");
                    R::call(f, vec![value])
                }
            },
            Ty::Decimal | Ty::Money => {
                let ty = target.rust();
                self.kit(&ty);
                match mode {
                    Mode::Store => {
                        let value = self.stored(&e);
                        R::call(format!("{ty}::of"), vec![value])
                    }
                    Mode::Pass => {
                        let f = self.step("as_fixed");
                        R::call(f, vec![e.by_ref()])
                    }
                }
            }
            Ty::Moment | Ty::Day => {
                let value = self.stored(&e);
                let f = self.kit(if *target == Ty::Moment { "moment_from" } else { "day_from" });
                R::call(f, vec![value])
            }
            Ty::Tags | Ty::Pairs => {
                let ty = target.rust();
                self.kit(&ty);
                let value = self.stored(&e);
                R::call(format!("{ty}::of"), vec![value])
            }
            Ty::Record(model) => match &e.ty {
                Ty::Record(other) if other == model => e.owned(),
                // A record that may not be there, given where one must be: when it
                // is not, the work fails as PHP's would.
                Ty::MaybeRecord(other) if other == model => {
                    let fail = self.kit("fail");
                    let failed = R::Closure("||".into(), Box::new(R::call(fail, vec![R::atom("500"), R::text("Server Error")])));
                    e.owned().method("ok_or_else", vec![failed]).tried()
                }
                _ => R::atom("Default::default()"),
            },
            Ty::MaybeRecord(model) => match &e.ty {
                Ty::Record(other) if other == model => R::call("Some", vec![e.owned()]),
                Ty::MaybeRecord(other) if other == model => e.owned(),
                _ => R::atom("None"),
            },
            Ty::Records(model) => match &e.ty {
                Ty::Records(other) if other == model => e.owned(),
                _ => R::atom("Vec::new()"),
            },
            Ty::List(item) => match (&e.ty, item.as_ref()) {
                (Ty::Tags, Ty::Text) => e.r.method("words", vec![]).method("to_vec", vec![]),
                _ => R::atom("Vec::new()"),
            },
            Ty::Any | Ty::Nothing => {
                let stored = self.step("stored");
                R::call(stored, vec![e.by_ref()])
            }
            Ty::Number(_) => e.owned(),
        }
    }

    /// A value given to a native function, borrowed where it takes it so.
    fn lend(&mut self, e: Expr, target: &Ty) -> R {
        match target {
            Ty::Text if e.ty == Ty::Text => e.by_ref(),
            Ty::MaybeText if e.ty == Ty::MaybeText => e.r.method("as_deref", vec![]),
            Ty::Record(model) | Ty::Records(model) if e.ty.record() == Some(model) || e.ty == Ty::Records(model.clone()) => e.by_ref(),
            Ty::MaybeRecord(model) => match &e.ty {
                Ty::MaybeRecord(other) if other == model => e.r.method("as_ref", vec![]),
                Ty::Record(other) if other == model => R::call("Some", vec![e.by_ref()]),
                _ => R::atom("None"),
            },
            Ty::Text | Ty::Decimal | Ty::Money | Ty::Tags | Ty::Pairs | Ty::Any | Ty::Nothing | Ty::List(_) | Ty::Records(_) | Ty::Record(_) => {
                let value = self.convert(e, target, Mode::Pass);
                R::borrow(value)
            }
            Ty::MaybeText => {
                let value = self.convert(e, target, Mode::Pass);
                value.method("as_deref", vec![])
            }
            _ => self.convert(e, target, Mode::Pass),
        }
    }

    /// A value given to an action: a record lent to it, the rest its own.
    fn pass(&mut self, e: Expr, target: &Ty) -> R {
        match target {
            Ty::Record(_) if e.ty == *target => match e.hold {
                Hold::Lent => e.r,
                Hold::Local => R::prefix("&mut ", e.r),
                _ => R::prefix("&mut ", e.r.method("clone", vec![])),
            },
            Ty::MaybeRecord(model) => match &e.ty {
                Ty::MaybeRecord(other) if other == model => e.r.method("as_mut", vec![]),
                Ty::Record(other) if other == model && e.hold == Hold::Lent => R::call("Some", vec![e.r]),
                Ty::Record(other) if other == model => R::call("Some", vec![R::prefix("&mut ", e.r)]),
                _ => R::atom("None"),
            },
            Ty::Records(_) if e.ty == *target => e.by_ref(),
            // A record that may not be there, lent where one must be: the one
            // found, or the server's failure when there is none.
            Ty::Record(model) if e.ty == Ty::MaybeRecord(model.clone()) => {
                let found = self.convert(e, target, Mode::Pass);
                R::prefix("&mut ", found)
            }
            _ => self.convert(e, target, Mode::Pass),
        }
    }

    /// A value stored in a field: a record as its id.
    fn store(&mut self, f: &FieldInfo, e: Expr) -> R {
        let ty = Ty::field(f);
        let value = if f.kind == "belongs_to" {
            match &e.ty {
                Ty::Record(_) => return self.setter_value(Expr::new(e.r.field("id"), Ty::Key, Hold::Place), &ty),
                Ty::MaybeRecord(_) => {
                    let closure = R::Closure("|m|".into(), Box::new(R::atom("m.id")));
                    Expr::made(e.r.method("as_ref", vec![]).method("map", vec![closure]), Ty::MaybeKey)
                }
                _ => e,
            }
        } else {
            e
        };
        self.setter_value(value, &ty)
    }

    /// What a setter is given: borrowed where it is a value another holds.
    fn setter_value(&mut self, e: Expr, ty: &Ty) -> R {
        if e.ty == *ty {
            return match e.hold {
                Hold::Made => e.r,
                _ if ty.copied() => e.r,
                Hold::Lent => e.r,
                _ => R::borrow(e.r),
            };
        }
        if *ty == Ty::MaybeKey && e.ty == Ty::Key {
            return e.r;
        }
        if matches!(ty, Ty::MaybeText) && e.ty == Ty::Text {
            return if e.hold == Hold::Made || e.hold == Hold::Lent { e.r } else { R::borrow(e.r) };
        }
        self.convert(e, ty, Mode::Store)
    }

    /// A value compared with a column in a `filter`: a record as its id, a
    /// value as the column holds it.
    fn compared(&mut self, f: Option<&FieldInfo>, e: Expr) -> R {
        match (f.is_some_and(|f| f.kind == "belongs_to"), &e.ty) {
            (true, Ty::Record(_)) => e.r.field("id"),
            (true, Ty::MaybeRecord(_)) => {
                let closure = R::Closure("|m|".into(), Box::new(R::atom("m.id")));
                e.r.method("as_ref", vec![]).method("map", vec![closure])
            }
            (_, Ty::Text) if e.hold == Hold::Lent => e.r,
            (_, ty) if ty.copied() => e.r,
            (_, Ty::Nothing | Ty::Any) => {
                let f = self.kit("plain");
                let stored = self.step("stored");
                R::call(f, vec![R::borrow(R::call(stored, vec![e.by_ref()]))])
            }
            _ => e.owned(),
        }
    }

    // ------------------------------------------------------------ calls

    /// A call where a value goes.
    fn call_value(&mut self, call: &Call) -> Expr {
        let (r, returns) = self.invoke(call);
        Expr::made(r, returns.unwrap_or(Ty::Nothing))
    }

    /// A call: its Rust and the type it gives back.
    fn invoke(&mut self, call: &Call) -> (R, Option<Ty>) {
        match call.kind.as_str() {
            "standard" => self.standard(call),
            "action" => {
                let app = self.app;
                let Some(action) = app.action(&call.function) else { return (R::atom("()"), None) };
                let mut args = Vec::new();
                for (i, param) in action.params.iter().enumerate() {
                    let ty = Ty::of(&param.ty());
                    let value = call.args.get(i).map(|arg| self.expr(arg)).unwrap_or_else(Expr::nothing);
                    args.push(self.pass(value, &ty));
                }
                let returns = action.returns.as_ref().map(Ty::of);
                (R::call(format!("super::{}", action_fn(&call.function)), args).awaited(), returns)
            }
            _ => {
                let app = self.app;
                let Some(native) = app.service(&call.function) else { return (R::atom("()"), None) };
                let mut args = Vec::new();
                for (i, param) in native.params.iter().enumerate() {
                    let ty = Ty::of(&param.ty());
                    let value = call.args.get(i).map(|arg| self.expr(arg)).unwrap_or_else(Expr::nothing);
                    args.push(self.lend(value, &ty));
                }
                let returns = native.returns.as_ref().map(Ty::of);
                self.uses("super", "native");
                (R::call(format!("native::{}", call.function), args).awaited(), returns)
            }
        }
    }

    fn standard(&mut self, call: &Call) -> (R, Option<Ty>) {
        let mut args: Vec<Expr> = call.args.iter().map(|a| self.expr(a)).collect();
        while args.len() < 4 {
            args.push(Expr::nothing());
        }
        let [a, b, c, d] = [args[0].clone(), args[1].clone(), args[2].clone(), args[3].clone()];
        // A value as JSON holds it: one from outside as it is.
        let json = |w: &mut Self, e: &Expr| -> R {
            if e.ty == Ty::Any {
                return e.by_ref();
            }
            let f = w.step("json_of");
            R::borrow(R::call(f, vec![e.by_ref()]))
        };
        let bridge = |w: &mut Self, function: &str, args: &[&Expr]| -> R {
            let f = w.step(function);
            R::call(f, args.iter().map(|e| e.bridged()).collect())
        };
        let text = |w: &mut Self, e: &Expr| -> R {
            match e.ty {
                Ty::Text => e.by_ref(),
                _ => {
                    let f = w.step("text_of");
                    R::borrow(R::call(f, vec![e.by_ref()]))
                }
            }
        };
        let ok = |r: R, ty: Ty| (r, Some(ty));
        match call.function.as_str() {
            "str.upper" => ok(bridge(self, "upper", &[&a]), Ty::Text),
            "str.lower" => ok(bridge(self, "lower", &[&a]), Ty::Text),
            "str.title" => ok(bridge(self, "title", &[&a]), Ty::Text),
            "str.slug" => ok(bridge(self, "slug", &[&a]), Ty::Text),
            "str.trim" => ok(bridge(self, "trim", &[&a]), Ty::Text),
            "str.length" => ok(bridge(self, "length", &[&a]), Ty::Int),
            "str.limit" => ok(bridge(self, "limit", &[&a, &b]).tried(), Ty::Text),
            "str.contains" | "str.starts_with" | "str.ends_with" => {
                let method = match call.function.as_str() {
                    "str.contains" => "contains",
                    "str.starts_with" => "starts_with",
                    _ => "ends_with",
                };
                let whole = match a.ty {
                    Ty::Text => a.r.clone(),
                    _ => {
                        let f = self.step("text_of");
                        R::call(f, vec![a.by_ref()])
                    }
                };
                let part = text(self, &b);
                ok(whole.method(method, vec![part]), Ty::Bool)
            }
            "str.replace" => ok(bridge(self, "replace", &[&a, &b, &c]), Ty::Text),
            "str.join" => {
                let pieces = [a, b]
                    .into_iter()
                    .map(|e| match e.word() {
                        Some(text) => Ok(text),
                        None => Err(e),
                    })
                    .collect();
                let joined = self.joined(pieces);
                (joined.owned(), Some(Ty::Text))
            }
            "str.uuid" => ok(bridge(self, "uuid", &[]), Ty::Text),
            "str.random" => ok(bridge(self, "random", &[&a]).tried(), Ty::Text),
            "num.add" | "num.subtract" | "num.multiply" => {
                let op = match call.function.as_str() {
                    "num.add" => "+",
                    "num.subtract" => "-",
                    _ => "*",
                };
                if a.ty.whole() && b.ty.whole() {
                    let sum = R::bin(op, a.r.clone(), b.r.clone());
                    return ok(sum, Ty::Int);
                }
                let (x, y) = (self.num(a), self.num(b));
                ok(R::bin(op, x, y), Ty::Float)
            }
            "num.divide" => ok(bridge(self, "divide", &[&a, &b]).tried(), Ty::Float),
            "num.round" => ok(bridge(self, "round", &[&a, &b]).tried(), Ty::Float),
            "num.min" | "num.max" => {
                let method = if call.function == "num.min" { "min" } else { "max" };
                if a.ty.whole() && b.ty.whole() && !matches!((&a.ty, &b.ty), (Ty::Number(_), Ty::Number(_))) {
                    let first = if matches!(a.ty, Ty::Number(_)) { R::atom(format!("{}_i64", a.r.flat())) } else { a.r.clone() };
                    return ok(first.method(method, vec![b.r.clone()]), Ty::Int);
                }
                let (x, y) = (self.num(a), self.num(b));
                let x = match x {
                    R::Atom(text) => R::atom(format!("{text}_f64")),
                    other => other,
                };
                ok(x.method(method, vec![y]), Ty::Float)
            }
            "num.abs" => {
                let x = self.num(a);
                let x = match x {
                    R::Atom(text) => R::atom(format!("{text}_f64")),
                    other => other,
                };
                ok(x.method("abs", vec![]), Ty::Float)
            }
            "num.format" => ok(bridge(self, "number_format", &[&a, &b]).tried(), Ty::Text),
            "is.equal" => ok(self.equal(a, b, false), Ty::Bool),
            "is.empty" => ok(bridge(self, "blank", &[&a]), Ty::Bool),
            "is.present" => ok(R::not(bridge(self, "blank", &[&a])), Ty::Bool),
            "is.greater" => ok(self.compare(">", a, b), Ty::Bool),
            "is.less" => ok(self.compare("<", a, b), Ty::Bool),
            "is.at_least" => ok(self.compare(">=", a, b), Ty::Bool),
            "is.at_most" => ok(self.compare("<=", a, b), Ty::Bool),
            "is.not" => {
                // Not equal is written as such.
                if let Some(Arg::Call(inner)) = call.args.first() {
                    if inner.function == "is.equal" {
                        let x = inner.args.first().map(|arg| self.expr(arg)).unwrap_or_else(Expr::nothing);
                        let y = inner.args.get(1).map(|arg| self.expr(arg)).unwrap_or_else(Expr::nothing);
                        return ok(self.equal(x, y, true), Ty::Bool);
                    }
                }
                let value = self.truthy(a);
                ok(R::not(value), Ty::Bool)
            }
            "is.both" | "is.either" => {
                let op = if call.function == "is.both" { "&&" } else { "||" };
                let (x, y) = (self.truthy(a), self.truthy(b));
                ok(R::bin(op, x, y), Ty::Bool)
            }
            "list.count" | "list.is_empty" => {
                let length = match a.ty {
                    Ty::Records(_) | Ty::List(_) => Some(a.r.clone().method("len", vec![])),
                    Ty::Tags => Some(a.r.clone().method("words", vec![]).method("len", vec![])),
                    _ => None,
                };
                match (call.function.as_str(), length) {
                    ("list.count", Some(length)) => ok(length.cast("i64"), Ty::Int),
                    ("list.count", None) => ok(bridge(self, "count", &[&a]), Ty::Int),
                    (_, Some(length)) => ok(R::bin("==", length, R::atom("0")), Ty::Bool),
                    (_, None) => ok(R::bin("==", bridge(self, "count", &[&a]), R::atom("0")), Ty::Bool),
                }
            }
            "auth.user" => {
                let user = self.model(USER);
                let f = self.step("current_user");
                ok(R::call(f, vec![R::call(format!("{user}::query"), vec![])]).awaited(), Ty::MaybeRecord(USER.into()))
            }
            "date.now" => ok(R::call(self.step("now"), vec![]), Ty::Moment),
            "date.today" => ok(R::call(self.step("today"), vec![]), Ty::Moment),
            "date.add_days" => ok(bridge(self, "add_days", &[&a, &b]).tried(), Ty::Moment),
            "date.format" => ok(bridge(self, "format_date", &[&a, &b]).tried(), Ty::Text),
            "date.diff_days" => ok(bridge(self, "diff_days", &[&a, &b]).tried(), Ty::Int),
            "log.info" | "log.warning" | "log.error" => {
                let level = call.function.trim_start_matches("log.");
                let f = self.step("log");
                (R::call(f, vec![R::text(level), a.by_ref()]), None)
            }
            "mail.send" => {
                let (to, subject, body) = (text(self, &a), text(self, &b), text(self, &c));
                let f = self.kit("send_mail");
                (R::call(f, vec![to, subject, body]).awaited(), None)
            }
            "cache.get" => {
                let key = text(self, &a);
                let f = self.kit("cache_get");
                (R::call(f, vec![key]).awaited(), Some(Ty::Any))
            }
            "cache.put" => {
                let key = text(self, &a);
                let value = self.stored(&b);
                let seconds = self.convert(c, &Ty::MaybeInt, Mode::Pass);
                let f = self.kit("cache_put");
                (R::call(f, vec![key, value, seconds]).awaited(), None)
            }
            "cache.forget" => {
                let key = text(self, &a);
                let f = self.kit("cache_forget");
                (R::call(f, vec![key]).awaited(), None)
            }
            "http.get" => {
                let url = text(self, &a);
                let f = self.kit("http_get");
                (R::call(f, vec![url]).awaited(), Some(Ty::Text))
            }
            "http.post" => {
                let (url, body) = (text(self, &a), text(self, &b));
                let f = self.kit("http_post");
                (R::call(f, vec![url, body]).awaited(), Some(Ty::Text))
            }
            "str.split" => ok(bridge(self, "split", &[&a, &b]), Ty::Any),
            "str.pad_left" => ok(bridge(self, "pad_left", &[&a, &b, &c]).tried(), Ty::Text),
            "str.base64_encode" => ok(bridge(self, "base64_encode", &[&a]), Ty::Text),
            "str.base64_decode" => ok(bridge(self, "base64_decode", &[&a]), Ty::Text),
            "str.url_encode" => ok(bridge(self, "url_encode", &[&a]), Ty::Text),
            "num.floor" => ok(bridge(self, "floor", &[&a]).tried(), Ty::Int),
            "num.ceil" => ok(bridge(self, "ceil", &[&a]).tried(), Ty::Int),
            "list.first" | "list.last" => {
                let last = call.function == "list.last";
                match a.ty.clone() {
                    Ty::Records(model) => ok(bridge(self, if last { "last_record" } else { "first_record" }, &[&a]), Ty::MaybeRecord(model)),
                    _ => ok(bridge(self, if last { "last" } else { "first" }, &[&a]), Ty::Any),
                }
            }
            "list.contains" => ok(bridge(self, "contains", &[&a, &b]), Ty::Bool),
            "list.join" => ok(bridge(self, "join_list", &[&a, &b]), Ty::Text),
            "list.pluck" => ok(bridge(self, "pluck", &[&a, &b]), Ty::Any),
            "list.sum" => ok(bridge(self, "sum", &[&a]).tried(), Ty::Float),
            "date.add_hours" => ok(bridge(self, "add_hours", &[&a, &b]).tried(), Ty::Moment),
            "date.add_months" => ok(bridge(self, "add_months", &[&a, &b]).tried(), Ty::Moment),
            "date.start_of_month" => ok(bridge(self, "start_of_month", &[&a]).tried(), Ty::Moment),
            "date.is_past" => ok(bridge(self, "is_past", &[&a]).tried(), Ty::Bool),
            "date.timestamp" => ok(bridge(self, "timestamp", &[&a]).tried(), Ty::Int),
            "json.encode" if a.ty == Ty::Any => ok(bridge(self, "json_value_text", &[&a]), Ty::Text),
            "json.encode" => ok(bridge(self, "json_encode", &[&a]), Ty::Text),
            "json.decode" => ok(bridge(self, "json_decode", &[&a]), Ty::Any),
            "json.get" => ok(bridge(self, "data_get", &[&a, &b]), Ty::Any),
            "hash.sha256" => ok(bridge(self, "sha256_hex", &[&a]), Ty::Text),
            "hash.hmac_sha256" => ok(bridge(self, "hmac_sha256", &[&a, &b]), Ty::Text),
            "secret.get" => {
                let name = text(self, &a);
                let f = self.kit("secret");
                ok(R::call(f, vec![name]), Ty::Text)
            }
            "http.send" => {
                let (method, url) = (text(self, &a), text(self, &b));
                let (headers, body) = (json(self, &c), json(self, &d));
                let f = self.kit("http_send");
                (R::call(f, vec![method, url, headers, body]).awaited(), Some(Ty::Any))
            }
            "storage.put" => {
                let (path, contents) = (text(self, &a), text(self, &b));
                let f = self.kit("storage_put");
                (R::call(f, vec![path, contents]).awaited(), None)
            }
            "storage.get" => {
                let path = text(self, &a);
                let f = self.kit("storage_get");
                (R::call(f, vec![path]).awaited(), Some(Ty::MaybeText))
            }
            "storage.exists" => {
                let path = text(self, &a);
                let f = self.kit("storage_exists");
                (R::call(f, vec![path]).awaited(), Some(Ty::Bool))
            }
            "storage.delete" => {
                let path = text(self, &a);
                let f = self.kit("storage_delete");
                (R::call(f, vec![path]).awaited(), None)
            }
            _ => (R::atom("()"), None),
        }
    }

    /// A number beside a float: written as one.
    fn beside(&self, e: &Expr, other: &Expr) -> R {
        match (&e.ty, &e.r, &other.ty) {
            (Ty::Number(_), R::Atom(text), Ty::Float | Ty::Number(false)) => R::atom(float_literal(text)),
            _ => e.r.clone(),
        }
    }

    /// PHP's `==`: Rust's own where both sides are numbers of a kind, or a
    /// text is compared with a word; a bridge where PHP reads them its own way.
    fn equal(&mut self, a: Expr, b: Expr, negated: bool) -> R {
        let op = if negated { "!=" } else { "==" };
        let keys = |x: &Ty, y: &Ty| matches!((x, y), (Ty::Key, Ty::Key | Ty::Number(true)) | (Ty::Number(true), Ty::Key));
        let native = (a.ty.whole() && b.ty.whole())
            || keys(&a.ty, &b.ty)
            || (a.ty == Ty::Bool && b.ty == Ty::Bool)
            || (a.ty == Ty::Text && a.hold != Hold::Lent && b.is_word())
            || (b.ty == Ty::Text && b.hold != Hold::Lent && a.is_word());
        if native {
            return R::bin(op, self.beside(&a, &b), self.beside(&b, &a));
        }
        if a.ty.numeric() && b.ty.numeric() {
            let (x, y) = (self.num(a), self.num(b));
            return R::bin(op, x, y);
        }
        let f = self.step("same");
        let same = R::call(f, vec![a.bridged(), b.bridged()]);
        if negated {
            R::not(same)
        } else {
            same
        }
    }

    /// Which of two values comes first, as PHP orders them.
    fn compare(&mut self, op: &'static str, a: Expr, b: Expr) -> R {
        if (a.ty.whole() && b.ty.whole()) || matches!((&a.ty, &b.ty), (Ty::Key, Ty::Key | Ty::Number(true)) | (Ty::Number(true), Ty::Key)) {
            return R::bin(op, a.r, b.r);
        }
        if a.ty.numeric() && b.ty.numeric() {
            let (x, y) = (self.num(a), self.num(b));
            return R::bin(op, x, y);
        }
        let f = self.step("compare");
        let order = R::call(f, vec![a.bridged(), b.bridged()]);
        let method = match op {
            ">" => "is_gt",
            "<" => "is_lt",
            ">=" => "is_ge",
            _ => "is_le",
        };
        order.method(method, vec![])
    }

    // ------------------------------------------------------------ queries

    /// The column a field is kept in.
    fn column(&self, model: &str, field: &str) -> String {
        self.app.entity(model).and_then(|e| e.field(field)).and_then(|f| f.column.clone()).unwrap_or_else(|| field.to_string())
    }

    fn like(&mut self, arg: &Arg, before: &str, after: &str) -> R {
        if let Arg::Value(Json::String(text)) = arg {
            return R::text(&format!("{before}{text}{after}"));
        }
        let value = self.expr(arg);
        let joined = self.joined(vec![Ok(before.to_string()), Err(value), Ok(after.to_string())]);
        joined.owned()
    }

    /// A query of a model, its conditions and its order.
    pub(super) fn query(&mut self, model: &str, conds: &[Cond], sorts: &[Sort]) -> R {
        let app = self.app;
        let mut query = self.query_of(model);
        for cond in conds {
            self.uses("laravel::db", "col");
            let field = app.entity(model).and_then(|e| e.field(&cond.field));
            let column = R::call("col", vec![R::text(&self.column(model, &cond.field))]);
            let nothing = matches!(cond.args.first(), Some(Arg::Value(Json::Null)));
            let kind = field.map(|f| f.kind.clone()).unwrap_or_default();
            // Tags and pairs are JSON: empty is nothing or nothing in it, and a tag is looked for inside.
            if matches!(kind.as_str(), "tags" | "keyvalue") {
                let name = R::text(&self.column(model, &cond.field));
                query = match cond.op.as_str() {
                    "is" => R::call(self.step("without_items"), vec![query, name]),
                    "not" => R::call(self.step("with_items"), vec![query, name]),
                    _ => {
                        let value = cond.args.first().map(|arg| self.expr(arg)).unwrap_or_else(Expr::nothing);
                        let value = self.text_of(value);
                        query.method("filter", vec![column.method("json_contains", vec![value])])
                    }
                };
                continue;
            }
            let condition = match cond.op.as_str() {
                "is" if nothing => column.method("is_null", vec![]),
                "not" if nothing => column.method("is_not_null", vec![]),
                "in" => {
                    let values: Vec<Expr> = cond.args.iter().map(|arg| self.expr(arg)).collect();
                    let items: Vec<R> = values.into_iter().map(|v| self.compared(field, v)).collect();
                    column.method("is_in", vec![R::Array(items)])
                }
                "contains" | "starts_with" | "ends_with" => {
                    let (before, after) = match cond.op.as_str() {
                        "contains" => ("%", "%"),
                        "starts_with" => ("", "%"),
                        _ => ("%", ""),
                    };
                    let pattern = match cond.args.first() {
                        Some(arg) => self.like(arg, before, after),
                        None => R::text(""),
                    };
                    column.method("like", vec![pattern])
                }
                op => {
                    let method = match op {
                        "is" => "eq",
                        "not" => "ne",
                        "gt" => "gt",
                        "gte" => "ge",
                        "lt" => "lt",
                        _ => "le",
                    };
                    let value = cond.args.first().map(|arg| self.expr(arg)).unwrap_or_else(Expr::nothing);
                    let value = self.compared(field, value);
                    column.method(method, vec![value])
                }
            };
            query = query.method("filter", vec![condition]);
        }
        for sort in sorts {
            self.uses("laravel::db", "col");
            let column = R::call("col", vec![R::text(&self.column(model, &sort.field))]);
            query = query.method("order_by", vec![column.method(if sort.desc { "desc" } else { "asc" }, vec![])]);
        }
        query
    }

    // ------------------------------------------------------------ statements

    /// The lines of a list of steps, in a block of their own.
    pub fn block(&mut self, steps: &[Step], tail: bool) -> String {
        self.open();
        let lines = self.steps(steps, tail);
        self.close();
        lines
    }

    /// The lines of a list of steps, in the block already open. With
    /// `tail`, the last ends the function without `return`.
    pub fn steps(&mut self, steps: &[Step], tail: bool) -> String {
        let mut lines = String::new();
        for (i, step) in steps.iter().enumerate() {
            let rest = &steps[i + 1..];
            let last = tail && rest.is_empty();
            // The glossary can explain a step, by where it is.
            if let Some(text) = term(self.app, &format!("{}.{}", self.own, step.at)) {
                lines.push_str(&comment(&text, &" ".repeat(self.indent()), "// "));
            }
            let Some(when) = &step.when else {
                let statement = self.statement(step, rest, Bind::Declare, last);
                lines.push_str(&std::mem::take(&mut self.before));
                lines.push_str(&statement);
                continue;
            };
            // A result named under a `when` is declared before it, so the steps after it can read it.
            let mut bind = Bind::Declare;
            if let Some(name) = result_of(step).filter(|name| rest.iter().any(|s| mentions(s, name))) {
                if let Some(ty) = self.result_type(step) {
                    let ty = match ty {
                        Ty::Record(model) => Ty::MaybeRecord(model),
                        other => other,
                    };
                    let rust = self.fresh(name);
                    self.types(&ty);
                    let zero = ty.zero().unwrap_or_else(|| "None".into());
                    lines.push_str(&self.line(&format!("let mut {rust}: {} = {zero};", ty.rust())));
                    self.bind(name, R::atom(&rust), ty.clone(), Hold::Local);
                    bind = Bind::Assign(rust, ty);
                }
            }
            let condition = self.condition(when);
            lines.push_str(&std::mem::take(&mut self.before));
            lines.push_str(&opening("if", &condition, self.indent()));
            self.open();
            let statement = self.statement(step, rest, bind, false);
            lines.push_str(&std::mem::take(&mut self.before));
            lines.push_str(&statement);
            self.close();
            lines.push_str(&self.line("}"));
        }
        lines
    }

    /// The type a step's result has.
    fn result_type(&mut self, step: &Step) -> Option<Ty> {
        Some(match &step.does {
            Does::Call { call, .. } => {
                let before = self.before.len();
                let uses = self.uses.clone();
                let ty = self.invoke(call).1;
                self.before.truncate(before);
                self.uses = uses;
                ty?
            }
            Does::Find { model, .. } => Ty::Record(model.clone()),
            Does::First { model, .. } => Ty::MaybeRecord(model.clone()),
            Does::Query { model, .. } => Ty::Records(model.clone()),
            Does::Count { .. } => Ty::Int,
            Does::Aggregate { function, model, field, .. } => self.aggregate_type(function, model, field),
            Does::Create { model, .. } => Ty::Record(model.clone()),
            _ => return None,
        })
    }

    /// A decimal is read at its places in every language: a sum or a bound of
    /// a decimal column at the column's, an average at a decimal's.
    fn aggregate_type(&self, function: &str, model: &str, field: &str) -> Ty {
        let kind = self.app.entity(model).and_then(|e| e.field(field)).map(|f| f.kind.clone()).unwrap_or_default();
        match (function, kind.as_str()) {
            ("avg", _) | (_, "decimal") => Ty::Decimal,
            (_, "money") => Ty::Money,
            ("sum", _) => Ty::Int,
            (_, "date") => Ty::Day,
            (_, "datetime") => Ty::Moment,
            _ => Ty::MaybeInt,
        }
    }

    /// The lines that name a step's result: declared, or assigned when it
    /// was declared before; left out when nothing reads it.
    fn result(&mut self, name: Option<&str>, rest: &[Step], bind: &Bind, value: R, ty: Ty, typed: bool) -> String {
        let used = name.is_some_and(|name| rest.iter().any(|s| mentions(s, name)));
        match (bind, used) {
            (Bind::Assign(rust, declared), true) => {
                let value = if *declared != ty && matches!(declared, Ty::MaybeRecord(_)) { R::call("Some", vec![value]) } else { value };
                assigned(&format!("{rust} ="), &value, ";", self.indent())
            }
            (_, true) => {
                let name = name.unwrap_or_default();
                let rust = self.fresh(name);
                let mutable = self.changed.contains(name)
                    || match &ty {
                        Ty::Record(_) => self.lent.contains_key(name),
                        Ty::MaybeRecord(_) => self.lent.get(name) == Some(&true),
                        _ => false,
                    };
                if typed {
                    self.types(&ty);
                }
                let annotation = if typed { Some(ty.rust()) } else { None };
                let text = self.declare(&rust, mutable, annotation.as_deref(), &value);
                self.bind(name, R::atom(&rust), ty, Hold::Local);
                text
            }
            (_, false) => assigned("let _ =", &value, ";", self.indent()),
        }
    }

    fn statement(&mut self, step: &Step, rest: &[Step], bind: Bind, last: bool) -> String {
        match &step.does {
            Does::Call { call, result } => {
                let (r, returns) = self.invoke(call);
                match returns {
                    Some(ty) => self.result(result.as_deref(), rest, &bind, r, ty, false),
                    None => self.statement_of(&r),
                }
            }
            Does::If { cond, then, otherwise } => {
                let condition = self.condition(cond);
                let mut lines = std::mem::take(&mut self.before);
                lines.push_str(&opening("if", &condition, self.indent()));
                lines.push_str(&self.block(then, false));
                if !otherwise.is_empty() {
                    lines.push_str(&self.line("} else {"));
                    lines.push_str(&self.block(otherwise, false));
                }
                lines.push_str(&self.line("}"));
                lines
            }
            Does::Each { list, item, steps } => self.each(list, item, steps),
            Does::Find { model, id, result } => {
                let query = self.query_of(model);
                let id = self.expr(id);
                let f = self.step("find_or_fail");
                let find = R::call(f, vec![query, R::text(model), id.by_ref()]).awaited();
                self.result(Some(result), rest, &bind, find, Ty::Record(model.clone()), false)
            }
            Does::First { model, conds, sorts, result } => {
                let query = self.query(model, conds, &crate::logic::by_id_last(sorts));
                let first = query.method("first", vec![]).awaited();
                self.result(Some(result), rest, &bind, first, Ty::MaybeRecord(model.clone()), true)
            }
            Does::Query { model, conds, sorts, limit, result } => {
                let mut query = self.query(model, conds, &crate::logic::by_id_last(sorts));
                if let Some(limit) = limit {
                    query = query.method("limit", vec![R::atom(limit.to_string())]);
                }
                let get = query.method("get", vec![]).awaited();
                self.result(Some(result), rest, &bind, get, Ty::Records(model.clone()), true)
            }
            Does::Count { model, conds, result } => {
                let query = self.query(model, conds, &[]);
                let f = self.step("count_of");
                let count = R::call(f, vec![query]).awaited();
                self.result(Some(result), rest, &bind, count, Ty::Int, false)
            }
            Does::Aggregate { function, model, field, conds, result } => {
                let query = self.query(model, conds, &[]);
                let ty = self.aggregate_type(function, model, field);
                let column = R::text(&self.column(model, field));
                let (read, typed) = match (function.as_str(), &ty) {
                    ("sum", Ty::Decimal | Ty::Money) => (R::call(self.step("sum_at"), vec![query, column]).awaited(), true),
                    ("sum", _) => (R::call(self.step("sum_whole"), vec![query, column]).awaited(), false),
                    ("avg", _) => (R::call(self.step("average"), vec![query, column]).awaited(), false),
                    (bound, Ty::MaybeInt) => (query.method(&format!("{bound}::<i64>"), vec![column]).awaited(), false),
                    (bound, ty) => {
                        let ty = ty.rust();
                        (query.method(&format!("{bound}::<{ty}>"), vec![column]).awaited().method("unwrap_or_default", vec![]), false)
                    }
                };
                self.result(Some(result), rest, &bind, read, ty, typed)
            }
            Does::Create { model, set, result } => self.create(model, set, result.as_deref(), rest, &bind),
            Does::Update { record, set } => self.update(record, set),
            Does::Delete { record } => {
                let target = self.reference(record);
                let r = match &target.ty {
                    Ty::MaybeRecord(_) => {
                        let mut lines = std::mem::take(&mut self.before);
                        let name = self.fresh("gone");
                        lines.push_str(&opening(&format!("if let Some({name}) ="), &target.r, self.indent()));
                        self.depth += 1;
                        lines.push_str(&self.stmt(&R::atom(&name).method("delete", vec![]).awaited()));
                        self.depth -= 1;
                        lines.push_str(&self.line("}"));
                        return lines;
                    }
                    _ => target.r.method("clone", vec![]).method("delete", vec![]).awaited(),
                };
                self.stmt(&r)
            }
            Does::Dispatch { job, args, run, delay } => {
                let app = self.app;
                let Some(target) = app.job(job) else { return String::new() };
                let mut fields = Vec::new();
                for (i, param) in target.params.iter().enumerate() {
                    let value = args.get(i).map(|arg| self.expr(arg)).unwrap_or_else(Expr::nothing);
                    let value = self.convert(value, &Ty::of(&param.ty()), Mode::Pass);
                    fields.push((local(&param.name), value));
                }
                self.uses("super", &job_type(job));
                let value = R::Struct(job_type(job), fields);
                let mode = run.clone().unwrap_or_else(|| target.run.clone());
                let dispatch = if mode == "sync" {
                    // Run where it is started, and told so.
                    R::call(self.kit("in_place"), vec![value.method("dispatch_sync", vec![])])
                } else {
                    match delay.filter(|seconds| *seconds > 0) {
                        Some(seconds) => {
                            self.uses("laravel::time", "ToSpan");
                            value.method("dispatch", vec![]).method("delay", vec![R::atom(format!("{seconds}.seconds()"))])
                        }
                        None => value.method("dispatch", vec![]),
                    }
                };
                self.stmt(&dispatch.awaited())
            }
            Does::Notify { to, notification, args } => {
                let app = self.app;
                let Some(target) = app.notification(notification) else { return String::new() };
                let recipient = self.expr(to);
                let mut fields = Vec::new();
                for (i, param) in target.params.iter().enumerate() {
                    let value = args.get(i).map(|arg| self.expr(arg)).unwrap_or_else(Expr::nothing);
                    let value = self.convert(value, &Ty::of(&param.ty()), Mode::Pass);
                    fields.push((local(&param.name), value));
                }
                let method = if target.queued { "queue" } else { "send" };
                self.uses("super", &notification_type(notification));
                let notice = R::Struct(notification_type(notification), fields);
                // A relation that is not set has nobody to tell.
                if let Ty::MaybeRecord(_) = recipient.ty {
                    let name = match &recipient.r {
                        R::Atom(name) if recipient.r.is_name() => name.clone(),
                        _ => self.fresh("recipient"),
                    };
                    let mut lines = std::mem::take(&mut self.before);
                    lines.push_str(&opening(&format!("if let Some({name}) ="), &R::borrow(recipient.r), self.indent()));
                    self.depth += 1;
                    lines.push_str(&self.stmt(&notice.method(method, vec![R::atom(&name)]).awaited()));
                    self.depth -= 1;
                    lines.push_str(&self.line("}"));
                    return lines;
                }
                self.stmt(&notice.method(method, vec![recipient.by_ref()]).awaited())
            }
            Does::Return { value } => {
                let value = self.expr(value);
                let given = match self.returns.clone() {
                    Some(ty) if value.ty == ty => Some(value.given()),
                    Some(ty) => Some(self.convert(value, &ty, Mode::Pass)),
                    None => None,
                };
                self.give(given, last)
            }
            Does::Stop => self.give(None, last),
            Does::Fail { message, status } => {
                let message = self.expr(message);
                let message = match (&message.ty, message.hold) {
                    (Ty::Text, Hold::Lent | Hold::Made) => message.r,
                    _ => self.text_of(message),
                };
                let fail = self.kit("fail");
                self.end_with(R::call(fail, vec![R::atom(status.to_string()), message]), last)
            }
        }
    }

    /// A call whose result is not kept.
    fn statement_of(&self, r: &R) -> String {
        match r {
            R::Atom(text) if text == "()" => String::new(),
            _ => self.stmt(r),
        }
    }

    fn update(&mut self, record: &str, set: &[Set]) -> String {
        let target = self.reference(record);
        let model = target.ty.record().unwrap_or_default().to_string();
        let maybe = matches!(target.ty, Ty::MaybeRecord(_));
        let app = self.app;
        let mut lines = String::new();
        let mut update = if maybe { R::atom("found") } else { target.r.clone() }.method("update", vec![]);
        for s in set {
            let value = self.expr(&s.value);
            let field = app.entity(&model).and_then(|e| e.field(&s.field));
            let mut stored = match field {
                Some(f) => self.store(f, value),
                None => value.r,
            };
            // A value read from the record is read before the record is changed.
            if let R::Atom(head) = target.r.clone() {
                if stored.mentions(&head) || stored.flat().contains(&format!("{head}.")) {
                    let name = self.fresh(&s.field);
                    lines.push_str(&self.declare(&name, false, None, &stored));
                    stored = R::atom(name);
                }
            }
            let column = field.and_then(|f| f.column.clone()).unwrap_or_else(|| s.field.clone());
            update = update.method(field_name(&column), vec![stored]);
        }
        let mut out = std::mem::take(&mut self.before);
        out.push_str(&lines);
        if maybe {
            out.push_str(&opening("if let Some(found) =", &target.r.method("as_mut", vec![]), self.indent()));
            self.depth += 1;
            out.push_str(&self.stmt(&update.awaited()));
            self.depth -= 1;
            out.push_str(&self.line("}"));
            return out;
        }
        out.push_str(&self.stmt(&update.awaited()));
        out
    }

    fn each(&mut self, list_arg: &Arg, item: &str, steps: &[Step]) -> String {
        let own = matches!(list_arg, Arg::Ref(path) if !path.contains('.') && (self.changed.contains(path) || self.lent.contains_key(path)));
        let list = self.expr(list_arg);
        let used = steps.iter().any(|s| mentions(s, item));
        let mutated = self.changed.contains(item) || self.lent.contains_key(item);
        let mut lines = std::mem::take(&mut self.before);
        self.open();
        let (head, source) = match &list.ty {
            Ty::Records(model) => {
                let name = if used { self.fresh(item) } else { "_".to_string() };
                let source = match (mutated, list.hold) {
                    (true, Hold::Local) if own => R::prefix("&mut ", list.r.clone()),
                    // Records another holds are gone through as copies of their own.
                    (true, _) => list.r.clone().method("clone", vec![]),
                    _ => list.by_ref(),
                };
                if used {
                    let hold = if mutated && !matches!(source, R::Prefix(..)) { Hold::Local } else { Hold::Lent };
                    self.bind(item, R::atom(&name), Ty::Record(model.clone()), hold);
                }
                let head = if mutated && !matches!(source, R::Prefix(..)) { format!("for mut {name} in") } else { format!("for {name} in") };
                (head, source)
            }
            Ty::List(of) => {
                let name = if used { self.fresh(item) } else { "_".to_string() };
                if used {
                    self.bind(item, R::atom(&name), of.as_ref().clone(), Hold::Lent);
                }
                (format!("for {name} in"), list.by_ref())
            }
            Ty::Tags => {
                let name = if used { self.fresh(item) } else { "_".to_string() };
                if used {
                    self.bind(item, R::atom(&name), Ty::Text, Hold::Lent);
                }
                (format!("for {name} in"), list.r.clone().method("words", vec![]))
            }
            _ => {
                let f = self.step("items");
                let name = if used { self.fresh(item) } else { "_".to_string() };
                if used {
                    self.bind(item, R::atom(&name), Ty::Any, Hold::Local);
                }
                (format!("for {name} in"), R::call(f, vec![list.by_ref()]))
            }
        };
        self.depth -= 1;
        lines.push_str(&opening(&head, &source, self.indent()));
        self.depth += 1;
        let body = self.steps(steps, false);
        self.close();
        lines.push_str(&body);
        lines.push_str(&self.line("}"));
        lines
    }

    fn create(&mut self, model: &str, set: &[Set], result: Option<&str>, rest: &[Step], bind: &Bind) -> String {
        let app = self.app;
        let mut create = match app.connection_of(model) {
            Some(_) => self.query_of(model).method("create", vec![]),
            None => {
                let model_type = self.model(model);
                R::call(format!("{model_type}::create"), vec![])
            }
        };
        if let Some(entity) = app.entity(model) {
            for f in entity.fields.iter().filter(|f| f.column.is_some()) {
                let column = f.column.clone().unwrap_or_default();
                let value = match set.iter().find(|s| s.field == f.name) {
                    Some(s) => {
                        let value = self.expr(&s.value);
                        self.store(f, value)
                    }
                    None => match self.starting(f) {
                        Some(start) => start,
                        None => continue,
                    },
                };
                create = create.method(field_name(&column), vec![value]);
            }
        }
        self.result(result, rest, bind, create.awaited(), Ty::Record(model.to_string()), false)
    }

    /// The value a new record's field starts with when the step does not set
    /// it, as every language starts it.
    fn starting(&mut self, f: &FieldInfo) -> Option<R> {
        let value = match &f.default {
            Some(value) => value.clone(),
            None => match f.kind.as_str() {
                "tags" => Json::Array(Vec::new()),
                "keyvalue" => Json::Object(serde_json::Map::new()),
                _ => return None,
            },
        };
        let plain = !f.optional;
        Some(match (f.kind.as_str(), &value) {
            ("integer", Json::Number(n)) if plain && n.is_i64() => R::atom(format!("{n}_i64")),
            ("belongs_to", Json::Number(n)) if plain && n.is_u64() => R::atom(format!("{n}_u64")),
            ("boolean", Json::Bool(b)) if plain => R::atom(b.to_string()),
            ("text" | "longtext" | "email" | "enum" | "richtext", Json::String(s)) if plain => R::text(s),
            _ => {
                let e = self.literal(&value);
                let e = match e.ty {
                    Ty::Any => e,
                    _ => Expr::made(R::Macro("json".into(), vec![R::atom(value.to_string())]), Ty::Any),
                };
                self.uses("serde_json", "json");
                self.convert(e, &Ty::field(f), Mode::Store)
            }
        })
    }

    /// The steps as the body of a function: in a transaction when the
    /// entry asks for one, and ending with what it gives back.
    pub fn body(&mut self, steps: &[Step], transaction: bool) -> String {
        if !transaction {
            let mut lines = self.steps(steps, true);
            if !ends(steps) {
                lines.push_str(&self.give(None, true));
            }
            return lines;
        }
        self.uses("laravel", "db");
        let mut inner = self.block(steps, true);
        if !ends(steps) {
            self.depth += 1;
            inner.push_str(&self.give(None, true));
            self.depth -= 1;
        }
        let mut lines = self.line("db::transaction(async move |_| {");
        lines.push_str(&inner);
        lines.push_str(&self.line("})"));
        lines.push_str(&self.line(".await"));
        lines
    }
}

// ---------------------------------------------------------------- files

/// What an entry is, in a line of its own: the glossary's words, or a
/// line that says where it was written from.
fn about(app: &AppManifest, name: &str, fallback: String) -> String {
    term(app, name).unwrap_or(fallback)
}

/// `pub async fn name(params) -> ret {`, its parameters a line each once
/// it is wider than the line.
fn signature(head: &str, params: &[String], ret: &str, indent: usize) -> String {
    let pad = " ".repeat(indent);
    let one = format!("{pad}{head}({}) -> {ret} {{\n", params.join(", "));
    if one.len() <= 121 {
        return one;
    }
    let mut out = format!("{pad}{head}(\n");
    for p in params {
        out.push_str(&format!("{pad}    {p},\n"));
    }
    out.push_str(&format!("{pad}) -> {ret} {{\n"));
    out
}

fn file(w: &Writer, about: &str, rest: &str) -> String {
    let mut w_uses = w.uses.clone();
    // `db` and what is used from it are one `use`: `laravel::db::{self, col}`.
    if let Some(at) = w_uses.iter().position(|(p, names)| p == "laravel" && names.contains("db")) {
        if let Some(inner) = w_uses.iter_mut().find(|(p, _)| p == "laravel::db") {
            inner.1.insert("self".into());
            w_uses[at].1.remove("db");
        }
    }
    // A function, or `Value`, that the code came not to name after all is not
    // brought in: Rust warns of it. A type may be a trait in use unnamed, so stays.
    let named = |name: &str| {
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        rest.match_indices(name).any(|(at, _)| !word(rest[..at].chars().next_back()) && !word(rest[at + name.len()..].chars().next()))
    };
    for (_, names) in &mut w_uses {
        names.retain(|name| name == "self" || !(name == "Value" || name.starts_with(|c: char| c.is_lowercase())) || named(name));
    }
    w_uses.retain(|(_, names)| !names.is_empty());
    let w = Writer { uses: w_uses, ..Writer::new(w.app, w.own, None, &[], 0) };
    let crates: Vec<(&str, &BTreeSet<String>)> =
        w.uses.iter().filter(|(p, _)| !p.starts_with("crate") && !p.starts_with("super")).map(|(p, n)| (p.as_str(), n)).collect();
    let own: Vec<(&str, &BTreeSet<String>)> =
        w.uses.iter().filter(|(p, _)| p.starts_with("crate") || p.starts_with("super")).map(|(p, n)| (p.as_str(), n)).collect();
    let imports = uses(&crates, &own);
    let imports = if imports.is_empty() { String::new() } else { format!("\n{imports}") };
    format!("{HEADER}{}{imports}{rest}", comment(about, "", "//! "))
}

fn action_file(app: &AppManifest, a: &crate::app::ActionInfo) -> GenFile {
    let returns = a.returns.as_ref().map(Ty::of);
    let depth = if a.transaction { 2 } else { 1 };
    let mut w = Writer::new(app, &a.name, returns.clone(), &a.steps, depth - 1);
    let mut params = Vec::new();
    for p in &a.params {
        let ty = Ty::of(&p.ty());
        let hold = if matches!(ty, Ty::Record(_) | Ty::Records(_)) { Hold::Lent } else { Hold::Local };
        let rust = w.param(&p.name, ty.clone(), hold);
        let mutable = !matches!(ty, Ty::Record(_) | Ty::MaybeRecord(_) | Ty::Records(_)) && w.changed.contains(&p.name);
        params.push(format!("{}{rust}: {}", if mutable { "mut " } else { "" }, ty.lent()));
    }
    let ret = match &returns {
        Some(ty) => {
            w.types(ty);
            format!("laravel::Result<{}>", ty.rust())
        }
        None => "laravel::Result<()>".to_string(),
    };
    w.depth = 1;
    let body = w.body(&a.steps, a.transaction);
    let func = action_fn(&a.name);
    let mut doc = comment(&about(app, &a.name, format!("The action `{}`, written from its steps in highlevel/.", a.name)), "", "/// ");
    if a.transaction {
        doc.push_str("///\n");
        doc.push_str(&comment("Its writes share one transaction: when it fails part-way, nothing it wrote is kept.", "", "/// "));
    }
    let rest = format!("\n{doc}{}{body}}}\n", signature(&format!("pub async fn {func}"), &params, &ret, 0));
    let content = file(&w, &format!("The action `{}`.", a.name), &rest);
    GenFile::new(format!("src/logic/{}.rs", snake(&a.name)), content)
}

/// The app's actions as the conformance host runs them for `/__highlevel/action`:
/// `act`, which runs one by its name, given its arguments as an action's test
/// gives them, and gives back what it gives back, a record as its id.
pub(super) fn host_actions(app: &AppManifest) -> GenFile {
    const TAKEN: [&str; 4] = ["name", "args", "returned", "record"];
    let (mut kit, mut steps, mut logic, mut models) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    // What the file reads from serde_json: `Value`, which `act` is given and gives back, and `json!` where it is used.
    let mut json = BTreeSet::from(["Value".to_string()]);
    let actions: BTreeSet<String> = app.actions.iter().map(|a| action_fn(&a.name)).collect();
    let mut arms = String::new();
    for action in &app.actions {
        let mut lines = String::new();
        let mut args = Vec::new();
        let mut listed = false;
        let mut found = Vec::new();
        let mut converted = Vec::new();
        for p in &action.params {
            let sent = format!("&args[{}]", lit(&p.name));
            let mut call = |f: &str| {
                converted.push(f.to_string());
                format!("{f}({sent})")
            };
            let arg = match Ty::of(&p.ty()) {
                Ty::Record(model) | Ty::MaybeRecord(model) => {
                    let mut var = local(&p.name);
                    if TAKEN.contains(&var.as_str()) || actions.contains(&var) || is_kit_name(&var) {
                        var.push_str("_given");
                    }
                    let mut kit_used = BTreeSet::new();
                    let query = super::rust_api::query_of(app, &model, &mut kit_used);
                    kit.extend(kit_used);
                    found.push(model.clone());
                    let (find, given, arg) = if p.optional {
                        kit.insert("key_or_nil".to_string());
                        steps.insert("related".to_string());
                        ("related", vec![query, format!("key_or_nil({sent})")], format!("{var}.as_mut()"))
                    } else {
                        steps.insert("find_or_fail".to_string());
                        ("find_or_fail", vec![query, lit(&model), sent.clone()], format!("&mut {var}"))
                    };
                    lines.push_str(&super::rust_api::call(&format!("let mut {var} = "), find, &given, ".await?;", 12));
                    arg
                }
                Ty::Text => call("text"),
                Ty::MaybeText => call("text_or_nil"),
                Ty::Int => call("integer"),
                Ty::MaybeInt => call("integer_or_nil"),
                Ty::Bool => call("boolean"),
                Ty::MaybeBool => call("boolean_or_nil"),
                Ty::Day => call("day_from"),
                Ty::Moment => call("moment_from"),
                Ty::Decimal | Ty::Money => {
                    steps.insert("as_fixed".to_string());
                    format!("as_fixed({sent})")
                }
                Ty::Any => format!("args[{}].clone()", lit(&p.name)),
                _ => {
                    listed = true;
                    String::new()
                }
            };
            args.push(arg);
        }
        let body = if listed {
            // A list is not given through the host: `highlevel conform` sets such an action's tests aside.
            "Err(laravel::Error::msg(format!(\"{name} is given a list, which the host does not give\"))),\n".to_string()
        } else {
            kit.extend(converted);
            models.extend(found);
            let func = action_fn(&action.name);
            logic.insert(func.clone());
            let returns = action.returns.as_ref().map(Ty::of);
            let (lead, answer) = match &returns {
                None => ("", "Ok(Value::Null)".to_string()),
                Some(Ty::Record(_)) => ("let returned = ", "Ok(json!(returned.id))".to_string()),
                Some(Ty::MaybeRecord(_)) => ("let returned = ", "Ok(json!(returned.map(|record| record.id)))".to_string()),
                Some(Ty::Records(_)) => {
                    ("let returned = ", "Ok(json!(returned.iter().map(|record| record.id).collect::<Vec<_>>()))".to_string())
                }
                Some(Ty::Any) => ("let returned = ", "Ok(returned)".to_string()),
                Some(_) => ("let returned = ", "Ok(json!(returned))".to_string()),
            };
            if !matches!(returns, None | Some(Ty::Any)) {
                json.insert("json".to_string());
            }
            lines.push_str(&super::rust_api::call(lead, &func, &args, ".await?;", 12));
            format!("{{\n{lines}            {answer}\n        }}\n")
        };
        arms.push_str(&format!("        {} => {body}", lit(&action.name)));
    }
    let use_lines = super::rust_api::uses(
        &[("serde_json", &json)],
        &[("app::highlevel", &kit), ("app::highlevel::steps", &steps), ("app::logic", &logic), ("app::models", &models)],
    );
    let (args, body) = if arms.is_empty() {
        ("_args", "    Err(laravel::Error::msg(format!(\"the app has no action {name}\")))\n".to_string())
    } else {
        (
            "args",
            format!(
                "    match name {{\n{arms}        _ => Err(laravel::Error::msg(format!(\"the app has no action {{name}}\"))),\n    }}\n"
            ),
        )
    };
    let content = format!(
        "{HEADER}//! The app's actions as the host runs them, for `/__highlevel/action`.\n\n{use_lines}\n/// Runs one of the app's actions by its name, given its arguments as an action's test gives them: a record by its\n/// id, a moment as its text. It gives back what the action gives back, a record as its id.\npub async fn act(name: &str, {args}: &Value) -> laravel::Result<Value> {{\n{body}}}\n"
    );
    GenFile::new("tests/highlevel/actions.rs", content)
}

/// Whether a name is one of the kit's own the host's actions read.
fn is_kit_name(name: &str) -> bool {
    [
        "text", "text_or_nil", "integer", "integer_or_nil", "boolean", "boolean_or_nil", "day_from", "moment_from",
        "key_or_nil", "on", "as_fixed", "find_or_fail", "related", "json",
    ]
    .contains(&name)
}

/// A job: its struct, which a step fills in and dispatches, and its steps
/// as `handle`, on laravel-rust's queue. A record it holds goes on the
/// queue by its key and is read again when it runs; one that is gone by
/// then fails the job, as PHP's does.
fn job_file(app: &AppManifest, j: &crate::app::JobInfo) -> GenFile {
    let mut w = Writer::new(app, &j.name, None, &j.steps, 2);
    let name = job_type(&j.name);
    let mut fields = String::new();
    let mut records = false;
    for p in &j.params {
        let ty = Ty::of(&p.ty());
        w.types(&ty);
        records |= matches!(ty, Ty::Record(_) | Ty::MaybeRecord(_) | Ty::Records(_));
        let field = local(&p.name);
        fields.push_str(&format!("    pub {field}: {},\n", ty.rust()));
        w.bind(&p.name, R::atom(format!("self.{field}")), ty, Hold::Place);
    }
    let mutable = !w.changed.is_empty();
    let body = w.body(&j.steps, j.transaction);
    // As it starts, it tells what it is given, a record by its id.
    let given: Vec<R> = j
        .params
        .iter()
        .map(|p| {
            let field = local(&p.name);
            let held = R::atom(format!("self.{field}"));
            match Ty::of(&p.ty()) {
                Ty::Record(_) => R::Field(Box::new(held), "id".into()),
                Ty::MaybeRecord(_) => held
                    .method("as_ref", vec![])
                    .method("map", vec![R::Closure(format!("|{field}|"), Box::new(R::atom(format!("{field}.id"))))]),
                ty => json_value(&Expr::new(held, ty, Hold::Place)),
            }
        })
        .collect();
    w.uses("serde_json", "json");
    let started = R::call(w.kit("job_started"), vec![R::text(&j.name), R::Macro("json".into(), vec![R::Array(given)])]);
    let body = format!("{}{body}", statement(&started, ";", 8));
    w.uses("laravel::queue", "Queueable");
    w.uses("laravel::queue", "job");
    let mut options = vec![format!("name = {}", lit(&j.name))];
    if let Some(queue) = &j.queue {
        options.push(format!("queue = {}", lit(queue)));
    }
    options.push(format!("tries = {}", j.retries + 1));
    if let Some(seconds) = j.timeout {
        options.push(format!("timeout = {seconds}.seconds()"));
    }
    if records {
        options.push("fail_when_missing_models".into());
    }
    let started = if j.run == "sync" { "in place" } else { "on the queue" };
    let mut doc = comment(&about(app, &j.name, format!("The job `{}`, written from its steps in highlevel/.", j.name)), "", "/// ");
    doc.push_str("///\n");
    doc.push_str(&comment(
        &format!("`dispatch` hands it to the queue's workers, and `dispatch_sync` runs it in place; it is started {started} unless a step says otherwise."),
        "",
        "/// ",
    ));
    let tries = if j.retries == 0 { "once".to_string() } else { format!("{} times", j.retries + 1) };
    let timeout = j.timeout.map(|s| format!(", for at most {s} seconds a try")).unwrap_or_default();
    let missing = if records { " A record it holds that is gone when it runs fails it." } else { "" };
    let how = comment(&format!("How the queue runs it: tried {tries}{timeout}, by the name it has in highlevel/.{missing}"), "", "/// ");
    let struct_text = if fields.is_empty() { format!("pub struct {name};\n") } else { format!("pub struct {name} {{\n{fields}}}\n") };
    let attribute = format!("#[job({})]\n", options.join(", "));
    let attribute = if attribute.len() <= 121 { attribute } else { format!("#[job(\n{})]\n", options.iter().map(|o| format!("    {o},\n")).collect::<String>()) };
    let rest = format!(
        "\n{doc}#[derive(Queueable)]\n{struct_text}\n{how}{attribute}impl {name} {{\n    async fn handle({}self) -> laravel::Result<()> {{\n{body}    }}\n}}\n",
        if mutable { "mut " } else { "" },
    );
    let content = file(&w, &format!("The job `{}`.", j.name), &rest);
    GenFile::new(format!("src/logic/{}.rs", snake(&name)), content)
}

/// Whether a text reads a name: `{recipient.name}`.
fn text_reads(parts: &[Part], name: &str) -> bool {
    parts.iter().any(|p| matches!(p, Part::Ref(path) if path.split('.').next() == Some(name)))
}

/// Whether a value reads a name.
fn arg_reads(arg: &Arg, name: &str) -> bool {
    match arg {
        Arg::Ref(path) => path.split('.').next() == Some(name),
        Arg::Value(_) => false,
        Arg::Text(parts) => text_reads(parts, name),
        Arg::Call(_) | Arg::Map(_) | Arg::List(_) => arg.inner().iter().any(|a| arg_reads(a, name)),
    }
}

/// A text given to what takes one as its own: written out as it is, or a
/// value of its own.
fn text_given(e: &Expr) -> R {
    if e.word().is_some() {
        e.r.clone()
    } else {
        e.owned()
    }
}

/// A value of a notification's data as `json!` reads it: a record as
/// Laravel answers with one, the others as they are.
fn json_value(e: &Expr) -> R {
    match &e.ty {
        Ty::Record(_) => e.r.clone().method("record", vec![]),
        Ty::MaybeRecord(model) => e.r.clone().method("as_ref", vec![]).method("map", vec![R::atom(format!("{model}::record"))]),
        Ty::Records(model) => e
            .r
            .clone()
            .method("iter", vec![])
            .method("map", vec![R::atom(format!("{model}::record"))])
            .method("collect::<Vec<_>>", vec![]),
        _ => e.r.clone(),
    }
}

/// An entry of `json!({...})` at an indent: on its line where it fits,
/// bound to a name of its own first where it does not.
fn json_entry(w: &mut Writer, key: &str, value: R, indent: usize, lets: &mut String) -> String {
    let pad = " ".repeat(indent);
    let flat = value.flat();
    if !flat.contains('\n') && indent + key.len() + 5 + flat.len() <= 120 {
        return format!("{pad}{}: {flat},\n", lit(key));
    }
    let name = w.fresh(key);
    lets.push_str(&assigned(&format!("let {name} ="), &value, ";", w.indent()));
    format!("{pad}{}: {name},\n", lit(key))
}

/// A notification: the struct an action fills in and sends, which reads
/// what it says once the work it is sent from is kept, as PHP does, and
/// the messages it sends on laravel-rust's notifications: an email as
/// Laravel's MailMessage lays one out (the kit's `Letter`), and a notice
/// kept for the bell in Laravel's `notifications` table (`Notices`).
fn notification_file(app: &AppManifest, n: &crate::app::NotificationInfo) -> GenFile {
    let mut w = Writer::new(app, &n.name, None, &[], 2);
    let name = notification_type(&n.name);
    let messages_type = format!("{}Messages", n.name.strip_suffix("Notification").unwrap_or(&n.name));
    let mut fields = String::new();
    for p in &n.params {
        let ty = Ty::of(&p.ty());
        w.types(&ty);
        let field = local(&p.name);
        fields.push_str(&format!("    pub {field}: {},\n", ty.rust()));
        w.bind(&p.name, R::atom(format!("self.{field}")), ty, Hold::Place);
    }
    let model = n.to.clone();
    w.model(&model);
    w.bind("recipient", R::atom("recipient"), Ty::Record(model.clone()), Hold::Lent);
    let whom = snake(&model).replace('_', " ");
    let mail = n.via.iter().any(|v| v == "mail") && super::rust_api::emailed(app, &model);
    let database = n.via.iter().any(|v| v == "database");

    // What it says, read once it is sent.
    let mut body = String::new();
    let mut kept: Vec<(&str, &str, &str)> = Vec::new();
    if mail {
        let subject = w.text(&n.subject);
        let mut letter = R::call(w.kit("Letter") + "::new", vec![text_given(&subject)]);
        for line in &n.lines {
            let line = w.text(line);
            letter = letter.method("line", vec![text_given(&line)]);
        }
        if let Some(link) = &n.action {
            let (text, url) = (w.text(&link.text), w.text(&link.url));
            letter = letter.method("action", vec![text_given(&text), text_given(&url)]);
        }
        body.push_str(&std::mem::take(&mut w.before));
        body.push_str(&assigned("let letter =", &letter, ";", w.indent()));
        kept.push(("letter", "Letter", "an email"));
    }
    if database {
        let mut lets = String::new();
        let mut entries = String::new();
        for set in &n.data {
            let value = w.expr(&set.value);
            entries.push_str(&json_entry(&mut w, &set.field, json_value(&value), 16, &mut lets));
        }
        if let Some(notice) = &n.notice {
            let mut keys = String::new();
            let title = w.text(&notice.title);
            keys.push_str(&json_entry(&mut w, "title", title.r, 20, &mut lets));
            if !notice.body.is_empty() {
                let text = w.text(&notice.body);
                keys.push_str(&json_entry(&mut w, "body", text.r, 20, &mut lets));
            }
            let url = if !notice.url.is_empty() {
                Some(notice.url.clone())
            } else {
                // The page of the record it is about, as a path: the bell is on the same site.
                n.params
                    .iter()
                    .filter(|p| !p.optional && !p.list)
                    .find_map(|p| super::screens::record_path(app, &p.kind).map(|path| vec![Part::Lit(path), Part::Ref(format!("{}.id", p.name))]))
            };
            if let Some(url) = url {
                let url = w.text(&url);
                keys.push_str(&json_entry(&mut w, "url", url.r, 20, &mut lets));
            }
            if let Some(tone) = &notice.tone {
                keys.push_str(&format!("{}\"tone\": {},\n", " ".repeat(20), lit(tone)));
            }
            entries.push_str(&format!("                // What the bell in the app's header shows.\n                \"notice\": {{\n{keys}                }},\n"));
        }
        w.uses("serde_json", "json");
        body.push_str(&std::mem::take(&mut w.before));
        body.push_str(&lets);
        let class = super::php::notification_class_name(n);
        let notice = w.kit("Notice");
        body.push_str(&format!("        let notice = {notice}::new(\n            {},\n            json!({{\n{entries}            }}),\n        );\n", lit(&class)));
        kept.push(("notice", "Notice", "a notice kept for the bell"));
    }
    let said: Vec<&str> = kept.iter().map(|(_, _, said)| *said).collect();
    let said = said.join(" and ");

    let method = if n.queued { "queue" } else { "send" };
    let mut doc = comment(&about(app, &n.name, format!("The notification `{}`, sent to {} {whom}.", n.name, super::rust_api::article(&whom))), "", "/// ");
    doc.push_str("///\n/// What it says is read when it is sent, once the work it is sent from is kept.\n");
    let struct_text = if fields.is_empty() { format!("pub struct {name};\n") } else { format!("pub struct {name} {{\n{fields}}}\n") };
    let sending = if n.queued { "Queues it for" } else { "Sends it to" };
    let rest = if kept.is_empty() {
        // Nothing it says reaches the recipient: there is no channel to send it on.
        format!(
            "\n{doc}{struct_text}\nimpl {name} {{\n{}    pub async fn {method}(self, to: &{model}) -> laravel::Result<()> {{\n        let _ = (self, to);\n        Ok(())\n    }}\n}}\n",
            comment(&format!("{sending} {} {whom}: {} {whom} is not emailed, and it is not kept, so nothing is sent.", super::rust_api::article(&whom), super::rust_api::article(&whom)), "    ", "/// "),
        )
    } else {
        w.uses("laravel", "db");
        w.uses("laravel", "notification");
        let reads = text_reads(&n.subject, "recipient")
            || n.lines.iter().any(|l| text_reads(l, "recipient"))
            || n.action.as_ref().is_some_and(|a| text_reads(&a.text, "recipient") || text_reads(&a.url, "recipient"))
            || n.data.iter().any(|s| arg_reads(&s.value, "recipient"))
            || n.notice.as_ref().is_some_and(|x| text_reads(&x.title, "recipient") || text_reads(&x.body, "recipient") || text_reads(&x.url, "recipient"));
        let recipient = if reads { "recipient" } else { "_recipient" };
        let made: Vec<&str> = kept.iter().map(|(field, ..)| *field).collect();
        let made = if made.len() == 1 { made[0].to_string() } else { made.join(", ") };
        let struct_fields: String = kept.iter().map(|(field, ty, _)| format!("    {field}: {ty},\n")).collect();
        let mut channels = String::new();
        for (field, ty, _) in &kept {
            if !channels.is_empty() {
                channels.push('\n');
            }
            match *field {
                "letter" => channels.push_str(&format!("    fn mail(&self, _: &{model}) -> {ty} {{\n        self.letter.clone()\n    }}\n")),
                _ => {
                    w.kit("Notices");
                    channels.push_str(&format!("    #[via(Notices)]\n    fn database(&self, _: &{model}) -> {ty} {{\n        self.notice.clone()\n    }}\n"));
                }
            }
        }
        let a = super::rust_api::article(&whom);
        format!(
            "\n{doc}{struct_text}\nimpl {name} {{\n{}    pub async fn {method}(self, to: &{model}) -> laravel::Result<()> {{\n        let to = to.clone();\n        db::after_commit(move || async move {{\n            let messages = self.messages(&to).await?;\n            notification::to(&to).{method}(messages).await\n        }})\n        .await\n    }}\n\n    /// What {a} {whom} is sent, as it reads now.\n    async fn messages(&self, {recipient}: &{model}) -> laravel::Result<{messages_type}> {{\n{body}        Ok({messages_type} {{ {made} }})\n    }}\n}}\n\n/// `{}` as {a} {whom} is sent it: {said}.\npub struct {messages_type} {{\n{struct_fields}}}\n\n#[notification]\nimpl {messages_type} {{\n{channels}}}\n",
            comment(&format!("{sending} {a} {whom} once the work it is sent from is kept: {said}."), "    ", "/// "),
            n.name,
        )
    };
    let content = file(&w, &format!("The notification `{}`.", n.name), &rest);
    GenFile::new(format!("src/logic/{}.rs", snake(&name)), content)
}

/// An event's Rust type: `OrderCreatedEvent`.
fn event_type(name: &str) -> String {
    if name.ends_with("Event") {
        name.to_string()
    } else {
        format!("{name}Event")
    }
}

/// An event, announced with `dispatch` on laravel-rust's events: the record
/// it is about.
fn event_file(app: &AppManifest, e: &crate::app::EventInfo) -> GenFile {
    let ty = event_type(&e.name);
    let one = super::rust_api::lower(&e.entity);
    let a = super::rust_api::article(&one);
    let mut w = Writer::new(app, &e.name, None, &[], 0);
    w.uses("laravel::event", "Event");
    w.model(&e.entity);
    let rest = format!(
        "\n/// Announced when {a} {one} is {}, once the write is kept.\n#[derive(Event)]\npub struct {ty} {{\n    pub record: {},\n}}\n",
        e.on, e.entity,
    );
    let content = file(&w, &format!("The event `{}`.", e.name), &rest);
    GenFile::new(format!("src/logic/{}.rs", snake(&ty)), content)
}

/// An observer's listener for a moment of a model: `order_observer_created`.
fn observer_fn(o: &crate::app::ObserverInfo, moment: &str) -> String {
    format!("{}_{moment}", snake(&o.name))
}

/// An observer: a listener of laravel-rust's model events for each moment
/// something listens to, which announces the app's event. A model event
/// waits for the transaction it is written in, as PHP's observer does with
/// `ShouldHandleEventsAfterCommit`.
fn observer_file(app: &AppManifest, o: &crate::app::ObserverInfo) -> (GenFile, Vec<String>) {
    let one = super::rust_api::lower(&o.entity);
    let a = super::rust_api::article(&one);
    let mut w = Writer::new(app, &o.name, None, &[], 0);
    w.uses("laravel::event", "Event");
    w.uses("laravel::event", "listener");
    w.model(&o.entity);
    let mut funcs = String::new();
    let mut names = Vec::new();
    for (moment, name) in &o.announces {
        if app.event(name).is_none() {
            continue;
        }
        let kind = crate::names::studly(moment);
        let ty = event_type(name);
        w.uses("laravel::model", &kind);
        w.uses("super", &ty);
        let func = observer_fn(o, moment);
        let told = R::call(w.kit("event_announced"), vec![R::text(name), R::atom("event.model.id")]);
        funcs.push_str(&format!(
            "\n/// Announces `{name}` when {a} {one} is {moment}.\n#[listener]\npub async fn {func}(event: Event<{kind}<{}>>) -> laravel::Result<()> {{\n{}{}}}\n",
            o.entity,
            statement(&told, ";", 4),
            statement(&R::Await(Box::new(R::Struct(ty, vec![("record".into(), R::atom("event.model.clone()"))]).method("dispatch", vec![]))), "", 4),
        ));
        names.push(func);
    }
    let about = format!(
        "The observer `{}`: it announces writes to {one} records. A write inside a transaction is announced once the writes are kept, and not at all if they are undone, as in every language Highlevel writes.",
        o.name
    );
    let content = file(&w, &about, &funcs);
    (GenFile::new(format!("src/logic/{}.rs", snake(&o.name)), content), names)
}

/// A job as something that starts it gives it the record an event is
/// about: as its first value, the others as they start.
fn job_given(app: &AppManifest, job: &crate::app::JobInfo, entity: &str, record: R) -> R {
    let ty = job_type(&job.name);
    if job.params.is_empty() {
        return R::atom(ty);
    }
    let mut w = Writer::new(app, &job.name, None, &[], 0);
    let fields = job
        .params
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let target = Ty::of(&p.ty());
            let value = if i == 0 {
                let given = Expr::new(record.clone(), Ty::Record(entity.to_string()), Hold::Place);
                w.convert(given, &target, Mode::Pass)
            } else {
                w.convert(Expr::nothing(), &target, Mode::Pass)
            };
            (local(&p.name), value)
        })
        .collect();
    R::Struct(ty, fields)
}

/// A listener: a function laravel-rust's events call with the event it
/// listens to, which starts its job for the record. It runs once the work
/// the event is announced from is kept.
fn listener_file(app: &AppManifest, l: &crate::app::ListenerInfo) -> GenFile {
    let ty = event_type(&l.event);
    let mut w = Writer::new(app, &l.name, None, &[], 0);
    w.uses("laravel::event", "Event");
    w.uses("laravel::event", "listener");
    w.uses("super", &ty);
    let entity = app.event(&l.event).map(|e| e.entity.clone()).unwrap_or_default();
    let func = snake(&l.name);
    let (body, how) = match app.job(&l.job) {
        Some(job) => {
            w.uses("super", &job_type(&job.name));
            let value = job_given(app, job, &entity, R::atom("event.record"));
            if l.run == "sync" {
                let ran = R::call(w.kit("in_place"), vec![value.method("dispatch_sync", vec![])]);
                (statement(&R::Await(Box::new(ran)), "", 4), "runs")
            } else {
                let mut body = statement(&value.method("dispatch", vec![]).awaited(), ";", 4);
                body.push_str("    Ok(())\n");
                (body, "starts")
            }
        }
        None => ("    Ok(())\n".to_string(), "starts"),
    };
    let rest = format!(
        "\n/// `{}` {how} `{}` for the record `{ty}` announces.\n#[listener]\npub async fn {func}(event: Event<{ty}>) -> laravel::Result<()> {{\n{body}}}\n",
        l.name,
        job_type(&l.job),
    );
    let content = file(&w, &format!("The listener `{}`.", l.name), &rest);
    GenFile::new(format!("src/logic/{func}.rs"), content)
}

/// A command: `job:prune-drafts` runs its job here, or with `--queue` hands
/// it to the queue's workers, as PHP's artisan command does.
fn command_file(app: &AppManifest, c: &crate::app::CommandInfo) -> GenFile {
    let mut w = Writer::new(app, &c.name, None, &[], 0);
    w.uses("laravel::console", "Console");
    w.uses("laravel::console", "command");
    let func = snake(&c.name);
    let ty = job_type(&c.job);
    let body = match app.job(&c.job) {
        Some(job) if job.params.is_empty() => {
            w.uses("super", &ty);
            let in_place = w.kit("in_place");
            format!(
                "    if queue {{\n        {ty}.dispatch().await?;\n        console.line({});\n        return Ok(());\n    }}\n    {in_place}({ty}.dispatch_sync()).await?;\n    console.line({});\n    Ok(())\n",
                lit(&format!("{} was handed to the queue.", c.job)),
                lit(&format!("{} ran.", c.job)),
            )
        }
        // A job that is given values is not started from a command.
        _ => "    let _ = (queue, console);\n    Ok(())\n".to_string(),
    };
    let rest = format!(
        "\n/// Run the {} job\n#[command({})]\npub async fn {func}(\n    /// Hand the job to the queue workers instead of running it here\n    #[arg(long)]\n    queue: bool,\n    console: &mut Console,\n) -> laravel::Result<()> {{\n{body}}}\n",
        c.job,
        lit(&c.signature),
    );
    let content = file(&w, &format!("The command `{}`, which runs the job `{}`.", c.signature, c.job), &rest);
    GenFile::new(format!("src/logic/{func}.rs"), content)
}

/// When the app's jobs run on their own, on laravel-rust's scheduler, each
/// task named as PHP names it. The scheduler keeps UTC; a task kept in
/// another zone is scheduled at the UTC hours it can fall on and asks each
/// of them whether it is due on that zone's clock, so a change of the
/// clocks moves it as it moves PHP's.
fn schedule_file(app: &AppManifest) -> GenFile {
    let mut w = Writer::new(app, "schedule", None, &[], 0);
    w.uses("laravel::schedule", "self");
    w.uses("laravel::schedule", "Schedule");
    let mut body = String::new();
    for (i, s) in app.schedules.iter().enumerate() {
        let Some(job) = app.job(&s.job) else { continue };
        if s.paused {
            body.push_str(&format!("    // paused: {} -> job {}\n", s.when, s.job));
            continue;
        }
        let ty = job_type(&job.name);
        let zone = if s.timezone == "UTC" { String::new() } else { format!(", in {}", s.timezone) };
        if !job.params.is_empty() {
            body.push_str(&format!("    // {}{zone}: the job {} is given values a schedule does not give\n", s.when, s.job));
            continue;
        }
        w.uses("super", &ty);
        let start = if s.run == "sync" {
            let ran = R::call(w.kit("in_place"), vec![R::atom(&ty).method("dispatch_sync", vec![])]);
            R::atom("schedule").method("call", vec![R::Closure("||".into(), Box::new(ran))])
        } else {
            R::atom("schedule").method("job", vec![R::atom(&ty)])
        };
        let mut task = start.method("name", vec![R::text(&format!("highlevel:{}:{}", job.name, i + 1))]);
        if s.timezone == "UTC" {
            task = task.method("cron", vec![R::text(&s.cron)]);
        } else {
            let (cron_utc, cron_in) = (w.kit("cron_utc"), w.kit("cron_in"));
            let (cron, zone) = (R::text(&s.cron), R::text(&s.timezone));
            task = task
                .method("cron", vec![R::call(cron_utc, vec![cron.clone(), zone.clone()])])
                .method("when", vec![R::call(cron_in, vec![cron, zone])]);
        }
        if s.overlap == "skip" {
            task = task.method("without_overlapping", vec![]);
        }
        if s.servers == "one" {
            task = task.method("on_one_runner", vec![]);
        }
        // One after another in the order they are written, as PHP's scheduler
        // runs them, where Rust's would start them all at once.
        task = task.method("blocking", vec![]);
        if !body.is_empty() {
            body.push('\n');
        }
        body.push_str(&format!("    // {}{zone}\n", s.when));
        body.push_str(&statement(&task, ";", 4));
    }
    let rest = format!(
        "\n/// When the app's jobs run on their own, as its entries say.\n#[schedule::tasks]\nfn schedule(schedule: &mut Schedule) {{\n{body}}}\n"
    );
    let content = file(&w, "The app's schedule.", &rest);
    GenFile::new("src/logic/schedule.rs", content)
}

/// The native functions, written by hand in highlevel/native/, as modules of the logic.
fn native_file(app: &AppManifest) -> GenFile {
    let mut text = format!(
        "{HEADER}//! The native functions, each written by hand in highlevel/native/. A function whose body is not written\n//! yet fails, saying where to write it.\n"
    );
    for n in &app.services {
        text.push_str(&format!("\n#[path = \"../../highlevel/native/{0}.rs\"]\nmod {0};\n", n.name));
    }
    if !app.services.is_empty() {
        text.push('\n');
    }
    for n in &app.services {
        text.push_str(&format!("pub use {0}::{0};\n", n.name));
    }
    GenFile::new("src/logic/native.rs", text)
}

/// The module of the logic: its files, and the models as the steps read them.
fn logic_module(app: &AppManifest, files: &[(String, Vec<String>)]) -> GenFile {
    let mut text = format!(
        "{HEADER}{}\n",
        comment(
            "The app's logic, written from its entries: the actions its endpoints are served by, the jobs they dispatch and the notifications they send, the events the app announces and what listens to them, its commands and its schedule.",
            "",
            "//! "
        )
    );
    let mut modules: Vec<(String, String)> = files.iter().map(|(module, _)| (module.clone(), format!("mod {module};\n"))).collect();
    if !app.services.is_empty() {
        modules.push(("native".into(), "pub mod native;\n".into()));
    }
    modules.sort();
    for (_, line) in modules {
        text.push_str(&line);
    }
    text.push('\n');
    let mut exports: Vec<String> = files
        .iter()
        .filter(|(_, items)| !items.is_empty())
        .map(|(module, items)| match items.as_slice() {
            [item] => format!("pub use {module}::{item};\n"),
            _ => format!("pub use {module}::{{{}}};\n", items.join(", ")),
        })
        .collect();
    exports.sort();
    for line in exports {
        text.push_str(&line);
    }
    let mut models: Vec<&str> = app.entities.iter().map(|e| e.name.as_str()).collect();
    models.push(USER);
    models.sort_unstable();
    let names: BTreeSet<String> = models.iter().map(|m| m.to_string()).collect();
    let steps: BTreeSet<String> = ["Held", "Plain"].iter().map(|s| s.to_string()).collect();
    text.push_str(&format!("\n{}", uses(&[], &[("crate::highlevel::steps", &steps), ("crate::models", &names)])));
    for model in models {
        text.push_str(&format!(
            "\n/// {a} {model} is read by the steps as the record it is.\nimpl Plain for {model} {{\n    fn plain(&self) -> Held {{\n        Held::Record({}, self.id)\n    }}\n}}\n",
            lit(model),
            a = if super::rust_api::article(&super::rust_api::lower(model)) == "an" { "An" } else { "A" },
        ));
    }
    GenFile::new("src/logic/mod.rs", text)
}

/// A native function's Rust body as it starts: a function of the app's
/// logic that compiles, and says it is not written yet until it is.
pub fn native_stub(n: &ServiceInfo) -> String {
    let mut models = BTreeSet::new();
    let mut params = Vec::new();
    let mut names = Vec::new();
    for p in &n.params {
        let ty = Ty::of(&p.ty());
        if let Some(model) = ty.record().map(str::to_string).or(match &ty {
            Ty::Records(model) => Some(model.clone()),
            _ => None,
        }) {
            models.insert(model);
        }
        let name = local(&p.name);
        params.push(format!("{name}: {}", ty.borrowed()));
        names.push(name);
    }
    let returned = n.returns.as_ref().map(Ty::of);
    if let Some(model) = returned.as_ref().and_then(|ty| match ty {
        Ty::Record(m) | Ty::MaybeRecord(m) | Ty::Records(m) => Some(m.clone()),
        _ => None,
    }) {
        models.insert(model);
    }
    let mut kit = BTreeSet::new();
    for ty in n.params.iter().map(|p| Ty::of(&p.ty())).chain(returned.clone()) {
        if matches!(ty, Ty::Decimal | Ty::Money | Ty::Moment | Ty::Day | Ty::Tags | Ty::Pairs) {
            kit.insert(ty.rust());
        }
    }
    let ret = returned.map(|ty| ty.rust()).unwrap_or_else(|| "()".to_string());
    let steps: BTreeSet<String> = ["not_written".to_string()].into();
    let imports = uses(&[], &[("crate::highlevel", &kit), ("crate::highlevel::steps", &steps), ("crate::models", &models)]);
    let unused = match names.as_slice() {
        [] => String::new(),
        [one] => format!("    let _ = {one};\n"),
        many => format!("    let _ = ({});\n", many.join(", ")),
    };
    format!(
        "//! The native function `{name}`, declared in highlevel/ as:\n//!\n//! ```text\n//! {sig}\n//! ```\n//!\n//! This is its Rust body: replace the lines that say it is not written yet. It runs in the request or job that\n//! calls it, inside its transaction where it has one.\n\n{imports}\n{}{unused}    Err(not_written({}))\n}}\n",
        signature(&format!("pub async fn {name}", name = n.name), &params, &format!("laravel::Result<{ret}>"), 0),
        lit(&n.name),
        name = n.name,
        sig = super::php::signature(n),
    )
}

/// Whether the app has logic to write: actions, or what it does in the background.
pub(super) fn has_logic(app: &AppManifest) -> bool {
    !(app.actions.is_empty()
        && app.jobs.is_empty()
        && app.notifications.is_empty()
        && app.events.is_empty()
        && app.listeners.is_empty()
        && app.commands.is_empty()
        && app.schedules.is_empty())
}

/// The app's logic: an action a file, a job, a notification, an event, an
/// observer, a listener and a command a file each, its schedule, the native
/// functions, and the module that holds them. None for an app with none.
pub(super) fn generate(app: &AppManifest) -> Vec<GenFile> {
    if !has_logic(app) {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut files: Vec<(String, Vec<String>)> = Vec::new();
    for a in &app.actions {
        out.push(action_file(app, a).of("actions", &a.name));
        files.push((snake(&a.name), vec![action_fn(&a.name)]));
    }
    for j in &app.jobs {
        out.push(job_file(app, j).of("jobs", &j.name));
        files.push((snake(&job_type(&j.name)), vec![job_type(&j.name)]));
    }
    for n in &app.notifications {
        out.push(notification_file(app, n).of("notifications", &n.name));
        let ty = notification_type(&n.name);
        let messages = format!("{}Messages", n.name.strip_suffix("Notification").unwrap_or(&n.name));
        let sent = n.via.iter().any(|v| v == "database") || (n.via.iter().any(|v| v == "mail") && super::rust_api::emailed(app, &n.to));
        files.push((snake(&ty), if sent { vec![messages, ty] } else { vec![ty] }));
    }
    for e in &app.events {
        out.push(event_file(app, e).of("events", &e.name));
        files.push((snake(&event_type(&e.name)), vec![event_type(&e.name)]));
    }
    for o in &app.observers {
        let (file, names) = observer_file(app, o);
        out.push(file);
        files.push((snake(&o.name), names));
    }
    for l in &app.listeners {
        out.push(listener_file(app, l).of("listeners", &l.name));
        files.push((snake(&l.name), vec![snake(&l.name)]));
    }
    // A command is run by its name, and `#[command]` names a type after its function: it is not exported.
    for c in &app.commands {
        out.push(command_file(app, c).of("commands", &c.name));
        files.push((snake(&c.name), Vec::new()));
    }
    if !app.schedules.is_empty() {
        out.push(schedule_file(app));
        files.push(("schedule".into(), Vec::new()));
    }
    files.sort();
    if !app.services.is_empty() {
        out.push(native_file(app));
    }
    out.push(logic_module(app, &files));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::ParamInfo;

    fn service(params: &[(&str, &str)], returns: Option<&str>) -> ServiceInfo {
        ServiceInfo {
            name: "send_receipt".into(),
            kind: "native".into(),
            params: params.iter().map(|(n, t)| ParamInfo { name: n.to_string(), kind: t.to_string(), optional: false, list: false }).collect(),
            returns: returns.map(|t| TypeInfo { kind: t.into(), optional: false, list: false }),
            uses: Vec::new(),
        }
    }

    #[test]
    fn a_native_stub_compiles_and_says_where_to_write_it() {
        let stub = native_stub(&service(&[("order", "Order")], None));
        assert!(stub.contains("use crate::highlevel::steps::not_written;\nuse crate::models::Order;\n"), "{stub}");
        assert!(stub.contains("pub async fn send_receipt(order: &Order) -> laravel::Result<()> {\n    let _ = order;\n    Err(not_written(\"send_receipt\"))\n}\n"), "{stub}");
        let none = native_stub(&service(&[], Some("integer")));
        assert!(none.contains("pub async fn send_receipt() -> laravel::Result<i64> {\n    Err(not_written(\"send_receipt\"))\n}\n"), "{none}");
    }

    #[test]
    fn names_that_are_rusts_or_the_bridges_are_given_others() {
        assert_eq!(local("unit_price"), "unit_price");
        assert_eq!(local("count"), "count_value");
        assert_eq!(local("type"), "type_value");
        assert_eq!(action_fn("ShipPaidOrders"), "ship_paid_orders");
        assert_eq!(float_literal("10000"), "10000.0");
        assert_eq!(escaped("{a}"), "{{a}}");
    }

    fn arg(value: serde_json::Value) -> Arg {
        let (arg, problems) = crate::logic::parse_arg(&value);
        assert!(problems.is_empty(), "{problems:?}");
        arg
    }

    #[test]
    fn values_meet_as_php_reads_them() {
        let app = AppManifest::default();
        let mut w = Writer::new(&app, "Job", None, &[], 1);
        w.bind("quantity", R::atom("quantity"), Ty::Int, Hold::Local);
        w.bind("price", R::atom("price"), Ty::Money, Hold::Local);
        w.bind("status", R::atom("status"), Ty::Text, Hold::Local);
        w.bind("total", R::atom("total"), Ty::Float, Hold::Local);
        let code = |w: &mut Writer, value: serde_json::Value| w.expr(&arg(value)).r.flat();
        assert_eq!(code(&mut w, serde_json::json!({"call": "num.multiply", "args": ["$quantity", "$price"]})), "quantity as f64 * price.float()");
        assert_eq!(code(&mut w, serde_json::json!({"call": "num.add", "args": ["$quantity", 1]})), "quantity + 1");
        assert_eq!(code(&mut w, serde_json::json!({"call": "is.not", "args": [{"call": "is.equal", "args": ["$status", "draft"]}]})), "status != \"draft\"");
        // A text that reads as a number is compared as PHP compares one.
        assert_eq!(code(&mut w, serde_json::json!({"call": "is.equal", "args": ["$status", "1"]})), "same(&status, \"1\")");
        assert_eq!(code(&mut w, serde_json::json!({"call": "is.greater", "args": ["$total", 10000]})), "total > 10000.0");
        assert_eq!(code(&mut w, serde_json::json!({"call": "is.greater", "args": ["$price", 5]})), "compare(&price, &5_i64).is_gt()");
        assert_eq!(code(&mut w, serde_json::json!({"text": "Paid: {price} for {status}"})), "format!(\"Paid: {} for {}\", text_of(&price), status)");
        assert_eq!(code(&mut w, serde_json::json!({"call": "str.join", "args": ["Count: ", "$quantity"]})), "format!(\"Count: {}\", quantity)");
        // A name no step gives reads as nothing, which is empty in a text.
        assert_eq!(code(&mut w, serde_json::json!({"text": "{a} costs"})), "\" costs\"");
        let used: Vec<&String> = w.uses.iter().flat_map(|(_, names)| names).collect();
        assert_eq!(used, ["compare", "same", "text_of"]);
    }

    #[test]
    fn a_number_written_in_the_steps_says_its_type_to_the_bridge() {
        let app = AppManifest::default();
        let mut w = Writer::new(&app, "Job", None, &[], 1);
        w.bind("status", R::atom("status"), Ty::Text, Hold::Local);
        let code = |w: &mut Writer, value: serde_json::Value| w.expr(&arg(value)).r.flat();
        // Rust would read a bare `6` as an `i32`, which the bridge does not take.
        assert_eq!(code(&mut w, serde_json::json!({"call": "str.pad_left", "args": ["$status", 6, "0"]})), "pad_left(&status, &6_i64, \"0\")?");
        assert_eq!(code(&mut w, serde_json::json!({"call": "str.limit", "args": ["$status", 2.5]})), "limit(&status, &2.5_f64)?");
        // An object put together names no type, so imports nothing for one.
        code(&mut w, serde_json::json!({"status": "$status", "tags": ["$status", "web"]}));
        assert!(!w.uses.iter().any(|(path, _)| path == "serde_json"), "{:?}", w.uses);
        // A whole number in one is stored as an `i64` too.
        let put = code(&mut w, serde_json::json!({"status": "$status", "max_tokens": 1024}));
        assert!(put.contains("stored(&1024_i64)"), "{put}");
        // And so in a comparison.
        assert_eq!(code(&mut w, serde_json::json!({"call": "is.equal", "args": [{"call": "json.decode", "args": ["$status"]}, 409]})), "same(&json_decode(&status), &409_i64)");
        // `null` written out is `Value::Null`, and brings `Value` in.
        assert_eq!(code(&mut w, serde_json::json!(null)), "Value::Null");
        assert!(w.uses.iter().any(|(path, names)| path == "serde_json" && names.contains("Value")), "{:?}", w.uses);
    }

    #[test]
    fn a_record_changed_by_a_value_it_holds_reads_the_value_first() {
        let project = crate::project::Project::locate(Some(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/shop")))).unwrap();
        let (source, diags) = crate::source::load(&project.sources().unwrap());
        assert!(diags.is_empty(), "{diags:?}");
        let app = crate::app::from_source(&source).unwrap();
        let (steps, problems) = crate::logic::parse(&[
            serde_json::json!({"update": "$order", "set": {"note": {"text": "was {order.total}"}}}),
            serde_json::json!({"call": "num.add", "args": ["$order.total", 1], "as": "more"}),
            serde_json::json!({"return": "$more", "when": {"call": "is.greater", "args": ["$more", 5]}}),
        ]);
        assert!(problems.is_empty(), "{problems:?}");
        let mut w = Writer::new(&app, "Bump", Some(Ty::Float), &steps, 1);
        w.bind("order", R::atom("order"), Ty::Record("Order".into()), Hold::Lent);
        let body = w.body(&steps, false);
        let read_first = "    let note = format!(\"was {}\", text_of(&order.total));\n    order.update().note(note).await?;\n";
        assert!(body.starts_with(read_first), "{body}");
        assert!(body.contains("    let more = order.total.float() + 1.0;\n    if more > 5.0 {\n        return Ok(more);\n    }\n    Ok(0.0)\n"), "{body}");
    }

    fn shop() -> AppManifest {
        let project = crate::project::Project::locate(Some(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/shop")))).unwrap();
        let (source, diags) = crate::source::load(&project.sources().unwrap());
        assert!(diags.is_empty(), "{diags:?}");
        crate::app::from_source(&source).unwrap()
    }

    /// A record that may not be there, given back where the action's is.
    #[test]
    fn a_record_found_is_given_back_where_one_must_be() {
        let app = shop();
        let (steps, problems) = crate::logic::parse(&[
            serde_json::json!({"first": "Order", "where": {"number": "$number"}, "as": "found"}),
            serde_json::json!({"return": "$found"}),
        ]);
        assert!(problems.is_empty(), "{problems:?}");
        let mut w = Writer::new(&app, "Find", Some(Ty::Record("Order".into())), &steps, 1);
        w.bind("number", R::atom("number"), Ty::Text, Hold::Lent);
        let body = w.body(&steps, false);
        // A record that is not there is the server's failure, not a default one.
        assert!(body.ends_with("    found.clone().ok_or_else(|| fail(500, \"Server Error\"))\n"), "{body}");
    }

    #[test]
    fn the_signed_in_users_role_is_read_when_a_policy_names_one() {
        let app = shop();
        assert!(app.uses_roles());
        let (steps, problems) = crate::logic::parse(&[
            serde_json::json!({"call": "auth.user", "args": [], "as": "user"}),
            serde_json::json!({"fail": "Admins only.", "status": 403, "when": {"call": "is.not", "args": [{"call": "is.equal", "args": ["$user.role", "admin"]}]}}),
        ]);
        assert!(problems.is_empty(), "{problems:?}");
        let mut w = Writer::new(&app, "Gate", None, &steps, 1);
        let body = w.body(&steps, false);
        assert!(body.contains("    if !same(&user.as_ref().map(|m| stored(&m.role)).unwrap_or_default(), \"admin\") {\n"), "{body}");
    }
}
