//! Operations: the one way the source is changed.
//!
//! The CLI's `add` commands call these today; the console and the agent
//! interface will call the same functions. Each one writes the JSON entries
//! for what was asked, checks the whole app with them in place, and saves
//! only if the result is valid. Several are scaffolders, in the way of
//! `artisan make:model -mcr`: `add resource` writes a request, a resource
//! and a controller, each of which can then be edited on its own.

mod page_edit;
mod pages;
mod screens;
mod steps;

pub use page_edit::{add_block, add_page, block, change_block, move_block, remove_block, remove_page, PageArgs, Place};
pub use screens::{add_own_icon, add_ui, appearance_words, brand_words, import_theme, nav_words, remove_own_icon, remove_ui, set_appearance, set_brand, set_icon, set_nav, set_shape, set_token, shape_words, AppearanceArgs, BrandArgs, NavArgs, ShapeArgs, UiArgs, DENSITIES};

use crate::check;
use crate::icons::{self, Slot};
use crate::diag::Diagnostic;
use crate::names::{snake, studly, table_name};
use std::collections::BTreeMap;
use crate::project::{Project, DIR};
use crate::source::{self, Files, Source};
use serde_json::{json, Map, Value};

/// A proposed change: the files to write, whole, and the files to delete.
#[derive(Default)]
pub struct Edit {
    pub files: Vec<(String, String)>,
    /// Source files that hold nothing any more, and native bodies that go with them.
    pub delete: Vec<String>,
    /// Files outside the entries to write: a native body under its new name.
    pub other: Vec<(String, String)>,
    pub summary: String,
    /// What is left for a person: hand-written code that the edit cannot follow into.
    pub notes: Vec<String>,
    /// What the edit did, when it is not what the command says: `add
    /// resource` on a model the API serves already changes it.
    pub verb: Option<&'static str>,
    /// Fields an entry had and no longer has, by entry: what `add resource`
    /// takes out of a resource or a request.
    pub dropped: Vec<(String, Vec<String>)>,
}

pub enum Failure {
    /// The request itself is wrong (unknown model, bad argument).
    Usage(String),
    /// The edit would leave the app invalid; nothing was written.
    Invalid { diags: Vec<Diagnostic> },
}

pub struct Ctx<'a> {
    pub project: &'a Project,
    pub files: &'a Files,
    pub source: &'a Source,
}

/// Whether code names `word` as a whole word. A field is looked for only
/// where code reaches for one: after `->`, after `.`, or in quotes.
fn mentions(code: &str, word: &str, field: bool) -> bool {
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    code.match_indices(word).any(|(at, _)| {
        let before = &code[..at];
        let after = &code[at + word.len()..];
        if before.chars().next_back().is_some_and(ident) || after.chars().next().is_some_and(ident) {
            return false;
        }
        !field || before.ends_with("->") || before.ends_with('.') || before.ends_with('\'') || before.ends_with('"')
    })
}

/// The code an edit that renames or removes a model, or one of its fields,
/// does not reach: the hand-written function bodies that name it, and the
/// files taken out of Highlevel's hands (ejected) that name it. A field is
/// looked for in the ejected files that also name its model.
fn by_hand(ctx: &Ctx, model: &str, field: Option<&str>) -> Vec<String> {
    let word = field.unwrap_or(model);
    let dir = ctx.project.dir().join("native");
    let mut files: Vec<String> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| std::fs::read_to_string(e.path()).is_ok_and(|code| mentions(&code, word, field.is_some())))
                .map(|e| format!("{DIR}/native/{}", e.file_name().to_string_lossy()))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    let mut notes: Vec<String> = files
        .into_iter()
        .map(|file| format!("{file} is written by hand and names `{word}`; change it there yourself."))
        .collect();
    let ejected = ctx.project.manifest().map(|m| m.ejected.into_keys().collect::<Vec<_>>()).unwrap_or_default();
    for path in ejected {
        let Some(code) = ctx.project.read(&path) else { continue };
        let names = match field {
            Some(field) => mentions(&code, field, true) && mentions(&code, model, false),
            None => mentions(&code, model, false),
        };
        if names {
            notes.push(format!("{path} is ejected and names `{word}`: Highlevel no longer writes it, so this change does not reach it; change it there yourself."));
        }
    }
    notes
}

fn usage<T>(msg: impl Into<String>) -> Result<T, Failure> {
    Err(Failure::Usage(msg.into()))
}

fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

fn pretty(value: &Value) -> String {
    source::pretty(value)
}

/// A refused edit wrote nothing, so a file it would have made is not named
/// as if it were there: the place inside the entry is enough.
fn unwritten(ctx: &Ctx, mut diags: Vec<Diagnostic>) -> Vec<Diagnostic> {
    for d in &mut diags {
        if !d.span.file.is_empty() && !ctx.files.contains_key(&d.span.file) && ctx.project.read(&d.span.file).is_none() {
            d.span = crate::diag::Span::new("", d.span.at.clone());
        }
    }
    diags
}

/// Check the app as it would be after the edit, then write the files.
pub fn commit(ctx: &Ctx, edit: &Edit) -> Result<(), Failure> {
    let app = checked(ctx, edit)?;
    // Nothing is written over a state a newer Highlevel wrote.
    ctx.project.writable().map_err(Failure::Usage)?;
    for (path, content) in edit.files.iter().chain(&edit.other) {
        ctx.project.write(path, content).map_err(Failure::Usage)?;
    }
    for path in &edit.delete {
        ctx.project.remove(path).map_err(Failure::Usage)?;
    }
    // A new native function reserves its name in every language straight away.
    ctx.project.ensure_stubs(&app).map_err(Failure::Usage)?;
    Ok(())
}

/// The app as it would be after the edit, checked as `check` checks it and
/// against what `plan` would refuse. Nothing is written.
fn checked(ctx: &Ctx, edit: &Edit) -> Result<crate::app::AppManifest, Failure> {
    let mut files = ctx.files.clone();
    for path in &edit.delete {
        files.remove(path);
    }
    for (path, content) in &edit.files {
        files.insert(path.clone(), content.clone());
    }
    let (mut source, mut diags) = source::load(&files);
    // The brand's images and the app's own icons as they would be: those on
    // disk, and those the edit writes or takes out.
    source.assets = source::Assets::read(&ctx.project.root, &source);
    let own = |path: &str| path.strip_prefix(crate::icons::DIR).and_then(|p| p.strip_prefix('/')).and_then(|p| p.strip_suffix(".svg")).map(str::to_string);
    for (path, content) in &edit.other {
        if let Some(name) = path.strip_prefix(crate::brand::DIR).and_then(|p| p.strip_prefix('/')) {
            source.assets.images.insert(name.to_string(), content.clone());
        }
        if let Some(name) = own(path) {
            source.assets.own.insert(name, content.clone());
        }
    }
    for path in &edit.delete {
        if let Some(name) = own(path) {
            source.assets.own.remove(&name);
        }
    }
    if source::all_read(&diags) {
        diags.extend(check::check(&source));
    }
    if !diags.is_empty() {
        return Err(Failure::Invalid { diags: unwritten(ctx, diags) });
    }
    // What `plan` would refuse is refused now, before anything is written.
    let app = crate::app::from_source(&source).map_err(Failure::Usage)?;
    let diags = ctx.project.edit_problems(&source, &app, ctx.source);
    if !diags.is_empty() {
        return Err(Failure::Invalid { diags: unwritten(ctx, diags) });
    }
    Ok(app)
}

/// Write entry files as given: each an entry or a list of entries, or
/// nothing, which deletes the file. The app is checked as it would be with
/// all of them, so several files that only make sense together go in one call.
pub fn write_files(ctx: &Ctx, files: &[(String, Option<Value>)]) -> Result<Edit, Failure> {
    if files.is_empty() {
        return usage("Nothing to write.");
    }
    let mut edit = Edit::default();
    let mut named = Vec::new();
    for (path, content) in files {
        if !Project::is_source(path) {
            return usage(format!(
                "`{path}` is not an entry file. Entry files are .json files under {DIR}/, outside skills/, native/ and state/."
            ));
        }
        match content {
            None => {
                if !ctx.files.contains_key(path) {
                    return usage(format!("{path} does not exist."));
                }
                edit.delete.push(path.clone());
            }
            Some(value) => {
                let entries = value.is_object() || value.as_array().is_some_and(|a| !a.is_empty() && a.iter().all(Value::is_object));
                if !entries {
                    return usage(format!("{path}: a file holds one entry, or a list of entries."));
                }
                let text = pretty(value);
                if ctx.files.get(path) != Some(&text) {
                    edit.files.push((path.clone(), text));
                }
            }
        }
        named.push(path.as_str());
    }
    edit.summary = named.join(", ");
    Ok(edit)
}

/// A new entry in a file of its own.
fn create(ctx: &Ctx, path: String, entry: Value) -> Result<(String, String), Failure> {
    if ctx.files.contains_key(&path) {
        return usage(format!("{path} already exists."));
    }
    Ok((path, pretty(&entry)))
}

/// Change one entry where it is written, leaving the rest of its file alone.
pub(crate) fn rewrite(
    ctx: &Ctx,
    file: &str,
    kind: &str,
    name: Option<&str>,
    change: impl FnOnce(&mut Map<String, Value>),
) -> Result<(String, String), Failure> {
    let text = ctx.files.get(file).ok_or_else(|| Failure::Usage(format!("{file} is missing.")))?;
    let mut value: Value = serde_json::from_str(text).map_err(|e| Failure::Usage(format!("{file}: {e}")))?;
    let is_it = |v: &Value| {
        v.get("kind").and_then(Value::as_str) == Some(kind)
            && name.is_none_or(|n| v.get("name").and_then(Value::as_str) == Some(n))
    };
    let entry = match &mut value {
        Value::Array(items) => items.iter_mut().find(|v| is_it(v)),
        single if is_it(single) => Some(single),
        _ => None,
    };
    let Some(Value::Object(entry)) = entry else {
        return usage(format!("{file} no longer holds the {kind} entry."));
    };
    change(entry);
    Ok((file.to_string(), pretty(&value)))
}

fn with_domain(mut entry: Value, domain: Option<&str>) -> Value {
    // After `name`, where a reader expects it.
    if let (Some(domain), Some(map)) = (domain, entry.as_object_mut()) {
        let at = map.keys().position(|k| k == "name").map(|i| i + 1).unwrap_or(map.len());
        map.shift_insert(at, "domain".to_string(), Value::from(domain));
    }
    entry
}

fn scalar_value(text: &str) -> Value {
    let unquoted = text.trim_matches(|c| c == '"' || c == '\'');
    if unquoted.len() != text.len() {
        return Value::from(unquoted);
    }
    match text {
        "true" => Value::from(true),
        "false" => Value::from(false),
        _ => text
            .parse::<i64>()
            .map(Value::from)
            .or_else(|_| text.parse::<f64>().map(Value::from))
            .unwrap_or_else(|_| Value::from(text)),
    }
}

/// A field written on the command line, as its JSON entry:
/// `total:money`, `sku:text:unique`, `qty:integer:min(1)=1`, `note:text?`,
/// `status:enum(draft,paid)=draft`, `customer:Customer`, `items:OrderItem[]`.
pub fn field(arg: &str) -> Result<Value, String> {
    let Some((name, rest)) = arg.split_once(':') else {
        return Err(format!(
            "`{arg}` is not a field. Write it as name:type, for example `total:money` or `customer:Customer`."
        ));
    };
    let (rest, default) = match rest.split_once('=') {
        Some((r, d)) => (r, Some(d.trim())),
        None => (rest, None),
    };
    let mut parts = rest.split(':').map(str::trim).filter(|p| !p.is_empty());
    let Some(ty) = parts.next() else {
        return Err(format!("`{arg}` has no type. Write it as name:type."));
    };
    let mut out = Map::new();
    out.insert("name".into(), Value::from(name.trim()));
    let (ty, optional) = match ty.strip_suffix('?') {
        Some(inner) => (inner, true),
        None => (ty, false),
    };
    if let Some(values) = ty.strip_prefix("enum(").and_then(|v| v.strip_suffix(')')) {
        out.insert("type".into(), Value::from("enum"));
        out.insert("values".into(), values.split(',').map(|v| Value::from(v.trim())).collect());
    } else if let Some(values) = ty.strip_prefix("tags(").and_then(|v| v.strip_suffix(')')) {
        // Tags that may only be some words: `labels:tags(urgent,later)`.
        out.insert("type".into(), Value::from("tags"));
        out.insert("values".into(), values.split(',').map(|v| Value::from(v.trim())).collect());
    } else if let Some(model) = ty.strip_suffix("[]") {
        out.insert("type".into(), Value::from("has_many"));
        out.insert("model".into(), Value::from(model));
    } else if ty.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
        // A capitalised type is another model, so the field is a relation.
        out.insert("type".into(), Value::from("belongs_to"));
        out.insert("model".into(), Value::from(ty));
    } else {
        out.insert("type".into(), Value::from(ty));
    }
    if optional {
        out.insert("optional".into(), Value::from(true));
    }
    for rule in parts {
        let bound = |word: &str| rule.strip_prefix(word).and_then(|r| r.strip_prefix('(')).and_then(|r| r.strip_suffix(')'));
        if rule == "unique" {
            out.insert("unique".into(), Value::from(true));
        } else if let Some(n) = bound("min") {
            out.insert("min".into(), scalar_value(n));
        } else if let Some(n) = bound("max") {
            out.insert("max".into(), scalar_value(n));
        } else if let Some(kinds) = bound("accept") {
            out.insert("accept".into(), kinds.split(',').map(|k| Value::from(k.trim().trim_start_matches('.'))).collect());
        } else {
            return Err(format!("`{rule}` is not a field rule. Rules: unique, min(n), max(n), accept(pdf,docx)."));
        }
    }
    if let Some(default) = default {
        out.insert("default".into(), scalar_value(default));
    }
    Ok(Value::Object(out))
}

/// A field as `field` reads it from the command line, made optional or given
/// a default: what to type to put a field right.
pub fn field_text(f: &source::FieldDecl, optional: bool, default: Option<&str>) -> String {
    let ty = match (f.kind.as_str(), &f.model) {
        ("belongs_to", Some(model)) => model.clone(),
        ("has_many", Some(model)) => format!("{model}[]"),
        ("enum" | "tags", _) if !f.values.is_empty() => format!("{}({})", f.kind, f.values.join(",")),
        (kind, _) => kind.to_string(),
    };
    let mut out = format!("{}:{ty}{}", f.name, if optional { "?" } else { "" });
    if f.unique {
        out.push_str(":unique");
    }
    if let Some(n) = &f.min {
        out.push_str(&format!(":min({n})"));
    }
    if let Some(n) = &f.max {
        out.push_str(&format!(":max({n})"));
    }
    if !f.accept.is_empty() {
        out.push_str(&format!(":accept({})", f.accept.join(",")));
    }
    if let Some(default) = default {
        out.push_str(&format!("={default}"));
    }
    out
}

/// `name:type` from the command line as a parameter entry.
fn param(arg: &str) -> Result<Value, Failure> {
    match arg.split_once(':') {
        Some((name, ty)) if !name.trim().is_empty() && !ty.trim().is_empty() => Ok(type_entry(Some(name.trim()), ty.trim())),
        _ => usage(format!("`{arg}` is not a parameter. Write it as name:type, for example `order:Order`.")),
    }
}

/// A type as it is typed: `Order`, `text?`, `Order[]` for a list.
fn type_entry(name: Option<&str>, ty: &str) -> Value {
    let (ty, optional) = match ty.strip_suffix('?') {
        Some(inner) => (inner, true),
        None => (ty, false),
    };
    let (ty, list) = match ty.strip_suffix("[]") {
        Some(inner) => (inner, true),
        None => (ty, false),
    };
    let mut out = Map::new();
    if let Some(name) = name {
        out.insert("name".into(), Value::from(name));
    }
    out.insert("type".into(), Value::from(ty));
    if list {
        out.insert("list".into(), Value::from(true));
    }
    if optional {
        out.insert("optional".into(), Value::from(true));
    }
    Value::Object(out)
}

/// Split on commas, leaving the ones inside quoted text alone.
fn split_args(text: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut quote: Option<char> = None;
    for c in text.chars() {
        match (quote, c) {
            (None, ',') => out.push(String::new()),
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), _) if q == c => quote = None,
            _ => {}
        }
        if c != ',' || quote.is_some() {
            out.last_mut().expect("never empty").push(c);
        }
    }
    out
}

