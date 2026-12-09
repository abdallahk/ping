//! What a list of steps means: every name resolves, every value fits the
//! place it is put in, and every record that is read or written exists in
//! the app's models. Also the entries built from steps: actions and
//! notifications.

use super::{is_lower_name, literal_fits, suggest, Ck};
use crate::app::{ParamInfo, TestCase, TypeInfo};
use crate::diag::{Diagnostic, Span};
use crate::logic::{self, Arg, Call, Cond, Does, Part, Set, Sort, Step};
use crate::stdlib;
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

/// The methods a request is sent with.
const HTTP_METHODS: [&str; 7] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

/// The type of a value while steps are checked.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Ty {
    /// A scalar type, `enum`, `any`, or a model's name.
    pub kind: String,
    pub list: bool,
    pub optional: bool,
}

impl Ty {
    pub fn of(kind: &str) -> Ty {
        Ty { kind: kind.to_string(), list: false, optional: false }
    }

    fn list_of(kind: &str) -> Ty {
        Ty { list: true, ..Ty::of(kind) }
    }

    /// A stored field's type as steps see it: tags are a list of texts.
    fn field(kind: &str) -> Ty {
        match kind {
            "tags" => Ty::list_of("text"),
            _ => Ty::of(kind),
        }
    }

    fn maybe(kind: &str) -> Ty {
        Ty { optional: true, ..Ty::of(kind) }
    }

    /// As the standard functions write a type: `text`, `User?`, `list`.
    fn parse(text: &str) -> Ty {
        if let Some(kind) = text.strip_suffix("[]") {
            return Ty::list_of(kind);
        }
        match text.strip_suffix('?') {
            Some(kind) => Ty::maybe(kind),
            None => Ty::of(text),
        }
    }

    fn from(info: &TypeInfo) -> Ty {
        Ty { kind: info.kind.clone(), list: info.list, optional: info.optional }
    }

    /// The type as messages show it: `Order`, `Order[]`.
    fn text(&self) -> String {
        format!("{}{}", self.kind, if self.list { "[]" } else { "" })
    }

    fn is_scalar(&self) -> bool {
        !self.list
            && (crate::source::SCALARS.contains(&self.kind.as_str())
                || matches!(self.kind.as_str(), "enum" | "any" | "richtext" | "file" | "image"))
    }
}

/// A name `.env` can set and a secret can have: `STRIPE_SECRET`.
pub fn is_secret_name(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_uppercase()) && text.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// Arithmetic that gives a whole number when everything it is given is whole.
const WHOLE: [&str; 6] = ["num.add", "num.subtract", "num.multiply", "num.min", "num.max", "num.abs"];

/// Whether a value of type `actual` can go where `expected` is asked for.
fn fits(actual: &Ty, expected: &Ty) -> bool {
    if expected.kind == "any" || (actual.kind == "any" && !actual.list) {
        return true;
    }
    if expected.kind == "list" {
        return actual.list;
    }
    actual.list == expected.list && stdlib::fits(&actual.kind, &expected.kind)
}

fn class(kind: &str) -> &'static str {
    match kind {
        "integer" | "decimal" | "money" => "number",
        "text" | "longtext" | "richtext" | "email" | "enum" | "file" | "image" => "text",
        "date" | "datetime" => "date",
        _ => "other",
    }
}

pub(super) type Scope = BTreeMap<String, Ty>;

/// The entry whose steps are being checked.
pub(super) struct Body<'b> {
    pub file: &'b str,
    pub name: &'b str,
    /// `job` or `action`: what the entry is, and the code its problems carry.
    pub what: &'static str,
    /// What an action gives back.
    pub returns: Option<&'b TypeInfo>,
}

/// A stored field as a `where` or a `set` sees it.
struct Stored {
    ty: Ty,
    /// The values of an enum.
    values: Vec<String>,
    relation: bool,
}

/// How to say what a place expects: `` `num.add` expects `decimal` for `a` ``.
struct Slot {
    expects: String,
    name: String,
    expected: Ty,
}

const USER_FIELDS: [(&str, &str); 5] =
    [("id", "integer"), ("name", "text"), ("email", "email"), ("created_at", "datetime"), ("updated_at", "datetime")];

impl<'a> Ck<'a> {
    pub(super) fn scope_of(params: &[ParamInfo]) -> Scope {
        params.iter().map(|p| (p.name.clone(), Ty::from(&p.ty()))).collect()
    }

    /// Check the steps of a job or an action.
    pub(super) fn body(&mut self, b: &Body, written: &[Value], params: &[ParamInfo]) {
        let (steps, problems) = logic::parse(written);
        for problem in problems {
            let diag = Diagnostic::new(b.what, &Span::new(b.file, format!("{}: steps.{}", b.name, problem.at)), problem.msg);
            self.d.push(match problem.help {
                Some(help) => diag.help(help),
                None => diag,
            });
        }
        if written.is_empty() {
            self.err_help(
                b.what,
                b.file,
                b.name,
                format!("{} `{}` does nothing", b.what, b.name),
                "add a step: `{\"call\": \"some_function\"}`",
            );
        }
        let mut scope = Self::scope_of(params);
        self.steps(b, &steps, &mut scope);
        if let Some(returns) = b.returns.filter(|returns| !returns.optional) {
            let ends = matches!(steps.last(), Some(Step { when: None, does: Does::Return { .. } | Does::Fail { .. }, .. }));
            if !ends && !written.is_empty() {
                self.err_help(
                    b.what,
                    b.file,
                    b.name,
                    format!("action `{}` returns `{}`, but its steps can end without giving one", b.name, returns.text()),
                    "end the steps with `{\"return\": …}`, or make the result optional",
                );
            }
        }
    }

    fn steps(&mut self, b: &Body, steps: &[Step], scope: &mut Scope) {
        let mut ended = false;
        for step in steps {
            if ended {
                self.err(b.what, b.file, format!("{}: steps.{}", b.name, step.at), "this step is never reached; the steps end before it");
                break;
            }
            self.step(b, step, scope);
            ended = step.when.is_none() && matches!(step.does, Does::Return { .. } | Does::Stop | Does::Fail { .. });
        }
    }

