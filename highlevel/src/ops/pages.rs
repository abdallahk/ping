//! What renaming or removing a model, a field or an endpoint does to the
//! pages: the blocks that name it follow the new name, and the blocks that
//! exist only for what is removed go with it.

use crate::pages::component;
use crate::source::Source;
use serde_json::{Map, Value};

type Entry = Map<String, Value>;

fn text<'a>(e: &'a Entry, key: &str) -> &'a str {
    e.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// Visit every block of a page, those inside others too, with the model it
/// reads. A visit that answers false takes the block out.
fn blocks(page: &mut Entry, visit: &mut dyn FnMut(&mut Entry, Option<&str>) -> bool) {
    let own = page.get("resource").and_then(Value::as_str).map(str::to_string);
    if let Some(Value::Array(list)) = page.get_mut("blocks") {
        walk(list, own.as_deref(), visit);
    }
}

fn walk(list: &mut Vec<Value>, own: Option<&str>, visit: &mut dyn FnMut(&mut Entry, Option<&str>) -> bool) {
    list.retain_mut(|b| {
        let Some(map) = b.as_object_mut() else { return true };
        let model = map.get("model").and_then(Value::as_str).map(str::to_string).or_else(|| own.map(str::to_string));
        if !visit(map, model.as_deref()) {
            return false;
        }
        if let Some(Value::Array(inner)) = map.get_mut("blocks") {
            walk(inner, own, visit);
        }
        if let Some(Value::Array(tabs)) = map.get_mut("tabs") {
            for tab in tabs.iter_mut().filter_map(Value::as_object_mut) {
                if let Some(Value::Array(inner)) = tab.get_mut("blocks") {
                    walk(inner, own, visit);
                }
            }
        }
        true
    });
}

/// The props of a block of these types.
fn props_of(block: &Entry, ty: &str) -> Vec<&'static str> {
    component(text(block, "type")).map(|c| c.props.iter().filter(|p| p.ty == ty).map(|p| p.name).collect()).unwrap_or_default()
}

fn required(block: &Entry, prop: &str) -> bool {
    component(text(block, "type")).is_some_and(|c| c.props.iter().any(|p| p.name == prop && p.required))
}

/// A field path of a block's model that names `model.field`: `field` itself
/// on the model, or `relation.field` through a relation to it.
fn names(source: &Source, of: Option<&str>, path: &str, model: &str, field: &str) -> bool {
    let Some(of) = of else { return false };
    match path.split_once('.') {
        None => of == model && path == field,
        Some((head, rest)) => {
            let target = source.model(of).and_then(|m| m.field(head)).and_then(|f| f.model.as_deref());
            (of == model && head == field) || (target == Some(model) && rest.split('.').next() == Some(field))
        }
    }
}

fn renamed_path(source: &Source, of: Option<&str>, path: &str, model: &str, old: &str, new: &str) -> Option<String> {
    let of = of?;
    match path.split_once('.') {
        None => (of == model && path == old).then(|| new.to_string()),
        Some((head, rest)) if of == model && head == old => Some(format!("{new}.{rest}")),
        Some((head, rest)) => {
            let target = source.model(of).and_then(|m| m.field(head)).and_then(|f| f.model.as_deref());
            match rest.split_once('.') {
                None if target == Some(model) && rest == old => Some(format!("{head}.{new}")),
                Some((first, more)) if target == Some(model) && first == old => Some(format!("{head}.{new}.{more}")),
                _ => None,
            }
        }
    }
}

/// Rename `{old}` in a text that reads the record.
fn rename_placeholder(text: &str, old: &str, new: &str) -> String {
    text.replace(&format!("{{{old}}}"), &format!("{{{new}}}"))
}