/// A step written on the command line. A call has a short form:
/// `send_receipt(order)`, `count = prune_drafts(7)`, `log.info("Done") when found`,
/// where a bare word is a reference and a number, `true`, `false` or quoted
/// text is a value. Any other step is written as it is stored, in JSON:
/// `{"find": "Order", "id": "$id", "as": "order"}`.
pub fn step(text: &str) -> Result<Value, String> {
    if text.trim_start().starts_with('{') {
        return match serde_json::from_str::<Value>(text) {
            Ok(step @ Value::Object(_)) => Ok(step),
            Ok(_) => Err(format!("`{text}` is not a step: a step is a JSON object.")),
            Err(e) => Err(format!("`{text}` is not a step: {e}.")),
        };
    }
    let bad = || format!("`{text}` is not a call. Write it as `function(arg, arg)`, for example `send_receipt(order)`.");
    let (head, tail) = text.rsplit_once(')').ok_or_else(bad)?;
    let (head, args) = head.split_once('(').ok_or_else(bad)?;
    let (result, call) = match head.split_once('=') {
        Some((result, call)) => (Some(result.trim()), call.trim()),
        None => (None, head.trim()),
    };
    if call.is_empty() {
        return Err(bad());
    }
    let mut out = Map::new();
    out.insert("call".into(), Value::from(call));
    let args: Vec<Value> = split_args(args)
        .iter()
        .map(|a| a.trim())
        .filter(|a| !a.is_empty())
        .map(|a| match scalar_value(a) {
            // An unquoted word names a parameter or an earlier result.
            Value::String(word) if !a.starts_with(['"', '\'']) => Value::from(format!("${word}")),
            // Quoted text that begins with a dollar sign is still text.
            Value::String(text) if text.starts_with('$') => Value::from(format!("${text}")),
            other => other,
        })
        .collect();
    if !args.is_empty() {
        out.insert("args".into(), Value::Array(args));
    }
    if let Some(result) = result {
        out.insert("as".into(), Value::from(result));
    }
    match tail.trim().strip_prefix("when") {
        Some(reference) if !reference.trim().is_empty() => {
            out.insert("when".into(), Value::from(format!("${}", reference.trim().trim_start_matches('$'))));
        }
        _ if !tail.trim().is_empty() => return Err(bad()),
        _ => {}
    }
    Ok(Value::Object(out))
}

pub fn add_model(ctx: &Ctx, name: &str, domain: Option<&str>, fields: &[String]) -> Result<Edit, Failure> {
    if ctx.source.model(name).is_some() {
        return usage(format!("Model `{name}` already exists. Add to it with `highlevel add field {name} name:type`."));
    }
    let fields: Vec<Value> = fields.iter().map(|f| field(f).map_err(Failure::Usage)).collect::<Result<_, _>>()?;
    let entry = with_domain(json!({ "kind": "model", "name": name, "fields": fields }), domain);
    let file = create(ctx, Source::path(domain, "models", None, name), entry)?;
    Ok(Edit { files: vec![file], summary: format!("model {name}"), ..Edit::default() })
}

/// Where a new field reaches beyond its model. Both are on unless asked
/// otherwise, as in the console's Add field form.
#[derive(Clone, Copy)]
pub struct Reach {
    /// In the responses of every API that serves the model, and so in its table.
    pub show: bool,
    /// In the requests that make and change one, and so in its forms.
    pub ask: bool,
}

impl Default for Reach {
    fn default() -> Self {
        Reach { show: true, ask: true }
    }
}

/// `a`, `a and b`, `a, b and c`.
pub(crate) fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Add a field to a model, and where `reach` says: to the resource of every
/// controller of the model (and to the columns of its list's table, when
/// that table names its own), and to the requests that make and change one,
/// whose fields every form of the model asks for. A file field turns on the
/// app's storage when it has none. The field is written as on the command
/// line (`note:text?`) or as its entry, a JSON object.
pub fn add_field(ctx: &Ctx, model: &str, arg: &str, reach: Reach) -> Result<Edit, Failure> {
    let Some(m) = ctx.source.model(model) else {
        return usage(format!("There is no model `{model}`. Create it with `highlevel add model {model}`."));
    };
    let new = if arg.trim_start().starts_with('{') {
        match serde_json::from_str::<Value>(arg) {
            Ok(entry @ Value::Object(_)) => entry,
            Ok(_) | Err(_) => return usage(format!("`{arg}` is not a field: write it as name:type, or as its entry, a JSON object.")),
        }
    } else {
        field(arg).map_err(Failure::Usage)?
    };
    let name = new["name"].as_str().unwrap_or_default().to_string();
    let kind = new["type"].as_str().unwrap_or_default().to_string();
    if m.field(&name).is_some() {
        return usage(format!("`{model}` has a field `{name}` already. Change it with `highlevel change field {model} {arg}`."));
    }
    let mut docs = Docs::load(ctx)?;
    docs.each(|e| {
        if is(e, "model") && text(e, "name") == model {
            match e.entry("fields").or_insert_with(|| Value::Array(Vec::new())) {
                Value::Array(fields) => fields.push(new.clone()),
                other => *other = Value::Array(vec![new.clone()]),
            }
        }
    });
    let mut reached: Vec<String> = Vec::new();
    let mut notes = Vec::new();
    if kind != "has_many" && (reach.show || reach.ask) {
        let controllers: Vec<&crate::app::ControllerInfo> = ctx.source.controllers.iter().map(|c| &c.decl).filter(|c| c.entity == model).collect();
        if controllers.is_empty() {
            notes.push(format!("{model} is in no API yet, so no response or form has `{name}`: `highlevel add resource {model}` puts it there."));
        }
        let apis = ctx.source.app.as_ref().map_or(0, |a| a.apis.len());
        // A response names a relation by a field of the record it points to.
        let shown = if kind == "belongs_to" { format!("{name}.id") } else { name.clone() };
        for c in &controllers {
            let mut here: Vec<String> = Vec::new();
            if reach.show {
                if docs.push_to(c, "resource", &c.resource, &shown) {
                    here.push(c.resource.clone());
                }
            }
            if reach.ask {
                let asked: Vec<&String> = c.requests.values().filter(|r| docs.push_to(c, "request", r, &name)).collect();
                match asked.as_slice() {
                    [] => {}
                    [one] => here.push(one.to_string()),
                    _ if asked.len() == c.requests.len() && asked.len() == 2 => here.push("both requests".into()),
                    many => here.extend(many.iter().map(|r| r.to_string())),
                }
            }
            let api = if apis > 1 { format!(" ({})", c.api) } else { String::new() };
            reached.extend(here.iter().map(|h| format!("{h}{api}")));
        }
        // The list's table, where it names its columns itself.
        if reach.show && !controllers.is_empty() {
            let mut table = false;
            docs.each(|e| {
                if !(is(e, "page") && text(e, "resource") == model && text(e, "view") == "list") {
                    return;
                }
                for b in e.get_mut("blocks").and_then(Value::as_array_mut).into_iter().flatten() {
                    let own = b.get("model").is_none_or(|m| m == model);
                    if b["type"] != "table" || !own {
                        continue;
                    }
                    if let Some(Value::Array(columns)) = b.get_mut("columns") {
                        let named = columns.iter().any(|c| c == &json!(name) || c.get("field") == Some(&json!(name)));
                        if !columns.is_empty() && !named {
                            columns.push(Value::from(name.clone()));
                            table = true;
                        }
                    }
                }
            });
            if table {
                reached.push(format!("the {model}.list table"));
            } else if let Some(note) = default_table_full(ctx, model, &name) {
                notes.push(note);
            }
        }
    }
    // A file is kept somewhere: the app's storage, on the local disk unless it says otherwise.
    if matches!(kind.as_str(), "file" | "image") && !ctx.source.primitive("storage") {
        let mut turned_on = false;
        docs.each(|e| {
            if is(e, "app") {
                if !e.get("primitives").is_some_and(Value::is_object) {
                    e.insert("primitives".into(), json!({}));
                }
                if let Some(Value::Object(p)) = e.get_mut("primitives") {
                    p.insert("storage".into(), Value::from("local"));
                    turned_on = true;
                }
            }
        });
        if turned_on {
            notes.push("The app keeps files now: `storage` is `local` in its primitives, Laravel's default disk.".into());
        }
    }
    let mut summary = format!("field {model}.{name}");
    if !reached.is_empty() {
        summary.push_str(&format!(", in {}", and_list(&reached)));
    }
    let mut edit = docs.finish(ctx, summary);
    edit.notes.extend(notes);
    Ok(edit)
}

/// The pages' default table of a model shows the first six fields its
/// response shows. When those are six already, a field added after them is
/// not among them: say how to name the columns.
fn default_table_full(ctx: &Ctx, model: &str, name: &str) -> Option<String> {
    let api = ui_api(ctx)?;
    let named = ctx.source.pages.iter().any(|p| {
        p.resource.as_deref() == Some(model)
            && p.view.as_deref() == Some("list")
            && p.blocks.iter().any(|b| b["type"] == "table" && b.get("columns").and_then(Value::as_array).is_some_and(|c| !c.is_empty()))
    });
    if named {
        return None;
    }
    let c = ctx.source.controllers.iter().find(|c| c.entity == model && c.api == api)?;
    let r = ctx.source.resources.iter().find(|r| r.api == api && r.name == c.resource)?;
    let m = ctx.source.model(model)?;
    let shown: Vec<&str> = r
        .fields
        .iter()
        .map(String::as_str)
        .filter(|f| *f != "id" && m.field(f).is_none_or(|f| f.kind != "keyvalue"))
        .collect();
    if shown.len() < 6 {
        return None;
    }
    let columns: Vec<&str> = shown.iter().take(5).copied().chain([name]).collect();
    Some(format!(
        "The {model} list's table shows the first six fields of {}, so `{name}` is not among them. To show it, name the table's columns: `highlevel change block {model}.list records columns='{}'`.",
        r.name,
        json!(columns)
    ))
}

/// Rules as `operations=who`: `list,create=authenticated`, `show=owner:owner,role:admin`.
pub fn add_policy(ctx: &Ctx, model: &str, rules: &[String]) -> Result<Edit, Failure> {
    let Some(m) = ctx.source.model(model) else {
        return usage(format!("There is no model `{model}`."));
    };
    let mut parsed: Vec<(String, Value)> = Vec::new();
    for rule in rules {
        let Some((ops, who)) = rule.split_once('=') else {
            return usage(format!(
                "`{rule}` is not a rule. Write it as operations=who, for example `list,show=authenticated` or `delete=role:admin`."
            ));
        };
        let allowed: Vec<Value> = who.split(',').map(|w| Value::from(w.trim())).collect();
        for op in ops.split(',').map(str::trim).filter(|o| !o.is_empty()) {
            // A rule guards an operation or one of the model's endpoints. An
            // endpoint that is not there yet comes with its rule, in one go.
            let endpoints = ctx.source.controllers.iter().filter(|c| c.entity == model).flat_map(|c| &c.endpoints);
            if !check::OPERATIONS.contains(&op) && !endpoints.clone().any(|e| e.name == op) {
                let names: Vec<&str> = check::OPERATIONS.iter().copied().chain(endpoints.map(|e| e.name.as_str())).collect();
                if let Some(hint) = check::suggest(op, names.into_iter()) {
                    return usage(format!("`{op}` is not an operation of {model}, nor one of its endpoints. {}", capitalised(&hint)));
                }
                return usage(format!(
                    "`{op}` is not an operation of {model}, nor one of its endpoints. To serve an action as `{op}` and say who may call it, \
                     add the endpoint with its rule: `highlevel add endpoint {model} {op} <Action> --allow {}`.",
                    who.trim()
                ));
            }
            parsed.push((op.to_string(), Value::Array(allowed.clone())));
        }
    }
    let ops: Vec<&str> = parsed.iter().map(|(op, _)| op.as_str()).collect();
    let summary = format!("policy for {model}: {}", ops.join(", "));
    let file = match ctx.source.policy_of(model) {
        Some(existing) => rewrite(ctx, &existing.file, "policy", Some(&existing.name), |entry| {
            if !entry.get("rules").is_some_and(Value::is_object) {
                entry.insert("rules".into(), json!({}));
            }
            if let Some(Value::Object(map)) = entry.get_mut("rules") {
                for (op, who) in parsed {
                    map.insert(op, who);
                }
            }
        })?,
        None => {
            let name = format!("{model}Policy");
            let rules: Map<String, Value> = parsed.into_iter().collect();
            let entry = with_domain(json!({ "kind": "policy", "name": name, "model": model, "rules": rules }), m.domain.as_deref());
            create(ctx, Source::path(m.domain.as_deref(), "policies", None, &name), entry)?
        }
    };
    Ok(Edit { files: vec![file], summary, ..Edit::default() })
}

pub struct NativeArgs<'a> {
    pub name: &'a str,
    pub params: &'a [String],
    pub returns: Option<&'a str>,
    pub uses: &'a [String],
}

pub fn add_native(ctx: &Ctx, args: &NativeArgs) -> Result<Edit, Failure> {
    if ctx.source.service(args.name).is_some() {
        return usage(format!("Native function `{}` is already declared.", args.name));
    }
    let params: Vec<Value> = args.params.iter().map(|p| param(p)).collect::<Result<_, _>>()?;
    let mut entry = json!({ "kind": "service", "name": args.name, "params": params });
    if let Some(returns) = args.returns {
        entry["returns"] = type_entry(None, returns);
    }
    if !args.uses.is_empty() {
        entry["uses"] = json!(args.uses);
    }
    let file = create(ctx, Source::path(None, "services", None, args.name), entry)?;
    Ok(Edit { files: vec![file], summary: format!("native function {}", args.name), ..Edit::default() })
}

pub struct JobArgs<'a> {
    pub name: &'a str,
    pub domain: Option<&'a str>,
    pub params: &'a [String],
    pub sync: bool,
    pub timeout: Option<u32>,
    pub queue: Option<&'a str>,
    pub retries: Option<u32>,
    pub steps: &'a [String],
}

pub fn add_job(ctx: &Ctx, args: &JobArgs) -> Result<Edit, Failure> {
    if ctx.source.job(args.name).is_some() {
        return usage(format!("Job `{}` already exists.", args.name));
    }
    let params: Vec<Value> = args.params.iter().map(|p| param(p)).collect::<Result<_, _>>()?;
    let steps: Vec<Value> = args.steps.iter().map(|s| step(s).map_err(Failure::Usage)).collect::<Result<_, _>>()?;
    let mut entry = with_domain(json!({ "kind": "job", "name": args.name }), args.domain);
    if !params.is_empty() {
        entry["params"] = Value::Array(params);
    }
    if args.sync {
        entry["run"] = json!("sync");
    }
    if let Some(queue) = args.queue {
        entry["queue"] = json!(queue);
    }
    if let Some(retries) = args.retries {
        entry["retries"] = json!(retries);
    }
    if let Some(timeout) = args.timeout {
        entry["timeout"] = json!(timeout);
    }
    entry["steps"] = Value::Array(steps);
    let mut files = vec![create(ctx, Source::path(args.domain, "jobs", None, args.name), entry)?];
    let mut summary = format!("job {}", args.name);
    // A job that takes nothing can be run by hand, so it gets a command.
    if args.params.is_empty() {
        let name = format!("Run{}", args.name);
        let signature = format!("job:{}", snake(args.name).replace('_', "-"));
        let command = with_domain(
            json!({ "kind": "command", "name": name, "signature": signature, "job": args.name }),
            args.domain,
        );
        files.push(create(ctx, Source::path(args.domain, "commands", None, &name), command)?);
        summary.push_str(&format!(" and command {signature}"));
    }
    Ok(Edit { files, summary, ..Edit::default() })
}

pub struct ActionArgs<'a> {
    pub name: &'a str,
    pub domain: Option<&'a str>,
    pub params: &'a [String],
    pub returns: Option<&'a str>,
    /// Do not wrap the action's writes in one transaction.
    pub no_transaction: bool,
    pub steps: &'a [String],
}

/// Add an action: steps that are called, and that can give something back.
pub fn add_action(ctx: &Ctx, args: &ActionArgs) -> Result<Edit, Failure> {
    if ctx.source.action(args.name).is_some() {
        return usage(format!("Action `{}` already exists.", args.name));
    }
    let params: Vec<Value> = args.params.iter().map(|p| param(p)).collect::<Result<_, _>>()?;
    let steps: Vec<Value> = args.steps.iter().map(|s| step(s).map_err(Failure::Usage)).collect::<Result<_, _>>()?;
    let mut entry = with_domain(json!({ "kind": "action", "name": args.name }), args.domain);
    if !params.is_empty() {
        entry["params"] = Value::Array(params);
    }
    if let Some(returns) = args.returns {
        entry["returns"] = type_entry(None, returns);
    }
    if args.no_transaction {
        entry["transaction"] = json!(false);
    }
    entry["steps"] = Value::Array(steps);
    let file = create(ctx, Source::path(args.domain, "actions", None, args.name), entry)?;
    Ok(Edit { files: vec![file], summary: format!("action {}", args.name), ..Edit::default() })
}