    fn describe(arg: &Arg) -> String {
        match arg {
            Arg::Ref(path) => format!("`${path}`"),
            Arg::Call(call) => format!("what `{}` returns", call.function),
            Arg::Text(_) => "a text".to_string(),
            Arg::Value(_) => "this value".to_string(),
            Arg::Map(_) => "this object".to_string(),
            Arg::List(_) => "this list".to_string(),
        }
    }

    /// The type a `$reference` comes to, following fields through relations.
    fn reference(&mut self, b: &Body, at: &str, path: &str, scope: &Scope) -> Option<Ty> {
        let parts: Vec<&str> = path.split('.').collect();
        let Some(mut ty) = scope.get(parts[0]).cloned() else {
            let diag = Diagnostic::new(b.what, &Span::new(b.file, at), format!("unknown reference `${}`", parts[0]));
            self.d.push(match suggest(parts[0], scope.keys().map(String::as_str)) {
                Some(hint) => diag.help(hint),
                None => diag.help(format!("a reference is one of the {}'s parameters, or the `as` name of an earlier step", b.what)),
            });
            return None;
        };
        for segment in &parts[1..] {
            if ty.list {
                self.err_help(
                    b.what,
                    b.file,
                    at,
                    format!("`{segment}` cannot be read from a list"),
                    "go through the list with `each`, and read the field from each item",
                );
                return None;
            }
            let through = ty.optional;
            if ty.kind == "any" && segment.parse::<usize>().is_ok() {
                self.err_help(
                    b.what,
                    b.file,
                    at,
                    format!("`{segment}` cannot be read with a dot: it is a place in a list"),
                    format!("call `json.get` with the path, as `{{\"call\": \"json.get\", \"args\": [\"${}\", \"{}\"]}}`", parts[0], parts[1..].join(".")),
                );
                return None;
            }
            ty = match (ty.kind.as_str(), *segment) {
                // What a value from outside holds is known only when it comes.
                ("any", _) => Ty::of("any"),
                (_, "id") => Ty::of("integer"),
                (_, "created_at" | "updated_at") => Ty::of("datetime"),
                ("User", "name") => Ty::of("text"),
                ("User", "email") => Ty::of("email"),
                ("User", _) => Ty::of("any"),
                (model, field) => {
                    let Some(m) = self.src.model(model) else {
                        self.err(b.what, b.file, at, format!("`{segment}` cannot be read from a `{model}`; only a model has fields"));
                        return None;
                    };
                    match m.field(field) {
                        None => {
                            let options: Vec<&str> = m.fields.iter().map(|f| f.name.as_str()).collect();
                            self.unknown(b.what, b.file, at, &format!("field of {model}"), field, options);
                            return None;
                        }
                        Some(f) if f.kind == "has_many" => Ty::list_of(f.model.as_deref().unwrap_or_default()),
                        Some(f) if f.kind == "belongs_to" => Ty { optional: f.optional, ..Ty::of(f.model.as_deref().unwrap_or_default()) },
                        Some(f) => Ty { optional: f.optional, ..Ty::field(&f.kind) },
                    }
                }
            };
            ty.optional |= through;
        }
        Some(ty)
    }

    /// What a function takes and gives back.
    fn signature(&mut self, b: &Body, at: &str, call: &Call) -> Option<(Vec<(String, Ty)>, Option<Ty>)> {
        match call.kind.as_str() {
            "standard" => {
                let Some(function) = stdlib::find(&call.function) else {
                    let message = format!("unknown standard function `{}`", call.function);
                    match stdlib::near(&call.function) {
                        Some(help) => self.err_help(b.what, b.file, at, message, help),
                        None => self.err_help(b.what, b.file, at, message, "`highlevel functions` lists them all"),
                    }
                    return None;
                };
                if let Some(primitive) = function.uses {
                    if !self.src.primitive(primitive) {
                        self.err_help(
                            "app",
                            b.file,
                            at,
                            format!("`{}` uses `{primitive}`, but the app does not declare it", function.name),
                            format!("add `\"{primitive}\": \"<provider>\"` to the app's primitives"),
                        );
                    }
                }
                Some((
                    function.params.iter().map(|(name, ty)| (name.to_string(), Ty::parse(ty))).collect(),
                    function.returns.map(Ty::parse),
                ))
            }
            "action" => {
                let Some(action) = self.src.action(&call.function) else {
                    let options: Vec<&str> = self.src.actions.iter().map(|a| a.name.as_str()).collect();
                    self.unknown(b.what, b.file, at, "action", &call.function, options);
                    return None;
                };
                Some((
                    action.params.iter().map(|p| (p.name.clone(), Ty::from(&p.ty()))).collect(),
                    action.returns.as_ref().map(Ty::from),
                ))
            }
            _ => {
                let Some(service) = self.src.service(&call.function) else {
                    let options: Vec<&str> = self.src.services.iter().map(|s| s.name.as_str()).collect();
                    let diag = Diagnostic::new(b.what, &Span::new(b.file, at), format!("unknown function `{}`", call.function));
                    self.d.push(match suggest(&call.function, options.into_iter()) {
                        Some(hint) => diag.help(hint),
                        None => diag.help(format!(
                            "declare it with `highlevel add native {}`, or see `highlevel functions` for the standard ones",
                            call.function
                        )),
                    });
                    return None;
                };
                Some((
                    service.params.iter().map(|p| (p.name.clone(), Ty::from(&p.ty()))).collect(),
                    service.returns.as_ref().map(Ty::from),
                ))
            }
        }
    }

    /// Check what is passed against what is taken, by position.
    fn args_fit(&mut self, b: &Body, at: &str, callee: &str, params: &[(String, Ty)], args: &[Arg], scope: &Scope) {
        // Optional parameters at the end may be left out.
        let needed = params.iter().rposition(|(_, ty)| !ty.optional).map_or(0, |last| last + 1);
        if args.len() > params.len() || args.len() < needed {
            let takes = if needed == params.len() { params.len().to_string() } else { format!("{needed} to {}", params.len()) };
            self.err(b.what, b.file, at, format!("`{callee}` takes {takes} argument(s), but {} were given", args.len()));
        }
        for (arg, (name, expected)) in args.iter().zip(params) {
            let slot = Slot {
                expects: format!("`{callee}` expects `{}` for `{name}`", expected.text()),
                name: name.clone(),
                expected: expected.clone(),
            };
            self.arg(b, at, arg, &slot, scope);
        }
    }

