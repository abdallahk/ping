//! Renames inside steps.
//!
//! A step can name a model, a field, a job, a function or a notification,
//! at any depth: in a reference, in a `where`, in a text. A rename follows
//! all of them, so that what was valid before it is valid after it.
//!
//! The steps are changed as the JSON they are written in, never by reading
//! them into the step types and writing those back, so a rename touches
//! nothing else in a file.

use crate::source::Source;
use crate::stdlib;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// What each name in scope holds: the name of a model, or of a plain type.
type Types = BTreeMap<String, String>;

const MODEL_VERBS: [&str; 5] = ["find", "first", "query", "count", "create"];
const AGGREGATES: [&str; 4] = ["sum", "avg", "min", "max"];

/// One rename, to be carried through every entry that has steps or texts.
#[derive(Default)]
pub struct Rename<'a> {
    /// A field of a model: (model, old, new).
    pub field: Option<(&'a str, &'a str, &'a str)>,
    pub model: Option<(&'a str, &'a str)>,
    pub job: Option<(&'a str, &'a str)>,
    /// A native function or an action: whatever `call` names.
    pub function: Option<(&'a str, &'a str)>,
    pub notification: Option<(&'a str, &'a str)>,
    /// A value of an enum field: (model, field, old, new).
    pub value: Option<(&'a str, &'a str, &'a str, &'a str)>,
}

/// A value written as itself, or a list of them, under its new name.
pub fn literal(value: &mut Value, old: &str, new: &str) {
    match value {
        Value::String(text) if text == old => *value = Value::from(new),
        Value::Array(items) => items.iter_mut().for_each(|item| literal(item, old, new)),
        _ => {}
    }
}

fn renamed(pair: Option<(&str, &str)>, value: &mut Value) {
    if let Some((old, new)) = pair {
        if value.as_str() == Some(old) {
            *value = Value::from(new);
        }
    }
}

/// What a `$reference` holds, followed through the records it reaches into.
fn kind(source: &Source, types: &Types, path: &str) -> Option<String> {
    let mut parts = path.split('.');
    let mut current = types.get(parts.next()?).cloned();
    for part in parts {
        current = source.model(&current?).and_then(|m| m.field(part)).and_then(|f| f.model.clone());
    }
    current
}

fn returns(source: &Source, function: &str) -> Option<String> {
    if let Some(standard) = stdlib::find(function) {
        return standard.returns.map(|ty| ty.trim_end_matches('?').to_string());
    }
    let declared = match source.action(function) {
        Some(action) => action.returns.as_ref(),
        None => source.service(function).and_then(|s| s.returns.as_ref()),
    };
    declared.map(|ty| ty.kind.clone())
}

/// What an argument holds, when that is a record.
fn kind_of(source: &Source, types: &Types, value: &Value) -> Option<String> {
    match value {
        Value::String(text) if text.starts_with('$') && !text.starts_with("$$") => kind(source, types, &text[1..]),
        Value::Object(map) => map.get("call").and_then(Value::as_str).and_then(|name| returns(source, name)),
        _ => None,
    }
}

fn is_arg(map: &Map<String, Value>) -> bool {
    map.contains_key("call") || (map.len() == 1 && map.contains_key("text"))
}