pub struct NotificationArgs<'a> {
    pub name: &'a str,
    pub domain: Option<&'a str>,
    /// The model it is sent to; a user when not given.
    pub to: Option<&'a str>,
    pub params: &'a [String],
    pub via: &'a [String],
    pub subject: Option<&'a str>,
    pub lines: &'a [String],
    /// A button: its text and where it leads.
    pub action: Option<(&'a str, &'a str)>,
    /// What is kept with a stored notification, as key=value.
    pub data: &'a [String],
    /// What the bell shows of a stored one: title, body, link and tone.
    pub notice: [Option<&'a str>; 4],
    pub queued: bool,
}

/// Add a notification: a message to a user, or to a record with an address.
pub fn add_notification(ctx: &Ctx, args: &NotificationArgs) -> Result<Edit, Failure> {
    if ctx.source.notification(args.name).is_some() {
        return usage(format!("Notification `{}` already exists.", args.name));
    }
    let params: Vec<Value> = args.params.iter().map(|p| param(p)).collect::<Result<_, _>>()?;
    let mut entry = with_domain(json!({ "kind": "notification", "name": args.name }), args.domain);
    if let Some(to) = args.to {
        entry["to"] = json!(to);
    }
    if !params.is_empty() {
        entry["params"] = Value::Array(params);
    }
    if !args.via.is_empty() {
        entry["via"] = json!(args.via);
    }
    if let Some(subject) = args.subject {
        entry["subject"] = json!(subject);
    }
    if !args.lines.is_empty() {
        entry["lines"] = json!(args.lines);
    }
    if let Some((text, url)) = args.action {
        entry["action"] = json!({ "text": text, "url": url });
    }
    if !args.data.is_empty() {
        let mut data = Map::new();
        for pair in args.data {
            let Some((key, value)) = pair.split_once('=').filter(|(key, value)| !key.trim().is_empty() && !value.trim().is_empty()) else {
                return usage(format!("`{pair}` is not a value to keep. Write it as key=value, for example `order_id=order.id`."));
            };
            let value = value.trim();
            // As in a call: a bare word is a reference, anything else a value.
            let value = match scalar_value(value) {
                Value::String(word) if !value.starts_with(['"', '\'']) => Value::from(format!("${word}")),
                Value::String(text) if text.starts_with('$') => Value::from(format!("${text}")),
                other => other,
            };
            data.insert(key.trim().to_string(), value);
        }
        entry["data"] = Value::Object(data);
    }
    let mut notice = Map::new();
    for (key, value) in ["title", "body", "url", "tone"].into_iter().zip(args.notice) {
        if let Some(value) = value {
            notice.insert(key.to_string(), json!(value));
        }
    }
    if !notice.is_empty() {
        entry["notice"] = Value::Object(notice);
    }
    if args.queued {
        entry["queued"] = json!(true);
    }
    let file = create(ctx, Source::path(args.domain, "notifications", None, args.name), entry)?;
    Ok(Edit { files: vec![file], summary: format!("notification {}", args.name), ..Edit::default() })
}

pub struct EndpointArgs<'a> {
    pub model: &'a str,
    pub name: &'a str,
    pub action: &'a str,
    pub api: &'a str,
    pub method: Option<&'a str>,
    /// Serve it on the collection (`/orders/summary`) instead of on one record.
    pub collection: bool,
    /// Who may call it, as a policy rule takes it: `authenticated`, `role:admin,owner:customer`.
    pub allow: Option<&'a str>,
}

/// Serve an action from a model's controller: `POST /orders/{id}/pay`.
pub fn add_endpoint(ctx: &Ctx, args: &EndpointArgs) -> Result<Edit, Failure> {
    let Some(m) = ctx.source.model(args.model) else {
        return usage(format!("There is no model `{}`.", args.model));
    };
    let Some(controller) = ctx.source.controllers.iter().find(|c| c.entity == args.model && c.api == args.api) else {
        return usage(format!(
            "`{}` is not exposed in API {}. Expose it first: `highlevel add resource {} --api {}`.",
            args.model, args.api, args.model, args.api
        ));
    };
    if controller.endpoints.iter().any(|e| e.name == args.name) {
        return usage(format!("{} already has an endpoint `{}`.", controller.name, args.name));
    }
    // Nothing is served unguarded, so who may call it is said here.
    let ruled = ctx.source.policy_of(args.model).is_some_and(|p| p.rules.get(args.name).is_some_and(|who| !who.is_empty()));
    if args.allow.is_none() && !ruled {
        let mut again = format!("highlevel add endpoint {} {} {}", args.model, args.name, args.action);
        if args.api != "v1" {
            again.push_str(&format!(" --api {}", args.api));
        }
        if let Some(method) = args.method {
            again.push_str(&format!(" --method {method}"));
        }
        if args.collection {
            again.push_str(" --collection");
        }
        let why = match ctx.source.policy_of(args.model) {
            Some(policy) => format!("{} has no rule for it", policy.name),
            None => format!("`{}` has no policy", args.model),
        };
        return usage(format!(
            "Nobody may call `{}` yet: {why}. Say who may as you add it: `{again} --allow role:admin` \
             (or public, authenticated, owner:<field>).",
            args.name
        ));
    }
    let mut endpoint = json!({ "name": args.name });
    if let Some(method) = args.method {
        endpoint["method"] = json!(method.to_lowercase());
    }
    if args.collection {
        endpoint["on"] = json!("collection");
    }
    endpoint["action"] = json!(args.action);
    let mut files = vec![rewrite(ctx, &controller.file, "controller", Some(&controller.name), |entry| {
        if !entry.get("endpoints").is_some_and(Value::is_array) {
            entry.insert("endpoints".into(), json!([]));
        }
        if let Some(Value::Array(endpoints)) = entry.get_mut("endpoints") {
            endpoints.push(endpoint);
        }
    })?];
    let mut summary = format!("endpoint {} on {}", args.name, controller.name);
    // Nothing is served unguarded: the rule goes in with the endpoint.
    if let Some(allow) = args.allow {
        let who: Vec<Value> = allow.split(',').map(|w| Value::from(w.trim())).collect();
        match ctx.source.policy_of(args.model) {
            Some(policy) => {
                // The policy may share the controller's file, so it is changed in what that file has become.
                let mut scratch = ctx.files.clone();
                scratch.extend(files.iter().cloned());
                let inner = Ctx { project: ctx.project, files: &scratch, source: ctx.source };
                let rule = rewrite(&inner, &policy.file, "policy", Some(&policy.name), |entry| {
                    if !entry.get("rules").is_some_and(Value::is_object) {
                        entry.insert("rules".into(), json!({}));
                    }
                    if let Some(Value::Object(rules)) = entry.get_mut("rules") {
                        rules.insert(args.name.to_string(), Value::Array(who));
                    }
                })?;
                files.retain(|(path, _)| *path != rule.0);
                files.push(rule);
            }
            None => {
                let name = format!("{}Policy", args.model);
                let entry = with_domain(
                    json!({ "kind": "policy", "name": name, "model": args.model, "rules": { args.name: who } }),
                    m.domain.as_deref(),
                );
                files.push(create(ctx, Source::path(m.domain.as_deref(), "policies", None, &name), entry)?);
            }
        }
        summary.push_str(&format!(", allowed to {allow}"));
    }
    Ok(Edit { files, summary, ..Edit::default() })
}

/// Start a job when something happens to a model: an event, and a listener for it.
pub fn add_hook(ctx: &Ctx, model: &str, on: &str, job: &str, sync: bool) -> Result<Edit, Failure> {
    let Some(m) = ctx.source.model(model) else {
        return usage(format!("There is no model `{model}`."));
    };
    let domain = m.domain.as_deref();
    let existing = ctx.source.events.iter().find(|e| e.entity == model && e.on == on);
    let event = existing.map(|e| e.name.clone()).unwrap_or_else(|| format!("{model}{}", studly(on)));
    let mut files = Vec::new();
    if existing.is_none() {
        let entry = with_domain(json!({ "kind": "event", "name": event, "model": model, "on": on }), domain);
        files.push(create(ctx, Source::path(domain, "events", None, &event), entry)?);
    }
    let name = format!("{job}On{event}");
    let mut listener = with_domain(json!({ "kind": "listener", "name": name, "event": event, "job": job }), domain);
    if sync {
        listener["run"] = json!("sync");
    }
    files.push(create(ctx, Source::path(domain, "listeners", None, &name), listener)?);
    Ok(Edit { files, summary: format!("event {event} and listener {name}"), ..Edit::default() })
}

pub struct ScheduleArgs<'a> {
    pub cadence: &'a str,
    pub job: &'a str,
    pub sync: bool,
    pub timezone: Option<&'a str>,
}

/// Run a job on a schedule. The cadence comes first; the job first is taken
/// too, as every other `add` and `remove schedule` lead with what they are
/// about. That reading is the only one there is when the first word is a job
/// and the second is not, or the second reads as a cadence and the first does not.
pub fn add_schedule(ctx: &Ctx, args: &ScheduleArgs) -> Result<Edit, Failure> {
    let job = |word: &str| ctx.source.jobs.iter().any(|j| j.name == word);
    let cadence = |word: &str| crate::cadence::cron(word).is_ok();
    let swapped = (job(args.cadence) && !job(args.job)) || (!cadence(args.cadence) && cadence(args.job));
    let args = &ScheduleArgs { cadence: if swapped { args.job } else { args.cadence }, job: if swapped { args.cadence } else { args.job }, ..*args };
    let mut entry = json!({ "kind": "schedule", "when": args.cadence.trim(), "job": args.job });
    if args.sync {
        entry["run"] = json!("sync");
    }
    if let Some(zone) = args.timezone {
        entry["timezone"] = json!(zone);
    }
    // Schedules have no names, so they share one file, as a list.
    let path = format!("{DIR}/schedules.json");
    let mut list = match ctx.files.get(&path) {
        None => Vec::new(),
        Some(text) => match serde_json::from_str::<Value>(text) {
            Ok(Value::Array(items)) => items,
            Ok(single) => vec![single],
            Err(e) => return usage(format!("{path}: {e}")),
        },
    };
    list.push(entry);
    Ok(Edit {
        files: vec![(path, pretty(&Value::Array(list)))],
        summary: format!("schedule `{}` -> job {}", args.cadence.trim(), args.job),
        ..Edit::default()
    })
}

pub struct ResourceArgs<'a> {
    pub model: &'a str,
    pub api: &'a str,
    pub fields: &'a [String],
    /// What the requests take, and so the forms ask for.
    pub ask: &'a [String],
    pub only: &'a [String],
    pub filter: &'a [String],
    pub sort: &'a [String],
}

/// Expose a model through the API: its requests, its resource and its
/// controller. A model the API serves already has them changed instead:
/// each list given takes the place of the one it names.
pub fn add_resource(ctx: &Ctx, args: &ResourceArgs) -> Result<Edit, Failure> {
    let Some(m) = ctx.source.model(args.model) else {
        return usage(format!("There is no model `{}`.", args.model));
    };
    let Some(app) = &ctx.source.app else {
        return usage("The project has no app entry.");
    };
    let (model, api, domain) = (args.model, args.api, m.domain.as_deref());
    if let Some(c) = ctx.source.controllers.iter().find(|c| c.entity == model && c.api == api) {
        return change_resource(ctx, args, c);
    }
    let mut files = Vec::new();
    if !app.apis.iter().any(|a| a.version == api) {
        files.push(rewrite(ctx, &app.file, "app", None, |entry| {
            match entry.entry("apis").or_insert_with(|| Value::Array(Vec::new())) {
                Value::Array(apis) => apis.push(json!({ "version": api, "auth": "token" })),
                other => *other = json!([{ "version": api, "auth": "token" }]),
            }
        })?);
    }
    let operations: Vec<String> = if args.only.is_empty() {
        check::OPERATIONS.iter().map(|o| o.to_string()).collect()
    } else {
        args.only.to_vec()
    };
    // Nothing is served unguarded: each operation needs a rule in the model's
    // policy, and the way out is said in commands, not in JSON.
    let policy = ctx.source.policy_of(model);
    let ruled = |op: &str| policy.is_some_and(|p| p.rules.get(op).is_some_and(|who| !who.is_empty()));
    let unruled: Vec<&str> =
        operations.iter().map(String::as_str).filter(|op| check::OPERATIONS.contains(op) && !ruled(op)).collect();
    if !unruled.is_empty() {
        let Some(policy) = policy else {
            return usage(format!(
                "`{model}` has no policy yet, so nobody could use what its API serves. Say who may do what first, \
                 for example `highlevel add policy {model} list,show,create,update=authenticated delete=role:admin`."
            ));
        };
        let ruled: Vec<&str> = operations.iter().map(String::as_str).filter(|op| !unruled.contains(op)).collect();
        let (them, it) = if unruled.len() == 1 { ("it", "it") } else { ("them", "they") };
        let mut ways = Vec::new();
        if !ruled.is_empty() {
            let api = if api == "v1" { String::new() } else { format!(" --api {api}") };
            ways.push(format!("leave {them} out, `highlevel add resource {model}{api} --only {}`", ruled.join(",")));
        }
        ways.push(format!("say who may first, `highlevel add policy {model} {}=role:admin`", unruled.join(",")));
        return usage(format!(
            "{} has no rule for {}, so the API cannot serve {them} until {it} {}. {}.",
            policy.name,
            unruled.iter().map(|op| format!("`{op}`")).collect::<Vec<_>>().join(", "),
            if unruled.len() == 1 { "has one" } else { "have one" },
            capitalised(&ways.join(", or "))
        ));
    }
    let exposed = as_given(&shown_by_default(m), args.fields, "--fields")?;
    let writable = as_given(&asked_of(m, &[]), args.ask, "--ask")?;
    let mut requests = Map::new();
    for (op, prefix) in [("create", "Store"), ("update", "Update")] {
        if operations.iter().any(|o| o == op) {
            let name = format!("{prefix}{model}Request");
            let entry = with_domain(
                json!({ "kind": "request", "name": name, "api": api, "model": model, "operation": op, "fields": writable }),
                domain,
            );
            files.push(create(ctx, Source::path(domain, "requests", Some(api), &name), entry)?);
            requests.insert(op.to_string(), Value::from(name));
        }
    }
    let resource = format!("{model}Resource");
    let entry = with_domain(json!({ "kind": "resource", "name": resource, "api": api, "model": model, "fields": exposed }), domain);
    files.push(create(ctx, Source::path(domain, "resources", Some(api), &resource), entry)?);
    let controller = format!("{model}Controller");
    let mut entry = with_domain(
        json!({ "kind": "controller", "name": controller, "api": api, "model": model, "operations": operations, "resource": resource }),
        domain,
    );
    if !requests.is_empty() {
        entry["requests"] = Value::Object(requests);
    }
    if !args.filter.is_empty() {
        entry["filters"] = json!(args.filter);
    }
    if !args.sort.is_empty() {
        entry["sorts"] = json!(args.sort);
    }
    files.push(create(ctx, Source::path(domain, "controllers", Some(api), &controller), entry)?);
    Ok(Edit { files, summary: format!("{controller}, {resource} and their requests in api {api}"), ..Edit::default() })
}

/// What a response shows by default: the id and every stored field, a
/// relation by the id it points to.
fn shown_by_default(m: &source::ModelDecl) -> Vec<String> {
    let mut out = vec!["id".to_string()];
    for f in &m.fields {
        match f.kind.as_str() {
            "has_many" => {}
            "belongs_to" => out.push(format!("{}.id", f.name)),
            _ => out.push(f.name.clone()),
        }
    }
    out
}

/// What a request takes: the fields asked for, or every field it can.
fn asked_of(m: &source::ModelDecl, ask: &[String]) -> Vec<String> {
    if !ask.is_empty() {
        return ask.to_vec();
    }
    m.fields.iter().filter(|f| f.kind != "has_many").map(|f| f.name.clone()).collect()
}

/// A list as `--fields` or `--ask` gives it: the whole list, or changes to
/// the one there is, `+name` to add a field and `-name` to take one out.
/// Nothing given is the list there is.
fn as_given(current: &[String], given: &[String], flag: &str) -> Result<Vec<String>, Failure> {
    let relative = |s: &String| s.starts_with('+') || s.starts_with('-');
    if !given.iter().any(relative) {
        return Ok(if given.is_empty() { current.to_vec() } else { given.to_vec() });
    }
    if let Some(whole) = given.iter().find(|s| !relative(s)) {
        return usage(format!(
            "{flag} is either the whole list or changes to the one there is, `+name` and `-name`, not both: `{whole}` has neither."
        ));
    }
    let mut out = current.to_vec();
    for item in given {
        let name = item[1..].trim();
        if name.is_empty() {
            return usage(format!("{flag}: `{item}` names no field; write `+gift` or `-note`."));
        }
        if item.starts_with('+') {
            if !out.iter().any(|f| f == name) {
                out.push(name.to_string());
            }
        } else if let Some(at) = out.iter().position(|f| f == name) {
            out.remove(at);
        } else {
            return usage(format!("{flag}: there is no `{name}` to take out; the list is {}.", current.join(", ")));
        }
    }
    Ok(out)
}