    /// Check a call and say what it returns: `Some(None)` when it returns nothing.
    fn call(&mut self, b: &Body, at: &str, call: &Call, scope: &Scope) -> Option<Option<Ty>> {
        let (params, returns) = self.signature(b, at, call)?;
        self.args_fit(b, at, &call.function, &params, &call.args, scope);
        if call.kind != "standard" {
            return Some(returns);
        }
        if WHOLE.contains(&call.function.as_str()) && call.args.iter().all(|arg| self.is_whole(b, at, arg, scope)) {
            return Some(Some(Ty::of("integer")));
        }
        match (call.function.as_str(), call.args.first()) {
            // The first or the last of a list is one of its items, or nothing.
            ("list.first" | "list.last", Some(list)) => {
                let said = self.d.len();
                let item = self.infer(b, at, list, scope).filter(|ty| ty.list);
                self.d.truncate(said);
                if let Some(item) = item {
                    return Some(Some(Ty { list: false, optional: true, ..item }));
                }
            }
            // What leaves the app as JSON is plain values.
            ("json.encode", Some(value)) => self.plain(b, at, "the value", value, scope, true),
            ("http.send", _) => {
                for (place, value) in ["the headers", "the body"].into_iter().zip(call.args.iter().skip(2)) {
                    self.plain(b, at, place, value, scope, true);
                }
            }
            ("list.pluck" | "list.sum", Some(list)) => {
                let said = self.d.len();
                let records = self.infer(b, at, list, scope).filter(|ty| ty.list && (self.src.model(&ty.kind).is_some() || ty.kind == "User"));
                self.d.truncate(said);
                if let Some(ty) = records {
                    let help = if call.function == "list.sum" {
                        format!("a `sum` step adds up a field of the `{}` records a query finds", ty.kind)
                    } else {
                        "go through the list with `each`, and read the field from each record".to_string()
                    };
                    self.err_help(b.what, b.file, at, format!("`{}` takes a list of values, not of `{}` records", call.function, ty.kind), help);
                }
            }
            // A secret is named as it is written, so that the app's config can carry it.
            ("secret.get", Some(name)) => {
                let named = matches!(name, Arg::Value(Value::String(text)) if is_secret_name(text));
                if !named {
                    self.err_help(
                        b.what,
                        b.file,
                        at,
                        "`secret.get` takes the secret's name as it is written, in capitals: `STRIPE_SECRET`",
                        "its name is what `.env` sets; the app's config is made to carry each secret it names",
                    );
                }
            }
            _ => {}
        }
        Some(returns)
    }

    /// Whether an argument is a whole number. It was checked already, so this says nothing.
    fn is_whole(&mut self, b: &Body, at: &str, arg: &Arg, scope: &Scope) -> bool {
        if let Arg::Value(value) = arg {
            return value.is_i64() || value.is_u64();
        }
        let said = self.d.len();
        let ty = self.infer(b, at, arg, scope);
        self.d.truncate(said);
        ty.is_some_and(|ty| ty.kind == "integer" && !ty.list)
    }

    /// The type of an argument that is not a written value.
    fn infer(&mut self, b: &Body, at: &str, arg: &Arg, scope: &Scope) -> Option<Ty> {
        match arg {
            Arg::Value(_) => None,
            Arg::Ref(path) => self.reference(b, at, path, scope),
            Arg::Call(call) => match self.call(b, at, call, scope)? {
                Some(ty) => Some(ty),
                None => {
                    self.err(b.what, b.file, at, format!("`{}` returns nothing, so it cannot be used as a value", call.function));
                    None
                }
            },
            Arg::Text(parts) => {
                self.text(b, at, parts, scope);
                Some(Ty::of("text"))
            }
            Arg::Map(entries) => {
                for (key, value) in entries {
                    self.plain(b, at, &format!("`{key}`"), value, scope, false);
                }
                Some(Ty::of("any"))
            }
            Arg::List(items) => {
                for item in items {
                    self.plain(b, at, "an item", item, scope, false);
                }
                Some(Ty::list_of("any"))
            }
        }
    }

    /// A value that goes into an object or a list put together, or out of the
    /// app as JSON: a record is not one, as each language writes it its own way.
    /// `quiet` when the value was checked already, and only this is to be said.
    fn plain(&mut self, b: &Body, at: &str, place: &str, arg: &Arg, scope: &Scope, quiet: bool) {
        let said = self.d.len();
        let ty = self.infer(b, at, arg, scope);
        if quiet {
            self.d.truncate(said);
        }
        if let Some(ty) = ty {
            if self.src.model(&ty.kind).is_some() || ty.kind == "User" {
                let field = match arg {
                    Arg::Ref(path) => format!("`${path}.id`"),
                    _ => "the fields wanted, as `$order.id`".to_string(),
                };
                self.err_help(
                    b.what,
                    b.file,
                    at,
                    format!("{place} is {}, a record, which cannot be sent as a value", Self::describe(arg)),
                    format!("put in {field} instead, or each field wanted"),
                );
            }
        }
    }

    /// Every `{reference}` in a text must come to a single value.
    pub(super) fn text(&mut self, b: &Body, at: &str, parts: &[Part], scope: &Scope) {
        for part in parts {
            let Part::Ref(path) = part else { continue };
            if let Some(ty) = self.reference(b, at, path, scope) {
                if !ty.is_scalar() {
                    self.err_help(
                        b.what,
                        b.file,
                        at,
                        format!("`{{{path}}}` is `{}`, which cannot be written into a text", ty.text()),
                        format!("name one of its fields, such as `{{{path}.id}}`"),
                    );
                }
            }
        }
    }

    fn arg(&mut self, b: &Body, at: &str, arg: &Arg, slot: &Slot, scope: &Scope) {
        match arg {
            Arg::Value(value) => {
                let ok = if slot.expected.list {
                    slot.expected.kind == "any"
                        || value.as_array().is_some_and(|items| items.iter().all(|i| literal_fits(i, &slot.expected.kind)))
                } else {
                    literal_fits(value, &slot.expected.kind)
                };
                if !ok {
                    self.err(b.what, b.file, at, format!("this value does not fit `{}`, the type of `{}`", slot.expected.text(), slot.name));
                }
            }
            other => {
                if let Some(actual) = self.infer(b, at, other, scope) {
                    if !fits(&actual, &slot.expected) {
                        self.err(b.what, b.file, at, format!("{} is `{}`, but {}", Self::describe(other), actual.text(), slot.expects));
                    }
                }
            }
        }
    }