impl Rename<'_> {
    /// A path with the renamed field in it under its new name, if it passes through it.
    fn path(&self, source: &Source, types: &Types, path: &str) -> Option<String> {
        let (model, old, new) = self.field?;
        let mut parts: Vec<String> = path.split('.').map(str::to_string).collect();
        let mut current = types.get(&parts[0]).cloned();
        let mut changed = false;
        for part in parts.iter_mut().skip(1) {
            let Some(of) = current else { break };
            current = source.model(&of).and_then(|m| m.field(part)).and_then(|f| f.model.clone());
            if of == model && part == old {
                *part = new.to_string();
                changed = true;
            }
        }
        changed.then(|| parts.join("."))
    }

    /// A text with `{references}` in it; `{{` and `}}` are braces.
    fn text(&self, source: &Source, types: &Types, text: &mut Value) {
        let Some(old) = text.as_str() else { return };
        let mut out = String::new();
        let mut rest = old;
        while let Some(at) = rest.find(['{', '}']) {
            out.push_str(&rest[..at]);
            let tail = &rest[at..];
            if tail.starts_with("{{") || tail.starts_with("}}") {
                out.push_str(&tail[..2]);
                rest = &tail[2..];
            } else if let (true, Some(end)) = (tail.starts_with('{'), tail.find('}')) {
                let path = &tail[1..end];
                out.push('{');
                out.push_str(&self.path(source, types, path.trim()).unwrap_or_else(|| path.to_string()));
                out.push('}');
                rest = &tail[end + 1..];
            } else {
                out.push_str(&tail[..1]);
                rest = &tail[1..];
            }
        }
        out.push_str(rest);
        if out != old {
            *text = Value::from(out);
        }
    }

    /// Whether a `$reference` reads the field whose value is renamed.
    fn reads_value(&self, source: &Source, types: &Types, value: &Value) -> bool {
        let Some((model, field, ..)) = self.value else { return false };
        let Some(path) = value.as_str().filter(|t| !t.starts_with("$$")).and_then(|t| t.strip_prefix('$')) else { return false };
        match path.rsplit_once('.') {
            Some((record, last)) => last == field && kind(source, types, record).as_deref() == Some(model),
            None => false,
        }
    }

    /// `is.equal` of the field and a value written as itself: the value follows.
    fn compared(&self, source: &Source, types: &Types, call: &mut Map<String, Value>) {
        let Some((.., old, new)) = self.value else { return };
        if call.get("call").and_then(Value::as_str) != Some("is.equal") {
            return;
        }
        let Some(Value::Array(args)) = call.get_mut("args") else { return };
        if args.iter().any(|a| self.reads_value(source, types, a)) {
            for arg in args.iter_mut().filter(|a| a.is_string()) {
                literal(arg, old, new);
            }
        }
    }

    fn arg(&self, source: &Source, types: &Types, value: &mut Value) {
        match value {
            Value::String(text) if text.starts_with('$') && !text.starts_with("$$") => {
                if let Some(now) = self.path(source, types, &text[1..]) {
                    *value = Value::from(format!("${now}"));
                }
            }
            Value::Object(map) if map.contains_key("call") => {
                renamed(self.function, &mut map["call"]);
                self.args(source, types, map);
                self.compared(source, types, map);
            }
            Value::Object(map) if map.len() == 1 && map.contains_key("text") => self.text(source, types, &mut map["text"]),
            // An object or a list put together from values: each value in it.
            // `{"object": {...}}` is an object whose own keys are kept as they are.
            Value::Object(map) => {
                let escaped = map.len() == 1 && map.get("object").is_some_and(Value::is_object);
                let inner = if escaped { map.get_mut("object").and_then(Value::as_object_mut) } else { Some(map) };
                for value in inner.into_iter().flat_map(|map| map.values_mut()) {
                    self.arg(source, types, value);
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|item| self.arg(source, types, item)),
            _ => {}
        }
    }

    fn args(&self, source: &Source, types: &Types, step: &mut Map<String, Value>) {
        for arg in step.get_mut("args").and_then(Value::as_array_mut).into_iter().flatten() {
            self.arg(source, types, arg);
        }
    }

    /// The name of a field of `model`, under its new name if it is the one renamed.
    fn field_name(&self, model: Option<&str>, name: &str) -> Option<String> {
        let (of, old, new) = self.field?;
        (model == Some(of) && name == old).then(|| new.to_string())
    }

    /// `where` and `set`: an object keyed by the fields of a model.
    fn fields(&self, source: &Source, types: &Types, model: Option<&str>, value: &mut Value) {
        let Some(map) = value.as_object_mut() else { return };
        let before = std::mem::take(map);
        for (field, mut value) in before {
            // The value of the enum renamed, written as itself.
            let renamed_value = self.value.filter(|(of, name, ..)| model == Some(*of) && field == *name).map(|(.., old, new)| (old, new));
            match &mut value {
                // A test: `{"gt": 100}`, `{"in": [1, 2]}`.
                Value::Object(test) if !is_arg(test) => {
                    for tested in test.values_mut() {
                        match &mut *tested {
                            Value::Array(items) => items.iter_mut().for_each(|item| self.arg(source, types, item)),
                            one => self.arg(source, types, one),
                        }
                        if let Some((old, new)) = renamed_value {
                            literal(tested, old, new);
                        }
                    }
                }
                other => {
                    self.arg(source, types, other);
                    if let Some((old, new)) = renamed_value {
                        literal(other, old, new);
                    }
                }
            }
            map.insert(self.field_name(model, &field).unwrap_or(field), value);
        }
    }

    fn sort(&self, model: Option<&str>, value: &mut Value) {
        let one = |value: &mut Value| {
            let Some(text) = value.as_str() else { return };
            let (minus, name) = if let Some(name) = text.strip_prefix('-') { ("-", name) } else { ("", text) };
            if let Some(now) = self.field_name(model, name) {
                *value = Value::from(format!("{minus}{now}"));
            }
        };
        match value {
            Value::Array(items) => items.iter_mut().for_each(one),
            single => one(single),
        }
    }

    fn block(&self, source: &Source, types: &Types, step: &mut Map<String, Value>, key: &str, item: Option<(String, Option<String>)>) {
        let mut inner = types.clone();
        if let Some((name, holds)) = item {
            match holds {
                Some(holds) => inner.insert(name, holds),
                None => inner.remove(&name),
            };
        }
        if let Some(Value::Array(steps)) = step.get_mut(key) {
            self.steps(source, &mut inner, steps);
        }
    }

    /// Steps, in order: what one step names is in scope for the steps after it.
    pub fn steps(&self, source: &Source, types: &mut Types, steps: &mut [Value]) {
        for step in steps.iter_mut().filter_map(Value::as_object_mut) {
            // What the step works on is read before anything in it is renamed.
            let word = |key: &str| step.get(key).and_then(Value::as_str).map(str::to_string);
            let mut model = MODEL_VERBS.iter().find_map(|verb| word(verb));
            let aggregate = AGGREGATES.iter().find(|verb| step.contains_key(**verb)).copied();
            if let Some(verb) = aggregate {
                model = word(verb).and_then(|text| text.split_once('.').map(|(model, _)| model.to_string()));
            }
            if let Some(record) = step.get("update") {
                model = kind_of(source, types, record);
            }
            let each = step.get("each").map(|list| kind_of(source, types, list));
            let called = word("call").and_then(|name| returns(source, &name));
            let result = word("as");

            for key in ["when", "id", "if", "each", "update", "delete", "notify", "return", "fail"] {
                if let Some(value) = step.get_mut(key) {
                    self.arg(source, types, value);
                }
            }
            self.args(source, types, step);
            self.compared(source, types, step);
            if let Some(value) = step.get_mut("where") {
                self.fields(source, types, model.as_deref(), value);
            }
            if let Some(value) = step.get_mut("set") {
                self.fields(source, types, model.as_deref(), value);
            }
            if let Some(value) = step.get_mut("sort") {
                self.sort(model.as_deref(), value);
            }

            // The names a step is made of.
            for verb in MODEL_VERBS {
                if let Some(value) = step.get_mut(verb) {
                    renamed(self.model, value);
                }
            }
            if let Some(value) = aggregate.and_then(|verb| step.get_mut(verb)) {
                if let Some((of, field)) = value.as_str().and_then(|text| text.split_once('.')) {
                    let field = self.field_name(Some(of), field).unwrap_or_else(|| field.to_string());
                    let of = self.model.filter(|(old, _)| *old == of).map_or(of, |(_, new)| new);
                    *value = Value::from(format!("{of}.{field}"));
                }
            }
            for (key, pair) in [("call", self.function), ("dispatch", self.job), ("with", self.notification)] {
                if let Some(value) = step.get_mut(key) {
                    renamed(pair, value);
                }
            }

            // Inside a block, the names given so far; an `each` adds the item it goes through.
            let item = result.clone().filter(|_| each.is_some()).map(|name| (name, each.clone().flatten()));
            self.block(source, types, step, "then", None);
            self.block(source, types, step, "else", None);
            self.block(source, types, step, "do", item);

            // What the step leaves behind for the steps after it.
            if let (Some(name), None) = (result, &each) {
                let holds = if step.contains_key("count") {
                    Some("integer".to_string())
                } else if aggregate.is_some() {
                    Some("decimal".to_string())
                } else if step.contains_key("call") {
                    called
                } else {
                    model
                };
                match holds {
                    Some(holds) => types.insert(name, holds),
                    None => types.remove(&name),
                };
            }
        }
    }

    /// An entry that has steps or texts: a job, an action, a notification.
    pub fn entry(&self, source: &Source, e: &mut Map<String, Value>) {
        let kind = e.get("kind").and_then(Value::as_str).unwrap_or_default().to_string();
        if !["job", "action", "notification"].contains(&kind.as_str()) {
            return;
        }
        let mut types: Types = e
            .get("params")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|p| Some((p["name"].as_str()?.to_string(), p["type"].as_str()?.to_string())))
            .collect();
        if kind == "notification" {
            types.insert("recipient".to_string(), e.get("to").and_then(Value::as_str).unwrap_or("User").to_string());
            if let Some(subject) = e.get_mut("subject") {
                self.text(source, &types, subject);
            }
            for line in e.get_mut("lines").and_then(Value::as_array_mut).into_iter().flatten() {
                self.text(source, &types, line);
            }
            for text in e.get_mut("action").and_then(Value::as_object_mut).into_iter().flat_map(|link| link.values_mut()) {
                self.text(source, &types, text);
            }
            // The bell's texts; its tone is a word, not a text.
            for (key, text) in e.get_mut("notice").and_then(Value::as_object_mut).into_iter().flat_map(|notice| notice.iter_mut()) {
                if key != "tone" {
                    self.text(source, &types, text);
                }
            }
            for value in e.get_mut("data").and_then(Value::as_object_mut).into_iter().flat_map(|data| data.values_mut()) {
                self.arg(source, &types, value);
            }
            if let Some(to) = e.get_mut("to") {
                renamed(self.model, to);
            }
            return;
        }
        if let Some(Value::Array(steps)) = e.get_mut("steps") {
            self.steps(source, &mut types, steps);
        }
        let returns = e.get("returns").and_then(|ty| ty.get("type")).and_then(Value::as_str).map(str::to_string);
        for test in e.get_mut("tests").and_then(Value::as_array_mut).into_iter().flatten().filter_map(Value::as_object_mut) {
            self.test(test, returns.as_deref());
        }
    }

    /// A test names models and fields in its records, and what it expects to be sent and started.
    fn test(&self, test: &mut Map<String, Value>, returns: Option<&str>) {
        let rekey = |map: &mut Map<String, Value>, change: &dyn Fn(&str) -> Option<String>| {
            *map = std::mem::take(map).into_iter().map(|(key, value)| (change(&key).unwrap_or(key), value)).collect();
        };
        let field = |row: &mut Map<String, Value>, old: &str, new: &str| {
            rekey(row, &|key| if key == old { Some(new.to_string()) } else if key == format!("{old}_id") { Some(format!("{new}_id")) } else { None });
        };
        // A row's value of the enum renamed.
        let value = |row: &mut Map<String, Value>| {
            if let Some((_, name, old, new)) = self.value {
                if let Some(held) = row.get_mut(name) {
                    literal(held, old, new);
                }
            }
        };
        let records = |records: Option<&mut Value>| {
            let Some(Value::Object(records)) = records else { return };
            if let Some((model, old, new)) = self.field {
                for row in records.get_mut(model).and_then(Value::as_array_mut).into_iter().flatten().filter_map(Value::as_object_mut) {
                    field(row, old, new);
                }
            }
            if let Some((model, ..)) = self.value {
                records.get_mut(model).and_then(Value::as_array_mut).into_iter().flatten().filter_map(Value::as_object_mut).for_each(value);
            }
            if let Some((old, new)) = self.model {
                rekey(records, &|key| (key == old).then(|| new.to_string()));
            }
        };
        records(test.get_mut("records"));
        if let Some((old, new)) = self.function {
            if let Some(Value::Object(pretend)) = test.get_mut("pretend") {
                rekey(pretend, &|key| (key == old).then(|| new.to_string()));
            }
        }
        let Some(Value::Object(expect)) = test.get_mut("expect") else { return };
        records(expect.get_mut("records"));
        // A record that is given back is expected by its fields.
        if let (Some((_, old, new)), Some(given_back)) = (self.field.filter(|(model, ..)| returns == Some(*model)), expect.get_mut("returns")) {
            match given_back {
                Value::Object(row) => field(row, old, new),
                Value::Array(rows) => rows.iter_mut().filter_map(Value::as_object_mut).for_each(|row| field(row, old, new)),
                _ => {}
            }
        }
        if let (true, Some(given_back)) = (self.value.is_some_and(|(model, ..)| returns == Some(model)), expect.get_mut("returns")) {
            match given_back {
                Value::Object(row) => value(row),
                Value::Array(rows) => rows.iter_mut().filter_map(Value::as_object_mut).for_each(value),
                _ => {}
            }
        }
        for (key, pair) in [("tells", self.notification), ("starts", self.job)] {
            for name in expect.get_mut(key).and_then(Value::as_array_mut).into_iter().flatten() {
                renamed(pair, name);
            }
        }
    }
}