/// What a list had that the new one leaves out.
fn left_out(before: &[String], after: &[String]) -> Vec<String> {
    before.iter().filter(|f| !after.contains(f)).cloned().collect()
}

/// `add resource` for a model the API serves already: each list given takes
/// the place of the one it names. A request comes with the operation it
/// checks, and goes with it.
fn change_resource(ctx: &Ctx, args: &ResourceArgs, c: &crate::app::ControllerInfo) -> Result<Edit, Failure> {
    let (model, api) = (args.model, args.api);
    let given = !(args.fields.is_empty() && args.ask.is_empty() && args.only.is_empty() && args.filter.is_empty() && args.sort.is_empty());
    if !given {
        let mut names = vec![c.name.clone(), c.resource.clone()];
        names.extend(c.requests.values().cloned());
        return usage(format!(
            "`{model}` is in API {api} already, with {}. To change it, say what: --fields for what its responses (and so its table) show, --ask for what its requests (and so its forms) take, --only for its operations, --filter and --sort. Each list takes the place of the one it has; in --fields and --ask, `+name` and `-name` change it instead. To add a field to all of them, `highlevel add field {model} name:type`.",
            and_list(&names)
        ));
    }
    let Some(m) = ctx.source.model(model) else { return usage(format!("There is no model `{model}`.")) };
    let domain = m.domain.clone();
    let list = |items: &[String]| Value::from(items.iter().map(|s| Value::from(s.as_str())).collect::<Vec<_>>());
    let mut said: Vec<String> = Vec::new();
    let mut docs = Docs::load(ctx)?;
    // What each entry loses. A list given whole that leaves out what is
    // there says so, with the way back.
    let mut dropped: Vec<(String, Vec<String>)> = Vec::new();
    if !args.fields.is_empty() {
        let before = docs.fields_of("resource", &c.resource, api).unwrap_or_default();
        let after = as_given(&before, args.fields, "--fields")?;
        let mut changed = false;
        docs.each(|e| {
            if is(e, "resource") && text(e, "name") == c.resource && text(e, "api") == api && e.get("fields") != Some(&list(&after)) {
                e.insert("fields".into(), list(&after));
                changed = true;
            }
        });
        if changed {
            let gone = left_out(&before, &after);
            let mut line = format!("{} shows {}", c.resource, after.join(", "));
            if !gone.is_empty() {
                line.push_str(&format!(", and no longer {}", and_list(&gone)));
                dropped.push((c.resource.clone(), gone));
            }
            said.push(line);
        }
    }
    let operations: Vec<String> = if args.only.is_empty() { c.operations.clone() } else { args.only.to_vec() };
    let mut requests: BTreeMap<String, String> = BTreeMap::new();
    for (op, prefix) in [("create", "Store"), ("update", "Update")] {
        let wanted = operations.iter().any(|o| o == op);
        match (c.requests.get(op), wanted) {
            (Some(name), true) => {
                requests.insert(op.to_string(), name.clone());
                if args.ask.is_empty() {
                    continue;
                }
                let before = docs.fields_of("request", name, api).unwrap_or_default();
                let after = as_given(&before, args.ask, "--ask")?;
                let mut changed = false;
                docs.each(|e| {
                    if is(e, "request") && text(e, "name") == name && text(e, "api") == api && e.get("fields") != Some(&list(&after)) {
                        e.insert("fields".into(), list(&after));
                        changed = true;
                    }
                });
                if changed {
                    let gone = left_out(&before, &after);
                    let mut line = format!("{name} takes {}", after.join(", "));
                    if !gone.is_empty() {
                        line.push_str(&format!(", and no longer {}", and_list(&gone)));
                        dropped.push((name.clone(), gone));
                    }
                    said.push(line);
                }
            }
            (Some(name), false) => {
                docs.remove(|e| is(e, "request") && text(e, "name") == name && text(e, "api") == api);
                said.push(format!("{name} goes with `{op}`"));
            }
            (None, true) => {
                let name = format!("{prefix}{model}Request");
                let path = Source::path(domain.as_deref(), "requests", Some(api), &name);
                if ctx.files.contains_key(&path) {
                    return usage(format!("{path} already exists."));
                }
                let fields = as_given(&asked_of(m, &[]), args.ask, "--ask")?;
                let entry = with_domain(
                    json!({ "kind": "request", "name": name, "api": api, "model": model, "operation": op, "fields": fields }),
                    domain.as_deref(),
                );
                docs.files.insert(path, entry);
                said.push(format!("{name} comes with `{op}`"));
                requests.insert(op.to_string(), name);
            }
            (None, false) => {}
        }
    }
    let mut controller: Vec<String> = Vec::new();
    if !args.only.is_empty() && c.operations != args.only {
        controller.push(format!("operations {}", args.only.join(", ")));
    }
    if !args.filter.is_empty() && c.filters != args.filter {
        controller.push(format!("filters {}", args.filter.join(", ")));
    }
    if !args.sort.is_empty() && c.sorts != args.sort {
        controller.push(format!("sorts {}", args.sort.join(", ")));
    }
    if !controller.is_empty() {
        docs.each(|e| {
            if !(is(e, "controller") && text(e, "name") == c.name && text(e, "api") == api) {
                return;
            }
            e.insert("operations".into(), list(&operations));
            if requests.is_empty() {
                e.shift_remove("requests");
            } else {
                e.insert("requests".into(), json!(requests));
            }
            if !args.filter.is_empty() {
                e.insert("filters".into(), list(args.filter));
            }
            if !args.sort.is_empty() {
                e.insert("sorts".into(), list(args.sort));
            }
        });
        said.push(format!("{} has {}", c.name, and_list(&controller)));
    }
    if said.is_empty() {
        return usage(format!("`{model}` in API {api} is already as asked; nothing was changed."));
    }
    let mut edit = docs.finish(ctx, format!("{model} in api {api}: {}", said.join("; ")));
    edit.verb = Some("Changed");
    // Given whole, a list that leaves something out is said apart, with
    // the way back; `-name` said so already. Requests that lose the same
    // fields are said once.
    let whole = |given: &[String]| !given.is_empty() && !given.iter().any(|s| s.starts_with('+') || s.starts_with('-'));
    let mut told: Vec<(Vec<String>, Vec<String>)> = Vec::new();
    for (entry, gone) in &dropped {
        let shown = *entry == c.resource;
        if !whole(if shown { args.fields } else { args.ask }) {
            continue;
        }
        match told.iter_mut().find(|(names, g)| g == gone && (names[0] == c.resource) == shown) {
            Some((names, _)) => names.push(entry.clone()),
            None => told.push((vec![entry.clone()], gone.clone())),
        }
    }
    for (names, gone) in told {
        let shown = names[0] == c.resource;
        let api = if api == "v1" { String::new() } else { format!(" --api {api}") };
        let back: Vec<String> = gone.iter().map(|f| format!("+{f}")).collect();
        edit.notes.push(format!(
            "{} no longer {} {}; `highlevel add resource {model}{api} {} {}` puts {} back.",
            and_list(&names),
            match (shown, names.len()) { (true, _) => "shows", (false, 1) => "takes", _ => "take" },
            and_list(&gone),
            if shown { "--fields" } else { "--ask" },
            back.join(","),
            if gone.len() == 1 { "it" } else { "them" },
        ));
    }
    edit.dropped = dropped;
    Ok(edit)
}

/// Say what something means. The text becomes a docblock or a comment
/// wherever that thing is generated.
pub fn add_term(ctx: &Ctx, term: &str, text: &str) -> Result<Edit, Failure> {
    let path = format!("{DIR}/glossary.json");
    let file = if ctx.files.contains_key(&path) {
        rewrite(ctx, &path, "glossary", None, |entry| {
            if !entry.get("terms").is_some_and(Value::is_object) {
                entry.insert("terms".into(), json!({}));
            }
            if let Some(Value::Object(terms)) = entry.get_mut("terms") {
                terms.insert(term.to_string(), Value::from(text));
            }
        })?
    } else {
        (path, pretty(&json!({ "kind": "glossary", "terms": { term: text } })))
    };
    Ok(Edit { files: vec![file], summary: format!("glossary term {term}"), ..Edit::default() })
}

// ------------------------------------------------------- whole-app edits

type Entry = Map<String, Value>;

fn text<'a>(e: &'a Entry, key: &str) -> &'a str {
    e.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn is(e: &Entry, kind: &str) -> bool {
    text(e, "kind") == kind
}

fn set(e: &mut Entry, key: &str, value: &str) {
    e.insert(key.to_string(), Value::from(value));
}

/// Replace a name wherever it is listed under `key`.
fn rename_in_list(e: &mut Entry, key: &str, change: &dyn Fn(&str) -> Option<String>) {
    if let Some(Value::Array(items)) = e.get_mut(key) {
        for item in items {
            if let Some(new) = item.as_str().and_then(change) {
                *item = Value::from(new);
            }
        }
    }
}

/// What sits at the foot of the sidebar follows a rename: `Order`, `domain:Sales`.
fn rename_at_foot(e: &mut Entry, from: &str, to: &str) {
    if let Some(Value::Object(nav)) = e.get_mut("nav") {
        rename_in_list(nav, "bottom", &|key| (key == from).then(|| to.to_string()));
    }
}

fn drop_from_list(e: &mut Entry, key: &str, gone: &dyn Fn(&str) -> bool) {
    if let Some(Value::Array(items)) = e.get_mut(key) {
        items.retain(|item| !item.as_str().is_some_and(gone));
    }
}

/// Every source file as JSON, for a change that reaches across entries.
struct Docs {
    files: BTreeMap<String, Value>,
    /// What was taken out, as `kind name`.
    removed: Vec<String>,
    edit: Edit,
}

impl Docs {
    fn load(ctx: &Ctx) -> Result<Docs, Failure> {
        let mut files = BTreeMap::new();
        for (path, content) in ctx.files {
            let value = serde_json::from_str(content).map_err(|e| Failure::Usage(format!("{path}: {e}")))?;
            files.insert(path.clone(), value);
        }
        Ok(Docs { files, removed: Vec::new(), edit: Edit::default() })
    }

    fn each(&mut self, mut change: impl FnMut(&mut Entry)) {
        for value in self.files.values_mut() {
            match value {
                Value::Array(items) => items.iter_mut().filter_map(Value::as_object_mut).for_each(&mut change),
                Value::Object(entry) => change(entry),
                _ => {}
            }
        }
    }

    /// The `fields` of an entry in an API, as they are now.
    fn fields_of(&mut self, kind: &str, name: &str, api: &str) -> Option<Vec<String>> {
        let mut found = None;
        self.each(|e| {
            if is(e, kind) && text(e, "name") == name && text(e, "api") == api {
                found = e.get("fields").and_then(Value::as_array).map(|items| items.iter().filter_map(|v| v.as_str().map(String::from)).collect());
            }
        });
        found
    }

    /// Add a name to the `fields` of an entry in a controller's API, unless
    /// it is there already. Whether it was added.
    fn push_to(&mut self, c: &crate::app::ControllerInfo, kind: &str, name: &str, value: &str) -> bool {
        let mut added = false;
        self.each(|e| {
            if !(is(e, kind) && text(e, "name") == name && text(e, "api") == c.api) {
                return;
            }
            if let Some(Value::Array(fields)) = e.get_mut("fields") {
                if !fields.iter().any(|f| f == value) {
                    fields.push(Value::from(value));
                    added = true;
                }
            }
        });
        added
    }

    /// Take out every entry the test picks. Returns how many went.
    fn remove(&mut self, gone: impl Fn(&Entry) -> bool) -> usize {
        let before = self.removed.len();
        let removed = &mut self.removed;
        let mut note = |e: &Entry| {
            let name = match text(e, "name") {
                "" if is(e, "page") => format!("{}.{}", text(e, "resource"), text(e, "view")),
                "" => format!("{} {}", text(e, "when"), text(e, "job")).trim().to_string(),
                name => name.to_string(),
            };
            removed.push(format!("{} {name}", text(e, "kind")));
        };
        for value in self.files.values_mut() {
            match value {
                Value::Array(items) => items.retain(|item| match item.as_object() {
                    Some(e) if gone(e) => {
                        note(e);
                        false
                    }
                    _ => true,
                }),
                Value::Object(e) if gone(e) => {
                    note(e);
                    *value = Value::Null;
                }
                _ => {}
            }
        }
        self.removed.len() - before
    }

    /// The names of the entries taken out so far.
    fn removed_names(&self) -> Vec<String> {
        self.removed.iter().filter_map(|r| r.split_once(' ').map(|(_, name)| name.to_string())).collect()
    }

    /// Drop the glossary's terms for these names, and for their fields and steps.
    fn forget_terms(&mut self, names: &[String]) {
        self.each(|e| {
            if !is(e, "glossary") {
                return;
            }
            if let Some(Value::Object(terms)) = e.get_mut("terms") {
                terms.retain(|key, _| !names.iter().any(|n| key == n || key.starts_with(&format!("{n}."))));
            }
        });
    }

    /// Drop the policy rules that guarded endpoints no controller serves any more.
    fn forget_endpoint_rules(&mut self) {
        let mut served: Vec<(String, String)> = Vec::new();
        self.each(|e| {
            if is(e, "controller") {
                let model = text(e, "model").to_string();
                for endpoint in e.get("endpoints").and_then(Value::as_array).into_iter().flatten() {
                    served.push((model.clone(), endpoint["name"].as_str().unwrap_or_default().to_string()));
                }
            }
        });
        self.each(|e| {
            if !is(e, "policy") {
                return;
            }
            let model = text(e, "model").to_string();
            if let Some(Value::Object(rules)) = e.get_mut("rules") {
                rules.retain(|op, _| check::OPERATIONS.contains(&op.as_str()) || served.iter().any(|(of, name)| *of == model && name == op));
            }
        });
    }

    /// Move the glossary's terms from one name to another, keeping their order.
    fn rename_terms(&mut self, change: &dyn Fn(&str) -> Option<String>) {
        self.each(|e| {
            if !is(e, "glossary") {
                return;
            }
            if let Some(Value::Object(terms)) = e.get_mut("terms") {
                *terms = std::mem::take(terms).into_iter().map(|(key, value)| (change(&key).unwrap_or(key), value)).collect();
            }
        });
    }

    /// A file named after an entry follows the entry's new name.
    fn rename_file(&mut self, from: &str, to: &str) {
        let suffix = format!("/{from}.json");
        let paths: Vec<String> = self.files.keys().filter(|p| p.ends_with(&suffix)).cloned().collect();
        for path in paths {
            let new = format!("{}/{to}.json", &path[..path.len() - suffix.len()]);
            if !self.files.contains_key(&new) {
                if let Some(value) = self.files.remove(&path) {
                    self.files.insert(new, value);
                }
            }
        }
    }

    /// Every entry, as it is now.
    fn entries(&self) -> Vec<Entry> {
        let mut entries: Vec<Entry> = Vec::new();
        for value in self.files.values() {
            match value {
                Value::Array(items) => entries.extend(items.iter().filter_map(Value::as_object).cloned()),
                Value::Object(entry) => entries.push(entry.clone()),
                _ => {}
            }
        }
        entries
    }

    /// Take out the icons set for what the entries no longer have, and say so.
    fn keep_icons(&mut self) {
        let entries = self.entries();
        let named = icons::Named::of_entries(entries.iter());
        let mut gone = Vec::new();
        self.each(|e| {
            if let (true, Some(Value::Object(icons))) = (is(e, "ui"), e.get_mut("icons")) {
                gone = icons::prune(icons, &named);
                if icons.is_empty() {
                    e.shift_remove("icons");
                }
            }
        });
        if !gone.is_empty() {
            let keys: Vec<String> = gone.iter().map(|k| format!("`{k}`")).collect();
            let (icon, go, they) = if gone.len() == 1 { ("icon", "goes", "it marks") } else { ("icons", "go", "they mark") };
            self.edit.notes.push(format!("The {icon} set for {} {go} too: {they} nothing now.", and_list(&keys)));
        }
    }