    /// A condition: a reference or a call that comes to true or false.
    fn condition(&mut self, b: &Body, at: &str, key: &str, arg: &Arg, scope: &Scope) {
        if let Arg::Value(_) = arg {
            self.err_help(
                b.what,
                b.file,
                at,
                format!("`{key}` takes a reference or a call"),
                format!("for example `\"{key}\": {{\"call\": \"is.greater\", \"args\": [\"$order.total\", 100]}}`"),
            );
            return;
        }
        if let Some(actual) = self.infer(b, at, arg, scope) {
            if !fits(&actual, &Ty::of("boolean")) {
                self.err_help(
                    b.what,
                    b.file,
                    at,
                    format!("`{key}` needs a boolean, but {} is `{}`", Self::describe(arg), actual.text()),
                    "test a value with a function such as `is.greater`, `is.equal` or `is.present`",
                );
            }
        }
    }

    fn define(&mut self, b: &Body, at: &str, name: &str, ty: Ty, scope: &mut Scope) {
        if !is_lower_name(name) {
            self.err("name", b.file, at, "result names are lowercase with underscores");
        }
        if scope.contains_key(name) {
            self.err("name", b.file, at, format!("`{name}` is already a parameter or an earlier result"));
        } else {
            scope.insert(name.to_string(), ty);
        }
    }

    /// A model that steps may read: one of the app's, or the built-in `User`.
    fn readable(&mut self, b: &Body, at: &str, model: &str) -> bool {
        if model == "User" || self.src.model(model).is_some() {
            return true;
        }
        let names = self.model_names();
        self.unknown(b.what, b.file, at, "model", model, names);
        false
    }

    /// A model that steps may write: one of the app's own.
    fn writable(&mut self, b: &Body, at: &str, verb: &str, model: &str) -> bool {
        if model == "User" {
            self.err_help(
                b.what,
                b.file,
                at,
                format!("`{verb}` cannot write a `User`"),
                "users are Laravel's own; write them in a native function",
            );
            return false;
        }
        self.readable(b, at, model)
    }

    fn stored(&mut self, b: &Body, at: &str, model: &str, field: &str, built_in: bool) -> Option<Stored> {
        let plain = |kind: &str| Stored { ty: Ty::of(kind), values: Vec::new(), relation: false };
        let Some(m) = self.src.model(model) else {
            // The built-in User.
            return match USER_FIELDS.iter().find(|(name, _)| *name == field) {
                Some((_, kind)) => Some(plain(kind)),
                None => {
                    self.unknown(b.what, b.file, at, "field of User", field, USER_FIELDS.iter().map(|(name, _)| *name).collect());
                    None
                }
            };
        };
        match m.field(field) {
            Some(f) if f.kind == "has_many" => {
                self.err(b.what, b.file, at, format!("`{model}.{field}` is a list of records, not a stored field"));
                None
            }
            Some(f) if f.kind == "belongs_to" => Some(Stored {
                ty: Ty { optional: f.optional, ..Ty::of(f.model.as_deref().unwrap_or_default()) },
                values: Vec::new(),
                relation: true,
            }),
            Some(f) => Some(Stored { ty: Ty { optional: f.optional, ..Ty::field(&f.kind) }, values: f.values.clone(), relation: false }),
            None => match (built_in, field) {
                (true, "id") => Some(plain("integer")),
                (true, "created_at" | "updated_at") => Some(plain("datetime")),
                _ => {
                    let mut options: Vec<&str> = m.fields.iter().filter(|f| f.kind != "has_many").map(|f| f.name.as_str()).collect();
                    if built_in {
                        options.extend(super::RESERVED_FIELDS);
                    }
                    self.unknown(b.what, b.file, at, &format!("field of {model}"), field, options);
                    None
                }
            },
        }
    }

    /// A value compared with, or stored in, a field.
    fn field_value(&mut self, b: &Body, at: &str, model: &str, field: &str, stored: &Stored, arg: &Arg, scope: &Scope) {
        // Tags that may only be some words: each one written must be one of them.
        if let (Arg::Value(Value::Array(items)), false) = (arg, stored.values.is_empty()) {
            for text in items.iter().filter_map(|i| i.as_str()).filter(|t| !stored.values.iter().any(|v| v == t)) {
                self.err_help(
                    b.what,
                    b.file,
                    at,
                    format!("`{text}` is not a value of `{model}.{field}`"),
                    format!("values: {}", stored.values.join(", ")),
                );
            }
        }
        if let (Arg::Value(Value::String(text)), false) = (arg, stored.values.is_empty()) {
            if !stored.values.contains(text) {
                self.err_help(
                    b.what,
                    b.file,
                    at,
                    format!("`{text}` is not a value of `{model}.{field}`"),
                    format!("values: {}", stored.values.join(", ")),
                );
            }
            return;
        }
        if let (Arg::Value(value), true) = (arg, stored.relation) {
            if !value.is_null() {
                self.err_help(
                    b.what,
                    b.file,
                    at,
                    format!("`{model}.{field}` is a `{}`, so it takes a record", stored.ty.kind),
                    format!("pass a `{}` record, such as one read with `find`", stored.ty.kind),
                );
                return;
            }
        }
        let slot = Slot {
            expects: format!("`{model}.{field}` is `{}`", stored.ty.text()),
            name: format!("{model}.{field}"),
            expected: Ty { optional: false, ..stored.ty.clone() },
        };
        self.arg(b, at, arg, &slot, scope);
    }

