//! Steps as Go: the body of an action, of a job's `Handle`, and the texts
//! and data of a notification.
//!
//! Every step becomes the statement a Go developer writes by hand on
//! go.laravel.com: a query is a `model.Query`, `dispatch` is
//! `queue.Dispatch`, `each` is a `for` over the records, and a call that can
//! fail is followed by its `if err != nil`. A value is held as the models
//! hold it. Where PHP's rules for a value are not Go's (what is equal, what
//! counts as true, how a number reads in a text), a bridge of
//! `internal/highlevel` reads it as PHP does, so the app answers alike in
//! every language. Expressions are printed as gofmt prints them.

use super::go::{go_field, go_name, param_name, quote, starting_value};
use super::php::term;
use crate::app::{AppManifest, FieldInfo, TypeInfo};
use crate::logic::{Arg, Call, Cond, Does, Part, Set, Sort, Step};
use crate::names::{snake, studly};
use serde_json::Value as Json;
use std::collections::BTreeSet;

// ---------------------------------------------------------------- Go expressions

/// A Go expression, kept as a tree so that it prints as gofmt prints it:
/// `a + b` alone, `a+b == c` beside a comparison, `f(x, a+b)` among
/// arguments.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum G {
    /// Printed as it is: a name, a literal.
    Atom(String),
    /// `f(a, b)`: the function is an expression of its own.
    Call(Box<G>, Vec<G>),
    /// `x.Name`, `x.Sum[V]`.
    Select(Box<G>, String),
    Bin(&'static str, Box<G>, Box<G>),
    Not(Box<G>),
    Paren(Box<G>),
    /// `T{a, b}`, `T{Key: value}`.
    Composite(String, Vec<(Option<String>, G)>),
    /// A function of one statement: `func(m *models.Order) any { return m.Status }`.
    Lambda(String, Box<G>),
}

fn precedence(op: &str) -> usize {
    match op {
        "||" => 1,
        "&&" => 2,
        "==" | "!=" | "<" | "<=" | ">" | ">=" => 3,
        "+" | "-" | "|" | "^" => 4,
        _ => 5,
    }
}

fn reduce(depth: usize) -> usize {
    depth.saturating_sub(1).max(1)
}

impl G {
    pub fn atom(text: impl Into<String>) -> G {
        G::Atom(text.into())
    }

    pub fn call(function: impl Into<String>, args: Vec<G>) -> G {
        G::Call(Box::new(G::Atom(function.into())), args)
    }

    /// A method called on what an expression is.
    pub fn method(self, name: &str, args: Vec<G>) -> G {
        G::Call(Box::new(G::Select(Box::new(self), name.to_string())), args)
    }

    pub fn select(self, name: &str) -> G {
        G::Select(Box::new(self), name.to_string())
    }

    /// `a op b`, with the brackets Go needs around either side.
    pub fn bin(op: &'static str, a: G, b: G) -> G {
        let p = precedence(op);
        let a = match a {
            G::Bin(o, ..) if precedence(o) < p => G::Paren(Box::new(a)),
            other => other,
        };
        let b = match b {
            G::Bin(o, ..) if precedence(o) <= p => G::Paren(Box::new(b)),
            other => other,
        };
        G::Bin(op, Box::new(a), Box::new(b))
    }

    pub fn not(a: G) -> G {
        match a {
            G::Bin(..) => G::Not(Box::new(G::Paren(Box::new(a)))),
            other => G::Not(Box::new(other)),
        }
    }

    pub fn nil() -> G {
        G::atom("nil")
    }