    /// Take what is no longer in the navigation from the sidebar's foot, and say so.
    fn keep_nav(&mut self) {
        let listed = crate::ui::NavNames::of_entries(&self.entries());
        let mut gone: Vec<String> = Vec::new();
        self.each(|e| {
            if !is(e, "ui") {
                return;
            }
            let Some(Value::Object(nav)) = e.get_mut("nav") else { return };
            let Some(Value::Array(bottom)) = nav.get_mut("bottom") else { return };
            let before = gone.len();
            bottom.retain(|key| {
                let named = key.as_str().is_some_and(|k| listed.check(k).is_ok());
                if !named {
                    gone.push(format!("`{}`", key.as_str().unwrap_or_default()));
                }
                named
            });
            if gone.len() > before && bottom.is_empty() {
                nav.shift_remove("bottom");
                if nav.is_empty() {
                    e.shift_remove("nav");
                }
            }
        });
        if !gone.is_empty() {
            let (go, it) = if gone.len() == 1 { ("goes", "it names") } else { ("go", "they name") };
            self.edit.notes.push(format!("{} {go} from the foot of the sidebar too: {it} nothing in the navigation now.", and_list(&gone)));
        }
    }

    /// The edit that turns the files on disk into these.
    fn finish(mut self, ctx: &Ctx, summary: String) -> Edit {
        self.keep_icons();
        self.keep_nav();
        for path in ctx.files.keys() {
            if !self.files.contains_key(path) {
                self.edit.delete.push(path.clone());
            }
        }
        for (path, value) in self.files {
            let empty = value.is_null() || value.as_array().is_some_and(Vec::is_empty);
            let original = ctx.files.get(&path).and_then(|content| serde_json::from_str::<Value>(content).ok());
            if empty {
                self.edit.delete.push(path);
            } else if original.as_ref() != Some(&value) {
                self.edit.files.push((path, pretty(&value)));
            }
        }
        self.edit.summary = summary;
        self.edit
    }
}

/// The API the pages are drawn from.
fn ui_api(ctx: &Ctx) -> Option<String> {
    let ui = ctx.source.ui.as_ref()?;
    ui.api.clone().or_else(|| ctx.source.app.as_ref().and_then(|a| a.apis.first().map(|api| api.version.clone())))
}

fn listed(removed: &[String]) -> String {
    match removed {
        [] => String::new(),
        [one] => one.clone(),
        [first, rest @ ..] => format!("{first}, with {}", rest.join(", ")),
    }
}

/// Take a model out, with everything that exists only for it: its policy,
/// events and their listeners, API entries, and the relations that list it.
/// Whatever else still refers to it is reported by the check.
pub fn remove_model(ctx: &Ctx, name: &str) -> Result<Edit, Failure> {
    if ctx.source.model(name).is_none() {
        return usage(format!("There is no model `{name}`."));
    }
    let events: Vec<&str> = ctx.source.events.iter().filter(|e| e.entity == name).map(|e| e.name.as_str()).collect();
    let mut docs = Docs::load(ctx)?;
    docs.remove(|e| is(e, "model") && text(e, "name") == name);
    docs.remove(|e| {
        (["policy", "event", "request", "resource", "controller", "form"].contains(&text(e, "kind")) && text(e, "model") == name)
            || (is(e, "listener") && events.contains(&text(e, "event")))
    });
    docs.each(|e| {
        if let (true, Some(Value::Array(fields))) = (is(e, "model"), e.get_mut("fields")) {
            fields.retain(|f| !(f["type"] == "has_many" && f["model"] == name));
        }
        if is(e, "page") {
            pages::remove_model(e, name);
        }
    });
    docs.remove(|e| is(e, "page") && (text(e, "resource") == name || (e.contains_key("name") && pages::is_empty(e))));
    let names = docs.removed_names();
    docs.forget_terms(&names);
    let summary = listed(&docs.removed);
    let mut edit = docs.finish(ctx, summary);
    edit.notes.extend(by_hand(ctx, name, None));
    // What still refers to the model, and is not taken with it, is named
    // with the way to take it out first, not left to the check's words.
    if let Err(Failure::Invalid { diags }) = checked(ctx, &edit) {
        let naming = still_naming(ctx, &diags, name);
        if !naming.is_empty() {
            return usage(format!(
                "`{name}` cannot be removed yet: these entries still refer to it.\n{}\n\
                 Remove or change them first (a relation's field goes from the resources, requests and pages with it), then run `highlevel remove model {name}` again. Nothing was changed.",
                naming.iter().map(|n| format!("  - {n}")).collect::<Vec<_>>().join("\n")
            ));
        }
    }
    Ok(edit)
}

/// What still names a model once it is taken out, each with the way to
/// take it out or change it: a relation of another model's, a notification
/// sent to it, a parameter or a step. Found by the check of the removal, as
/// the places that name a model there is not; what follows from those (a
/// `customer.name` in a resource) goes with them, and is not listed.
fn still_naming(ctx: &Ctx, diags: &[Diagnostic], name: &str) -> Vec<String> {
    let source = ctx.source;
    // The places that name it, by entry, in the order the check found them.
    let mut found: Vec<(&str, &str, Vec<String>)> = Vec::new();
    for d in diags.iter().filter(|d| d.message == format!("unknown model `{name}`") || d.message == format!("unknown type `{name}`")) {
        let (entry, place) = d.span.at.split_once(": ").unwrap_or((d.span.at.as_str(), ""));
        match found.iter_mut().find(|(e, f, _)| *e == entry && *f == d.span.file) {
            Some((_, _, places)) if places.iter().any(|p| p == place) => {}
            Some((_, _, places)) => places.push(place.to_string()),
            None => found.push((entry, d.span.file.as_str(), vec![place.to_string()])),
        }
    }
    let mut out = Vec::new();
    for (entry, file, mut places) in found {
        let file = if file.is_empty() { String::new() } else { format!(" in {file}") };
        // Each relation of another model's is a field to remove.
        if source.model(entry).is_some() {
            places.retain(|place| match place.strip_prefix("fields.") {
                Some(field) => {
                    out.push(format!("{entry}.{field}, a relation to it: `highlevel remove field {entry} {field}`"));
                    false
                }
                None => true,
            });
        }
        if places.is_empty() {
            continue;
        }
        if places == ["model"] && source.notifications.iter().any(|n| n.name == entry) {
            out.push(format!("the notification {entry}, sent to a {name}: send it to another model (`to`{file}), or `highlevel remove notification {entry}`"));
            continue;
        }
        let kind = if source.actions.iter().any(|a| a.name == entry) {
            Some("action")
        } else if source.jobs.iter().any(|j| j.name == entry) {
            Some("job")
        } else if source.pages.iter().any(|p| p.name.as_deref() == Some(entry)) {
            Some("page")
        } else {
            None
        };
        let or = kind.map(|kind| format!(", or `highlevel remove {kind} {entry}`")).unwrap_or_default();
        out.push(format!("{entry}, at {}{file}: change it there{or}", and_list(&places)));
    }
    out
}

/// Take a field out of its model and out of every request, resource,
/// filter and sort that names it.
pub fn remove_field(ctx: &Ctx, model: &str, field: &str) -> Result<Edit, Failure> {
    let Some(m) = ctx.source.model(model) else {
        return usage(format!("There is no model `{model}`."));
    };
    let Some(f) = m.field(field) else {
        return usage(format!("`{model}` has no field `{field}`."));
    };
    // The other side's list of these records goes when the last way back to it does.
    let orphaned = match (f.kind.as_str(), &f.model) {
        ("belongs_to", Some(target)) => {
            let others = m.fields.iter().any(|o| o.name != field && o.kind == "belongs_to" && o.model.as_ref() == Some(target));
            (!others).then(|| target.clone())
        }
        _ => None,
    };
    let source = ctx.source;
    let mut docs = Docs::load(ctx)?;
    docs.each(|e| {
        let own = text(e, "model") == model;
        match text(e, "kind") {
            "model" => {
                let this = text(e, "name") == model;
                let other = orphaned.as_deref() == Some(text(e, "name"));
                if let Some(Value::Array(fields)) = e.get_mut("fields") {
                    fields.retain(|f| {
                        !(this && f["name"] == field) && !(other && f["type"] == "has_many" && f["model"] == model)
                    });
                }
                if this {
                    drop_from_list(e, "searchable", &|f| f == field);
                    if e.get("searchable").and_then(Value::as_array).is_some_and(Vec::is_empty) {
                        e.shift_remove("searchable");
                    }
                }
            }
            "request" if own => drop_from_list(e, "fields", &|f| f == field),
            "controller" if own => {
                drop_from_list(e, "filters", &|f| f == field);
                drop_from_list(e, "sorts", &|f| f == field);
            }
            "resource" => {
                let of = text(e, "model").to_string();
                drop_from_list(e, "fields", &|path| match path.split_once('.') {
                    // `customer.name` goes with `name` of the model `customer` points to.
                    Some((head, rest)) => {
                        let target = source.model(&of).and_then(|m| m.field(head)).and_then(|f| f.model.as_deref());
                        (of == model && head == field) || (target == Some(model) && rest == field)
                    }
                    None => of == model && path == field,
                });
            }
            "action" => steps::forget_field_in_tests(e, model, field),
            "page" => pages::remove_field(source, e, model, field),
            "form" if own => pages::form_remove_field(e, field),
            _ => {}
        }
    });
    docs.remove(|e| is(e, "page") && e.contains_key("name") && pages::is_empty(e));
    docs.forget_terms(&[format!("{model}.{field}")]);
    let mut edit = docs.finish(ctx, format!("field {model}.{field}"));
    edit.notes.extend(by_hand(ctx, model, Some(field)));
    Ok(edit)
}

/// Take rules out of a model's policy, or the whole policy when none is named.
pub fn remove_policy(ctx: &Ctx, model: &str, operations: &[String]) -> Result<Edit, Failure> {
    let Some(policy) = ctx.source.policy_of(model) else {
        return usage(format!("`{model}` has no policy."));
    };
    let operations: Vec<&str> = operations.iter().flat_map(|o| o.split(',')).map(str::trim).filter(|o| !o.is_empty()).collect();
    if let Some(missing) = operations.iter().find(|op| !policy.rules.contains_key(**op)) {
        return usage(format!("{} has no rule for `{missing}`.", policy.name));
    }
    let name = policy.name.clone();
    let mut docs = Docs::load(ctx)?;
    if operations.is_empty() {
        docs.remove(|e| is(e, "policy") && text(e, "name") == name);
        docs.forget_terms(std::slice::from_ref(&name));
        return Ok(docs.finish(ctx, format!("policy {name}")));
    }
    docs.each(|e| {
        if let (true, Some(Value::Object(rules))) = (is(e, "policy") && text(e, "name") == name, e.get_mut("rules")) {
            rules.retain(|op, _| !operations.contains(&op.as_str()));
        }
    });
    Ok(docs.finish(ctx, format!("{} from {name}", operations.join(", "))))
}

/// Take a model out of an API: its controller, resource and requests.
pub fn remove_resource(ctx: &Ctx, model: &str, api: &str) -> Result<Edit, Failure> {
    let mut docs = Docs::load(ctx)?;
    let count = docs.remove(|e| {
        ["request", "resource", "controller"].contains(&text(e, "kind")) && text(e, "model") == model && text(e, "api") == api
    });
    if count == 0 {
        return usage(format!("`{model}` is not exposed in API {api}."));
    }
    if ui_api(ctx).as_deref() == Some(api) {
        docs.remove(|e| is(e, "page") && text(e, "resource") == model);
        docs.each(|e| {
            if is(e, "page") {
                pages::remove_controller(e, model);
            }
        });
        docs.remove(|e| is(e, "page") && e.contains_key("name") && pages::is_empty(e));
    }
    docs.forget_endpoint_rules();
    let names = docs.removed_names();
    docs.forget_terms(&names);
    let summary = listed(&docs.removed);
    Ok(docs.finish(ctx, summary))
}

/// Make a model searchable by these fields, or by more of them.
pub fn add_search(ctx: &Ctx, model: &str, fields: &[String], engine: Option<&str>) -> Result<Edit, Failure> {
    let Some(m) = ctx.source.model(model) else {
        return usage(format!("There is no model `{model}`."));
    };
    let Some(app) = &ctx.source.app else {
        return usage("The project has no app entry.");
    };
    if fields.is_empty() {
        return usage(format!("Name the fields a search looks in: `highlevel add search {model} name email`."));
    }
    let mut files = Vec::new();
    // The database engine needs nothing beside the app's own database.
    if engine.is_some() || !app.primitives.contains_key("search") {
        let engine = engine.unwrap_or("database");
        files.push(rewrite(ctx, &app.file, "app", None, |entry| {
            let primitives = entry.entry("primitives").or_insert_with(|| json!({}));
            if let Value::Object(primitives) = primitives {
                primitives.insert("search".to_string(), Value::from(engine));
                primitives.sort_keys();
            }
        })?);
    }
    files.push(rewrite(ctx, &m.file, "model", Some(model), |entry| {
        let list = entry.entry("searchable").or_insert_with(|| Value::Array(Vec::new()));
        if let Value::Array(list) = list {
            for field in fields {
                if !list.iter().any(|f| f.as_str() == Some(field)) {
                    list.push(Value::from(field.as_str()));
                }
            }
        }
    })?);
    Ok(Edit { files, summary: format!("search on {model}: {}", fields.join(", ")), ..Edit::default() })
}

/// Stop a model from being searched, or stop a search from looking in some fields.
pub fn remove_search(ctx: &Ctx, model: &str, fields: &[String]) -> Result<Edit, Failure> {
    let Some(m) = ctx.source.model(model) else {
        return usage(format!("There is no model `{model}`."));
    };
    if m.searchable.is_empty() {
        return usage(format!("`{model}` is not searchable."));
    }
    if let Some(missing) = fields.iter().find(|f| !m.searchable.contains(f)) {
        return usage(format!("A search of `{model}` does not look in `{missing}`."));
    }
    let file = rewrite(ctx, &m.file, "model", Some(model), |entry| {
        drop_from_list(entry, "searchable", &|f| fields.is_empty() || fields.iter().any(|g| g == f));
        if entry.get("searchable").and_then(Value::as_array).is_some_and(Vec::is_empty) {
            entry.shift_remove("searchable");
        }
    })?;
    let summary = if fields.is_empty() { format!("search on {model}") } else { format!("search on {model}: {}", fields.join(", ")) };
    Ok(Edit { files: vec![file], summary, ..Edit::default() })
}

/// Add an API version, or change how an existing one is signed in to.
pub fn add_api(ctx: &Ctx, version: &str, auth: Option<&str>, register: Option<bool>) -> Result<Edit, Failure> {
    let Some(app) = &ctx.source.app else {
        return usage("The project has no app entry.");
    };
    let exists = app.apis.iter().any(|a| a.version == version);
    let file = rewrite(ctx, &app.file, "app", None, |entry| {
        let apis = entry.entry("apis").or_insert_with(|| Value::Array(Vec::new()));
        if !apis.is_array() {
            *apis = Value::Array(Vec::new());
        }
        let Value::Array(apis) = apis else { return };
        if !exists {
            apis.push(json!({ "version": version, "auth": auth.unwrap_or("token") }));
        }
        let Some(Value::Object(api)) = apis.iter_mut().find(|a| a.get("version").and_then(Value::as_str) == Some(version)) else {
            return;
        };
        if let Some(auth) = auth {
            set(api, "auth", auth);
        }
        match register {
            Some(true) => drop(api.insert("register".to_string(), Value::Bool(true))),
            Some(false) => drop(api.shift_remove("register")),
            None => {}
        }
    })?;
    Ok(Edit { files: vec![file], summary: format!("API {version}"), ..Edit::default() })
}

/// Generate the app in one more language.
pub fn add_target(ctx: &Ctx, lang: &str) -> Result<Edit, Failure> {
    let Some(app) = &ctx.source.app else {
        return usage("The project has no app entry.");
    };
    if !crate::check::LANGUAGES.contains(&lang) {
        return usage(format!("`{lang}` is not a language Highlevel knows. Use php, go or rust."));
    }
    if app.targets.iter().any(|t| t == lang) {
        return usage(format!("{lang} is a target already: {}.", app.targets.join(", ")));
    }
    let file = rewrite(ctx, &app.file, "app", None, |entry| {
        let mut targets: Vec<Value> = entry.get("targets").and_then(Value::as_array).cloned().unwrap_or_else(|| vec![json!("php")]);
        targets.push(json!(lang));
        entry.insert("targets".into(), Value::Array(targets));
    })?;
    let root = &ctx.project.root;
    let notes = vec![match crate::doctor::detect(root) {
        // The code of each language is written into an app of that language.
        Some(kit) if kit.lang != lang => format!(
            "This folder holds {}, a {} app; the {lang} code goes into a {lang} app of its own. {}",
            kit.name,
            kit.lang,
            crate::create::make_from_copy(root, lang)
        ),
        _ => format!(
            "Generate it with `highlevel apply --lang {lang}`; `highlevel doctor --lang {lang}` says what the {lang} app needs around the code first."
        ),
    }];
    Ok(Edit { files: vec![file], summary: format!("the target {lang}"), notes, ..Edit::default() })
}