    fn conds(&mut self, b: &Body, at: &str, model: &str, conds: &[Cond], scope: &Scope) {
        for cond in conds {
            let Some(stored) = self.stored(b, at, model, &cond.field, true) else { continue };
            let empty = matches!(cond.op.as_str(), "is" | "not") && cond.args.iter().all(|a| matches!(a, Arg::Value(Value::Null)));
            // Tags: whether they hold one, or whether there are none. Pairs: only whether there are none.
            if stored.ty.list || stored.ty.kind == "keyvalue" {
                let tags = stored.ty.list;
                if !empty && !(tags && cond.op == "contains") {
                    let asks = if tags { "whether they `contains` a tag, or whether they are `null`" } else { "whether they are `null`" };
                    self.err(b.what, b.file, at, format!("`{model}.{}` is `{}`; a step can ask {asks}", cond.field, stored.ty.text()));
                    continue;
                }
                let one = Stored { ty: Ty::of("text"), values: stored.values.clone(), relation: false };
                for arg in cond.args.iter().filter(|a| !matches!(a, Arg::Value(Value::Null))) {
                    self.field_value(b, at, model, &cond.field, &one, arg, scope);
                }
                continue;
            }
            let kind = class(&stored.ty.kind);
            let allowed = match cond.op.as_str() {
                "gt" | "gte" | "lt" | "lte" => kind == "number" || kind == "date",
                "contains" | "starts_with" | "ends_with" => kind == "text",
                _ => true,
            };
            if !allowed {
                let takes = if matches!(cond.op.as_str(), "gt" | "gte" | "lt" | "lte") { "numbers and dates" } else { "texts" };
                self.err(
                    b.what,
                    b.file,
                    at,
                    format!("`{}` compares {takes}, and `{model}.{}` is `{}`", cond.op, cond.field, stored.ty.text()),
                );
                continue;
            }
            for arg in &cond.args {
                // `null` asks whether the field is empty.
                if matches!(arg, Arg::Value(Value::Null)) && (cond.op == "is" || cond.op == "not") {
                    continue;
                }
                self.field_value(b, at, model, &cond.field, &stored, arg, scope);
            }
        }
    }

    fn sorts(&mut self, b: &Body, at: &str, model: &str, sorts: &[Sort]) {
        for sort in sorts {
            if let Some(stored) = self.stored(b, at, model, &sort.field, true) {
                if stored.relation {
                    self.err(b.what, b.file, at, format!("`{model}.{}` is a relation and cannot be sorted by", sort.field));
                } else if stored.ty.list || stored.ty.kind == "keyvalue" {
                    self.err(b.what, b.file, at, format!("`{model}.{}` is `{}` and cannot be sorted by", sort.field, stored.ty.text()));
                }
            }
        }
    }

    fn sets(&mut self, b: &Body, at: &str, model: &str, sets: &[Set], scope: &Scope) {
        for set in sets {
            let Some(stored) = self.stored(b, at, model, &set.field, false) else { continue };
            if matches!(set.value, Arg::Value(Value::Null)) {
                if !stored.ty.optional {
                    self.err(b.what, b.file, at, format!("`{model}.{}` is required and cannot be set to nothing", set.field));
                }
                continue;
            }
            self.field_value(b, at, model, &set.field, &stored, &set.value, scope);
        }
    }

    /// A reference to one record of the app's own models.
    fn record(&mut self, b: &Body, at: &str, verb: &str, path: &str, scope: &Scope) -> Option<String> {
        let ty = self.reference(b, at, path, scope)?;
        if ty.list || ty.is_scalar() {
            self.err_help(
                b.what,
                b.file,
                at,
                format!("`{verb}` takes a record, but `${path}` is `{}`", ty.text()),
                if ty.list { "go through the list with `each`" } else { "read a record with `find` or `first`" },
            );
            return None;
        }
        self.writable(b, at, verb, &ty.kind).then_some(ty.kind)
    }

