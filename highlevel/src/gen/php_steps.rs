//! Steps as PHP: the body of a job's or an action's `handle`, and the texts
//! of a notification.
//!
//! Every step becomes the statement a Laravel developer would write by hand:
//! a query is an Eloquent query, `dispatch` is `Job::dispatch()`, `each` is a
//! `foreach`.

use super::php::{model_class, q};
use crate::app::AppManifest;
use crate::logic::{Arg, Call, Cond, Does, Part, Set, Sort, Step};
use crate::stdlib;
use serde_json::Value as Json;
use std::collections::BTreeSet;

const WIDTH: usize = 100;

pub(super) struct Writer<'a> {
    pub app: &'a AppManifest,
    /// The class being written. An import that shares its name keeps its full name.
    pub own: &'a str,
    /// The names read as `$this->name`: a job's or a notification's parameters.
    pub props: Vec<String>,
    /// The name that reads as `$notifiable`, in a notification.
    pub recipient: Option<&'static str>,
    /// Variables that may hold nothing, so reading a field from them must not fail.
    pub optional: BTreeSet<String>,
    /// Full class names to import.
    pub imports: BTreeSet<String>,
    /// The steps run inside a database transaction: what they hand to the queue waits for it.
    pub in_transaction: bool,
    /// What ending early gives back: `return;` or `return null;`.
    pub returns_value: bool,
    /// The places an action that gives back money gives it at: `"20.00"`, as
    /// the dry run, Go and Rust give it, where PHP's arithmetic gives `20`.
    pub returns_places: Option<u32>,
}

/// PHP for a written value.
pub(super) fn literal(value: &Json) -> String {
    match value {
        Json::String(s) => q(s),
        Json::Number(n) => n.to_string(),
        Json::Bool(b) => b.to_string(),
        Json::Null => "null".to_string(),
        Json::Array(items) => format!("[{}]", items.iter().map(literal).collect::<Vec<_>>().join(", ")),
        Json::Object(map) => {
            format!("[{}]", map.iter().map(|(key, value)| format!("{} => {}", q(key), literal(value))).collect::<Vec<_>>().join(", "))
        }
    }
}

/// Put the arguments into a standard function's PHP: `{0}` is the first.
fn expand(template: &str, args: &[String]) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let close = rest[open..].find('}').map(|c| open + c);
        match close.and_then(|c| rest[open + 1..c].parse::<usize>().ok().map(|i| (c, i))) {
            Some((c, i)) => {
                let arg = args.get(i).map(String::as_str).unwrap_or("null");
                // Text that is written out needs no cast to text.
                if arg.starts_with('\'') && out.ends_with("(string) ") {
                    out.truncate(out.len() - "(string) ".len());
                }
                out.push_str(arg);
                rest = &rest[c + 1..];
            }
            None => {
                out.push('{');
                rest = &rest[open + 1..];
            }
        }
    }
    out + rest
}

/// Whether a standard function's PHP is an expression with an operator, which
/// needs brackets when it is put inside another.
fn is_operator(template: &str) -> bool {
    template.starts_with("! ") || [" . ", " + ", " - ", " * ", " / ", " == ", " > ", " < ", " >= ", " <= ", " && ", " || "].iter().any(|op| template.contains(op))
}

fn pad(lines: Vec<String>) -> Vec<String> {
    lines.into_iter().map(|line| if line.is_empty() { line } else { format!("    {line}") }).collect()
}