/// Stop generating the app in a language. Its code stays where it is.
pub fn remove_target(ctx: &Ctx, lang: &str) -> Result<Edit, Failure> {
    let Some(app) = &ctx.source.app else {
        return usage("The project has no app entry.");
    };
    if !app.targets.iter().any(|t| t == lang) {
        return usage(format!("{lang} is not a target of this app: {}.", app.targets.join(", ")));
    }
    if app.targets.len() == 1 {
        return usage(format!("{lang} is the app's only target. Add another first: `highlevel target add <lang>`."));
    }
    let file = rewrite(ctx, &app.file, "app", None, |entry| {
        if let Some(Value::Array(targets)) = entry.get_mut("targets") {
            targets.retain(|t| t.as_str() != Some(lang));
        }
    })?;
    Ok(Edit { files: vec![file], summary: format!("the target {lang}"), ..Edit::default() })
}

/// Take an API version out, with the controllers, resources and requests in it.
pub fn remove_api(ctx: &Ctx, version: &str) -> Result<Edit, Failure> {
    if !ctx.source.app.as_ref().is_some_and(|a| a.apis.iter().any(|v| v.version == version)) {
        return usage(format!("There is no API version `{version}`."));
    }
    let drawn_from = ui_api(ctx).as_deref() == Some(version);
    let mut docs = Docs::load(ctx)?;
    docs.remove(|e| ["request", "resource", "controller"].contains(&text(e, "kind")) && text(e, "api") == version);
    if drawn_from {
        // The models' pages, and what custom pages send to their controllers, go with the API they are drawn from.
        let models: Vec<String> = ctx.source.controllers.iter().filter(|c| c.api == version).map(|c| c.entity.clone()).collect();
        docs.remove(|e| is(e, "page") && !text(e, "resource").is_empty());
        docs.each(|e| {
            if is(e, "page") {
                for model in &models {
                    pages::remove_controller(e, model);
                }
            }
        });
        docs.remove(|e| is(e, "page") && e.contains_key("name") && pages::is_empty(e));
    }
    docs.forget_endpoint_rules();
    let names = docs.removed_names();
    docs.forget_terms(&names);
    docs.each(|e| {
        if is(e, "app") {
            if let Some(Value::Array(apis)) = e.get_mut("apis") {
                apis.retain(|a| a.get("version").and_then(Value::as_str) != Some(version));
            }
        }
        // The pages are drawn from the first API left.
        if is(e, "ui") && text(e, "api") == version {
            e.shift_remove("api");
        }
    });
    let mut summary = format!("API {version}");
    if !docs.removed.is_empty() {
        summary.push_str(&format!(", with {}", docs.removed.join(", ")));
    }
    Ok(docs.finish(ctx, summary))
}

/// Take a native function out. A body that was written by hand is kept.
pub fn remove_native(ctx: &Ctx, name: &str) -> Result<Edit, Failure> {
    if ctx.source.service(name).is_none() {
        return usage(format!("There is no native function `{name}`."));
    }
    let mut docs = Docs::load(ctx)?;
    docs.remove(|e| is(e, "service") && text(e, "name") == name);
    docs.forget_terms(&[name.to_string()]);
    let mut kept = Vec::new();
    for lang in check::LANGUAGES {
        let path = Project::body_path(name, lang);
        match ctx.project.body_state(name, lang) {
            crate::project::BodyState::Stub => docs.edit.delete.push(path),
            crate::project::BodyState::Written => kept.push(path),
            crate::project::BodyState::Missing => {}
        }
    }
    let mut summary = format!("native function {name}");
    if !kept.is_empty() {
        summary.push_str(&format!(". Its hand-written body was kept: {}", kept.join(", ")));
    }
    Ok(docs.finish(ctx, summary))
}

/// Take a job out, with what exists only to run it: its command, the
/// listeners that start it and its schedules.
pub fn remove_job(ctx: &Ctx, name: &str) -> Result<Edit, Failure> {
    if ctx.source.job(name).is_none() {
        return usage(format!("There is no job `{name}`."));
    }
    // An event that only this job listened to has no reason to stay.
    let lonely: Vec<&str> = ctx
        .source
        .events
        .iter()
        .filter(|ev| {
            let mut listeners = ctx.source.listeners.iter().filter(|l| l.event == ev.name).peekable();
            listeners.peek().is_some() && listeners.all(|l| l.job == name)
        })
        .map(|ev| ev.name.as_str())
        .collect();
    let mut docs = Docs::load(ctx)?;
    docs.remove(|e| is(e, "job") && text(e, "name") == name);
    docs.remove(|e| {
        (["command", "listener", "schedule"].contains(&text(e, "kind")) && text(e, "job") == name)
            || (is(e, "event") && lonely.contains(&text(e, "name")))
    });
    let mut names = docs.removed_names();
    names.push(name.to_string());
    docs.forget_terms(&names);
    let summary = listed(&docs.removed);
    Ok(docs.finish(ctx, summary))
}

/// Take an action out. A step or an endpoint that still calls it is reported by the check.
pub fn remove_action(ctx: &Ctx, name: &str) -> Result<Edit, Failure> {
    if ctx.source.action(name).is_none() {
        return usage(format!("There is no action `{name}`."));
    }
    let mut docs = Docs::load(ctx)?;
    docs.remove(|e| is(e, "action") && text(e, "name") == name);
    docs.forget_terms(&[name.to_string()]);
    Ok(docs.finish(ctx, format!("action {name}")))
}

/// Take a notification out. A step that still sends it is reported by the check.
pub fn remove_notification(ctx: &Ctx, name: &str) -> Result<Edit, Failure> {
    if ctx.source.notification(name).is_none() {
        return usage(format!("There is no notification `{name}`."));
    }
    let mut docs = Docs::load(ctx)?;
    docs.remove(|e| is(e, "notification") && text(e, "name") == name);
    docs.forget_terms(&[name.to_string()]);
    Ok(docs.finish(ctx, format!("notification {name}")))
}

/// Stop serving an endpoint, and drop the policy rule that existed only for it.
pub fn remove_endpoint(ctx: &Ctx, model: &str, name: &str, api: &str) -> Result<Edit, Failure> {
    let serves = |c: &&source::Entry<crate::app::ControllerInfo>| c.entity == model && c.endpoints.iter().any(|e| e.name == name);
    let Some(controller) = ctx.source.controllers.iter().filter(|c| c.api == api).find(serves) else {
        return usage(format!("`{model}` has no endpoint `{name}` in API {api}."));
    };
    let controller = controller.name.clone();
    let pages_api = ui_api(ctx).as_deref() == Some(api);
    let mut docs = Docs::load(ctx)?;
    docs.each(|e| {
        if is(e, "controller") && text(e, "name") == controller && text(e, "api") == api {
            if let Some(Value::Array(endpoints)) = e.get_mut("endpoints") {
                endpoints.retain(|endpoint| endpoint["name"] != name);
                if endpoints.is_empty() {
                    e.shift_remove("endpoints");
                }
            }
        }
        if is(e, "page") && pages_api {
            pages::remove_endpoint(e, model, name);
        }
    });
    docs.remove(|e| is(e, "page") && e.contains_key("name") && pages::is_empty(e));
    // Another API version may serve an endpoint of the same name under the same rule; then the rule stays.
    docs.forget_endpoint_rules();
    Ok(docs.finish(ctx, format!("endpoint {name} from {controller}")))
}

/// Stop a job from starting when something happens to a model.
pub fn remove_hook(ctx: &Ctx, model: &str, on: &str, job: &str) -> Result<Edit, Failure> {
    let event = ctx.source.events.iter().find(|e| e.entity == model && e.on == on);
    let listener = event.and_then(|ev| ctx.source.listeners.iter().find(|l| l.event == ev.name && l.job == job));
    let (Some(event), Some(listener)) = (event, listener) else {
        return usage(format!("`{job}` is not started when a `{model}` is {on}."));
    };
    let alone = !ctx.source.listeners.iter().any(|l| l.event == event.name && l.name != listener.name);
    let mut docs = Docs::load(ctx)?;
    docs.remove(|e| is(e, "listener") && text(e, "name") == listener.name);
    if alone {
        docs.remove(|e| is(e, "event") && text(e, "name") == event.name);
    }
    let names = docs.removed_names();
    docs.forget_terms(&names);
    let summary = listed(&docs.removed);
    Ok(docs.finish(ctx, summary))
}

/// Take a job off the schedule. With several schedules, say which cadence.
pub fn remove_schedule(ctx: &Ctx, job: &str, cadence: Option<&str>) -> Result<Edit, Failure> {
    let matching: Vec<&str> = ctx
        .source
        .schedules
        .iter()
        .filter(|s| s.job == job && cadence.is_none_or(|c| s.when == c))
        .map(|s| s.when.as_str())
        .collect();
    match (matching.len(), cadence) {
        (0, Some(c)) => return usage(format!("`{job}` has no schedule `{c}`.")),
        (0, None) => return usage(format!("`{job}` is not scheduled.")),
        (n, None) if n > 1 => {
            return usage(format!(
                "`{job}` has {n} schedules: {}. Say which: `highlevel remove schedule {job} \"{}\"`.",
                matching.join("; "),
                matching[0]
            ))
        }
        _ => {}
    }
    let mut docs = Docs::load(ctx)?;
    docs.remove(|e| is(e, "schedule") && text(e, "job") == job && cadence.is_none_or(|c| text(e, "when") == c));
    let summary = listed(&docs.removed);
    Ok(docs.finish(ctx, summary))
}

pub struct TestArgs<'a> {
    pub action: &'a str,
    pub name: &'a str,
    pub given: Option<&'a str>,
    pub who: Option<&'a str>,
    pub records: Option<&'a str>,
    pub pretend: Option<&'a str>,
    pub now: Option<&'a str>,
    pub returns: Option<&'a str>,
    pub fails: Option<&'a str>,
    pub status: Option<u16>,
    /// The records as they are left.
    pub leaves: Option<&'a str>,
    pub tells: &'a [String],
    pub starts: &'a [String],
    /// The requests it sends, in order, each a JSON object: `none` for none.
    pub sends: &'a [String],
}

/// Add a test to an action: what it is given, and what is expected of it.
/// A test of the same name is replaced where it stands.
pub fn add_test(ctx: &Ctx, args: &TestArgs) -> Result<Edit, Failure> {
    let Some(action) = ctx.source.action(args.action) else {
        return usage(format!("There is no action `{}`. Tests are written for actions.", args.action));
    };
    if args.name.trim().is_empty() {
        return usage("Name the test: what it shows, in a few words.");
    }
    let object = |text: Option<&str>, flag: &str| -> Result<Option<Value>, Failure> {
        let Some(text) = text else { return Ok(None) };
        match serde_json::from_str::<Value>(text) {
            Ok(value) if value.is_object() => Ok(Some(value)),
            Ok(_) => usage(format!("{flag} is a JSON object.")),
            Err(e) => usage(format!("{flag} is not JSON: {e}")),
        }
    };
    let names = |list: &[String]| -> Option<Value> {
        match list {
            [] => None,
            [only] if only == "none" => Some(json!([])),
            list => Some(json!(list)),
        }
    };
    let mut test = Map::new();
    test.insert("name".into(), json!(args.name.trim()));
    if let Some(given) = object(args.given, "--given")? {
        test.insert("given".into(), given);
    }
    if let Some(who) = args.who {
        test.insert("as".into(), json!(who));
    }
    if let Some(records) = object(args.records, "--records")? {
        test.insert("records".into(), records);
    }
    if let Some(pretend) = object(args.pretend, "--pretend")? {
        test.insert("pretend".into(), pretend);
    }
    if let Some(now) = args.now {
        test.insert("now".into(), json!(now));
    }
    let mut expect = Map::new();
    if let Some(returns) = args.returns {
        expect.insert("returns".into(), serde_json::from_str(returns).unwrap_or_else(|_| json!(returns)));
    }
    if let Some(fails) = args.fails {
        expect.insert("fails".into(), json!(fails));
    }
    if let Some(status) = args.status {
        expect.insert("status".into(), json!(status));
    }
    if let Some(leaves) = object(args.leaves, "--leaves")? {
        expect.insert("records".into(), leaves);
    }
    if let Some(tells) = names(args.tells) {
        expect.insert("tells".into(), tells);
    }
    if let Some(starts) = names(args.starts) {
        expect.insert("starts".into(), starts);
    }
    match args.sends {
        [] => {}
        [only] if only == "none" => {
            expect.insert("sends".into(), json!([]));
        }
        list => {
            let mut sends = Vec::new();
            for (n, text) in list.iter().enumerate() {
                let value = match serde_json::from_str::<Value>(text) {
                    Ok(value) if value.is_object() => value,
                    Ok(_) => return usage(format!("--sends {} is a JSON object: {{\"method\": \"POST\", \"url\": \"https://…\"}}.", n + 1)),
                    Err(e) => return usage(format!("--sends {} is not JSON: {e}", n + 1)),
                };
                if let Err(e) = serde_json::from_value::<crate::app::Sent>(value.clone()) {
                    return usage(format!("--sends {} is not a request: {e}. It has a `method` and a `url`, and may have `headers` and a `body`.", n + 1));
                }
                sends.push(value);
            }
            expect.insert("sends".into(), Value::Array(sends));
        }
    }
    if !expect.is_empty() {
        test.insert("expect".into(), Value::Object(expect));
    }
    let name = args.name.trim().to_string();
    let replaced = action.tests.iter().any(|t| t.name == name);
    let file = rewrite(ctx, &action.file, "action", Some(args.action), |entry| {
        if !entry.get("tests").is_some_and(Value::is_array) {
            entry.insert("tests".into(), json!([]));
        }
        if let Some(Value::Array(tests)) = entry.get_mut("tests") {
            match tests.iter_mut().find(|t| t.get("name").and_then(Value::as_str) == Some(name.as_str())) {
                Some(old) => *old = Value::Object(test),
                None => tests.push(Value::Object(test)),
            }
        }
    })?;
    let summary = format!("test “{name}” of {}{}", args.action, if replaced { " (it replaces the one of that name)" } else { "" });
    Ok(Edit { files: vec![file], summary, ..Edit::default() })
}

pub fn remove_test(ctx: &Ctx, action: &str, name: &str) -> Result<Edit, Failure> {
    let Some(found) = ctx.source.action(action) else {
        return usage(format!("There is no action `{action}`."));
    };
    if !found.tests.iter().any(|t| t.name == name) {
        let have: Vec<&str> = found.tests.iter().map(|t| t.name.as_str()).collect();
        return usage(format!("{action} has no test “{name}”. {}", if have.is_empty() { "It has no tests.".to_string() } else { format!("It has: {}.", have.join("; ")) }));
    }
    let file = rewrite(ctx, &found.file, "action", Some(action), |entry| {
        if let Some(Value::Array(tests)) = entry.get_mut("tests") {
            tests.retain(|t| t.get("name").and_then(Value::as_str) != Some(name));
        }
        if entry.get("tests").and_then(Value::as_array).is_some_and(Vec::is_empty) {
            entry.remove("tests");
        }
    })?;
    Ok(Edit { files: vec![file], summary: format!("test “{name}” of {action}"), ..Edit::default() })
}

pub fn remove_term(ctx: &Ctx, term: &str) -> Result<Edit, Failure> {
    if !ctx.source.glossary.iter().any(|g| g.terms.contains_key(term)) {
        return usage(format!("The glossary has no term `{term}`."));
    }
    let mut docs = Docs::load(ctx)?;
    docs.each(|e| {
        if let (true, Some(Value::Object(terms))) = (is(e, "glossary"), e.get_mut("terms")) {
            terms.remove(term);
        }
    });
    docs.remove(|e| is(e, "glossary") && e.get("terms").and_then(Value::as_object).is_some_and(Map::is_empty));
    Ok(docs.finish(ctx, format!("term {term}")))
}