    fn step(&mut self, b: &Body, step: &Step, scope: &mut Scope) {
        let at = format!("{}: steps.{}", b.name, step.at);
        let at = at.as_str();
        if let Some(when) = &step.when {
            self.condition(b, at, "when", when, scope);
        }
        match &step.does {
            Does::Call { call, result } => {
                let returns = self.call(b, at, call, scope);
                if let (Some(name), Some(returns)) = (result, returns) {
                    match returns {
                        Some(ty) => self.define(b, at, name, ty, scope),
                        None => self.err(b.what, b.file, at, format!("`{}` returns nothing, so there is no result to name", call.function)),
                    }
                }
            }
            Does::If { cond, then, otherwise } => {
                self.condition(b, at, "if", cond, scope);
                // What a branch names is known only inside it.
                self.steps(b, then, &mut scope.clone());
                self.steps(b, otherwise, &mut scope.clone());
            }
            Does::Each { list, item, steps } => {
                let mut inner = scope.clone();
                match list {
                    Arg::Value(_) => self.err_help(b.what, b.file, at, "`each` takes a list", "for example `\"each\": \"$order.items\"`"),
                    list => {
                        if let Some(ty) = self.infer(b, at, list, scope) {
                            if ty.list {
                                self.define(b, at, item, Ty::of(&ty.kind), &mut inner);
                            } else {
                                self.err_help(
                                    b.what,
                                    b.file,
                                    at,
                                    format!("`each` goes through a list, but {} is `{}`", Self::describe(list), ty.text()),
                                    "lists come from `query`, from a to-many relation such as `$order.items`, or from a parameter that is a list",
                                );
                            }
                        }
                    }
                }
                self.steps(b, steps, &mut inner);
            }
            Does::Find { model, id, result } => {
                if self.readable(b, at, model) {
                    let slot = Slot { expects: "`find` expects an `integer` for `id`".into(), name: "id".into(), expected: Ty::of("integer") };
                    self.arg(b, at, id, &slot, scope);
                    self.define(b, at, result, Ty::of(model), scope);
                }
            }
            Does::First { model, conds, sorts, result } => {
                if self.readable(b, at, model) {
                    self.conds(b, at, model, conds, scope);
                    self.sorts(b, at, model, sorts);
                    self.define(b, at, result, Ty::maybe(model), scope);
                }
            }
            Does::Query { model, conds, sorts, result, .. } => {
                if self.readable(b, at, model) {
                    self.conds(b, at, model, conds, scope);
                    self.sorts(b, at, model, sorts);
                    self.define(b, at, result, Ty::list_of(model), scope);
                }
            }
            Does::Count { model, conds, result } => {
                if self.readable(b, at, model) {
                    self.conds(b, at, model, conds, scope);
                    self.define(b, at, result, Ty::of("integer"), scope);
                }
            }
            Does::Aggregate { function, model, field, conds, result } => {
                if self.readable(b, at, model) {
                    self.conds(b, at, model, conds, scope);
                    if let Some(stored) = self.stored(b, at, model, field, true) {
                        let kind = class(&stored.ty.kind);
                        let adds = function == "sum" || function == "avg";
                        if kind != "number" && (adds || kind != "date") {
                            let takes = if adds { "numbers" } else { "numbers and dates" };
                            self.err(b.what, b.file, at, format!("`{function}` works on {takes}, and `{model}.{field}` is `{}`", stored.ty.text()));
                        }
                        let ty = match function.as_str() {
                            "sum" => Ty::of(&stored.ty.kind),
                            "avg" => Ty::maybe("decimal"),
                            _ => Ty::maybe(&stored.ty.kind),
                        };
                        self.define(b, at, result, ty, scope);
                    }
                }
            }
            Does::Create { model, set, result } => {
                if self.writable(b, at, "create", model) {
                    self.sets(b, at, model, set, scope);
                    let fields = self.src.model(model).map(|m| m.fields.as_slice()).unwrap_or_default();
                    for field in fields {
                        let required = field.kind != "has_many" && !field.optional && field.default.is_none();
                        if required && !set.iter().any(|s| s.field == field.name) {
                            self.err_help(
                                b.what,
                                b.file,
                                at,
                                format!("`create` leaves out `{}`, which a `{model}` needs", field.name),
                                "add it to `set`, or give the field a default or make it optional",
                            );
                        }
                    }
                    if let Some(name) = result {
                        self.define(b, at, name, Ty::of(model), scope);
                    }
                }
            }
            Does::Update { record, set } => {
                if let Some(model) = self.record(b, at, "update", record, scope) {
                    self.sets(b, at, &model, set, scope);
                    if set.is_empty() {
                        self.err(b.what, b.file, at, "`update` sets nothing");
                    }
                }
            }
            Does::Delete { record } => {
                self.record(b, at, "delete", record, scope);
            }
            Does::Dispatch { job, args, run, .. } => {
                let Some(target) = self.src.job(job) else {
                    let options: Vec<&str> = self.src.jobs.iter().map(|j| j.name.as_str()).collect();
                    self.unknown(b.what, b.file, at, "job", job, options);
                    return;
                };
                let params: Vec<(String, Ty)> = target.params.iter().map(|p| (p.name.clone(), Ty::from(&p.ty()))).collect();
                self.args_fit(b, at, job, &params, args, scope);
                self.run_mode(b.file, at.to_string(), run);
                self.trigger_mode(b.file, at.to_string(), run, target);
            }
            Does::Notify { to, notification, args } => {
                let Some(target) = self.src.notification(notification) else {
                    let options: Vec<&str> = self.src.notifications.iter().map(|n| n.name.as_str()).collect();
                    self.unknown(b.what, b.file, at, "notification", notification, options);
                    return;
                };
                let who = target.to.as_deref().unwrap_or("User");
                match to {
                    Arg::Value(_) => self.err_help(b.what, b.file, at, "`notify` takes the record to notify", "for example `\"notify\": \"$order.customer\"`"),
                    to => {
                        if let Some(ty) = self.infer(b, at, to, scope) {
                            if ty.kind != who && ty.kind != "any" {
                                self.err(
                                    b.what,
                                    b.file,
                                    at,
                                    format!("`{notification}` is sent to a `{who}`, but {} is `{}`", Self::describe(to), ty.text()),
                                );
                            }
                        }
                    }
                }
                let params: Vec<(String, Ty)> = target.params.iter().map(|p| (p.name.clone(), Ty::from(&p.ty()))).collect();
                self.args_fit(b, at, notification, &params, args, scope);
            }
            Does::Return { value } => match (b.what, b.returns) {
                ("action", Some(returns)) => {
                    if matches!(value, Arg::Value(Value::Null)) && returns.optional {
                        return;
                    }
                    let slot = Slot {
                        expects: format!("`{}` returns `{}`", b.name, returns.text()),
                        name: format!("what {} returns", b.name),
                        expected: Ty::from(returns),
                    };
                    self.arg(b, at, value, &slot, scope);
                }
                ("action", None) => self.err_help(
                    b.what,
                    b.file,
                    at,
                    format!("action `{}` returns nothing", b.name),
                    "declare what it returns, such as `\"returns\": {\"type\": \"Order\"}`, or end early with `stop`",
                ),
                _ => self.err_help(b.what, b.file, at, "a job gives nothing back, so it cannot `return`", "end early with `{\"stop\": true}`; steps that return a value belong in an action"),
            },
            Does::Stop => {
                if let Some(returns) = b.returns.filter(|returns| !returns.optional) {
                    self.err_help(
                        b.what,
                        b.file,
                        at,
                        format!("`stop` gives nothing back, but `{}` returns `{}`", b.name, returns.text()),
                        "use `return`, or `fail` to end with an error",
                    );
                }
            }
            Does::Fail { message, .. } => {
                let slot = Slot { expects: "`fail` expects a `text`".into(), name: "the message".into(), expected: Ty::of("text") };
                self.arg(b, at, message, &slot, scope);
            }
        }
    }

    // ------------------------------------------------------------ actions

    pub(super) fn actions(&mut self) {
        let mut seen = HashSet::new();
        for action in &self.src.actions {
            let file = action.file.as_str();
            self.class_name(&mut seen, "action", file, &action.name, action.name.clone());
            // PHP brings the model and the action into the same files by their names.
            if self.model_names().contains(&action.name.as_str()) {
                self.err_help(
                    "name",
                    file,
                    action.name.clone(),
                    format!("action `{}` has the name of a model", action.name),
                    format!("name it for what it does to the model, such as `Add{0}` or `Find{0}`", action.name),
                );
            }
            self.domain(file, &action.name, &action.domain);
            self.params(file, &action.name, &action.params);
            if let Some(returns) = &action.returns {
                self.type_name(file, format!("{}: returns", action.name), &returns.kind);
            }
            let body = Body { file, name: &action.name, what: "action", returns: action.returns.as_ref() };
            self.body(&body, &action.steps, &action.params);
            self.tests(file, &action.name, &action.params, action.returns.as_ref(), &action.tests);
        }
        // Steps cannot recurse: an action never reaches itself through the actions it calls.
        let calls: BTreeMap<&str, Vec<String>> = self
            .src
            .actions
            .iter()
            .map(|a| {
                let steps = logic::parse(&a.steps).0;
                let called = logic::calls(&steps).iter().filter(|c| c.kind == "action").map(|c| c.function.clone()).collect();
                (a.name.as_str(), called)
            })
            .collect();
        for action in &self.src.actions {
            let mut reached: Vec<&str> = Vec::new();
            let mut next: Vec<&str> = calls[action.name.as_str()].iter().map(String::as_str).collect();
            while let Some(name) = next.pop() {
                if reached.contains(&name) {
                    continue;
                }
                reached.push(name);
                next.extend(calls.get(name).into_iter().flatten().map(String::as_str));
            }
            if reached.contains(&action.name.as_str()) {
                self.err_help(
                    "action",
                    &action.file,
                    action.name.clone(),
                    format!("action `{}` calls itself", action.name),
                    "steps cannot recurse; put the repetition in a native function",
                );
            }
        }
    }