/// A field that is removed goes from the records the tests give and expect.
pub fn forget_field_in_tests(e: &mut Map<String, Value>, model: &str, field: &str) {
    let column = format!("{field}_id");
    let forget = |records: Option<&mut Value>| {
        for row in records.and_then(|r| r.get_mut(model)).and_then(Value::as_array_mut).into_iter().flatten().filter_map(Value::as_object_mut) {
            row.retain(|key, _| key != field && *key != column);
        }
    };
    let returned = e.get("returns").and_then(|ty| ty.get("type")).and_then(Value::as_str) == Some(model);
    for test in e.get_mut("tests").and_then(Value::as_array_mut).into_iter().flatten().filter_map(Value::as_object_mut) {
        forget(test.get_mut("records"));
        forget(test.get_mut("expect").and_then(|expect| expect.get_mut("records")));
        if let (true, Some(given_back)) = (returned, test.get_mut("expect").and_then(|expect| expect.get_mut("returns"))) {
            match given_back {
                Value::Object(row) => row.retain(|key, _| key != field && *key != column),
                Value::Array(rows) => rows.iter_mut().filter_map(Value::as_object_mut).for_each(|row| row.retain(|key, _| key != field && *key != column)),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn source() -> Source {
        let files = [(
            "highlevel/app.json".to_string(),
            json!([
                {"kind": "app", "name": "shop"},
                {"kind": "model", "name": "Customer", "fields": [{"name": "name", "type": "text"}]},
                {"kind": "model", "name": "Order", "fields": [
                    {"name": "total", "type": "money"},
                    {"name": "status", "type": "text"},
                    {"name": "customer", "type": "belongs_to", "model": "Customer"}
                ]}
            ])
            .to_string(),
        )]
        .into_iter()
        .collect();
        crate::source::load(&files).0
    }

    fn after(rename: Rename, mut entry: Value) -> Value {
        rename.entry(&source(), entry.as_object_mut().unwrap());
        entry
    }

    #[test]
    fn a_field_is_renamed_wherever_a_step_names_it() {
        let entry = json!({"kind": "action", "name": "Close", "params": [{"name": "order", "type": "Order"}], "steps": [
            {"query": "Order", "where": {"total": {"gt": "$order.total"}, "status": "open"}, "sort": "-total", "as": "bigger"},
            {"each": "$bigger", "as": "other", "do": [
                {"if": {"call": "is.greater", "args": ["$other.total", 100]}, "then": [
                    {"update": "$other", "set": {"total": 0, "status": {"text": "was {other.total} {{total}}"}}}
                ]}
            ]},
            {"sum": "Order.total", "as": "total"},
            {"call": "log.info", "args": ["$order.customer.name"], "when": "$total"},
            {"call": "json.encode", "args": [{"total": "$order.total", "lines": ["$order.total", {"object": {"text": "$order.total"}}]}]}
        ]});
        let now = after(Rename { field: Some(("Order", "total", "amount")), ..Rename::default() }, entry);
        assert_eq!(
            now["steps"],
            json!([
                {"query": "Order", "where": {"amount": {"gt": "$order.amount"}, "status": "open"}, "sort": "-amount", "as": "bigger"},
                {"each": "$bigger", "as": "other", "do": [
                    {"if": {"call": "is.greater", "args": ["$other.amount", 100]}, "then": [
                        {"update": "$other", "set": {"amount": 0, "status": {"text": "was {other.amount} {{total}}"}}}
                    ]}
                ]},
                {"sum": "Order.amount", "as": "total"},
                {"call": "log.info", "args": ["$order.customer.name"], "when": "$total"},
                // An object put together keeps its own keys: only what it reads is renamed.
                {"call": "json.encode", "args": [{"total": "$order.amount", "lines": ["$order.amount", {"object": {"text": "$order.amount"}}]}]}
            ])
        );
        // The same name on another model is another field.
        let entry = json!({"kind": "job", "name": "J", "params": [{"name": "order", "type": "Order"}], "steps": [
            {"call": "log.info", "args": ["$order.customer.name"]},
            {"first": "Customer", "where": {"name": "Ada"}, "as": "ada"}
        ]});
        let now = after(Rename { field: Some(("Customer", "name", "full_name")), ..Rename::default() }, entry);
        assert_eq!(now["steps"][0]["args"][0], "$order.customer.full_name");
        assert_eq!(now["steps"][1]["where"], json!({"full_name": "Ada"}));
    }

    #[test]
    fn names_are_renamed_at_any_depth() {
        let entry = json!({"kind": "job", "name": "J", "steps": [
            {"if": true, "then": [
                {"find": "Order", "id": 1, "as": "order"},
                {"dispatch": "Bill", "args": ["$order"]},
                {"notify": "$order.customer", "with": "Shipped"},
                {"call": "tax", "args": [{"call": "tax", "args": [1]}]}
            ], "else": [{"count": "Order", "as": "n"}, {"max": "Order.total", "as": "top"}]}
        ]});
        let rename = Rename {
            model: Some(("Order", "Sale")),
            job: Some(("Bill", "Charge")),
            function: Some(("tax", "vat")),
            notification: Some(("Shipped", "Sent")),
            ..Rename::default()
        };
        assert_eq!(
            after(rename, entry)["steps"],
            json!([{"if": true, "then": [
                {"find": "Sale", "id": 1, "as": "order"},
                {"dispatch": "Charge", "args": ["$order"]},
                {"notify": "$order.customer", "with": "Sent"},
                {"call": "vat", "args": [{"call": "vat", "args": [1]}]}
            ], "else": [{"count": "Sale", "as": "n"}, {"max": "Sale.total", "as": "top"}]}])
        );
    }

    #[test]
    fn a_notification_follows_a_field_in_its_texts() {
        let entry = json!({"kind": "notification", "name": "Shipped", "to": "Customer", "params": [{"name": "order", "type": "Order"}],
            "subject": "Hello {recipient.name}", "lines": ["Order of {order.total}."],
            "action": {"text": "See it", "url": "https://shop.test/{order.total}"}, "data": {"total": "$order.total"},
            "notice": {"title": "{order.total} paid", "body": "By {recipient.name}.", "tone": "success"}});
        let now = after(Rename { field: Some(("Order", "total", "amount")), ..Rename::default() }, entry.clone());
        assert_eq!(now["lines"][0], "Order of {order.amount}.");
        assert_eq!(now["notice"], json!({"title": "{order.amount} paid", "body": "By {recipient.name}.", "tone": "success"}));
        assert_eq!(now["action"]["url"], "https://shop.test/{order.amount}");
        assert_eq!(now["data"], json!({"total": "$order.amount"}));
        let now = after(Rename { field: Some(("Customer", "name", "full_name")), model: Some(("Customer", "Buyer")), ..Rename::default() }, entry);
        assert_eq!(now["subject"], "Hello {recipient.full_name}");
        assert_eq!(now["to"], "Buyer");
    }
}