/// Give a field another definition, keeping its name and its data.
pub fn change_field(ctx: &Ctx, model: &str, arg: &str) -> Result<Edit, Failure> {
    let Some(m) = ctx.source.model(model) else {
        return usage(format!("There is no model `{model}`."));
    };
    let mut new = field(arg).map_err(Failure::Usage)?;
    let name = new["name"].as_str().unwrap_or_default().to_string();
    let Some(old) = m.field(&name) else {
        return usage(format!("`{model}` has no field `{name}`. Add it with `highlevel add field {model} {arg}`."));
    };
    if let (Some(was), Some(map)) = (&old.was, new.as_object_mut()) {
        map.shift_insert(1, "was".to_string(), Value::from(was.as_str()));
    }
    // The values it keeps, when it is an enum still.
    let values: Vec<String> = if new["type"] == "enum" { new["values"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect() } else { Vec::new() };
    // So do the renames of the values it keeps, for their rows.
    let renamed: Map<String, Value> = old.values_was.iter().filter(|(value, _)| values.contains(value)).map(|(value, was)| (value.clone(), Value::from(was.as_str()))).collect();
    if let (false, Some(map)) = (renamed.is_empty(), new.as_object_mut()) {
        if !map.contains_key("values_was") {
            let at = map.keys().position(|k| k == "values").map_or(map.len(), |i| i + 1);
            map.shift_insert(at, "values_was".to_string(), Value::Object(renamed));
        }
    }
    let file = rewrite(ctx, &m.file, "model", Some(model), |entry| {
        if let Some(Value::Array(fields)) = entry.get_mut("fields") {
            if let Some(slot) = fields.iter_mut().find(|f| f["name"] == name.as_str()) {
                *slot = new;
            }
        }
    })?;
    let mut edit = Edit { files: vec![file], summary: format!("field {model}.{name}"), ..Edit::default() };
    // The icons of values it no longer has go with them.
    if let Some(ui) = &ctx.source.ui {
        let gone: Vec<String> = ui
            .icons
            .keys()
            .filter(|key| matches!(Slot::parse(key), Ok(Slot::Value(m, f, v)) if m == model && f == name && !values.contains(&v)))
            .cloned()
            .collect();
        if !gone.is_empty() {
            let ui_file = rewrite(ctx, &ui.file, "ui", None, |entry| {
                if let Some(Value::Object(icons)) = entry.get_mut("icons") {
                    icons.retain(|key, _| !gone.contains(key));
                    if icons.is_empty() {
                        entry.shift_remove("icons");
                    }
                }
            })?;
            edit.files.push(ui_file);
            let keys: Vec<String> = gone.iter().map(|k| format!("`{k}`")).collect();
            let (icon, go, they) = if gone.len() == 1 { ("icon", "goes", "it marks") } else { ("icons", "go", "they mark") };
            edit.notes.push(format!("The {icon} set for {} {go} too: {they} a value {model}.{name} no longer has.", and_list(&keys)));
        }
    }
    Ok(edit)
}

/// Record the name an entry was last applied with, so that its data is
/// renamed with it: none when it was never applied, or has that name again.
fn remember(e: &mut Entry, was: Option<&str>) {
    match was {
        Some(old) => {
            e.shift_insert(e.keys().position(|k| k == "name").map_or(0, |i| i + 1), "was".to_string(), Value::from(old));
            // `shift_insert` on a key that is already there only updates the value.
            set(e, "was", old);
        }
        None => {
            e.shift_remove("was");
        }
    }
}

fn valid_name(new: &str, capital: bool, what: &str) -> Result<(), Failure> {
    let ok = !new.is_empty()
        && new.chars().all(|c| c.is_ascii_alphanumeric() || (!capital && c == '_'))
        && new.chars().next().is_some_and(|c| if capital { c.is_ascii_uppercase() } else { c.is_ascii_lowercase() });
    if ok {
        Ok(())
    } else if capital {
        usage(format!("`{new}` is not a {what} name. Start it with a capital letter: `OrderItem`."))
    } else {
        usage(format!("`{new}` is not a {what} name. Write it in lower case with underscores: `unit_price`."))
    }
}

/// Rename a model, and everything named after it or pointing to it. Its
/// table is renamed with its rows.
pub fn rename_model(ctx: &Ctx, old: &str, new: &str) -> Result<Edit, Failure> {
    if ctx.source.model(old).is_none() {
        return usage(format!("There is no model `{old}`."));
    }
    valid_name(new, true, "model")?;
    if ctx.source.model(new).is_some() || new == "User" {
        return usage(format!("There is already a model `{new}`."));
    }
    // The name it was last applied with: an earlier rename's while that is
    // still to be applied, else this one. A `was` left from a rename that
    // was applied names a table that is gone.
    let state = ctx.project.state().ok();
    let has_table = |name: &str| state.as_ref().is_some_and(|s| s.schema.tables.contains_key(&table_name(name)));
    let applied_as = ctx.source.model(old).and_then(|m| m.was.clone()).filter(|w| has_table(w)).unwrap_or_else(|| old.to_string());
    let applied = has_table(&applied_as);
    let was = (applied && applied_as != new).then_some(applied_as.as_str());
    // Entries named after the model, in the way `add` names them, follow it.
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    let mut follow = |current: &str, was: String, now: String| {
        if current == was {
            names.insert(was, now);
        }
    };
    for p in ctx.source.policies.iter().filter(|p| p.model == old) {
        follow(&p.name, format!("{old}Policy"), format!("{new}Policy"));
    }
    for e in ctx.source.events.iter().filter(|e| e.entity == old) {
        follow(&e.name, format!("{old}{}", studly(&e.on)), format!("{new}{}", studly(&e.on)));
    }
    for r in ctx.source.requests.iter().filter(|r| r.entity == old) {
        let verb = if r.operation == "create" { "Store" } else { "Update" };
        follow(&r.name, format!("{verb}{old}Request"), format!("{verb}{new}Request"));
    }
    for r in ctx.source.resources.iter().filter(|r| r.entity == old) {
        follow(&r.name, format!("{old}Resource"), format!("{new}Resource"));
    }
    for c in ctx.source.controllers.iter().filter(|c| c.entity == old) {
        follow(&c.name, format!("{old}Controller"), format!("{new}Controller"));
    }
    for l in &ctx.source.listeners {
        if let Some(event) = names.get(&l.event).cloned() {
            if l.name == format!("{}On{}", l.job, l.event) {
                names.insert(l.name.clone(), format!("{}On{event}", l.job));
            }
        }
    }
    names.insert(old.to_string(), new.to_string());
    let renamed = |name: &str| names.get(name).cloned();

    let renamer = steps::Rename { model: Some((old, new)), ..steps::Rename::default() };
    let mut docs = Docs::load(ctx)?;
    docs.each(|e| {
        let kind = text(e, "kind").to_string();
        // What the steps and texts say of the model, read while it still has its old name.
        renamer.entry(ctx.source, e);
        if kind == "model" && text(e, "name") == old {
            set(e, "name", new);
            remember(e, was);
        } else if let Some(now) = (!["model", "service", "job", "action", "notification", "page"].contains(&kind.as_str())).then(|| renamed(text(e, "name"))).flatten() {
            set(e, "name", &now);
        }
        for key in ["model", "event", "resource"] {
            if let Some(now) = (kind != "model").then(|| renamed(text(e, key))).flatten() {
                set(e, key, &now);
            }
        }
        if let Some(Value::Object(requests)) = e.get_mut("requests") {
            for request in requests.values_mut() {
                if let Some(now) = request.as_str().and_then(&renamed) {
                    *request = Value::from(now);
                }
            }
        }
        // Relations that point to the model, and parameters of its type.
        for key in ["fields", "params"] {
            let which = if key == "fields" { "model" } else { "type" };
            if let Some(Value::Array(items)) = e.get_mut(key) {
                for item in items.iter_mut().filter_map(Value::as_object_mut) {
                    if text(item, which) == old {
                        set(item, which, new);
                    }
                }
            }
        }
        if let Some(Value::Object(returns)) = e.get_mut("returns") {
            if text(returns, "type") == old {
                set(returns, "type", new);
            }
        }
        if kind == "page" {
            pages::rename_model(e, old, new);
        }
        // The icons of the model, its endpoints and its values.
        if let (true, Some(Value::Object(icons))) = (kind == "ui", e.get_mut("icons")) {
            icons::rename_keys(icons, &|slot| match slot {
                Slot::Model(m) if m == old => Some(Slot::Model(new.into())),
                Slot::Endpoint(m, e) if m == old => Some(Slot::Endpoint(new.into(), e.clone())),
                Slot::Value(m, f, v) if m == old => Some(Slot::Value(new.into(), f.clone(), v.clone())),
                _ => None,
            });
        }
        if kind == "ui" {
            rename_at_foot(e, old, new);
        }
    });
    docs.rename_terms(&|key| {
        let (head, rest) = key.split_once('.').map_or((key, None), |(h, r)| (h, Some(r)));
        renamed(head).map(|now| rest.map_or(now.clone(), |r| format!("{now}.{r}")))
    });
    for (was, now) in &names {
        docs.rename_file(was, now);
    }
    for view in crate::pages::VIEWS {
        docs.rename_file(&format!("{old}.{view}"), &format!("{new}.{view}"));
    }
    let others = names.len() - 1;
    let mut summary = format!("model {old} to {new}");
    if others > 0 {
        summary.push_str(&format!(", and {others} {} named after it", if others == 1 { "entry" } else { "entries" }));
    }
    let mut edit = docs.finish(ctx, summary);
    edit.notes.extend(by_hand(ctx, old, None));
    Ok(edit)
}

/// Rename a field, wherever it is named. Its column is renamed with its values.
pub fn rename_field(ctx: &Ctx, model: &str, old: &str, new: &str) -> Result<Edit, Failure> {
    let Some(m) = ctx.source.model(model) else {
        return usage(format!("There is no model `{model}`."));
    };
    let Some(f) = m.field(old) else {
        return usage(format!("`{model}` has no field `{old}`."));
    };
    valid_name(new, false, "field")?;
    if m.field(new).is_some() {
        return usage(format!("`{model}` already has a field `{new}`."));
    }
    // The names it and its model were last applied with: an earlier
    // rename's while that is still to be applied, else these. A `was` left
    // from a rename that was applied names a table or column that is gone.
    let state = ctx.project.state().ok();
    let columns: Vec<String> = state
        .as_ref()
        .and_then(|s| {
            let table = m.was.as_deref().map(table_name).filter(|t| s.schema.tables.contains_key(t)).unwrap_or_else(|| table_name(model));
            s.schema.tables.get(&table).map(|t| t.columns.iter().map(|c| c.name.clone()).collect())
        })
        .unwrap_or_default();
    let column = |name: &str| match f.kind.as_str() {
        "has_many" => None,
        "belongs_to" => Some(format!("{name}_id")),
        _ => Some(name.to_string()),
    };
    let has_column = |name: &str| column(name).is_some_and(|c| columns.contains(&c));
    let applied_as = f.was.clone().filter(|w| has_column(w)).unwrap_or_else(|| old.to_string());
    let applied = has_column(&applied_as);
    let was = (applied && applied_as != new).then_some(applied_as.as_str());
    let source = ctx.source;
    let renamer = steps::Rename { field: Some((model, old, new)), ..steps::Rename::default() };
    let mut docs = Docs::load(ctx)?;
    docs.each(|e| {
        let own = text(e, "model") == model;
        let exact = |f: &str| (f == old).then(|| new.to_string());
        match text(e, "kind") {
            "model" if text(e, "name") == model => {
                if let Some(Value::Array(fields)) = e.get_mut("fields") {
                    for field in fields.iter_mut().filter_map(Value::as_object_mut) {
                        if text(field, "name") == old {
                            set(field, "name", new);
                            remember(field, was);
                        }
                    }
                }
                rename_in_list(e, "searchable", &exact);
            }
            "request" if own => rename_in_list(e, "fields", &exact),
            "controller" if own => {
                rename_in_list(e, "filters", &exact);
                rename_in_list(e, "sorts", &exact);
            }
            "policy" if own => {
                if let Some(Value::Object(rules)) = e.get_mut("rules") {
                    for who in rules.values_mut().filter_map(Value::as_array_mut).flatten() {
                        if who.as_str() == Some(&format!("owner:{old}")) {
                            *who = Value::from(format!("owner:{new}"));
                        }
                    }
                }
            }
            "resource" => {
                let of = text(e, "model").to_string();
                rename_in_list(e, "fields", &|path| match path.split_once('.') {
                    Some((head, rest)) if of == model && head == old => Some(format!("{new}.{rest}")),
                    Some((head, rest)) => {
                        let target = source.model(&of).and_then(|m| m.field(head)).and_then(|f| f.model.as_deref());
                        (target == Some(model) && rest == old).then(|| format!("{head}.{new}"))
                    }
                    None => (of == model).then(|| exact(path)).flatten(),
                });
            }
            "job" | "action" | "notification" => renamer.entry(source, e),
            "page" => pages::rename_field(source, e, model, old, new),
            "form" if own => pages::form_rename_field(e, old, new),
            // The icons of its values.
            "ui" => {
                if let Some(Value::Object(icons)) = e.get_mut("icons") {
                    icons::rename_keys(icons, &|slot| match slot {
                        Slot::Value(m, f, v) if m == model && f == old => Some(Slot::Value(m.clone(), new.into(), v.clone())),
                        _ => None,
                    });
                }
            }
            _ => {}
        }
    });
    let key = format!("{model}.{old}");
    docs.rename_terms(&|term| (term == key).then(|| format!("{model}.{new}")));
    let mut edit = docs.finish(ctx, format!("field {model}.{old} to {new}"));
    edit.notes.extend(by_hand(ctx, model, Some(old)));
    Ok(edit)
}

/// Rename a job, with its command, its listeners and its schedules.
pub fn rename_job(ctx: &Ctx, old: &str, new: &str) -> Result<Edit, Failure> {
    if ctx.source.job(old).is_none() {
        return usage(format!("There is no job `{old}`."));
    }
    valid_name(new, true, "job")?;
    if ctx.source.job(new).is_some() {
        return usage(format!("There is already a job `{new}`."));
    }
    let signature = |job: &str| format!("job:{}", snake(job).replace('_', "-"));
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for c in ctx.source.commands.iter().filter(|c| c.job == old && c.name == format!("Run{old}")) {
        names.insert(c.name.clone(), format!("Run{new}"));
    }
    for l in ctx.source.listeners.iter().filter(|l| l.job == old && l.name == format!("{old}On{}", l.event)) {
        names.insert(l.name.clone(), format!("{new}On{}", l.event));
    }
    names.insert(old.to_string(), new.to_string());
    let renamed = |name: &str| names.get(name).cloned();

    let renamer = steps::Rename { job: Some((old, new)), ..steps::Rename::default() };
    let mut docs = Docs::load(ctx)?;
    docs.each(|e| {
        let kind = text(e, "kind").to_string();
        // A step that dispatches the job names it too.
        renamer.entry(ctx.source, e);
        if kind == "job" && text(e, "name") == old {
            set(e, "name", new);
        } else if ["command", "listener", "schedule"].contains(&kind.as_str()) && text(e, "job") == old {
            set(e, "job", new);
            if let Some(now) = renamed(text(e, "name")) {
                set(e, "name", &now);
            }
            if text(e, "signature") == signature(old) {
                set(e, "signature", &signature(new));
            }
        }
    });
    docs.rename_terms(&|key| {
        let (head, rest) = key.split_once('.').map_or((key, None), |(h, r)| (h, Some(r)));
        renamed(head).map(|now| rest.map_or(now.clone(), |r| format!("{now}.{r}")))
    });
    for (was, now) in &names {
        docs.rename_file(was, now);
    }
    Ok(docs.finish(ctx, format!("job {old} to {new}")))
}

/// Rename a native function: its entry, every step that calls it, and its bodies.
pub fn rename_native(ctx: &Ctx, old: &str, new: &str) -> Result<Edit, Failure> {
    if ctx.source.service(old).is_none() {
        return usage(format!("There is no native function `{old}`."));
    }
    valid_name(new, false, "function")?;
    if ctx.source.service(new).is_some() {
        return usage(format!("There is already a native function `{new}`."));
    }
    let renamer = steps::Rename { function: Some((old, new)), ..steps::Rename::default() };
    let mut docs = Docs::load(ctx)?;
    docs.each(|e| {
        if is(e, "service") && text(e, "name") == old {
            set(e, "name", new);
        }
        renamer.entry(ctx.source, e);
    });
    docs.rename_terms(&|key| (key == old).then(|| new.to_string()));
    docs.rename_file(old, new);
    // A stub is written again under the new name; a written body moves.
    let mut moved = Vec::new();
    for lang in check::LANGUAGES {
        let (from, to) = (Project::body_path(old, lang), Project::body_path(new, lang));
        match ctx.project.body_state(old, lang) {
            crate::project::BodyState::Stub => docs.edit.delete.push(from),
            crate::project::BodyState::Written => {
                if let Some(content) = ctx.project.read(&from) {
                    docs.edit.other.push((to.clone(), content));
                    docs.edit.delete.push(from);
                    moved.push(to);
                }
            }
            crate::project::BodyState::Missing => {}
        }
    }
    let mut summary = format!("native function {old} to {new}");
    if !moved.is_empty() {
        summary.push_str(&format!(". Its body moved to {}", moved.join(", ")));
    }
    Ok(docs.finish(ctx, summary))
}

/// Rename an action: its entry, every step that calls it and every endpoint that serves it.
pub fn rename_action(ctx: &Ctx, old: &str, new: &str) -> Result<Edit, Failure> {
    if ctx.source.action(old).is_none() {
        return usage(format!("There is no action `{old}`."));
    }
    valid_name(new, true, "action")?;
    if ctx.source.action(new).is_some() {
        return usage(format!("There is already an action `{new}`."));
    }
    let renamer = steps::Rename { function: Some((old, new)), ..steps::Rename::default() };
    let mut docs = Docs::load(ctx)?;
    docs.each(|e| {
        if is(e, "action") && text(e, "name") == old {
            set(e, "name", new);
        }
        renamer.entry(ctx.source, e);
        for endpoint in e.get_mut("endpoints").and_then(Value::as_array_mut).into_iter().flatten() {
            if endpoint["action"] == old {
                endpoint["action"] = Value::from(new);
            }
        }
    });
    docs.rename_terms(&|key| {
        let (head, rest) = key.split_once('.').map_or((key, None), |(h, r)| (h, Some(r)));
        (head == old).then(|| rest.map_or(new.to_string(), |r| format!("{new}.{r}")))
    });
    docs.rename_file(old, new);
    Ok(docs.finish(ctx, format!("action {old} to {new}")))
}

/// Rename a notification, and every step that sends it.
pub fn rename_notification(ctx: &Ctx, old: &str, new: &str) -> Result<Edit, Failure> {
    if ctx.source.notification(old).is_none() {
        return usage(format!("There is no notification `{old}`."));
    }
    valid_name(new, true, "notification")?;
    if ctx.source.notification(new).is_some() {
        return usage(format!("There is already a notification `{new}`."));
    }
    let renamer = steps::Rename { notification: Some((old, new)), ..steps::Rename::default() };
    let mut docs = Docs::load(ctx)?;
    docs.each(|e| {
        if is(e, "notification") && text(e, "name") == old {
            set(e, "name", new);
        }
        renamer.entry(ctx.source, e);
        // Its icon in the bell.
        if let (true, Some(Value::Object(icons))) = (is(e, "ui"), e.get_mut("icons")) {
            icons::rename_keys(icons, &|slot| matches!(slot, Slot::Notification(n) if n == old).then(|| Slot::Notification(new.into())));
        }
    });
    docs.rename_terms(&|key| (key == old).then(|| new.to_string()));
    docs.rename_file(old, new);
    Ok(docs.finish(ctx, format!("notification {old} to {new}")))
}

/// A refusal for a name there is none of, with the nearest one there is.
fn unknown<'a>(refusal: String, name: &str, options: impl Iterator<Item = &'a str>) -> Failure {
    match check::suggest(name, options) {
        Some(near) => Failure::Usage(format!("{refusal} {}", capitalised(&near))),
        None => Failure::Usage(refusal),
    }
}