    /// The tests of an action: each names its case, gives what the action
    /// takes, and expects something the action can do.
    fn tests(&mut self, file: &str, action: &str, params: &[ParamInfo], returns: Option<&TypeInfo>, tests: &[TestCase]) {
        let mut seen = HashSet::new();
        for (i, test) in tests.iter().enumerate() {
            let at = format!("{action}: tests.{}", i + 1);
            if test.name.trim().is_empty() {
                self.err_help("test", file, at.clone(), "a test needs a name", "say which case it is: \"a paid order is refused\"");
            } else if !seen.insert(test.name.as_str()) {
                self.err("test", file, at.clone(), format!("two tests are called `{}`", test.name));
            }
            for key in test.given.keys() {
                if !params.iter().any(|p| p.name == *key) {
                    self.unknown("test", file, format!("{at}.given"), "parameter", key, params.iter().map(|p| p.name.as_str()).collect());
                }
            }
            let expect = &test.expect;
            if expect.fails.is_some() && expect.returns.is_some() {
                self.err_help("test", file, format!("{at}.expect"), "a test expects a result or a refusal, not both", "keep `returns` or `fails`");
            }
            if expect.status.is_some() && expect.fails.is_none() {
                self.err_help("test", file, format!("{at}.expect.status"), "`status` goes with `fails`", "add the message it refuses with: \"fails\": \"…\"");
            }
            if expect.returns.is_some() && returns.is_none() {
                self.err_help("test", file, format!("{at}.expect.returns"), format!("`{action}` gives nothing back"), "expect `records`, `tells`, `starts` or `sends`, or give the action a `returns`");
            }
            // Of a record that is given back, the fields that are expected are fields it has.
            if let (Some(decl), Some(expected)) = (returns.and_then(|ty| self.src.model(&ty.kind)), &expect.returns) {
                let rows: Vec<&Value> = match expected {
                    Value::Array(rows) => rows.iter().collect(),
                    one => vec![one],
                };
                for key in rows.iter().filter_map(|row| row.as_object()).flat_map(|row| row.keys()).filter(|key| !matches!(key.as_str(), "id" | "created_at" | "updated_at")) {
                    let named = decl.fields.iter().any(|f| f.kind != "has_many" && (f.name == *key || (f.kind == "belongs_to" && format!("{}_id", f.name) == *key)));
                    if !named {
                        self.unknown("test", file, format!("{at}.expect.returns"), "field", key, decl.fields.iter().map(|f| f.name.as_str()).collect());
                    }
                }
            }
            for (place, records, expected) in [("records", &test.records, false), ("expect.records", &expect.records, true)] {
                for (model, rows) in records.iter().flatten() {
                    let at = format!("{at}.{place}.{model}");
                    let decl = self.src.model(model);
                    if decl.is_none() && model != "User" {
                        self.unknown("test", file, at, "model", model, self.model_names());
                        continue;
                    }
                    let Value::Array(rows) = rows else {
                        self.err_help("test", file, at, format!("the records of `{model}` are a list"), "[{\"id\": 1, \"status\": \"paid\"}]");
                        continue;
                    };
                    for row in rows {
                        let Value::Object(row) = row else {
                            self.err("test", file, at.clone(), "a record is an object of its fields");
                            continue;
                        };
                        if expected && !row.get("id").is_some_and(Value::is_u64) {
                            self.err_help("test", file, at.clone(), "an expected record is found by its `id`", "{\"id\": 1, \"status\": \"paid\"}");
                        }
                        let Some(decl) = decl else { continue };
                        for key in row.keys().filter(|key| !matches!(key.as_str(), "id" | "created_at" | "updated_at")) {
                            let named = decl.fields.iter().any(|f| f.kind != "has_many" && (f.name == *key || (f.kind == "belongs_to" && format!("{}_id", f.name) == *key)));
                            if !named {
                                self.unknown("test", file, at.clone(), "field", key, decl.fields.iter().map(|f| f.name.as_str()).collect());
                            }
                        }
                    }
                }
            }
            for name in expect.tells.iter().flatten() {
                if self.src.notification(name).is_none() {
                    self.unknown("test", file, format!("{at}.expect.tells"), "notification", name, self.src.notifications.iter().map(|n| n.name.as_str()).collect());
                }
            }
            for name in expect.starts.iter().flatten() {
                if self.src.job(name).is_none() {
                    self.unknown("test", file, format!("{at}.expect.starts"), "job", name, self.src.jobs.iter().map(|j| j.name.as_str()).collect());
                }
            }
            for (n, sent) in expect.sends.iter().flatten().enumerate() {
                if !HTTP_METHODS.iter().any(|m| m.eq_ignore_ascii_case(&sent.method)) {
                    self.err_help("test", file, format!("{at}.expect.sends.{n}.method"), format!("`{}` is not a method a request is sent with", sent.method), HTTP_METHODS.join(", "));
                }
                if sent.url.trim().is_empty() {
                    self.err_help("test", file, format!("{at}.expect.sends.{n}.url"), "a request is sent to an address", "\"url\": \"https://api.example.com/things\"");
                }
            }
            // What is stood in for: the replies to the requests it sends, and the secrets it reads.
            if let Some(replies) = test.pretend.as_ref().and_then(|p| p.get("http.send")) {
                let replies: Vec<&Value> = match replies {
                    Value::Array(list) => list.iter().collect(),
                    one => vec![one],
                };
                for reply in replies {
                    let fine = reply.as_object().is_some_and(|reply| {
                        reply.keys().all(|key| matches!(key.as_str(), "status" | "body" | "json"))
                            && reply.get("status").is_none_or(|status| status.as_u64().is_some_and(|s| (100..600).contains(&s)))
                    });
                    if !fine {
                        self.err_help("test", file, format!("{at}.pretend.http.send"), "a reply stood in for is an object of its `status`, `body` or `json`, or a list of them answered in turn", "{\"status\": 201, \"json\": {\"id\": \"ch_1\"}}");
                        break;
                    }
                }
            }
            if let Some(secrets) = test.pretend.as_ref().and_then(|p| p.get("secret.get")) {
                if !secrets.as_object().is_some_and(|secrets| secrets.values().all(Value::is_string)) {
                    self.err_help("test", file, format!("{at}.pretend.secret.get"), "the secrets stood in for are an object of their texts, by name", "{\"STRIPE_SECRET\": \"sk_test_1\"}");
                }
            }
        }
    }