    fn is_name(&self) -> bool {
        matches!(self, G::Atom(text) if text.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.'))
    }

    /// The expression where a statement holds it: `x := …`, `return …`, `if …`.
    pub fn go(&self) -> String {
        self.print(0, 1)
    }

    fn print(&self, prec1: usize, depth: usize) -> String {
        match self {
            G::Atom(text) => text.clone(),
            G::Call(function, args) => {
                let depth = if args.len() > 1 { depth + 1 } else { depth };
                let args: Vec<String> = args.iter().map(|a| a.print(0, depth)).collect();
                format!("{}({})", function.print(7, depth), args.join(", "))
            }
            G::Select(x, name) => format!("{}.{name}", x.print(7, depth)),
            G::Bin(op, x, y) => {
                let depth = depth.max(1);
                let prec = precedence(op);
                let blank = prec < self.cutoff(depth);
                let left = x.print(prec, depth + diff_prec(x, prec));
                let right = y.print(prec + 1, depth + 1);
                let text = if blank { format!("{left} {op} {right}") } else { format!("{left}{op}{right}") };
                if prec < prec1 {
                    format!("({text})")
                } else {
                    text
                }
            }
            G::Not(x) => format!("!{}", x.print(6, depth)),
            G::Paren(x) => match x.as_ref() {
                G::Paren(_) => x.print(0, depth),
                inner => format!("({})", inner.print(0, reduce(depth))),
            },
            G::Composite(ty, items) => {
                let items: Vec<String> = items
                    .iter()
                    .map(|(key, value)| match key {
                        Some(key) => format!("{key}: {}", value.print(0, 1)),
                        None => value.print(0, 1),
                    })
                    .collect();
                format!("{ty}{{{}}}", items.join(", "))
            }
            G::Lambda(head, body) => format!("{head} {{ return {} }}", body.print(0, 1)),
        }
    }

    /// The precedence below which an operator has spaces around it, as gofmt
    /// works it out for a whole expression.
    fn cutoff(&self, depth: usize) -> usize {
        let (has4, has5) = self.walk();
        match (has4 && has5, depth == 1) {
            (true, true) => 5,
            (true, false) => 4,
            (false, true) => 6,
            (false, false) => 4,
        }
    }

    fn walk(&self) -> (bool, bool) {
        let G::Bin(op, x, y) = self else { return (false, false) };
        let p = precedence(op);
        let (mut has4, mut has5) = (p == 4, p == 5);
        if let G::Bin(o, ..) = x.as_ref() {
            if precedence(o) >= p {
                let (a, b) = x.walk();
                has4 |= a;
                has5 |= b;
            }
        }
        if let G::Bin(o, ..) = y.as_ref() {
            if precedence(o) > p {
                let (a, b) = y.walk();
                has4 |= a;
                has5 |= b;
            }
        }
        (has4, has5)
    }
}

fn diff_prec(x: &G, prec: usize) -> usize {
    match x {
        G::Bin(op, ..) if precedence(op) == prec => 0,
        _ => 1,
    }
}

// ---------------------------------------------------------------- types

/// A value's Go type, as the models and the native functions hold it.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Ty {
    Text,
    MaybeText,
    Int,
    MaybeInt,
    Float,
    Bool,
    MaybeBool,
    Decimal,
    Money,
    Moment,
    Day,
    /// When a record was made or changed: `*time.Time`.
    Stamp,
    Tags,
    Pairs,
    /// A record that is there: `*models.Order`.
    Record(String),
    /// A record that may not be: nil for none.
    MaybeRecord(String),
    /// Records: `[]models.Order`.
    Records(String),
    /// A list of plain values: `[]int64`.
    List(Box<Ty>),
    /// A number written out, whole or not: Go gives it the type of where it goes.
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
    pub fn field(f: &FieldInfo) -> Ty {
        let maybe = f.optional;
        match f.kind.as_str() {
            "integer" if maybe => Ty::MaybeInt,
            "integer" => Ty::Int,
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

    pub fn go(&self) -> String {
        match self {
            Ty::Text => "string".into(),
            Ty::MaybeText => "*string".into(),
            Ty::Int | Ty::Number(true) => "int64".into(),
            Ty::MaybeInt => "*int64".into(),
            Ty::Float | Ty::Number(false) => "float64".into(),
            Ty::Bool => "bool".into(),
            Ty::MaybeBool => "*bool".into(),
            Ty::Decimal => "highlevel.Decimal".into(),
            Ty::Money => "highlevel.Money".into(),
            Ty::Moment => "highlevel.Moment".into(),
            Ty::Day => "highlevel.Day".into(),
            Ty::Stamp => "*time.Time".into(),
            Ty::Tags => "highlevel.Tags".into(),
            Ty::Pairs => "highlevel.Pairs".into(),
            Ty::Record(model) | Ty::MaybeRecord(model) => format!("*models.{model}"),
            Ty::Records(model) => format!("[]models.{model}"),
            Ty::List(item) => format!("[]{}", item.go()),
            Ty::Nothing | Ty::Any => "any".into(),
        }
    }

    /// Nothing of the type, as Go writes it.
    pub fn zero(&self) -> String {
        match self {
            Ty::Text => "\"\"".into(),
            Ty::Int | Ty::Float | Ty::Number(_) => "0".into(),
            Ty::Bool => "false".into(),
            Ty::Decimal | Ty::Money | Ty::Moment | Ty::Day => format!("{}{{}}", self.go()),
            _ => "nil".into(),
        }
    }

    fn numeric(&self) -> bool {
        matches!(self, Ty::Int | Ty::Float | Ty::Number(_))
    }

    fn whole(&self) -> bool {
        matches!(self, Ty::Int | Ty::Number(true))
    }

    /// A value Go reads as PHP does without a bridge.
    fn plain(&self) -> bool {
        matches!(self, Ty::Text | Ty::Int | Ty::Float | Ty::Number(_) | Ty::Bool | Ty::Decimal | Ty::Money)
    }
}

/// A value and its type.
#[derive(Clone, Debug)]
pub(super) struct Expr {
    pub g: G,
    pub ty: Ty,
}

impl Expr {
    fn new(g: G, ty: Ty) -> Expr {
        Expr { g, ty }
    }

    fn nothing() -> Expr {
        Expr::new(G::nil(), Ty::Nothing)
    }

    /// A text written out that PHP never reads as a number.
    fn is_word(&self) -> bool {
        match (&self.g, &self.ty) {
            (G::Atom(text), Ty::Text) if text.starts_with('"') => {
                let inner = serde_json::from_str::<String>(text).unwrap_or_default();
                inner.trim().parse::<f64>().is_err()
            }
            _ => false,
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

/// Names the code Highlevel writes uses for itself, or that Go has already:
/// a step's name that is one of them is given another.
const RESERVED: [&str; 58] = [
    "break", "case", "chan", "const", "continue", "default", "defer", "else", "fallthrough", "for", "func", "go", "goto", "if", "import", "interface",
    "map", "package", "range", "return", "select", "struct", "switch", "type", "var", "ctx", "err", "result", "j", "n", "m", "recipient", "context",
    "db", "model", "models", "queue", "notification", "highlevel", "native", "strings", "math", "time", "mail", "errors", "any", "bool", "string",
    "int64", "float64", "len", "min", "max", "nil", "true", "false", "append", "new",
];

/// A Go name for a step's name: `unit_price` -> `unitPrice`.
fn local(name: &str) -> String {
    let name = param_name(name);
    if RESERVED.contains(&name.as_str()) {
        format!("{name}Value")
    } else {
        name
    }
}

/// Whether a step, or any it holds, reads a name.
pub(super) fn mentions(step: &Step, name: &str) -> bool {
    let arg = |a: &Arg| arg_mentions(a, name);
    let args = |list: &[Arg]| list.iter().any(|a| arg_mentions(a, name));
    let conds = |list: &[Cond]| list.iter().any(|c| args(&c.args));
    let sets = |list: &[Set]| list.iter().any(|s| arg(&s.value));
    let path = |p: &str| p.split('.').next() == Some(name);
    let steps = |list: &[Step]| list.iter().any(|s| mentions(s, name));
    step.when.as_ref().is_some_and(arg)
        || match &step.does {
            Does::Call { call, .. } => args(&call.args),
            Does::If { cond, then, otherwise } => arg(cond) || steps(then) || steps(otherwise),
            Does::Each { list, steps: inner, .. } => arg(list) || steps(inner),
            Does::Find { id, .. } => arg(id),
            Does::First { conds: c, .. } | Does::Query { conds: c, .. } | Does::Count { conds: c, .. } | Does::Aggregate { conds: c, .. } => conds(c),
            Does::Create { set, .. } => sets(set),
            Does::Update { record, set } => path(record) || sets(set),
            Does::Delete { record } => path(record),
            Does::Dispatch { args: a, .. } => args(a),
            Does::Notify { to, args: a, .. } => arg(to) || args(a),
            Does::Return { value } => arg(value),
            Does::Stop => false,
            Does::Fail { message, .. } => arg(message),
        }
}

fn arg_mentions(arg: &Arg, name: &str) -> bool {
    match arg {
        Arg::Ref(path) => path.split('.').next() == Some(name),
        Arg::Value(_) => false,
        Arg::Text(parts) => parts.iter().any(|p| matches!(p, Part::Ref(path) if path.split('.').next() == Some(name))),
        Arg::Call(_) | Arg::Map(_) | Arg::List(_) => arg.inner().iter().any(|a| arg_mentions(a, name)),
    }
}

/// Whether steps always end before what follows them: Go wants nothing
/// written after a `return`.
pub(super) fn ends(steps: &[Step]) -> bool {
    match steps.last() {
        Some(step) if step.when.is_none() => match &step.does {
            Does::Return { .. } | Does::Stop | Does::Fail { .. } => true,
            Does::If { then, otherwise, .. } => ends(then) && ends(otherwise),
            _ => false,
        },
        _ => false,
    }
}

pub(super) fn pad(lines: Vec<String>) -> Vec<String> {
    lines.into_iter().map(|line| if line.is_empty() { line } else { format!("\t{line}") }).collect()
}

// ---------------------------------------------------------------- the writer

#[derive(Clone, Default)]
struct Scope {
    /// The names steps use, with their Go names and types.
    names: Vec<(String, String, Ty)>,
    /// The relations read in this block, by the path that reads them.
    loaded: Vec<(String, String, Ty)>,
    /// The Go names declared in this block.
    taken: BTreeSet<String>,
}

/// How a step's result is named.
#[derive(Clone)]
enum Bind {
    /// `name := …`, declared here.
    Declare,
    /// `name = …`, declared before the `if` its step runs under.
    Assign(String),
}

#[derive(Clone)]
pub(super) struct Writer<'a> {
    pub app: &'a AppManifest,
    /// The entry being written, by whose name the glossary explains a step.
    own: &'a str,
    scopes: Vec<Scope>,
    /// The packages the code uses.
    pub imports: BTreeSet<&'static str>,
    /// What the function gives back besides an error.
    returns: Option<Ty>,
    /// The steps run inside `highlevel.Transaction`: a value given back is kept in
    /// `result`, and the function inside ends with nil.
    in_closure: bool,
    /// Lines that must come before the statement being written: the
    /// relations it reads, the functions it calls.
    before: Vec<String>,
    /// What the function gives back with an error, where it is not what
    /// `returns` has: `notification.Messages{}`.
    pub fails_with: Option<String>,
}

impl<'a> Writer<'a> {
    pub fn new(app: &'a AppManifest, own: &'a str, returns: Option<Ty>) -> Writer<'a> {
        Writer { app, own, scopes: vec![Scope::default()], imports: BTreeSet::new(), returns, in_closure: false, before: Vec::new(), fails_with: None }
    }

    /// A parameter of the function: its Go name, which the steps read it by.
    pub fn param(&mut self, name: &str, ty: Ty) -> String {
        let go = self.fresh(name);
        self.uses(&ty);
        self.bind(name, &go, ty);
        go
    }

    /// Import what a type names.
    pub fn uses(&mut self, ty: &Ty) {
        let go = ty.go();
        if go.contains("highlevel.") {
            self.import("app/internal/highlevel");
        }
        if go.contains("models.") {
            self.import("app/models");
        }
        if go.contains("time.") {
            self.import("time");
        }
    }

    /// The lines that must come before what was last written, taken.
    pub fn take_before(&mut self) -> Vec<String> {
        std::mem::take(&mut self.before)
    }

    /// A name the steps read, held by the Go code given: a parameter, or a
    /// field of the job or notification.
    pub fn bind(&mut self, name: &str, go: &str, ty: Ty) {
        let scope = self.scopes.last_mut().expect("a scope");
        scope.names.push((name.to_string(), go.to_string(), ty));
        scope.taken.insert(go.split('.').next().unwrap_or(go).to_string());
    }

    fn lookup(&self, name: &str) -> Option<(String, Ty)> {
        self.scopes.iter().rev().flat_map(|s| s.names.iter().rev()).find(|(n, _, _)| n == name).map(|(_, go, ty)| (go.clone(), ty.clone()))
    }

    fn loaded(&self, path: &str) -> Option<(String, Ty)> {
        self.scopes.iter().rev().flat_map(|s| s.loaded.iter()).find(|(p, _, _)| p == path).map(|(_, go, ty)| (go.clone(), ty.clone()))
    }

    /// A Go name no other in reach has.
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
    }

    fn close(&mut self) {
        self.scopes.pop();
    }

    pub fn import(&mut self, path: &'static str) {
        self.imports.insert(path);
    }

    pub fn highlevel(&mut self, function: &str, args: Vec<G>) -> G {
        self.import("app/internal/highlevel");
        G::call(format!("highlevel.{function}"), args)
    }

    fn model_type(&mut self, model: &str) -> String {
        self.import("app/models");
        format!("models.{model}")
    }

    /// The context a model's queries run on: the work's own, or its connection.
    fn ctx_of(&mut self, model: &str) -> G {
        match self.app.connection_of(model) {
            Some(connection) => self.highlevel("On", vec![G::atom("ctx"), G::atom(quote(connection))]),
            None => G::atom("ctx"),
        }
    }

    /// How an error ends the function.
    fn bail(&self) -> String {
        if let Some(zero) = &self.fails_with {
            return format!("return {zero}, err");
        }
        match (&self.returns, self.in_closure) {
            (Some(ty), false) => format!("return {}, err", ty.zero()),
            _ => "return err".to_string(),
        }
    }

    fn checked(&self) -> Vec<String> {
        vec!["if err != nil {".to_string(), format!("\t{}", self.bail()), "}".to_string()]
    }

    /// Ending with an error made here: `return nil, highlevel.Fail(…)`.
    fn end_with(&self, error: G) -> String {
        match (&self.returns, self.in_closure) {
            (Some(ty), false) => format!("return {}, {}", ty.zero(), error.go()),
            _ => format!("return {}", error.go()),
        }
    }

    /// Ending well, with what the work gives back.
    fn give(&self, value: Option<G>) -> Vec<String> {
        if self.in_closure {
            return match value {
                Some(value) => vec![format!("result = {}", value.go()), "return nil".to_string()],
                None => vec!["return nil".to_string()],
            };
        }
        match &self.returns {
            Some(ty) => vec![format!("return {}, nil", value.map(|v| v.go()).unwrap_or_else(|| ty.zero()))],
            None => vec!["return nil".to_string()],
        }
    }

    // ------------------------------------------------------------ values

    pub fn expr(&mut self, arg: &Arg) -> Expr {
        match arg {
            Arg::Value(value) => self.literal(value),
            Arg::Ref(path) => self.reference(path),
            Arg::Text(parts) => self.text(parts),
            Arg::Call(call) => self.call_value(call),
            // Put together as a literal is: an ordered object, a list of anything.
            Arg::Map(map) => {
                self.import("app/internal/highlevel");
                let entries = map
                    .iter()
                    .map(|(key, value)| (None, G::Composite(String::new(), vec![(Some("Key".into()), G::atom(quote(key))), (Some("Value".into()), self.expr(value).g)])))
                    .collect();
                Expr::new(G::Composite("highlevel.Ordered".into(), entries), Ty::Any)
            }
            Arg::List(items) => {
                let items = items.iter().map(|item| (None, self.expr(item).g)).collect();
                Expr::new(G::Composite("[]any".into(), items), Ty::Any)
            }
        }
    }

    fn literal(&mut self, value: &Json) -> Expr {
        match value {
            Json::Null => Expr::nothing(),
            Json::Bool(b) => Expr::new(G::atom(b.to_string()), Ty::Bool),
            Json::String(s) => Expr::new(G::atom(quote(s)), Ty::Text),
            Json::Number(n) => Expr::new(G::atom(n.to_string()), Ty::Number(n.is_i64() || n.is_u64())),
            Json::Array(items) => {
                let items = items.iter().map(|item| (None, self.literal(item).g)).collect();
                Expr::new(G::Composite("[]any".into(), items), Ty::Any)
            }
            Json::Object(map) => {
                self.import("app/internal/highlevel");
                let entries = map
                    .iter()
                    .map(|(key, value)| (None, G::Composite(String::new(), vec![(Some("Key".into()), G::atom(quote(key))), (Some("Value".into()), self.literal(value).g)])))
                    .collect();
                Expr::new(G::Composite("highlevel.Ordered".into(), entries), Ty::Any)
            }
        }
    }

    /// A reference: a name, then each field read from it. A relation is read
    /// once a block, before the statement that reads it.
    pub fn reference(&mut self, path: &str) -> Expr {
        let mut parts = path.split('.');
        let head = parts.next().unwrap_or_default();
        let Some((go, ty)) = self.lookup(head) else { return Expr::nothing() };
        let mut value = Expr::new(G::atom(go), ty);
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
            Ty::Any => return Expr::new(self.highlevel("Get", vec![base.g, G::atom(quote(part))]), Ty::Any),
            _ => return Expr::nothing(),
        };
        if let Some((go, ty)) = self.loaded(path) {
            return Expr::new(G::atom(go), ty);
        }
        let model_type = self.model_type(&model);
        let read = |w: &mut Self, field: &str, ty: Ty| -> Expr {
            if maybe {
                let lambda = G::Lambda(format!("func(m *{model_type}) any"), Box::new(G::atom(format!("m.{field}"))));
                Expr::new(w.highlevel("Of", vec![base.g.clone(), lambda]), Ty::Any)
            } else {
                Expr::new(base.g.clone().select(field), ty)
            }
        };
        if model == "User" {
            return match part {
                "id" => read(self, "ID", Ty::Int),
                "name" => read(self, "Name", Ty::Text),
                "email" => read(self, "Email", Ty::Text),
                // The kit's user has a role when a policy asks for one.
                "role" if self.app.uses_roles() => read(self, "Role", Ty::MaybeText),
                "created_at" | "updated_at" => {
                    let field = if part == "created_at" { "CreatedAt" } else { "UpdatedAt" };
                    let at = read(self, field, Ty::Any);
                    if maybe {
                        at
                    } else {
                        Expr::new(self.highlevel("MomentOf", vec![at.g]), Ty::Moment)
                    }
                }
                _ => Expr::nothing(),
            };
        }
        let app = self.app;
        let Some(field) = app.entity(&model).and_then(|e| e.field(part)) else {
            return match part {
                "id" => read(self, "ID", Ty::Int),
                "created_at" => read(self, "CreatedAt", Ty::Stamp),
                "updated_at" => read(self, "UpdatedAt", Ty::Stamp),
                _ => Expr::nothing(),
            };
        };
        let target = field.target.clone().unwrap_or_default();
        match field.kind.as_str() {
            "belongs_to" => {
                let key = read(self, &go_name(field.column.as_deref().unwrap_or_default()), Ty::Any).g;
                let target_type = self.model_type(&target);
                let ctx = self.ctx_of(&target);
                let name = self.fresh(part);
                let load = self.highlevel(&format!("Related[{target_type}]"), vec![ctx, key]);
                self.before.push(format!("{name}, err := {}", load.go()));
                self.before.extend(self.checked());
                let ty = Ty::MaybeRecord(target);
                self.scopes.last_mut().expect("a scope").loaded.push((path.to_string(), name.clone(), ty.clone()));
                Expr::new(G::atom(name), ty)
            }
            "has_many" => {
                let key = read(self, "ID", Ty::Int).g;
                let column = self.back_key(&model, &target);
                let target_type = self.model_type(&target);
                let ctx = self.ctx_of(&target);
                self.import("go.laravel.com/model");
                let name = self.fresh(part);
                let query = G::call(format!("model.Query[{target_type}]"), vec![])
                    .method("WhereEq", vec![G::atom(quote(&column)), key])
                    .method("OrderBy", vec![G::atom("\"id\"")])
                    .method("Get", vec![ctx]);
                self.before.push(format!("{name}, err := {}", query.go()));
                self.before.extend(self.checked());
                let ty = Ty::Records(target);
                self.scopes.last_mut().expect("a scope").loaded.push((path.to_string(), name.clone(), ty.clone()));
                Expr::new(G::atom(name), ty)
            }
            _ => {
                let ty = Ty::field(field);
                read(self, &go_field(field.column.as_deref().unwrap_or(part)), ty)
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

    /// A text put together from its parts.
    pub fn text(&mut self, parts: &[Part]) -> Expr {
        let mut out: Option<G> = None;
        for part in parts {
            let piece = match part {
                Part::Lit(text) => G::atom(quote(text)),
                Part::Ref(path) => {
                    let value = self.reference(path);
                    self.text_of(value)
                }
            };
            out = Some(match out {
                None => piece,
                Some(so_far) => G::bin("+", so_far, piece),
            });
        }
        Expr::new(out.unwrap_or_else(|| G::atom("\"\"")), Ty::Text)
    }

    pub fn text_of(&mut self, e: Expr) -> G {
        match e.ty {
            Ty::Text => e.g,
            _ => self.highlevel("TextOf", vec![e.g]),
        }
    }

    /// A value as a number goes into a sum.
    fn num(&mut self, e: Expr) -> G {
        match e.ty {
            Ty::Float | Ty::Number(_) => e.g,
            Ty::Int => G::call("float64", vec![e.g]),
            _ => self.highlevel("Num", vec![e.g]),
        }
    }

    fn truthy(&mut self, e: Expr) -> G {
        match e.ty {
            Ty::Bool => e.g,
            _ => self.highlevel("Truthy", vec![e.g]),
        }
    }

    /// A condition, as `if` and `when` read it.
    pub fn condition(&mut self, arg: &Arg) -> G {
        let value = self.expr(arg);
        self.truthy(value)
    }

    /// A value the rules read as PHP holds it: through `Stored` unless Go
    /// already holds it so.
    fn stored(&mut self, e: Expr) -> G {
        if e.ty.plain() {
            e.g
        } else {
            self.highlevel("Stored", vec![e.g])
        }
    }

    /// A value put where a type is asked for.
    fn convert(&mut self, e: Expr, target: &Ty, mode: Mode) -> G {
        if &e.ty == target {
            return e.g;
        }
        if e.ty == Ty::Nothing {
            return G::atom(target.zero());
        }
        match target {
            Ty::Text => self.text_of(e),
            Ty::MaybeText => match e.ty {
                Ty::Text => self.highlevel("Ptr", vec![e.g]),
                _ => self.highlevel("TextOrNothing", vec![e.g]),
            },
            Ty::Int => match &e.ty {
                Ty::Number(true) => e.g,
                Ty::Number(false) => {
                    let text = match &e.g {
                        G::Atom(text) => text.parse::<f64>().map(|f| (f.trunc() as i64).to_string()).unwrap_or_else(|_| "0".into()),
                        _ => "0".into(),
                    };
                    G::atom(text)
                }
                Ty::Float => G::call("int64", vec![e.g]),
                Ty::MaybeInt => self.highlevel("KeyOf", vec![e.g]),
                _ => {
                    let value = self.stored(e);
                    self.highlevel("Integer", vec![value])
                }
            },
            Ty::MaybeInt => match e.ty {
                Ty::Int => self.highlevel("Ptr", vec![e.g]),
                Ty::Number(true) => {
                    let whole = G::call("int64", vec![e.g]);
                    self.highlevel("Ptr", vec![whole])
                }
                _ => {
                    let value = self.stored(e);
                    self.highlevel("IntegerOrNil", vec![value])
                }
            },
            Ty::Float => self.num(e),
            Ty::Bool => self.truthy(e),
            Ty::MaybeBool => match e.ty {
                Ty::Bool => self.highlevel("Ptr", vec![e.g]),
                _ => {
                    let value = self.stored(e);
                    self.highlevel("BoolOrNil", vec![value])
                }
            },
            Ty::Decimal | Ty::Money => {
                let value = self.stored(e);
                let function = match (target, mode) {
                    (Ty::Decimal, Mode::Store) => "DecimalOf",
                    (Ty::Decimal, Mode::Pass) => "AsDecimal",
                    (_, Mode::Store) => "MoneyOf",
                    (_, Mode::Pass) => "AsMoney",
                };
                self.highlevel(function, vec![value])
            }
            Ty::Moment => match e.ty {
                Ty::Day => self.highlevel("MomentOf", vec![e.g.select("Time")]),
                _ => {
                    let value = self.stored(e);
                    self.highlevel("MomentFrom", vec![value])
                }
            },
            Ty::Day => match e.ty {
                Ty::Moment => self.highlevel("DayOf", vec![e.g.select("Time")]),
                _ => {
                    let value = self.stored(e);
                    self.highlevel("DayFrom", vec![value])
                }
            },
            Ty::Tags => {
                let value = self.stored(e);
                self.highlevel("TagsOf", vec![value])
            }
            Ty::Pairs => {
                let value = self.stored(e);
                self.highlevel("PairsOf", vec![value])
            }
            Ty::Record(model) | Ty::MaybeRecord(model) => match &e.ty {
                Ty::Record(other) | Ty::MaybeRecord(other) if other == model => e.g,
                _ => G::nil(),
            },
            Ty::Records(model) => match &e.ty {
                Ty::Records(other) if other == model => e.g,
                _ => G::nil(),
            },
            Ty::List(item) => match (&e.ty, item.as_ref()) {
                (Ty::Tags, Ty::Text) => G::call("[]string", vec![e.g]),
                _ => G::nil(),
            },
            Ty::Any | Ty::Nothing | Ty::Number(_) | Ty::Stamp => e.g,
        }
    }

    /// A value stored in a field: a record as its id.
    fn store(&mut self, f: &FieldInfo, e: Expr) -> G {
        if f.kind != "belongs_to" {
            return self.convert(e, &Ty::field(f), Mode::Store);
        }
        let key = match e.ty {
            Ty::Record(_) => Expr::new(e.g.select("ID"), Ty::Int),
            Ty::MaybeRecord(_) => Expr::new(self.highlevel("KeyOfRecord", vec![e.g]), Ty::MaybeInt),
            _ => e,
        };
        let target = if f.optional { Ty::MaybeInt } else { Ty::Int };
        self.convert(key, &target, Mode::Store)
    }

    /// A value compared with a field in a `where`: a record as its id.
    fn compared(&mut self, f: Option<&FieldInfo>, e: Expr) -> G {
        match (f.is_some_and(|f| f.kind == "belongs_to"), &e.ty) {
            (true, Ty::Record(_)) => e.g.select("ID"),
            (true, Ty::MaybeRecord(_)) => self.highlevel("KeyOfRecord", vec![e.g]),
            _ => e.g,
        }
    }

    // ------------------------------------------------------------ calls

    /// A call where a value goes. A call that can fail runs before the
    /// statement, and its result is read by name.
    fn call_value(&mut self, call: &Call) -> Expr {
        let (g, returns, fallible) = self.invoke(call);
        let ty = returns.unwrap_or(Ty::Nothing);
        if !fallible {
            return Expr::new(g, ty);
        }
        let base = match call.kind.as_str() {
            "standard" => call.function.replace('.', "_"),
            _ => snake(&call.function),
        };
        let name = self.fresh(&base);
        self.before.push(format!("{name}, err := {}", g.go()));
        self.before.extend(self.checked());
        Expr::new(G::atom(name), ty)
    }

    /// A call: its Go, the type it gives back, and whether it can fail.
    fn invoke(&mut self, call: &Call) -> (G, Option<Ty>, bool) {
        match call.kind.as_str() {
            "standard" => self.standard(call),
            "action" => {
                let app = self.app;
                let Some(action) = app.action(&call.function) else { return (G::nil(), None, false) };
                let params: Vec<Ty> = action.params.iter().map(|p| Ty::of(&p.ty())).collect();
                let args = self.passed(&call.args, &params);
                let returns = action.returns.as_ref().map(Ty::of);
                (G::call(studly(&call.function), args), returns, true)
            }
            _ => {
                let app = self.app;
                let Some(native) = app.service(&call.function) else { return (G::nil(), None, false) };
                let params: Vec<Ty> = native.params.iter().map(|p| Ty::of(&p.ty())).collect();
                let args = self.passed(&call.args, &params);
                let returns = native.returns.as_ref().map(Ty::of);
                self.import("app/highlevel/native");
                (G::call(format!("native.{}", studly(&call.function)), args), returns, true)
            }
        }
    }

    /// The arguments of a function of the app's own: the context, then each
    /// as its parameter takes it; one left out is nothing.
    fn passed(&mut self, args: &[Arg], params: &[Ty]) -> Vec<G> {
        let mut out = vec![G::atom("ctx")];
        for (i, param) in params.iter().enumerate() {
            let value = match args.get(i) {
                Some(arg) => self.expr(arg),
                None => Expr::nothing(),
            };
            out.push(self.convert(value, param, Mode::Pass));
        }
        out
    }

    fn standard(&mut self, call: &Call) -> (G, Option<Ty>, bool) {
        let mut args: Vec<Expr> = call.args.iter().map(|a| self.expr(a)).collect();
        while args.len() < 4 {
            args.push(Expr::nothing());
        }
        let [a, b, c, d] = [args[0].clone(), args[1].clone(), args[2].clone(), args[3].clone()];
        let ok = |g: G, ty: Ty| (g, Some(ty), false);
        let hl = |w: &mut Self, function: &str, args: Vec<Expr>| -> G { w.highlevel(function, args.into_iter().map(|e| e.g).collect()) };
        match call.function.as_str() {
            "str.upper" => ok(hl(self, "Upper", vec![a]), Ty::Text),
            "str.lower" => ok(hl(self, "Lower", vec![a]), Ty::Text),
            "str.title" => ok(hl(self, "Title", vec![a]), Ty::Text),
            "str.slug" => ok(hl(self, "Slug", vec![a]), Ty::Text),
            "str.trim" => ok(hl(self, "Trim", vec![a]), Ty::Text),
            "str.length" => ok(hl(self, "Length", vec![a]), Ty::Int),
            "str.limit" => ok(hl(self, "Limit", vec![a, b]), Ty::Text),
            "str.contains" | "str.starts_with" | "str.ends_with" => {
                self.import("strings");
                let function = match call.function.as_str() {
                    "str.contains" => "strings.Contains",
                    "str.starts_with" => "strings.HasPrefix",
                    _ => "strings.HasSuffix",
                };
                let (text, part) = (self.text_of(a), self.text_of(b));
                ok(G::call(function, vec![text, part]), Ty::Bool)
            }
            "str.replace" => ok(hl(self, "Replace", vec![a, b, c]), Ty::Text),
            "str.join" => {
                let (first, second) = (self.text_of(a), self.text_of(b));
                ok(G::bin("+", first, second), Ty::Text)
            }
            "str.uuid" => ok(hl(self, "UUID", vec![]), Ty::Text),
            "str.random" => ok(hl(self, "Random", vec![a]), Ty::Text),
            "num.add" | "num.subtract" | "num.multiply" => {
                let op = match call.function.as_str() {
                    "num.add" => "+",
                    "num.subtract" => "-",
                    _ => "*",
                };
                if a.ty.whole() && b.ty.whole() {
                    let sum = G::bin(op, a.g.clone(), b.g.clone());
                    return match (&a.ty, &b.ty) {
                        (Ty::Number(_), Ty::Number(_)) => ok(G::call("int64", vec![sum]), Ty::Int),
                        _ => ok(sum, Ty::Int),
                    };
                }
                let both_written = matches!((&a.ty, &b.ty), (Ty::Number(_), Ty::Number(_)));
                let sum = G::bin(op, self.num(a), self.num(b));
                ok(if both_written { G::call("float64", vec![sum]) } else { sum }, Ty::Float)
            }
            "num.divide" => ok(hl(self, "Divide", vec![a, b]), Ty::Float),
            "num.round" => ok(hl(self, "Round", vec![a, b]), Ty::Float),
            "num.min" | "num.max" => {
                let function = if call.function == "num.min" { "min" } else { "max" };
                if a.ty.whole() && b.ty.whole() && !matches!((&a.ty, &b.ty), (Ty::Number(_), Ty::Number(_))) {
                    return ok(G::call(function, vec![a.g, b.g]), Ty::Int);
                }
                let (x, y) = (self.num(a), self.num(b));
                ok(G::call(function, vec![G::call("float64", vec![x]), y]), Ty::Float)
            }
            "num.abs" => {
                self.import("math");
                let x = self.num(a);
                ok(G::call("math.Abs", vec![x]), Ty::Float)
            }
            "num.format" => ok(hl(self, "NumberFormat", vec![a, b]), Ty::Text),
            "is.equal" => ok(self.equal(a, b, false), Ty::Bool),
            "is.empty" => ok(hl(self, "Blank", vec![a]), Ty::Bool),
            "is.present" => ok(G::not(hl(self, "Blank", vec![a])), Ty::Bool),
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
                ok(G::not(value), Ty::Bool)
            }
            "is.both" | "is.either" => {
                let op = if call.function == "is.both" { "&&" } else { "||" };
                let (x, y) = (self.truthy(a), self.truthy(b));
                ok(G::bin(op, x, y), Ty::Bool)
            }
            "list.count" | "list.is_empty" => {
                let count = match a.ty {
                    Ty::Records(_) | Ty::List(_) | Ty::Tags => G::call("len", vec![a.g]),
                    _ => hl(self, "Count", vec![a]),
                };
                if call.function == "list.count" {
                    let count = if matches!(count, G::Call(ref f, _) if **f == G::atom("len")) { G::call("int64", vec![count]) } else { count };
                    ok(count, Ty::Int)
                } else {
                    ok(G::bin("==", count, G::atom("0")), Ty::Bool)
                }
            }
            // The user the work runs for: nil in a job, command or scheduled task given none.
            "auth.user" => {
                let user = self.model_type("User");
                ok(self.highlevel(&format!("CurrentUser[{user}]"), vec![G::atom("ctx")]), Ty::MaybeRecord("User".into()))
            }
            "date.now" => ok(self.highlevel("Now", vec![G::atom("ctx")]), Ty::Moment),
            "date.today" => ok(self.highlevel("Today", vec![G::atom("ctx")]), Ty::Moment),
            "date.add_days" => ok(hl(self, "AddDays", vec![a, b]), Ty::Moment),
            "date.format" => ok(hl(self, "FormatDate", vec![a, b]), Ty::Text),
            "date.diff_days" => ok(hl(self, "DiffDays", vec![a, b]), Ty::Int),
            "log.info" | "log.warning" | "log.error" => {
                let level = call.function.trim_start_matches("log.");
                (self.highlevel("Log", vec![G::atom("ctx"), G::atom(quote(level)), a.g]), None, false)
            }
            "mail.send" => (hl(self, "SendMail", vec![Expr::new(G::atom("ctx"), Ty::Any), a, b, c]), None, true),
            "cache.get" => (hl(self, "CacheGet", vec![Expr::new(G::atom("ctx"), Ty::Any), a]), Some(Ty::Any), true),
            "cache.put" => (hl(self, "CachePut", vec![Expr::new(G::atom("ctx"), Ty::Any), a, b, c]), None, true),
            "cache.forget" => (hl(self, "CacheForget", vec![Expr::new(G::atom("ctx"), Ty::Any), a]), None, true),
            "http.get" => (hl(self, "HTTPGet", vec![Expr::new(G::atom("ctx"), Ty::Any), a]), Some(Ty::Text), true),
            "http.post" => (hl(self, "HTTPPost", vec![Expr::new(G::atom("ctx"), Ty::Any), a, b]), Some(Ty::Text), true),
            "str.split" => ok(hl(self, "Split", vec![a, b]), Ty::Any),
            "str.pad_left" => ok(hl(self, "PadLeft", vec![a, b, c]), Ty::Text),
            "str.base64_encode" => ok(hl(self, "Base64Encode", vec![a]), Ty::Text),
            "str.base64_decode" => ok(hl(self, "Base64Decode", vec![a]), Ty::Text),
            "str.url_encode" => ok(hl(self, "URLEncode", vec![a]), Ty::Text),
            "num.floor" => ok(hl(self, "Floor", vec![a]), Ty::Int),
            "num.ceil" => ok(hl(self, "Ceil", vec![a]), Ty::Int),
            "list.first" | "list.last" => {
                let last = call.function == "list.last";
                match a.ty.clone() {
                    Ty::Records(model) => ok(hl(self, if last { "LastRecord" } else { "FirstRecord" }, vec![a]), Ty::MaybeRecord(model)),
                    _ => ok(hl(self, if last { "Last" } else { "First" }, vec![a]), Ty::Any),
                }
            }
            "list.contains" => ok(hl(self, "Contains", vec![a, b]), Ty::Bool),
            "list.join" => ok(hl(self, "JoinList", vec![a, b]), Ty::Text),
            "list.pluck" => ok(hl(self, "Pluck", vec![a, b]), Ty::Any),
            "list.sum" => (hl(self, "Sum", vec![a]), Some(Ty::Float), true),
            "date.add_hours" => ok(hl(self, "AddHours", vec![a, b]), Ty::Moment),
            "date.add_months" => ok(hl(self, "AddMonths", vec![a, b]), Ty::Moment),
            "date.start_of_month" => ok(hl(self, "StartOfMonth", vec![a]), Ty::Moment),
            "date.is_past" => ok(hl(self, "IsPast", vec![Expr::new(G::atom("ctx"), Ty::Any), a]), Ty::Bool),
            "date.timestamp" => ok(hl(self, "Timestamp", vec![a]), Ty::Int),
            "json.encode" => ok(hl(self, "JSONEncode", vec![a]), Ty::Text),
            "json.decode" => ok(hl(self, "JSONDecode", vec![a]), Ty::Any),
            "json.get" => ok(hl(self, "DataGet", vec![a, b]), Ty::Any),
            "hash.sha256" => ok(hl(self, "SHA256", vec![a]), Ty::Text),
            "hash.hmac_sha256" => ok(hl(self, "HMACSHA256", vec![a, b]), Ty::Text),
            "secret.get" => ok(hl(self, "SecretGet", vec![Expr::new(G::atom("ctx"), Ty::Any), a]), Ty::Text),
            "http.send" => (hl(self, "HTTPSend", vec![Expr::new(G::atom("ctx"), Ty::Any), a, b, c, d]), Some(Ty::Any), true),
            "storage.put" => (hl(self, "StoragePut", vec![Expr::new(G::atom("ctx"), Ty::Any), a, b]), None, true),
            "storage.get" => (hl(self, "StorageGet", vec![Expr::new(G::atom("ctx"), Ty::Any), a]), Some(Ty::Text), true),
            "storage.exists" => (hl(self, "StorageExists", vec![Expr::new(G::atom("ctx"), Ty::Any), a]), Some(Ty::Bool), true),
            "storage.delete" => (hl(self, "StorageDelete", vec![Expr::new(G::atom("ctx"), Ty::Any), a]), None, true),
            _ => (G::nil(), None, false),
        }
    }

    /// PHP's `==`: Go's own where both sides are numbers, or a text is
    /// compared with a word; a bridge where PHP reads them its own way.
    fn equal(&mut self, a: Expr, b: Expr, negated: bool) -> G {
        let op = if negated { "!=" } else { "==" };
        let native = (a.ty.whole() && b.ty.whole())
            || (a.ty == Ty::Bool && b.ty == Ty::Bool)
            || (a.ty == Ty::Text && b.is_word())
            || (b.ty == Ty::Text && a.is_word());
        if native {
            return G::bin(op, a.g, b.g);
        }
        if a.ty.numeric() && b.ty.numeric() {
            let (x, y) = (self.num(a), self.num(b));
            return G::bin(op, x, y);
        }
        let same = self.highlevel("Same", vec![a.g, b.g]);
        if negated {
            G::not(same)
        } else {
            same
        }
    }

    /// Which of two values comes first, as PHP orders them.
    fn compare(&mut self, op: &'static str, a: Expr, b: Expr) -> G {
        if a.ty.whole() && b.ty.whole() {
            return G::bin(op, a.g, b.g);
        }
        if a.ty.numeric() && b.ty.numeric() {
            let (x, y) = (self.num(a), self.num(b));
            return G::bin(op, x, y);
        }
        let order = self.highlevel("Compare", vec![a.g, b.g]);
        G::bin(op, order, G::atom("0"))
    }

    // ------------------------------------------------------------ queries

    /// The column a field is kept in.
    fn column(&self, model: &str, field: &str) -> String {
        self.app.entity(model).and_then(|e| e.field(field)).and_then(|f| f.column.clone()).unwrap_or_else(|| field.to_string())
    }

    fn like(&mut self, arg: &Arg, before: &str, after: &str) -> G {
        if let Arg::Value(Json::String(text)) = arg {
            return G::atom(quote(&format!("{before}{text}{after}")));
        }
        let value = self.expr(arg);
        let mut pattern = self.text_of(value);
        if !before.is_empty() {
            pattern = G::bin("+", G::atom(quote(before)), pattern);
        }
        if !after.is_empty() {
            pattern = G::bin("+", pattern, G::atom(quote(after)));
        }
        pattern
    }

    /// A query of a model, its conditions and its order.
    pub(super) fn query(&mut self, model: &str, conds: &[Cond], sorts: &[Sort]) -> G {
        let app = self.app;
        let model_type = self.model_type(model);
        self.import("go.laravel.com/model");
        let mut query = G::call(format!("model.Query[{model_type}]"), vec![]);
        for cond in conds {
            let field = app.entity(model).and_then(|e| e.field(&cond.field));
            let column = G::atom(quote(&self.column(model, &cond.field)));
            let nothing = matches!(cond.args.first(), Some(Arg::Value(Json::Null)));
            let kind = field.map(|f| f.kind.clone()).unwrap_or_default();
            // Tags and pairs are JSON: empty is nothing or nothing in it, and a tag is looked for inside.
            if matches!(kind.as_str(), "tags" | "keyvalue") {
                query = match cond.op.as_str() {
                    "is" => self.highlevel("WithoutItems", vec![query, column]),
                    "not" => self.highlevel("WithItems", vec![query, column]),
                    _ => {
                        let value = cond.args.first().map(|arg| self.expr(arg)).unwrap_or_else(Expr::nothing);
                        query.method("WhereJSONContains", vec![column, value.g])
                    }
                };
                continue;
            }
            let value = |w: &mut Self, arg: Option<&Arg>| -> G {
                let value = arg.map(|arg| w.expr(arg)).unwrap_or_else(Expr::nothing);
                w.compared(field, value)
            };
            query = match cond.op.as_str() {
                "is" if nothing => query.method("WhereNull", vec![column]),
                "not" if nothing => query.method("WhereNotNull", vec![column]),
                "in" => {
                    let values: Vec<Expr> = cond.args.iter().map(|arg| self.expr(arg)).collect();
                    let words = values.iter().all(|v| v.ty == Ty::Text);
                    let items: Vec<(Option<String>, G)> = values.into_iter().map(|v| (None, self.compared(field, v))).collect();
                    let list = G::Composite(if words { "[]string".into() } else { "[]any".into() }, items);
                    query.method("WhereIn", vec![column, list])
                }
                "contains" | "starts_with" | "ends_with" => {
                    let (before, after) = match cond.op.as_str() {
                        "contains" => ("%", "%"),
                        "starts_with" => ("", "%"),
                        _ => ("%", ""),
                    };
                    let pattern = match cond.args.first() {
                        Some(arg) => self.like(arg, before, after),
                        None => G::atom("\"\""),
                    };
                    query.method("WhereLike", vec![column, pattern, G::atom("false")])
                }
                op => {
                    let method = match op {
                        "is" => "WhereEq",
                        "not" => "WhereNe",
                        "gt" => "WhereGt",
                        "gte" => "WhereGe",
                        "lt" => "WhereLt",
                        _ => "WhereLe",
                    };
                    let value = value(self, cond.args.first());
                    query.method(method, vec![column, value])
                }
            };
        }
        for sort in sorts {
            query = query.method(if sort.desc { "OrderByDesc" } else { "OrderBy" }, vec![G::atom(quote(&sort.field))]);
        }
        query
    }

    // ------------------------------------------------------------ statements

    /// The lines of a list of steps, in a block of their own.
    pub fn block(&mut self, steps: &[Step]) -> Vec<String> {
        self.open();
        let lines = self.steps(steps);
        self.close();
        lines
    }

    /// The lines of a list of steps, in the block already open.
    pub fn steps(&mut self, steps: &[Step]) -> Vec<String> {
        let mut lines = Vec::new();
        for (i, step) in steps.iter().enumerate() {
            let rest = &steps[i + 1..];
            // The glossary can explain a step, by where it is.
            if let Some(text) = term(self.app, &format!("{}.{}", self.own, step.at)) {
                lines.push(format!("// {text}"));
            }
            let Some(when) = &step.when else {
                let statement = self.statement(step, rest, Bind::Declare);
                lines.append(&mut self.before);
                lines.extend(statement);
                continue;
            };
            // A result named under a `when` is declared before it, so the steps after it can read it.
            let mut bind = Bind::Declare;
            if let Some(name) = result_of(step).filter(|name| rest.iter().any(|s| mentions(s, name))) {
                let mut probe = self.clone();
                probe.open();
                probe.statement(step, rest, Bind::Declare);
                if let Some((_, ty)) = probe.lookup(name) {
                    let go = self.fresh(name);
                    lines.push(format!("var {go} {}", ty.go()));
                    self.bind(name, &go, ty);
                    bind = Bind::Assign(go);
                }
            }
            let condition = self.condition(when);
            lines.append(&mut self.before);
            self.open();
            let statement = self.statement(step, rest, bind);
            let mut inner = std::mem::take(&mut self.before);
            inner.extend(statement);
            self.close();
            lines.push(format!("if {} {{", condition.go()));
            lines.extend(pad(inner));
            lines.push("}".to_string());
        }
        lines
    }

    /// The lines that name a step's result: declared, or assigned when it
    /// was declared before; left out when nothing reads it.
    fn result(&mut self, name: Option<&str>, rest: &[Step], bind: &Bind, value: G, ty: Ty, fallible: bool) -> Vec<String> {
        let used = name.is_some_and(|name| rest.iter().any(|s| mentions(s, name)));
        let mut lines = Vec::new();
        match (bind, used) {
            (Bind::Assign(go), true) if fallible => {
                lines.push("var err error".to_string());
                lines.push(format!("{go}, err = {}", value.go()));
                lines.extend(self.checked());
            }
            (Bind::Assign(go), true) => lines.push(format!("{go} = {}", value.go())),
            (_, true) => {
                let name = name.unwrap_or_default();
                let go = self.fresh(name);
                if fallible {
                    lines.push(format!("{go}, err := {}", value.go()));
                    lines.extend(self.checked());
                } else {
                    lines.push(format!("{go} := {}", value.go()));
                }
                self.bind(name, &go, ty);
            }
            (_, false) if fallible => {
                lines.push(format!("if _, err := {}; err != nil {{", value.go()));
                lines.push(format!("\t{}", self.bail()));
                lines.push("}".to_string());
            }
            (_, false) => lines.push(format!("_ = {}", value.go())),
        }
        lines
    }

    /// A call that gives back only an error, checked.
    fn run(&self, call: G) -> Vec<String> {
        vec![format!("if err := {}; err != nil {{", call.go()), format!("\t{}", self.bail()), "}".to_string()]
    }

    fn statement(&mut self, step: &Step, rest: &[Step], bind: Bind) -> Vec<String> {
        match &step.does {
            Does::Call { call, result } => {
                let (g, returns, fallible) = self.invoke(call);
                match (returns, result) {
                    (Some(ty), Some(name)) => self.result(Some(name), rest, &bind, g, ty, fallible),
                    (Some(ty), None) => self.result(None, rest, &bind, g, ty, fallible),
                    (None, _) if fallible => self.run(g),
                    (None, _) => vec![g.go()],
                }
            }
            Does::If { cond, then, otherwise } => {
                let condition = self.condition(cond);
                let mut lines = vec![format!("if {} {{", condition.go())];
                lines.extend(pad(self.block(then)));
                if !otherwise.is_empty() {
                    lines.push("} else {".to_string());
                    lines.extend(pad(self.block(otherwise)));
                }
                lines.push("}".to_string());
                lines
            }
            Does::Each { list, item, steps } => self.each(list, item, steps),
            Does::Find { model, id, result } => {
                let model_type = self.model_type(model);
                let ctx = self.ctx_of(model);
                let id = self.expr(id).g;
                let find = self.highlevel(&format!("FindOrFail[{model_type}]"), vec![ctx, id]);
                self.result(Some(result), rest, &bind, find, Ty::Record(model.clone()), true)
            }
            Does::First { model, conds, sorts, result } => {
                let query = self.query(model, conds, &crate::logic::by_id_last(sorts));
                let ctx = self.ctx_of(model);
                let first = self.highlevel("FirstOf", vec![ctx, query]);
                self.result(Some(result), rest, &bind, first, Ty::MaybeRecord(model.clone()), true)
            }
            Does::Query { model, conds, sorts, limit, result } => {
                let mut query = self.query(model, conds, &crate::logic::by_id_last(sorts));
                if let Some(limit) = limit {
                    query = query.method("Limit", vec![G::atom(limit.to_string())]);
                }
                let ctx = self.ctx_of(model);
                let get = query.method("Get", vec![ctx]);
                self.result(Some(result), rest, &bind, get, Ty::Records(model.clone()), true)
            }
            Does::Count { model, conds, result } => {
                let query = self.query(model, conds, &[]);
                let ctx = self.ctx_of(model);
                let count = self.highlevel("CountOf", vec![ctx, query]);
                self.result(Some(result), rest, &bind, count, Ty::Int, true)
            }
            Does::Aggregate { function, model, field, conds, result } => {
                let query = self.query(model, conds, &[]);
                let ctx = self.ctx_of(model);
                // A decimal is read at its places in every language: a sum or a bound of a decimal
                // column at the column's, an average at a decimal's.
                let kind = self.app.entity(model).and_then(|e| e.field(field)).map(|f| f.kind.clone()).unwrap_or_default();
                let ty = match (function.as_str(), kind.as_str()) {
                    ("avg", _) | (_, "decimal") => Ty::Decimal,
                    (_, "money") => Ty::Money,
                    ("sum", _) => Ty::Int,
                    (_, "date") => Ty::Day,
                    (_, "datetime") => Ty::Moment,
                    _ => Ty::MaybeInt,
                };
                if matches!(ty, Ty::Decimal | Ty::Money | Ty::Day | Ty::Moment) {
                    self.import("app/internal/highlevel");
                }
                let method = format!("{}[{}]", studly(function), ty.go());
                let read = query.method(&method, vec![ctx, G::atom(quote(&self.column(model, field)))]);
                self.result(Some(result), rest, &bind, read, ty, true)
            }
            Does::Create { model, set, result } => self.create(model, set, result.as_deref(), rest, &bind),
            Does::Update { record, set } => {
                let target = self.reference(record);
                let model = match &target.ty {
                    Ty::Record(m) | Ty::MaybeRecord(m) => m.clone(),
                    _ => String::new(),
                };
                let app = self.app;
                let mut values = Vec::new();
                for s in set {
                    let value = self.expr(&s.value);
                    let field = app.entity(&model).and_then(|e| e.field(&s.field));
                    let stored = match field {
                        Some(f) => self.store(f, value),
                        None => value.g,
                    };
                    values.push((Some(quote(&self.column(&model, &s.field))), stored));
                }
                self.import("go.laravel.com/model");
                self.import("go.laravel.com/db");
                let ctx = self.ctx_of(&model);
                self.run(G::call("model.Update", vec![ctx, target.g, G::Composite("db.Values".into(), values)]))
            }
            Does::Delete { record } => {
                let target = self.reference(record);
                let model = match &target.ty {
                    Ty::Record(m) | Ty::MaybeRecord(m) => m.clone(),
                    _ => String::new(),
                };
                self.import("go.laravel.com/model");
                let ctx = self.ctx_of(&model);
                self.run(G::call("model.Delete", vec![ctx, target.g]))
            }
            Does::Dispatch { job, args, run, delay } => {
                let app = self.app;
                let Some(target) = app.job(job) else { return Vec::new() };
                let mut fields = Vec::new();
                for (i, param) in target.params.iter().enumerate() {
                    let value = args.get(i).map(|arg| self.expr(arg)).unwrap_or_else(Expr::nothing);
                    let value = self.convert(value, &Ty::of(&param.ty()), Mode::Pass);
                    fields.push((Some(go_name(&param.name)), value));
                }
                let value = G::Composite(job_type(job), fields);
                self.import("go.laravel.com/queue");
                let mode = run.clone().unwrap_or_else(|| target.run.clone());
                if mode == "sync" {
                    return self.run(G::call("queue.DispatchSync", vec![G::atom("ctx"), value]));
                }
                let dispatch = match delay.filter(|seconds| *seconds > 0) {
                    Some(seconds) => {
                        self.import("time");
                        let wait = G::bin("*", G::atom(seconds.to_string()), G::atom("time.Second"));
                        G::call("queue.Delay", vec![wait]).method("Dispatch", vec![G::atom("ctx"), value])
                    }
                    None => G::call("queue.Dispatch", vec![G::atom("ctx"), value]),
                };
                vec![format!("if _, err := {}; err != nil {{", dispatch.go()), format!("\t{}", self.bail()), "}".to_string()]
            }
            Does::Notify { to, notification, args } => {
                let app = self.app;
                let Some(target) = app.notification(notification) else { return Vec::new() };
                let recipient = self.expr(to);
                let mut fields = vec![(Some("ctx".to_string()), G::atom("ctx"))];
                for (i, param) in target.params.iter().enumerate() {
                    let value = args.get(i).map(|arg| self.expr(arg)).unwrap_or_else(Expr::nothing);
                    let value = self.convert(value, &Ty::of(&param.ty()), Mode::Pass);
                    fields.push((Some(go_name(&param.name)), value));
                }
                self.import("go.laravel.com/notification");
                let function = if target.queued { "notification.Queue" } else { "notification.Send" };
                let maybe = matches!(recipient.ty, Ty::MaybeRecord(_));
                let to = if recipient.g.is_name() {
                    recipient.g
                } else {
                    let name = self.fresh("recipient_record");
                    self.before.push(format!("{name} := {}", recipient.g.go()));
                    G::atom(name)
                };
                let send = self.run(G::call(function, vec![G::atom("ctx"), G::Composite(notification_type(notification), fields), to.clone()]));
                // A relation that is not set has nobody to tell.
                if maybe {
                    let mut lines = vec![format!("if {} != nil {{", to.go())];
                    lines.extend(pad(send));
                    lines.push("}".to_string());
                    lines
                } else {
                    send
                }
            }
            Does::Return { value } => {
                let value = self.expr(value);
                let given = match self.returns.clone() {
                    Some(ty) => Some(self.convert(value, &ty, Mode::Pass)),
                    None => None,
                };
                self.give(given)
            }
            Does::Stop => self.give(None),
            Does::Fail { message, status } => {
                let message = self.expr(message).g;
                let fail = self.highlevel("Fail", vec![G::atom(status.to_string()), message]);
                vec![self.end_with(fail)]
            }
        }
    }

    fn each(&mut self, list: &Arg, item: &str, steps: &[Step]) -> Vec<String> {
        let list = self.expr(list);
        let list_g = if list.g.is_name() {
            list.g.clone()
        } else {
            let name = self.fresh("items");
            self.before.push(format!("{name} := {}", list.g.go()));
            G::atom(name)
        };
        // What the list needs is written before the loop, not in its body,
        // whose first step would take it.
        let prelude = std::mem::take(&mut self.before);
        let used = steps.iter().any(|s| mentions(s, item));
        self.open();
        let head = match &list.ty {
            Ty::Records(model) if used => {
                let index = self.fresh("i");
                let go = self.fresh(item);
                self.bind(item, &go, Ty::Record(model.clone()));
                vec![format!("for {index} := range {} {{", list_g.go()), format!("\t{go} := &{}[{index}]", list_g.go())]
            }
            Ty::Records(_) | Ty::List(_) | Ty::Tags if !used => vec![format!("for range {} {{", list_g.go())],
            Ty::List(of) => {
                let go = self.fresh(item);
                self.bind(item, &go, of.as_ref().clone());
                vec![format!("for _, {go} := range {} {{", list_g.go())]
            }
            Ty::Tags => {
                let go = self.fresh(item);
                self.bind(item, &go, Ty::Text);
                vec![format!("for _, {go} := range {} {{", list_g.go())]
            }
            _ => {
                let items = self.highlevel("Items", vec![list_g]);
                let go = if used { self.fresh(item) } else { "_".to_string() };
                if used {
                    self.bind(item, &go, Ty::Any);
                }
                vec![format!("for _, {go} := range {} {{", items.go())]
            }
        };
        let body = self.steps(steps);
        self.close();
        let mut lines = prelude;
        lines.extend(head);
        lines.extend(pad(body));
        lines.push("}".to_string());
        lines
    }

    fn create(&mut self, model: &str, set: &[Set], result: Option<&str>, rest: &[Step], bind: &Bind) -> Vec<String> {
        let app = self.app;
        let model_type = self.model_type(model);
        let mut fields = Vec::new();
        if let Some(entity) = app.entity(model) {
            for f in entity.fields.iter().filter(|f| f.column.is_some()) {
                let column = f.column.clone().unwrap_or_default();
                let value = match set.iter().find(|s| s.field == f.name) {
                    Some(s) => {
                        let value = self.expr(&s.value);
                        self.store(f, value)
                    }
                    None => match starting_value(f) {
                        Some(start) => {
                            self.import("app/internal/highlevel");
                            G::atom(start)
                        }
                        None => continue,
                    },
                };
                fields.push((Some(go_field(&column)), value));
            }
        }
        let record = G::Composite(format!("&{model_type}"), fields);
        self.import("go.laravel.com/model");
        let ctx = self.ctx_of(model);
        let used = result.is_some_and(|name| rest.iter().any(|s| mentions(s, name)));
        if !used {
            return self.run(G::call("model.Create", vec![ctx, record]));
        }
        let name = result.unwrap_or_default();
        let mut lines = Vec::new();
        let go = match bind {
            Bind::Assign(go) => {
                lines.push(format!("{go} = {}", record.go()));
                go.clone()
            }
            Bind::Declare => {
                let go = self.fresh(name);
                lines.push(format!("{go} := {}", record.go()));
                self.bind(name, &go, Ty::Record(model.to_string()));
                go
            }
        };
        lines.extend(self.run(G::call("model.Create", vec![ctx, G::atom(go)])));
        lines
    }

    /// The steps as the body of a function: in a transaction when the
    /// entry asks for one, and ending with what it gives back.
    pub fn body(&mut self, steps: &[Step], transaction: bool) -> Vec<String> {
        if !transaction {
            let mut lines = self.steps(steps);
            if !ends(steps) {
                lines.extend(self.give(None));
            }
            return lines;
        }
        // The kit's transaction, as DB::transaction: work that waits for the
        // commit and fails is its failure, where db.Transaction reports it.
        self.import("app/internal/highlevel");
        self.in_closure = true;
        let mut inner = self.block(steps);
        if !ends(steps) {
            inner.push("return nil".to_string());
        }
        self.in_closure = false;
        let mut lines = Vec::new();
        match &self.returns {
            Some(ty) => {
                lines.push(format!("var result {}", ty.go()));
                lines.push("err := highlevel.Transaction(ctx, func(ctx context.Context) error {".to_string());
                lines.extend(pad(inner));
                lines.push("})".to_string());
                lines.push("return result, err".to_string());
            }
            None => {
                lines.push("return highlevel.Transaction(ctx, func(ctx context.Context) error {".to_string());
                lines.extend(pad(inner));
                lines.push("})".to_string());
            }
        }
        lines
    }
}

/// The name a step gives what it reads or makes.
pub(super) fn result_of(step: &Step) -> Option<&str> {
    match &step.does {
        Does::Call { result, .. } | Does::Create { result, .. } => result.as_deref(),
        Does::Find { result, .. } | Does::First { result, .. } | Does::Query { result, .. } | Does::Count { result, .. } | Does::Aggregate { result, .. } => {
            Some(result)
        }
        _ => None,
    }
}

/// A job's Go type: `SendReceiptJob`.
pub(super) fn job_type(name: &str) -> String {
    let name = studly(name);
    if name.ends_with("Job") {
        name
    } else {
        format!("{name}Job")
    }
}

/// A notification's Go type: `OrderPaidNotification`.
pub(super) fn notification_type(name: &str) -> String {
    let name = studly(name);
    if name.ends_with("Notification") {
        name
    } else {
        format!("{name}Notification")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arg(value: serde_json::Value) -> Arg {
        let (arg, problems) = crate::logic::parse_arg(&value);
        assert!(problems.is_empty(), "{problems:?}");
        arg
    }

    #[test]
    fn expressions_print_as_gofmt_prints_them() {
        let a = G::atom("a");
        let b = G::atom("b");
        let c = G::atom("c");
        assert_eq!(G::bin("+", a.clone(), b.clone()).go(), "a + b");
        assert_eq!(G::bin("==", G::bin("+", a.clone(), b.clone()), c.clone()).go(), "a+b == c");
        assert_eq!(G::bin("+", a.clone(), G::bin("*", b.clone(), c.clone())).go(), "a + b*c");
        assert_eq!(G::call("f", vec![a.clone(), G::bin("+", b.clone(), c.clone())]).go(), "f(a, b+c)");
        assert_eq!(G::call("f", vec![G::bin("+", b.clone(), c.clone())]).go(), "f(b + c)");
        assert_eq!(G::not(G::bin("==", a.clone(), b.clone())).go(), "!(a == b)");
        assert_eq!(G::bin("*", G::bin("+", a.clone(), b.clone()), c.clone()).go(), "(a + b) * c");
        assert_eq!(G::bin("&&", G::bin(">", a.clone(), b.clone()), G::bin("<", b, c)).go(), "a > b && b < c");
        let chain = G::call("q", vec![]).method("WhereLike", vec![G::atom("\"name\""), G::bin("+", G::atom("\"%\""), a), G::atom("false")]);
        assert_eq!(chain.go(), "q().WhereLike(\"name\", \"%\"+a, false)");
    }

    #[test]
    fn values_meet_as_php_reads_them() {
        let app = AppManifest::default();
        let mut w = Writer::new(&app, "Job", None);
        w.bind("quantity", "quantity", Ty::Int);
        w.bind("price", "price", Ty::Money);
        w.bind("status", "status", Ty::Text);
        w.bind("total", "total", Ty::Float);
        let code = |w: &mut Writer, value: serde_json::Value| w.expr(&arg(value)).g.go();
        assert_eq!(code(&mut w, serde_json::json!({"call": "num.multiply", "args": ["$quantity", "$price"]})), "float64(quantity) * highlevel.Num(price)");
        assert_eq!(code(&mut w, serde_json::json!({"call": "num.add", "args": ["$quantity", 1]})), "quantity + 1");
        assert_eq!(code(&mut w, serde_json::json!({"call": "is.not", "args": [{"call": "is.equal", "args": ["$status", "draft"]}]})), "status != \"draft\"");
        // A text that reads as a number is compared as PHP compares one.
        assert_eq!(code(&mut w, serde_json::json!({"call": "is.equal", "args": ["$status", "1"]})), "highlevel.Same(status, \"1\")");
        assert_eq!(code(&mut w, serde_json::json!({"call": "is.greater", "args": ["$total", 10000]})), "total > 10000");
        assert_eq!(code(&mut w, serde_json::json!({"call": "is.greater", "args": ["$price", 5]})), "highlevel.Compare(price, 5) > 0");
        assert_eq!(code(&mut w, serde_json::json!({"text": "Paid: {price} for {status}"})), "\"Paid: \" + highlevel.TextOf(price) + \" for \" + status");
        assert_eq!(code(&mut w, serde_json::json!({"call": "str.join", "args": ["Count: ", "$quantity"]})), "\"Count: \" + highlevel.TextOf(quantity)");
    }
}