fn model_of<'a>(ctx: &'a Ctx, model: &str) -> Result<&'a source::Entry<source::ModelDecl>, Failure> {
    ctx.source.model(model).ok_or_else(|| unknown(format!("There is no model `{model}`."), model, ctx.source.models.iter().map(|m| m.name.as_str())))
}

/// Rename an endpoint of a model's own, in every API that serves it: its
/// policy rule, the pages that run it and its icon follow.
pub fn rename_endpoint(ctx: &Ctx, model: &str, old: &str, new: &str) -> Result<Edit, Failure> {
    model_of(ctx, model)?;
    let served: Vec<&str> = ctx.source.controllers.iter().filter(|c| c.entity == model).flat_map(|c| c.endpoints.iter().map(|e| e.name.as_str())).collect();
    if !served.contains(&old) {
        return Err(unknown(format!("`{model}` has no endpoint `{old}`."), old, served.iter().copied()));
    }
    let lower = new.chars().next().is_some_and(|c| c.is_ascii_lowercase()) && new.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !lower {
        return usage(format!("`{new}` is not an endpoint name. Write it in lower case with underscores: `mark_shipped`."));
    }
    if check::OPERATIONS.contains(&new) {
        return usage(format!("`{new}` is one of the usual operations. Give the endpoint another name."));
    }
    if served.contains(&new) {
        return usage(format!("`{model}` already has an endpoint `{new}`."));
    }
    // Clients called it at its old address when it was applied.
    let applied = ctx.project.app().is_ok_and(|app| app.routes.iter().any(|r| r.entity == model && r.operation == old));
    let mut docs = Docs::load(ctx)?;
    docs.each(|e| match text(e, "kind") {
        "controller" if text(e, "model") == model => {
            for endpoint in e.get_mut("endpoints").and_then(Value::as_array_mut).into_iter().flatten() {
                if endpoint["name"] == old {
                    endpoint["name"] = Value::from(new);
                }
            }
        }
        // Its rule, in its place among the others.
        "policy" if text(e, "model") == model => {
            if let Some(Value::Object(rules)) = e.get_mut("rules") {
                *rules = std::mem::take(rules).into_iter().map(|(op, who)| (if op == old { new.to_string() } else { op }, who)).collect();
            }
        }
        "page" => pages::rename_endpoint(e, model, old, new),
        "ui" => {
            if let Some(Value::Object(icons)) = e.get_mut("icons") {
                icons::rename_keys(icons, &|slot| match slot {
                    Slot::Endpoint(m, e) if m == model && e == old => Some(Slot::Endpoint(m.clone(), new.into())),
                    _ => None,
                });
            }
        }
        _ => {}
    });
    let mut edit = docs.finish(ctx, format!("endpoint {model}.{old} to {new}"));
    if applied {
        edit.notes.push(format!("An endpoint's address is part of the API: `{old}` moves to `{new}`, so `apply` asks for `--allow-breaking`."));
    }
    Ok(edit)
}

/// A field as last applied, under the names it had then: its values.
fn applied_values(ctx: &Ctx, m: &source::ModelDecl, f: &source::FieldDecl) -> Option<Vec<String>> {
    let app = ctx.project.app().ok()?;
    let tables = [Some(table_name(&m.name)), m.was.as_deref().map(table_name)];
    let entity = tables.iter().flatten().find_map(|t| app.entities.iter().find(|e| &e.table == t))?;
    let columns = [f.column(), f.was.clone()];
    let field = columns.iter().flatten().find_map(|c| entity.fields.iter().find(|a| a.column.as_ref() == Some(c)))?;
    Some(field.values.clone())
}

/// Hand-written code that names a value of an enum in quotes, and the field.
fn by_hand_value(ctx: &Ctx, model: &str, field: &str, value: &str) -> Vec<String> {
    let names = |code: &str| (code.contains(&format!("'{value}'")) || code.contains(&format!("\"{value}\""))) && mentions(code, field, true);
    let dir = ctx.project.dir().join("native");
    let mut files: Vec<String> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| std::fs::read_to_string(e.path()).is_ok_and(|code| names(&code)))
                .map(|e| format!("{DIR}/native/{}", e.file_name().to_string_lossy()))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    let mut notes: Vec<String> = files.into_iter().map(|file| format!("{file} is written by hand and names `{value}`; change it there yourself.")).collect();
    let ejected = ctx.project.manifest().map(|m| m.ejected.into_keys().collect::<Vec<_>>()).unwrap_or_default();
    for path in ejected {
        if ctx.project.read(&path).is_some_and(|code| names(&code) && mentions(&code, model, false)) {
            notes.push(format!("{path} is ejected and names `{value}`: Highlevel no longer writes it, so this change does not reach it; change it there yourself."));
        }
    }
    notes
}

/// Rename a value of an enum, wherever it is named. The rows that hold it
/// take the new name at the next apply.
pub fn rename_value(ctx: &Ctx, model: &str, field: &str, old: &str, new: &str) -> Result<Edit, Failure> {
    let m = model_of(ctx, model)?;
    let Some(f) = m.field(field) else {
        return Err(unknown(format!("`{model}` has no field `{field}`."), field, m.fields.iter().map(|f| f.name.as_str())));
    };
    if f.kind != "enum" {
        return usage(format!("`{model}.{field}` is not an enum: only an enum's values are renamed."));
    }
    if !f.values.iter().any(|v| v == old) {
        return Err(unknown(format!("`{model}.{field}` has no value `{old}`."), old, f.values.iter().map(String::as_str)));
    }
    if new.is_empty() || new.trim() != new || new.starts_with('$') {
        return usage(format!("`{new}` cannot be a value: write it without spaces around it, and not starting with `$`."));
    }
    if f.values.iter().any(|v| v == new) {
        return usage(format!("`{model}.{field}` already has a value `{new}`."));
    }
    // The value the rows hold, as last applied: an earlier rename's, else this one.
    let applied = applied_values(ctx, m, f).unwrap_or_default();
    let pending = f.values_was.get(old).filter(|was| applied.contains(was));
    let was = pending.cloned().or_else(|| applied.contains(&old.to_string()).then(|| old.to_string())).filter(|was| was != new);
    // Rows still to be given another value's new name hold this one.
    if let Some((other, _)) = f.values_was.iter().find(|(other, was)| *was == new && *other != old && applied.contains(was)) {
        return usage(format!(
            "The rows hold `{new}` until the next apply makes them `{other}`. Apply first, then rename `{old}` to `{new}`."
        ));
    }
    let source = ctx.source;
    let renamer = steps::Rename { value: Some((model, field, old, new)), ..steps::Rename::default() };
    let mut docs = Docs::load(ctx)?;
    docs.each(|e| match text(e, "kind") {
        "model" if text(e, "name") == model => {
            for item in e.get_mut("fields").and_then(Value::as_array_mut).into_iter().flatten().filter_map(Value::as_object_mut) {
                if text(item, "name") != field {
                    continue;
                }
                if let Some(values) = item.get_mut("values") {
                    steps::literal(values, old, new);
                }
                if let Some(default) = item.get_mut("default") {
                    steps::literal(default, old, new);
                }
                // What the rows hold, by the value's new name.
                let mut map = item.shift_remove("values_was").and_then(|v| v.as_object().cloned()).unwrap_or_default();
                map.shift_remove(old);
                if let Some(was) = &was {
                    map.insert(new.to_string(), Value::from(was.as_str()));
                }
                if !map.is_empty() {
                    let at = item.keys().position(|k| k == "values").map_or(item.len(), |i| i + 1);
                    item.shift_insert(at, "values_was".to_string(), Value::Object(map));
                }
            }
        }
        "job" | "action" | "notification" => renamer.entry(source, e),
        "page" => pages::rename_value(source, e, model, field, old, new),
        "form" if text(e, "model") == model => pages::form_rename_value(e, field, old, new),
        "ui" => {
            if let Some(Value::Object(icons)) = e.get_mut("icons") {
                icons::rename_keys(icons, &|slot| match slot {
                    Slot::Value(m, f, v) if m == model && f == field && v == old => Some(Slot::Value(m.clone(), f.clone(), new.into())),
                    _ => None,
                });
            }
        }
        _ => {}
    });
    let mut edit = docs.finish(ctx, format!("value {model}.{field} {old} to {new}"));
    if let Some(was) = &was {
        let api = if ctx.source.controllers.iter().any(|c| c.entity == model) { " A value is part of the API, so `apply` asks for `--allow-breaking`." } else { "" };
        edit.notes.push(format!("The rows that hold `{was}` hold `{new}` after the next apply.{api}"));
    }
    edit.notes.extend(by_hand_value(ctx, model, field, old));
    Ok(edit)
}

/// Rename a domain: every entry in it, its folder of entries and its icon.
/// The PHP classes move to its new namespace at the next apply.
pub fn rename_domain(ctx: &Ctx, old: &str, new: &str) -> Result<Edit, Failure> {
    let mut docs = Docs::load(ctx)?;
    let mut domains: Vec<String> = Vec::new();
    docs.each(|e| {
        let d = text(e, "domain");
        if !d.is_empty() && !domains.iter().any(|x| x == d) {
            domains.push(d.to_string());
        }
    });
    if !domains.iter().any(|d| d == old) {
        return Err(unknown(format!("There is no domain `{old}`."), old, domains.iter().map(String::as_str)));
    }
    if !(new.chars().next().is_some_and(|c| c.is_ascii_uppercase()) && new.chars().all(|c| c.is_ascii_alphanumeric())) {
        return usage(format!("`{new}` is not a domain name. A domain is one capitalised word: `Sales`, `CustomerCare`."));
    }
    if domains.iter().any(|d| d == new) {
        return usage(format!("There is already a domain `{new}`."));
    }
    docs.each(|e| {
        if text(e, "domain") == old {
            set(e, "domain", new);
        }
        if let (true, Some(Value::Object(icons))) = (is(e, "ui"), e.get_mut("icons")) {
            icons::rename_keys(icons, &|slot| matches!(slot, Slot::Domain(d) if d == old).then(|| Slot::Domain(new.into())));
        }
        if is(e, "ui") {
            rename_at_foot(e, &format!("domain:{old}"), &format!("domain:{new}"));
        }
    });
    // Its folder of entries follows it.
    let (from, to) = (format!("{DIR}/domains/{}/", snake(old)), format!("{DIR}/domains/{}/", snake(new)));
    let moved: Vec<String> = docs.files.keys().filter(|p| p.starts_with(&from)).cloned().collect();
    for path in moved {
        let now = format!("{to}{}", &path[from.len()..]);
        if !docs.files.contains_key(&now) {
            if let Some(value) = docs.files.remove(&path) {
                docs.files.insert(now, value);
            }
        }
    }
    let mut edit = docs.finish(ctx, format!("domain {old} to {new}"));
    // Code written by hand that names its PHP namespace.
    let namespace = format!("App\\Domains\\{old}\\");
    let dir = ctx.project.dir().join("native");
    let mut files: Vec<String> = std::fs::read_dir(&dir)
        .map(|entries| entries.flatten().filter(|e| std::fs::read_to_string(e.path()).is_ok_and(|code| code.contains(&namespace))).map(|e| format!("{DIR}/native/{}", e.file_name().to_string_lossy())).collect())
        .unwrap_or_default();
    files.sort();
    let shown = namespace.trim_end_matches('\\');
    edit.notes.extend(files.into_iter().map(|file| format!("{file} is written by hand and names `{shown}`; change it there yourself.")));
    Ok(edit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hand_written_code_is_searched_for_whole_names() {
        let code = "use App\\Models\\Order;\nreturn fn (Order $order) => $order->number . $order['note'];";
        assert!(mentions(code, "Order", false));
        assert!(!mentions(code, "Ord", false));
        assert!(!mentions("OrderItem::all(); $reorder = 1;", "Order", false));
        assert!(mentions(code, "number", true));
        assert!(mentions(code, "note", true));
        // A word that is not reached for as a field is not one.
        assert!(!mentions("$number = 3; // the note", "number", true));
        assert!(!mentions("$number = 3; // the note", "note", true));
    }

    #[test]
    fn fields_from_the_command_line() {
        assert_eq!(field("total:money").unwrap(), json!({"name": "total", "type": "money"}));
        assert_eq!(field("sku:text:unique").unwrap(), json!({"name": "sku", "type": "text", "unique": true}));
        assert_eq!(
            field("qty:integer:min(1)=1").unwrap(),
            json!({"name": "qty", "type": "integer", "min": 1, "default": 1})
        );
        assert_eq!(field("note:text?").unwrap(), json!({"name": "note", "type": "text", "optional": true}));
        assert_eq!(
            field("status:enum(draft,paid)=draft").unwrap(),
            json!({"name": "status", "type": "enum", "values": ["draft", "paid"], "default": "draft"})
        );
        assert_eq!(field("customer:Customer").unwrap(), json!({"name": "customer", "type": "belongs_to", "model": "Customer"}));
        assert_eq!(field("items:OrderItem[]").unwrap(), json!({"name": "items", "type": "has_many", "model": "OrderItem"}));
        assert_eq!(field("labels:tags(urgent,later)?").unwrap(), json!({"name": "labels", "type": "tags", "values": ["urgent", "later"], "optional": true}));
        assert_eq!(
            field("receipt:file?:accept(pdf,.png):max(2048)").unwrap(),
            json!({"name": "receipt", "type": "file", "optional": true, "accept": ["pdf", "png"], "max": 2048})
        );
        assert!(field("total").is_err());
        assert!(field("total:money:big").is_err());
    }

    #[test]
    fn steps_from_the_command_line() {
        assert_eq!(step("send_receipt(order)").unwrap(), json!({"call": "send_receipt", "args": ["$order"]}));
        assert_eq!(
            step("count = prune_drafts(7)").unwrap(),
            json!({"call": "prune_drafts", "args": [7], "as": "count"})
        );
        assert_eq!(
            step("log.info('Done', order.number) when found").unwrap(),
            json!({"call": "log.info", "args": ["Done", "$order.number"], "when": "$found"})
        );
        assert_eq!(step("str.uuid()").unwrap(), json!({"call": "str.uuid"}));
        assert_eq!(step("log.info('Done, at last')").unwrap(), json!({"call": "log.info", "args": ["Done, at last"]}));
        assert_eq!(step("log.info('$5')").unwrap(), json!({"call": "log.info", "args": ["$$5"]}));
        assert!(step("send_receipt").is_err());
        assert!(step("send_receipt(order) sometimes").is_err());
    }
}