    // ------------------------------------------------------ notifications

    pub(super) fn notifications(&mut self) {
        let mut seen = HashSet::new();
        for n in &self.src.notifications {
            let file = n.file.as_str();
            self.class_name(&mut seen, "notification", file, &n.name, n.name.clone());
            self.domain(file, &n.name, &n.domain);
            self.params(file, &n.name, &n.params);
            let to = n.to.as_deref().unwrap_or("User");
            let model = match to {
                "User" => None,
                other => match self.model_of(file, &n.name, other) {
                    Some(model) => Some(model),
                    None => continue,
                },
            };
            let mail = n.via.is_empty() || n.via.iter().any(|v| v == "mail");
            let stores = n.via.iter().any(|v| v == "database");
            for channel in n.via.iter().filter(|v| *v != "mail" && *v != "database") {
                self.err_help("notification", file, format!("{}: via", n.name), format!("unknown channel `{channel}`"), "channels: mail, database");
            }
            if mail {
                if !self.src.primitive("mail") {
                    self.err_help(
                        "app",
                        file,
                        format!("{}: via", n.name),
                        format!("`{}` is sent by mail, but the app does not declare `mail`", n.name),
                        "add `\"mail\": \"log\"` (or another provider) to the app's primitives",
                    );
                }
                if model.is_some_and(|m| !m.fields.iter().any(|f| f.kind == "email")) {
                    self.err_help(
                        "notification",
                        file,
                        format!("{}: to", n.name),
                        format!("`{to}` has no email address to send mail to"),
                        format!("give `{to}` a field of type `email`"),
                    );
                }
                if n.subject.is_none() || n.lines.is_empty() {
                    self.err_help(
                        "notification",
                        file,
                        n.name.clone(),
                        format!("`{}` is sent by mail, so it needs a `subject` and at least one of `lines`", n.name),
                        "for example `\"subject\": \"Your order has shipped\", \"lines\": [\"Order {order.number} is on its way.\"]`",
                    );
                }
            }
            if let Some(notice) = &n.notice {
                if !stores {
                    self.err_help(
                        "notification",
                        file,
                        format!("{}: notice", n.name),
                        format!("`{}` has a notice for the bell, but is not kept in the app", n.name),
                        "add `\"database\"` to `via`",
                    );
                }
                if let Some(tone) = notice.tone.as_deref().filter(|t| !["info", "success", "warning", "danger"].contains(t)) {
                    self.err_help("notification", file, format!("{}: notice.tone", n.name), format!("unknown tone `{tone}`"), "tones: info, success, warning, danger");
                }
            }
            if stores && n.data.contains_key("notice") {
                self.err(
                    "notification",
                    file,
                    format!("{}: data.notice", n.name),
                    "`notice` is where the bell's title, body and link are kept; call this another name",
                );
            }
            if stores && self.src.models.iter().any(|m| crate::names::table_name(&m.name) == "notifications") {
                self.err_help(
                    "notification",
                    file,
                    format!("{}: via", n.name),
                    format!("`{}` is kept in Laravel's `notifications` table, which a model of the app already has", n.name),
                    "rename the model, or send it by mail only",
                );
            }
            if n.queued && !self.src.primitive("queue") {
                self.err_help(
                    "app",
                    file,
                    format!("{}: queued", n.name),
                    format!("`{}` is queued, but the app has no `queue` primitive", n.name),
                    "add `\"queue\": \"database\"` to the app's primitives",
                );
            }
            // What its texts can refer to: its parameters, and who it is sent to.
            let mut scope = Self::scope_of(&n.params);
            if scope.insert("recipient".to_string(), Ty::of(to)).is_some() {
                self.err("name", file, format!("{}: params.recipient", n.name), "`recipient` already names who the notification is sent to");
            }
            let body = Body { file, name: &n.name, what: "notification", returns: None };
            let mut texts: Vec<(String, &str)> = Vec::new();
            texts.extend(n.subject.iter().map(|text| ("subject".to_string(), text.as_str())));
            texts.extend(n.lines.iter().enumerate().map(|(i, text)| (format!("lines.{}", i + 1), text.as_str())));
            if let Some(link) = &n.action {
                texts.push(("action.text".to_string(), &link.text));
                texts.push(("action.url".to_string(), &link.url));
            }
            if let Some(notice) = &n.notice {
                for (key, text) in [("title", &notice.title), ("body", &notice.body), ("url", &notice.url)] {
                    texts.extend(text.iter().map(|text| (format!("notice.{key}"), text.as_str())));
                }
            }
            for (key, text) in texts {
                let at = format!("{}: {key}", n.name);
                let (parts, problems) = logic::parse_text(text);
                for problem in problems {
                    self.err("notification", file, at.clone(), problem.msg);
                }
                self.text(&body, &at, &parts, &scope);
            }
            for (key, value) in &n.data {
                let at = format!("{}: data.{key}", n.name);
                let (arg, problems) = logic::parse_arg(value);
                for problem in problems {
                    self.err("notification", file, at.clone(), problem.msg);
                }
                if let Some(ty) = self.infer(&body, &at, &arg, &scope) {
                    if !ty.is_scalar() {
                        self.err_help(
                            "notification",
                            file,
                            at,
                            format!("`{key}` would keep a `{}`; only single values are kept", ty.text()),
                            "keep the record's id, such as `$order.id`",
                        );
                    }
                }
            }
        }
    }
}