impl<'a> Writer<'a> {
    pub fn new(app: &'a AppManifest, own: &'a str) -> Writer<'a> {
        Writer {
            app,
            own,
            props: Vec::new(),
            recipient: None,
            optional: BTreeSet::new(),
            imports: BTreeSet::new(),
            in_transaction: false,
            returns_value: false,
            returns_places: None,
        }
    }

    /// The `use` lines for everything the code names.
    pub fn uses(&self) -> String {
        self.imports.iter().map(|class| format!("use {class};\n")).collect()
    }

    /// Name a class the way a Laravel app does: imported at the top and used
    /// by its short name. A class whose short name is taken keeps its full name.
    pub fn class(&mut self, full: &str) -> String {
        let short = full.rsplit('\\').next().unwrap_or(full);
        let taken = short == self.own || self.imports.iter().any(|other| other != full && other.rsplit('\\').next() == Some(short));
        if taken {
            return format!("\\{full}");
        }
        self.imports.insert(full.to_string());
        short.to_string()
    }

    /// Import the Laravel classes a piece of generated PHP names in full.
    fn laravel(&mut self, code: &str) -> String {
        let mut out = String::new();
        let mut rest = code;
        while let Some(at) = rest.find("\\Illuminate\\") {
            out.push_str(&rest[..at]);
            let path = &rest[at + 1..];
            let end = path.find(|c: char| !(c.is_ascii_alphanumeric() || c == '\\')).unwrap_or(path.len());
            out.push_str(&self.class(&path[..end]));
            rest = &path[end..];
        }
        out + rest
    }

    fn model(&mut self, name: &str) -> String {
        let full = model_class(self.app, name);
        self.class(&full)
    }

    /// A reference as PHP. A parameter of a job is a property, anything else a
    /// local variable, and each further name reads a field. A relation that
    /// is not set reads as null instead of failing.
    pub fn reference(&self, path: &str) -> String {
        let mut parts = path.split('.');
        let head = parts.next().unwrap_or_default();
        let mut out = if self.recipient == Some(head) {
            "$notifiable".to_string()
        } else if self.props.iter().any(|p| p == head) {
            format!("$this->{head}")
        } else {
            format!("${head}")
        };
        for (i, part) in parts.enumerate() {
            out.push_str(if i == 0 && !self.optional.contains(head) { "->" } else { "?->" });
            out.push_str(part);
        }
        out
    }

    /// A text as PHP, and whether it is more than one piece.
    pub fn text(&mut self, parts: &[Part]) -> (String, bool) {
        let pieces: Vec<String> = parts
            .iter()
            .map(|part| match part {
                Part::Lit(text) => q(text),
                Part::Ref(path) => self.reference(path),
            })
            .collect();
        match pieces.as_slice() {
            [] => ("''".to_string(), false),
            [one] if matches!(parts[0], Part::Lit(_)) => (one.clone(), false),
            [one] => (format!("(string) {one}"), false),
            _ => (pieces.join(" . "), true),
        }
    }

    fn call(&mut self, call: &Call) -> (String, bool) {
        match call.kind.as_str() {
            "standard" => {
                // A secret is read from the config, which carries each one by name.
                if let (Some(name), "secret.get") = (call.args.first().and_then(|a| if let Arg::Value(Json::String(name)) = a { Some(name) } else { None }), call.function.as_str()) {
                    return (format!("(string) config({})", q(&format!("highlevel.secrets.{name}"))), false);
                }
                let Some(function) = stdlib::find(&call.function) else { return ("null".to_string(), false) };
                let operator = is_operator(function.php);
                let args: Vec<String> = call
                    .args
                    .iter()
                    .map(|arg| match self.arg(arg) {
                        (code, true) if operator => format!("({code})"),
                        (code, _) => code,
                    })
                    .collect();
                (self.laravel(&expand(function.php, &args)), operator)
            }
            "action" => {
                let args = self.args(&call.args, self.app.action(&call.function).map(|a| a.params.len()));
                let class = match self.app.action(&call.function) {
                    Some(action) => self.class(&super::php::action_class_name(action)),
                    None => call.function.clone(),
                };
                (format!("app({class}::class)->handle({args})"), false)
            }
            _ => {
                let args = self.args(&call.args, self.app.service(&call.function).map(|f| f.params.len()));
                let class = self.class("App\\Highlevel\\Native");
                (format!("{class}::{}({args})", call.function), false)
            }
        }
    }

    /// An argument as PHP, and whether it needs brackets inside an operator.
    pub fn arg(&mut self, arg: &Arg) -> (String, bool) {
        match arg {
            Arg::Value(value) => (literal(value), false),
            Arg::Ref(path) => (self.reference(path), false),
            Arg::Call(call) => self.call(call),
            Arg::Text(parts) => self.text(parts),
            Arg::Map(entries) => {
                let entries: Vec<String> = entries.iter().map(|(key, value)| format!("{} => {}", q(key), self.arg(value).0)).collect();
                (format!("[{}]", entries.join(", ")), false)
            }
            Arg::List(items) => {
                let items: Vec<String> = items.iter().map(|item| self.arg(item).0).collect();
                (format!("[{}]", items.join(", ")), false)
            }
        }
    }

    /// The arguments of a call that takes `takes` of them: optional ones left out at the
    /// end are passed as nothing.
    fn args(&mut self, args: &[Arg], takes: Option<usize>) -> String {
        let mut passed: Vec<String> = args.iter().map(|arg| self.arg(arg).0).collect();
        while passed.len() < takes.unwrap_or(0) {
            passed.push("null".to_string());
        }
        passed.join(", ")
    }

    /// Whether what a call returns may be nothing.
    fn may_be_nothing(&self, call: &Call) -> bool {
        match call.kind.as_str() {
            "standard" => stdlib::find(&call.function).and_then(|f| f.returns).is_some_and(|r| r.ends_with('?')),
            "action" => self.app.action(&call.function).and_then(|a| a.returns.as_ref()).is_some_and(|r| r.optional),
            _ => self.app.service(&call.function).and_then(|s| s.returns.as_ref()).is_some_and(|r| r.optional),
        }
    }

    /// The column a field is stored in, and whether it holds a record's id.
    fn column(&self, model: &str, field: &str) -> (String, bool) {
        match self.app.entity(model).and_then(|e| e.field(field)) {
            Some(f) => (f.column.clone().unwrap_or_else(|| field.to_string()), f.kind == "belongs_to"),
            None => (field.to_string(), false),
        }
    }

    /// A value compared with or stored in a field: a record is stored as its id.
    fn field_value(&mut self, arg: &Arg, relation: bool) -> (String, bool) {
        match arg {
            Arg::Ref(path) if relation => (self.reference(&format!("{path}.id")), false),
            Arg::Call(call) if relation => {
                let nothing = self.may_be_nothing(call);
                (format!("{}{}id", self.call(call).0, if nothing { "?->" } else { "->" }), false)
            }
            other => self.arg(other),
        }
    }

    fn like(&mut self, arg: &Arg, before: &str, after: &str) -> String {
        match arg {
            Arg::Value(Json::String(text)) => q(&format!("{before}{text}{after}")),
            other => {
                let (code, compound) = self.arg(other);
                let code = if compound { format!("({code})") } else { code };
                [(!before.is_empty()).then(|| q(before)), Some(code), (!after.is_empty()).then(|| q(after))]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" . ")
            }
        }
    }

    /// An Eloquent query as the calls chained after `Model::query()`.
    pub fn query(&mut self, model: &str, conds: &[Cond], sorts: &[Sort]) -> Vec<String> {
        let mut chain = Vec::new();
        for cond in conds {
            let (column, relation) = self.column(model, &cond.field);
            let column = q(&column);
            let nothing = matches!(cond.args.first(), Some(Arg::Value(Json::Null)));
            let value = match cond.args.first() {
                Some(arg) => self.field_value(arg, relation).0,
                None => "null".to_string(),
            };
            // Tags and pairs are JSON: empty is null or nothing in it, and a tag is looked for inside.
            let kind = self.app.entity(model).and_then(|e| e.field(&cond.field)).map(|f| f.kind.clone()).unwrap_or_default();
            if matches!(kind.as_str(), "tags" | "keyvalue") {
                chain.push(match cond.op.as_str() {
                    "is" => format!("->where(fn ($q) => $q->whereNull({column})->orWhereJsonLength({column}, 0))"),
                    "not" => format!("->whereJsonLength({column}, '>', 0)"),
                    _ => format!("->whereJsonContains({column}, {value})"),
                });
                continue;
            }
            chain.push(match cond.op.as_str() {
                "is" if nothing => format!("->whereNull({column})"),
                "not" if nothing => format!("->whereNotNull({column})"),
                "is" => format!("->where({column}, {value})"),
                "not" => format!("->where({column}, '!=', {value})"),
                "gt" => format!("->where({column}, '>', {value})"),
                "gte" => format!("->where({column}, '>=', {value})"),
                "lt" => format!("->where({column}, '<', {value})"),
                "lte" => format!("->where({column}, '<=', {value})"),
                "in" => {
                    let values: Vec<String> = cond.args.iter().map(|arg| self.field_value(arg, relation).0).collect();
                    format!("->whereIn({column}, [{}])", values.join(", "))
                }
                "contains" => format!("->whereLike({column}, {})", self.like(&cond.args[0], "%", "%")),
                "starts_with" => format!("->whereLike({column}, {})", self.like(&cond.args[0], "", "%")),
                _ => format!("->whereLike({column}, {})", self.like(&cond.args[0], "%", "")),
            });
        }
        for sort in sorts {
            chain.push(format!("->{}({})", if sort.desc { "orderByDesc" } else { "orderBy" }, q(&sort.field)));
        }
        chain
    }

    /// `$name = Model::query()->…;` on one line when it is short, one call per line otherwise.
    fn chained(&mut self, result: &str, model: &str, chain: Vec<String>) -> Vec<String> {
        let start = format!("${result} = {}::query()", self.model(model));
        let line = format!("{start}{};", chain.concat());
        if line.len() + 8 <= WIDTH {
            return vec![line];
        }
        let mut lines = vec![start];
        let last = chain.len() - 1;
        lines.extend(chain.into_iter().enumerate().map(|(i, call)| format!("    {call}{}", if i == last { ";" } else { "" })));
        lines
    }

    fn sets(&mut self, model: Option<&str>, sets: &[Set]) -> Vec<String> {
        sets.iter()
            .map(|set| {
                let (column, relation) = match model {
                    Some(model) => self.column(model, &set.field),
                    None => (set.field.clone(), false),
                };
                format!("    {} => {},", q(&column), self.field_value(&set.value, relation).0)
            })
            .collect()
    }

    /// The model a record reference holds, worked out from the steps before it.
    /// Whether a reference may read as nothing: it starts from a value that
    /// may be missing, or passes through a relation that need not be set.
    fn reads_nothing(&self, path: &str, known: &[(String, String)]) -> bool {
        let mut parts = path.split('.');
        let head = parts.next().unwrap_or_default();
        if self.optional.contains(head) {
            return true;
        }
        let mut model = known.iter().rev().find(|(name, _)| name == head).map(|(_, model)| model.clone());
        for part in parts {
            let Some(field) = model.as_deref().and_then(|m| self.app.entity(m)).and_then(|e| e.field(part)) else { return false };
            if field.optional {
                return true;
            }
            model = field.target.clone();
        }
        false
    }

    fn model_of(&self, path: &str, known: &[(String, String)]) -> Option<String> {
        let mut parts = path.split('.');
        let head = parts.next()?;
        let mut model = known.iter().rev().find(|(name, _)| name == head).map(|(_, model)| model.clone())?;
        for part in parts {
            model = self.app.entity(&model)?.field(part)?.target.clone()?;
        }
        Some(model)
    }

    fn statement(&mut self, step: &Step, known: &mut Vec<(String, String)>) -> Vec<String> {
        match &step.does {
            Does::Call { call, result } => {
                let code = self.call(call).0;
                match result {
                    Some(name) => {
                        if self.may_be_nothing(call) {
                            self.optional.insert(name.clone());
                        }
                        let returns = match call.kind.as_str() {
                            "action" => self.app.action(&call.function).and_then(|a| a.returns.clone()),
                            "native" => self.app.service(&call.function).and_then(|s| s.returns.clone()),
                            _ => None,
                        };
                        if let Some(returns) = returns {
                            known.push((name.clone(), returns.kind));
                        }
                        vec![format!("${name} = {code};")]
                    }
                    None => vec![format!("{code};")],
                }
            }
            Does::If { cond, then, otherwise } => {
                let mut lines = vec![format!("if ({}) {{", self.arg(cond).0)];
                lines.extend(pad(self.block(then, &mut known.clone())));
                if !otherwise.is_empty() {
                    lines.push("} else {".to_string());
                    lines.extend(pad(self.block(otherwise, &mut known.clone())));
                }
                lines.push("}".to_string());
                lines
            }
            Does::Each { list, item, steps } => {
                let mut inner = known.clone();
                if let Arg::Ref(path) = list {
                    if let Some(model) = self.model_of(path, known) {
                        inner.push((item.clone(), model));
                    }
                }
                let mut lines = vec![format!("foreach ({} as ${item}) {{", self.arg(list).0)];
                lines.extend(pad(self.block(steps, &mut inner)));
                lines.push("}".to_string());
                lines
            }
            Does::Find { model, id, result } => {
                known.push((result.clone(), model.clone()));
                vec![format!("${result} = {}::findOrFail({});", self.model(model), self.arg(id).0)]
            }
            Does::First { model, conds, sorts, result } => {
                known.push((result.clone(), model.clone()));
                self.optional.insert(result.clone());
                let mut chain = self.query(model, conds, &crate::logic::by_id_last(sorts));
                chain.push("->first()".to_string());
                self.chained(result, model, chain)
            }
            Does::Query { model, conds, sorts, limit, result } => {
                known.push((result.clone(), model.clone()));
                let mut chain = self.query(model, conds, &crate::logic::by_id_last(sorts));
                if let Some(limit) = limit {
                    chain.push(format!("->limit({limit})"));
                }
                chain.push("->get()".to_string());
                self.chained(result, model, chain)
            }
            Does::Count { model, conds, result } => {
                let mut chain = self.query(model, conds, &[]);
                chain.push("->count()".to_string());
                self.chained(result, model, chain)
            }
            Does::Aggregate { function, model, field, conds, result } => {
                let mut chain = self.query(model, conds, &[]);
                chain.push(format!("->{function}({})", q(&self.column(model, field).0)));
                // A decimal is written at its places on every database, as in every language:
                // a sum or a bound of a decimal column at the column's, an average at a decimal's.
                let kind = self.app.entity(model).and_then(|e| e.field(field)).map(|f| f.kind.as_str()).unwrap_or_default();
                let places = match (function.as_str(), kind) {
                    ("avg", _) | (_, "decimal") => Some(4),
                    (_, "money") => Some(2),
                    _ => None,
                };
                let mut lines = self.chained(result, model, chain);
                let named = format!("${result}");
                match places {
                    Some(places) => {
                        let decimal = self.class("App\\Highlevel\\Decimal");
                        lines.push(format!("{named} = {decimal}::at({named}, {places});"));
                    }
                    // A database may give a sum of whole numbers as text.
                    None if function == "sum" && kind == "integer" => lines.push(format!("{named} = (int) {named};")),
                    None => {}
                }
                lines
            }
            Does::Create { model, set, result } => {
                let class = self.model(model);
                let start = match result {
                    Some(name) => {
                        known.push((name.clone(), model.clone()));
                        format!("${name} = {class}::create([")
                    }
                    None => format!("{class}::create(["),
                };
                let mut lines = vec![start];
                lines.extend(self.sets(Some(model), set));
                lines.push("]);".to_string());
                lines
            }
            Does::Update { record, set } => {
                let model = self.model_of(record, known);
                let mut lines = vec![format!("{}->update([", self.reference(record))];
                lines.extend(self.sets(model.as_deref(), set));
                lines.push("]);".to_string());
                lines
            }
            Does::Delete { record } => vec![format!("{}->delete();", self.reference(record))],
            Does::Dispatch { job, args, run, delay } => {
                let target = self.app.job(job);
                let class = match target {
                    Some(target) => self.class(&super::php::job_class_name(target)),
                    None => job.clone(),
                };
                let mode = run.clone().or_else(|| target.map(|t| t.run.clone())).unwrap_or_else(|| "async".to_string());
                let args = self.args(args, target.map(|t| t.params.len()));
                if mode == "sync" {
                    return vec![format!("{class}::dispatchSync({args});")];
                }
                let mut code = format!("{class}::dispatch({args})");
                if let Some(seconds) = delay.filter(|seconds| *seconds > 0) {
                    code.push_str(&format!("->delay(now()->addSeconds({seconds}))"));
                }
                if self.in_transaction {
                    code.push_str("->afterCommit()");
                }
                vec![format!("{code};")]
            }
            Does::Notify { to, notification, args } => {
                let class = match self.app.notification(notification) {
                    Some(target) => self.class(&super::php::notification_class_name(target)),
                    None => notification.clone(),
                };
                let facade = self.class("Illuminate\\Support\\Facades\\Notification");
                // A relation that is not set has nobody to tell.
                let nobody = match to {
                    Arg::Ref(path) => self.reads_nothing(path, known),
                    Arg::Call(call) => self.may_be_nothing(call),
                    _ => false,
                };
                let to = self.arg(to).0;
                let send = format!("{facade}::send({to}, new {class}({}))", self.args(args, self.app.notification(notification).map(|n| n.params.len())));
                // Inside a transaction a message waits for the commit, so that nothing is
                // said about what is then undone. A queued one waits by itself.
                let queued = self.app.notification(notification).is_some_and(|n| n.queued);
                let send = if self.in_transaction && !queued {
                    format!("{}::afterCommit(fn () => {send});", self.class("Illuminate\\Support\\Facades\\DB"))
                } else {
                    format!("{send};")
                };
                if nobody {
                    vec![format!("if ({to} !== null) {{"), format!("    {send}"), "}".to_string()]
                } else {
                    vec![send]
                }
            }
            Does::Return { value } => {
                let given = self.arg(value).0;
                match self.returns_places {
                    Some(places) if given != "null" => {
                        let decimal = self.class("App\\Highlevel\\Decimal");
                        vec![format!("return {decimal}::at({given}, {places});")]
                    }
                    _ => vec![format!("return {given};")],
                }
            }
            Does::Stop => vec![if self.returns_value { "return null;" } else { "return;" }.to_string()],
            Does::Fail { message, status } => {
                vec![format!("throw new \\Highlevel\\Failed({}, {status});", self.arg(message).0)]
            }
        }
    }

    fn block(&mut self, steps: &[Step], known: &mut Vec<(String, String)>) -> Vec<String> {
        let mut lines = Vec::new();
        for (i, step) in steps.iter().enumerate() {
            // The glossary can explain a step, by where it is.
            if let Some(text) = super::php::term(self.app, &format!("{}.{}", self.own, step.at)) {
                lines.push(format!("// {text}"));
            }
            let when = step.when.as_ref().map(|when| self.arg(when).0);
            // A result named under a `when` holds what Go and Rust start it at
            // when the step does not run, so the steps after it can read it.
            if when.is_some() {
                let rest = &steps[i + 1..];
                if let Some(name) = super::go_steps::result_of(step).filter(|name| rest.iter().any(|s| super::go_steps::mentions(s, name))) {
                    let zero = self.unrun(step);
                    lines.push(format!("${name} = {zero};"));
                    if zero == "null" {
                        self.optional.insert(name.to_string());
                    }
                }
            }
            let statement = self.statement(step, known);
            match when {
                Some(condition) => {
                    lines.push(format!("if ({condition}) {{"));
                    lines.extend(pad(statement));
                    lines.push("}".to_string());
                }
                None => lines.extend(statement),
            }
        }
        lines
    }

    /// What a step's result holds when its `when` keeps it from running:
    /// nothing for a record, and the zero of a value, as in Go and Rust.
    fn unrun(&self, step: &Step) -> &'static str {
        let zero = |kind: &str, list: bool, optional: bool| match kind {
            _ if list => "[]",
            _ if optional => "null",
            "text" | "string" | "email" | "url" | "slug" => "''",
            "integer" | "int" => "0",
            "float" | "number" => "0.0",
            "boolean" | "bool" => "false",
            _ => "null",
        };
        match &step.does {
            Does::Count { .. } => "0",
            Does::Query { .. } => "collect()",
            Does::Call { call, .. } => match call.kind.as_str() {
                "standard" => stdlib::find(&call.function).and_then(|f| f.returns).map_or("null", |r| {
                    let (r, optional) = r.strip_suffix('?').map_or((r, false), |r| (r, true));
                    let (r, list) = r.strip_suffix("[]").map_or((r, r == "list"), |r| (r, true));
                    zero(r, list, optional)
                }),
                kind => {
                    let returns = if kind == "action" { self.app.action(&call.function).and_then(|a| a.returns.as_ref()) } else { self.app.service(&call.function).and_then(|s| s.returns.as_ref()) };
                    match returns {
                        Some(t) if t.list && self.app.entity(&t.kind).is_some() => "collect()",
                        Some(t) => zero(&t.kind, t.list, t.optional),
                        None => "null",
                    }
                }
            },
            _ => "null",
        }
    }

    /// The steps as the lines of a method body, indented `depth` levels.
    /// `records` are the parameters that hold a record, with their model.
    pub fn body(&mut self, steps: &[Step], records: &[(String, String)], depth: usize) -> String {
        let mut known = records.to_vec();
        let indent = "    ".repeat(depth);
        self.block(steps, &mut known)
            .into_iter()
            .map(|line| if line.is_empty() { "\n".to_string() } else { format!("{indent}{line}\n") })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_functions_nest_with_brackets_where_php_needs_them() {
        let app = AppManifest::default();
        let mut w = Writer::new(&app, "Job");
        w.props = vec!["order".into()];
        let (arg, problems) = crate::logic::parse_arg(&serde_json::json!(
            {"call": "is.greater", "args": [{"call": "num.add", "args": ["$order.total", 1]}, {"call": "num.abs", "args": ["$limit"]}]}
        ));
        assert!(problems.is_empty());
        assert_eq!(w.arg(&arg).0, "($this->order->total + 1) > abs($limit)");
        let (arg, _) = crate::logic::parse_arg(&serde_json::json!({"call": "str.upper", "args": [{"text": "Order {order.customer.name}!"}]}));
        assert_eq!(w.arg(&arg).0, "Str::upper('Order ' . $this->order->customer?->name . '!')");
        assert_eq!(w.uses(), "use Illuminate\\Support\\Str;\n");
        // A class that shares the name of the one being written keeps its full name.
        assert_eq!(Writer::new(&app, "Str").laravel("\\Illuminate\\Support\\Str::uuid()"), "\\Illuminate\\Support\\Str::uuid()");
    }

    /// A result named under a `when` is there when the step does not run,
    /// holding what Go and Rust start it at.
    #[test]
    fn a_result_named_under_a_when_is_there_when_the_step_is_not_run() {
        let project = crate::project::Project::locate(Some(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/shop")))).unwrap();
        let (source, diags) = crate::source::load(&project.sources().unwrap());
        assert!(diags.is_empty(), "{diags:?}");
        let app = crate::app::from_source(&source).unwrap();
        let (steps, problems) = crate::logic::parse(&[
            serde_json::json!({"first": "Order", "where": {"number": "$number"}, "as": "found", "when": {"call": "is.present", "args": ["$number"]}}),
            serde_json::json!({"count": "Order", "where": {"number": "$number"}, "as": "orders", "when": {"call": "is.present", "args": ["$number"]}}),
            serde_json::json!({"call": "str.upper", "args": ["$number"], "as": "loud", "when": {"call": "is.present", "args": ["$number"]}}),
            serde_json::json!({"count": "Order", "as": "unread", "when": {"call": "is.present", "args": ["$number"]}}),
            serde_json::json!({"return": {"text": "{found.number} {orders} {loud}"}}),
        ]);
        assert!(problems.is_empty(), "{problems:?}");
        let body = Writer::new(&app, "Find").body(&steps, &[], 0);
        assert!(body.starts_with("$found = null;\nif (filled($number)) {\n    $found = Order::query()"), "{body}");
        assert!(body.contains("$orders = 0;\nif (filled($number)) {\n"), "{body}");
        assert!(body.contains("$loud = '';\nif (filled($number)) {\n"), "{body}");
        // What nothing after it reads is not given a start.
        assert!(!body.contains("$unread = 0;"), "{body}");
        assert!(body.contains("$found?->number"), "{body}");
    }

    #[test]
    fn money_an_action_gives_back_is_at_two_places() {
        let project = crate::project::Project::locate(Some(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/shop")))).unwrap();
        let (source, diags) = crate::source::load(&project.sources().unwrap());
        assert!(diags.is_empty(), "{diags:?}");
        let app = crate::app::from_source(&source).unwrap();
        let (steps, problems) = crate::logic::parse(&[
            serde_json::json!({"return": null, "when": {"call": "is.empty", "args": ["$total"]}}),
            serde_json::json!({"return": "$total"}),
        ]);
        assert!(problems.is_empty(), "{problems:?}");
        let mut w = Writer::new(&app, "Price");
        w.returns_places = Some(2);
        let body = w.body(&steps, &[], 0);
        // `20.00`, as the dry run, Go and Rust give it, not PHP's `20`.
        assert!(body.contains("return Decimal::at($total, 2);"), "{body}");
        assert!(body.contains("return null;"), "{body}");
        assert!(w.uses().contains("App\\Highlevel\\Decimal"), "{:?}", w.uses());
    }
}
