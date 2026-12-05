//! Operations: the one way the source is changed.
//!
//! The CLI's `add` commands call these today; the console and the agent
//! interface will call the same functions. Each one writes the JSON entries
//! for what was asked, checks the whole app with them in place, and saves
//! only if the result is valid. Several are scaffolders, in the way of
//! `artisan make:model -mcr`: `add resource` writes a request, a resource
//! and a controller, each of which can then be edited on its own.

use crate::check;
use crate::diag::Diagnostic;
use crate::names::{snake, studly};
use crate::project::{Project, DIR};
use crate::source::{self, Files, Source};
use serde_json::{json, Map, Value};

/// A proposed change: the files to write, whole.
pub struct Edit {
    pub files: Vec<(String, String)>,
    pub summary: String,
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

fn usage<T>(msg: impl Into<String>) -> Result<T, Failure> {
    Err(Failure::Usage(msg.into()))
}

fn pretty(value: &Value) -> String {
    source::pretty(value)
}

/// Check the app as it would be after the edit, then write the files.
pub fn commit(ctx: &Ctx, edit: &Edit) -> Result<(), Failure> {
    let mut files = ctx.files.clone();
    for (path, content) in &edit.files {
        files.insert(path.clone(), content.clone());
    }
    let (source, mut diags) = source::load(&files);
    if diags.is_empty() {
        diags = check::check(&source);
    }
    if !diags.is_empty() {
        return Err(Failure::Invalid { diags });
    }
    for (path, content) in &edit.files {
        ctx.project.write(path, content).map_err(Failure::Usage)?;
    }
    // A new native function reserves its name in every language straight away.
    let app = crate::app::from_source(&source).map_err(Failure::Usage)?;
    ctx.project.ensure_stubs(&app).map_err(Failure::Usage)?;
    Ok(())
}

/// A new entry in a file of its own.
fn create(ctx: &Ctx, path: String, entry: Value) -> Result<(String, String), Failure> {
    if ctx.files.contains_key(&path) {
        return usage(format!("{path} already exists."));
    }
    Ok((path, pretty(&entry)))
}

/// Change one entry where it is written, leaving the rest of its file alone.
fn rewrite(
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
        } else {
            return Err(format!("`{rule}` is not a field rule. Rules: unique, min(n), max(n)."));
        }
    }
    if let Some(default) = default {
        out.insert("default".into(), scalar_value(default));
    }
    Ok(Value::Object(out))
}

/// `name:type` from the command line as a parameter entry.
fn param(arg: &str) -> Result<Value, Failure> {
    match arg.split_once(':') {
        Some((name, ty)) if !name.trim().is_empty() && !ty.trim().is_empty() => Ok(type_entry(Some(name.trim()), ty.trim())),
        _ => usage(format!("`{arg}` is not a parameter. Write it as name:type, for example `order:Order`.")),
    }
}

fn type_entry(name: Option<&str>, ty: &str) -> Value {
    let (ty, optional) = match ty.strip_suffix('?') {
        Some(inner) => (inner, true),
        None => (ty, false),
    };
    let mut out = Map::new();
    if let Some(name) = name {
        out.insert("name".into(), Value::from(name));
    }
    out.insert("type".into(), Value::from(ty));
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

/// A call written on the command line, as a step entry:
/// `send_receipt(order)`, `count = prune_drafts(7)`, `log.info("Done") when found`.
/// A bare word is a reference; a number, `true`, `false` or quoted text is a value.
pub fn step(text: &str) -> Result<Value, String> {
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
    Ok(Edit { files: vec![file], summary: format!("model {name}") })
}

pub fn add_field(ctx: &Ctx, model: &str, arg: &str) -> Result<Edit, Failure> {
    let Some(m) = ctx.source.model(model) else {
        return usage(format!("There is no model `{model}`. Create it with `highlevel add model {model}`."));
    };
    let new = field(arg).map_err(Failure::Usage)?;
    let name = new["name"].as_str().unwrap_or_default().to_string();
    let file = rewrite(ctx, &m.file, "model", Some(model), |entry| {
        match entry.entry("fields").or_insert_with(|| Value::Array(Vec::new())) {
            Value::Array(fields) => fields.push(new),
            other => *other = Value::Array(vec![new]),
        }
    })?;
    Ok(Edit { files: vec![file], summary: format!("field {model}.{name}") })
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
        let who: Vec<Value> = who.split(',').map(|w| Value::from(w.trim())).collect();
        for op in ops.split(',').map(str::trim).filter(|o| !o.is_empty()) {
            parsed.push((op.to_string(), Value::Array(who.clone())));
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
    Ok(Edit { files: vec![file], summary })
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
    Ok(Edit { files: vec![file], summary: format!("native function {}", args.name) })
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
    Ok(Edit { files, summary })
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
    Ok(Edit { files, summary: format!("event {event} and listener {name}") })
}

pub struct ScheduleArgs<'a> {
    pub cadence: &'a str,
    pub job: &'a str,
    pub sync: bool,
    pub timezone: Option<&'a str>,
}

pub fn add_schedule(ctx: &Ctx, args: &ScheduleArgs) -> Result<Edit, Failure> {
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
    })
}

pub struct ResourceArgs<'a> {
    pub model: &'a str,
    pub api: &'a str,
    pub fields: &'a [String],
    pub only: &'a [String],
    pub filter: &'a [String],
    pub sort: &'a [String],
}

/// Expose a model through the API: its requests, its resource and its controller.
pub fn add_resource(ctx: &Ctx, args: &ResourceArgs) -> Result<Edit, Failure> {
    let Some(m) = ctx.source.model(args.model) else {
        return usage(format!("There is no model `{}`.", args.model));
    };
    let Some(app) = &ctx.source.app else {
        return usage("The project has no app entry.");
    };
    let (model, api, domain) = (args.model, args.api, m.domain.as_deref());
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
    // By default a response holds the id and every stored field.
    let exposed: Vec<String> = if args.fields.is_empty() {
        let mut out = vec!["id".to_string()];
        for f in &m.fields {
            match f.kind.as_str() {
                "has_many" => {}
                "belongs_to" => out.push(format!("{}.id", f.name)),
                _ => out.push(f.name.clone()),
            }
        }
        out
    } else {
        args.fields.to_vec()
    };
    let writable: Vec<&str> = m.fields.iter().filter(|f| f.kind != "has_many").map(|f| f.name.as_str()).collect();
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
    Ok(Edit { files, summary: format!("{controller}, {resource} and their requests in api {api}") })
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
    Ok(Edit { files: vec![file], summary: format!("glossary term {term}") })
}

#[cfg(test)]
mod tests {
    use super::*;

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