/// A model is renamed: what pages name it follows.
pub fn rename_model(page: &mut Entry, old: &str, new: &str) {
    if text(page, "resource") == old {
        page.insert("resource".into(), Value::from(new));
    }
    let endpoint = |s: &str| s.strip_prefix(&format!("{old}.")).map(|rest| format!("{new}.{rest}"));
    blocks(page, &mut |b, _| {
        if text(b, "model") == old {
            b.insert("model".into(), Value::from(new));
        }
        if let Some(now) = b.get("endpoint").and_then(Value::as_str).and_then(endpoint) {
            b.insert("endpoint".into(), Value::from(now));
        }
        for item in b.get_mut("buttons").and_then(Value::as_array_mut).into_iter().flatten() {
            let Some(s) = item.as_str() else { continue };
            if s == format!("create:{old}") {
                *item = Value::from(format!("create:{new}"));
            } else if let Some(now) = endpoint(s) {
                *item = Value::from(now);
            }
        }
        true
    });
}

/// A field is renamed: every prop of a block that names it follows.
pub fn rename_field(source: &Source, page: &mut Entry, model: &str, old: &str, new: &str) {
    let record = (text(page, "view") == "record" && text(page, "resource") == model).then_some(());
    let renamed = |of: Option<&str>, path: &str| renamed_path(source, of, path, model, old, new);
    blocks(page, &mut |b, of| {
        for prop in props_of(b, "field") {
            if let Some(now) = b.get(prop).and_then(Value::as_str).and_then(|p| renamed(of, p)) {
                b.insert(prop.into(), Value::from(now));
            }
        }
        for prop in props_of(b, "fields") {
            for item in b.get_mut(prop).and_then(Value::as_array_mut).into_iter().flatten() {
                if let Some(now) = item.as_str().and_then(|p| renamed(of, p)) {
                    *item = Value::from(now);
                }
            }
        }
        // A table's columns: a name, or an object whose field and line under it name fields.
        for prop in props_of(b, "columns") {
            for item in b.get_mut(prop).and_then(Value::as_array_mut).into_iter().flatten() {
                match item {
                    Value::String(path) => {
                        if let Some(now) = renamed(of, path) {
                            *item = Value::from(now);
                        }
                    }
                    Value::Object(column) => {
                        for key in ["field", "description"] {
                            if let Some(now) = column.get(key).and_then(Value::as_str).and_then(|p| renamed(of, p)) {
                                column.insert(key.into(), Value::from(now));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        for prop in props_of(b, "search") {
            for item in b.get_mut(prop).and_then(Value::as_array_mut).into_iter().flatten() {
                if let Some(now) = item.as_str().and_then(|p| renamed(of, p)) {
                    *item = Value::from(now);
                }
            }
        }
        for prop in props_of(b, "views") {
            for view in b.get_mut(prop).and_then(Value::as_array_mut).into_iter().flatten() {
                if let Some(Value::Object(map)) = view.get_mut("where") {
                    *map = std::mem::take(map).into_iter().map(|(k, v)| (renamed(of, &k).unwrap_or(k), v)).collect();
                }
            }
        }
        for prop in props_of(b, "sort") {
            let rename_one = |v: &mut Value| {
                if let Some(s) = v.as_str() {
                    let desc = s.starts_with('-');
                    if let Some(now) = renamed(of, s.trim_start_matches('-')) {
                        *v = Value::from(if desc { format!("-{now}") } else { now });
                    }
                }
            };
            match b.get_mut(prop) {
                Some(Value::Array(items)) => items.iter_mut().for_each(rename_one),
                Some(v) => rename_one(v),
                None => {}
            }
        }
        for prop in props_of(b, "measure") {
            if let Some((op, f)) = b.get(prop).and_then(Value::as_str).and_then(|m| m.split_once(':')) {
                if let Some(now) = renamed(of, f) {
                    let measure = format!("{op}:{now}");
                    b.insert(prop.into(), Value::from(measure));
                }
            }
        }
        for prop in props_of(b, "where").into_iter().chain(props_of(b, "widgets")) {
            if let Some(Value::Object(map)) = b.get_mut(prop) {
                *map = std::mem::take(map).into_iter().map(|(k, v)| (renamed(of, &k).unwrap_or(k), v)).collect();
                if record.is_some() {
                    for v in map.values_mut() {
                        if let Some(s) = v.as_str().filter(|s| *s == format!("$record.{old}") || s.starts_with(&format!("$record.{old}."))) {
                            *v = Value::from(s.replacen(&format!("$record.{old}"), &format!("$record.{new}"), 1));
                        }
                    }
                }
            }
        }
        if record.is_some() {
            for prop in props_of(b, "template") {
                if let Some(t) = b.get(prop).and_then(Value::as_str) {
                    let now = rename_placeholder(t, old, new);
                    b.insert(prop.into(), Value::from(now));
                }
            }
        }
        true
    });
}

/// An endpoint of a model's own is renamed: the buttons, the rows' actions
/// and the action blocks that run it follow.
pub fn rename_endpoint(page: &mut Entry, model: &str, old: &str, new: &str) {
    let own = text(page, "resource") == model;
    let renamed = |s: &str| {
        if s == format!("{model}.{old}") {
            Some(format!("{model}.{new}"))
        } else {
            (own && s == old).then(|| new.to_string())
        }
    };
    blocks(page, &mut |b, of| {
        if let Some(now) = b.get("endpoint").and_then(Value::as_str).and_then(renamed) {
            b.insert("endpoint".into(), Value::from(now));
        }
        for item in b.get_mut("buttons").and_then(Value::as_array_mut).into_iter().flatten() {
            if let Some(now) = item.as_str().and_then(renamed) {
                *item = Value::from(now);
            }
        }
        // A table's rows run their own model's endpoints, by name.
        if of == Some(model) {
            for prop in props_of(b, "actions") {
                for item in b.get_mut(prop).and_then(Value::as_array_mut).into_iter().flatten() {
                    if item.as_str() == Some(old) {
                        *item = Value::from(new);
                    }
                }
            }
        }
        true
    });
}

/// A condition on the field, as a step's `where` or a form's `when` writes
/// it: the value, a list of them, or a test (`{"in": […]}`).
fn condition(value: &mut Value, old: &str, new: &str) {
    match value {
        Value::Object(test) if !test.contains_key("call") && !test.contains_key("text") => {
            test.values_mut().for_each(|tested| super::steps::literal(tested, old, new));
        }
        other => super::steps::literal(other, old, new),
    }
}

/// A value of an enum is renamed: the conditions on its field follow, in a
/// block's `where` and in a table's views.
pub fn rename_value(source: &Source, page: &mut Entry, model: &str, field: &str, old: &str, new: &str) {
    let rename = |of: Option<&str>, map: &mut Map<String, Value>| {
        for (path, value) in map.iter_mut() {
            if names(source, of, path, model, field) {
                condition(value, old, new);
            }
        }
    };
    blocks(page, &mut |b, of| {
        for prop in props_of(b, "where") {
            if let Some(Value::Object(map)) = b.get_mut(prop) {
                rename(of, map);
            }
        }
        for prop in props_of(b, "views") {
            for view in b.get_mut(prop).and_then(Value::as_array_mut).into_iter().flatten() {
                if let Some(Value::Object(map)) = view.get_mut("where") {
                    rename(of, map);
                }
            }
        }
        true
    });
}

/// A model goes: its pages go, and so does every block that reads it or
/// names its endpoints. A custom page left with nothing is taken out by the caller.
pub fn remove_model(page: &mut Entry, model: &str) {
    blocks(page, &mut |b, of| {
        if of == Some(model) && (b.contains_key("model") || component(text(b, "type")).is_some_and(|c| c.props.iter().any(|p| p.name == "model"))) {
            return false;
        }
        if text(b, "endpoint").starts_with(&format!("{model}.")) {
            return false;
        }
        if let Some(Value::Array(items)) = b.get_mut("buttons") {
            items.retain(|i| !i.as_str().is_some_and(|s| s == format!("create:{model}") || s.starts_with(&format!("{model}."))));
        }
        true
    });
}

/// A model's controller is no longer in the pages' API: its forms, buttons and actions go.
pub fn remove_controller(page: &mut Entry, model: &str) {
    let own = text(page, "resource") == model;
    blocks(page, &mut |b, of| {
        match text(b, "type") {
            "form" if of == Some(model) => return false,
            "action" => {
                let e = text(b, "endpoint");
                if e.starts_with(&format!("{model}.")) || (own && !e.contains('.')) {
                    return false;
                }
            }
            _ => {}
        }
        if let Some(Value::Array(items)) = b.get_mut("buttons") {
            items.retain(|i| match i.as_str() {
                Some(s) => !(s == format!("create:{model}") || s.starts_with(&format!("{model}.")) || (own && !s.contains('.'))),
                None => true,
            });
        }
        // Without a controller, nothing can be done to a table's rows.
        if of == Some(model) {
            for prop in props_of(b, "actions") {
                if b.get(prop).is_some_and(Value::is_array) {
                    b.shift_remove(prop);
                }
            }
        }
        true
    });
}

/// A field goes: lists of fields lose it, conditions on it go, and a block
/// that cannot be without it (a chart by it, a board of it, a sum of it) goes too.
pub fn remove_field(source: &Source, page: &mut Entry, model: &str, field: &str) {
    let gone = |of: Option<&str>, path: &str| names(source, of, path, model, field);
    blocks(page, &mut |b, of| {
        for prop in props_of(b, "field") {
            if b.get(prop).and_then(Value::as_str).is_some_and(|p| gone(of, p)) {
                if required(b, prop) {
                    return false;
                }
                b.shift_remove(prop);
            }
        }
        for prop in props_of(b, "measure") {
            if b.get(prop).and_then(Value::as_str).and_then(|m| m.split_once(':')).is_some_and(|(_, f)| gone(of, f)) {
                return false;
            }
        }
        for prop in props_of(b, "fields") {
            if let Some(Value::Array(items)) = b.get_mut(prop) {
                items.retain(|i| !i.as_str().is_some_and(|p| gone(of, p)));
            }
        }
        for prop in props_of(b, "sort") {
            let drop = match b.get(prop) {
                Some(Value::String(s)) => gone(of, s.trim_start_matches('-')),
                _ => false,
            };
            if drop {
                b.shift_remove(prop);
            } else if let Some(Value::Array(items)) = b.get_mut(prop) {
                items.retain(|i| !i.as_str().is_some_and(|s| gone(of, s.trim_start_matches('-'))));
            }
        }
        for prop in props_of(b, "where").into_iter().chain(props_of(b, "widgets")) {
            if let Some(Value::Object(map)) = b.get_mut(prop) {
                map.retain(|k, _| !gone(of, k));
            }
        }
        // A table loses the column; a column that only described it with a line loses the line.
        for prop in props_of(b, "columns") {
            if let Some(Value::Array(items)) = b.get_mut(prop) {
                items.retain(|i| match i {
                    Value::String(p) => !gone(of, p),
                    Value::Object(c) => !c.get("field").and_then(Value::as_str).is_some_and(|p| gone(of, p)),
                    _ => true,
                });
                for item in items.iter_mut().filter_map(Value::as_object_mut) {
                    if item.get("description").and_then(Value::as_str).is_some_and(|p| gone(of, p)) {
                        item.shift_remove("description");
                    }
                }
            }
        }
        for prop in props_of(b, "search") {
            if let Some(Value::Array(items)) = b.get_mut(prop) {
                items.retain(|i| !i.as_str().is_some_and(|p| gone(of, p)));
            }
        }
        // A view that asked for it means something else without it, so it goes.
        for prop in props_of(b, "views") {
            if let Some(Value::Array(views)) = b.get_mut(prop) {
                views.retain(|v| !v.get("where").and_then(Value::as_object).is_some_and(|w| w.keys().any(|k| gone(of, k))));
            }
        }
        true
    });
}

/// An endpoint goes: the buttons and the action blocks that run it.
pub fn remove_endpoint(page: &mut Entry, model: &str, name: &str) {
    let own = text(page, "resource") == model;
    let runs = |s: &str| s == format!("{model}.{name}") || (own && s == name);
    blocks(page, &mut |b, of| {
        if text(b, "type") == "action" && runs(text(b, "endpoint")) {
            return false;
        }
        if let Some(Value::Array(items)) = b.get_mut("buttons") {
            items.retain(|i| !i.as_str().is_some_and(runs));
        }
        // A table's rows run their own model's endpoints, by name.
        if of == Some(model) {
            for prop in props_of(b, "actions") {
                if let Some(Value::Array(items)) = b.get_mut(prop) {
                    items.retain(|i| i.as_str() != Some(name));
                }
            }
        }
        true
    });
}

/// A page that is left with no blocks says nothing.
pub fn is_empty(page: &Entry) -> bool {
    page.get("blocks").and_then(Value::as_array).is_none_or(Vec::is_empty)
}

/// Each field item of a `form` entry, wherever it is: its fields, and each section's.
fn form_items(form: &mut Entry, visit: &mut dyn FnMut(&mut Vec<Value>)) {
    if let Some(Value::Array(items)) = form.get_mut("fields") {
        visit(items);
    }
    if let Some(Value::Array(sections)) = form.get_mut("sections") {
        for section in sections.iter_mut().filter_map(Value::as_object_mut) {
            if let Some(Value::Array(items)) = section.get_mut("fields") {
                visit(items);
            }
        }
    }
}

fn item_name(item: &Value) -> Option<&str> {
    item.as_str().or_else(|| item.get("field").and_then(Value::as_str))
}

/// A field of the form's model is gone: from the form, from what other
/// fields are shown on, and a section left with nothing goes too.
pub fn form_remove_field(form: &mut Entry, field: &str) {
    form_items(form, &mut |items| {
        items.retain(|i| item_name(i) != Some(field));
        for item in items.iter_mut().filter_map(Value::as_object_mut) {
            if let Some(Value::Object(when)) = item.get_mut("when") {
                when.shift_remove(field);
                if when.is_empty() {
                    item.shift_remove("when");
                }
            }
        }
    });
    if let Some(Value::Array(sections)) = form.get_mut("sections") {
        sections.retain(|s| s.get("fields").and_then(Value::as_array).is_some_and(|f| !f.is_empty()));
    }
}

/// A value of an enum of the form's model has a new name, where other fields are shown on it.
pub fn form_rename_value(form: &mut Entry, field: &str, old: &str, new: &str) {
    form_items(form, &mut |items| {
        for item in items.iter_mut().filter_map(Value::as_object_mut) {
            if let Some(held) = item.get_mut("when").and_then(|when| when.get_mut(field)) {
                condition(held, old, new);
            }
        }
    });
}

/// A field of the form's model has a new name, there and where other fields are shown on it.
pub fn form_rename_field(form: &mut Entry, old: &str, new: &str) {
    form_items(form, &mut |items| {
        for item in items.iter_mut() {
            match item {
                Value::String(name) if name == old => *name = new.to_string(),
                Value::Object(map) => {
                    if map.get("field").and_then(Value::as_str) == Some(old) {
                        map.insert("field".into(), Value::from(new));
                    }
                    if let Some(Value::Object(when)) = map.get_mut("when") {
                        if when.contains_key(old) {
                            // Rebuilt, so the condition keeps its place among the others.
                            *when = std::mem::take(when).into_iter().map(|(k, v)| (if k == old { new.to_string() } else { k }, v)).collect();
                        }
                    }
                }
                _ => {}
            }
        }
    });
}
