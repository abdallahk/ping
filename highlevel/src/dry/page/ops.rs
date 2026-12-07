//! What a table does beyond reading, as `Blocks.php` does it: something
//! done to its rows (`act`), its rows as a file (`export`), and records made
//! from the rows of a file (`import`). Each is played against the page's
//! pretend database, as the page's own check lets the user in, and gives
//! the answer the app would give and the records it would keep.

use super::super::steps::{Run, Why};
use super::super::values::{at_places, day_text, parse_date, php_format, V};
use super::super::world::id_of;
use super::super::{field_rule, invalid, param_rule, validate, Kind, Rule};
use super::{may, open, person, reach, s, strings, Opened, PageScenario, Reader};
use crate::app::AppManifest;
use serde_json::{json, Map, Value};

/// A file sent with a request: what it is called, and what it holds.
#[derive(Debug, Clone)]
pub struct Upload {
    pub name: String,
    pub content: Vec<u8>,
}

/// The most rows a file may hold, besides the first, which names the columns.
pub const IMPORT_ROWS: usize = 10_000;

/// What the app answers when the database refuses a write.
const REFUSED: &str = "The database would not allow it.";

/// One of a table's operations, `act`, `export` or `import`, played as the
/// scenario's user asks it of the scenario's block. `sent` is the body of an
/// `act` or an `import`, or the query of an `export`.
///
/// Gives `{status, body, type, file, records, pretended, scenario}`: the
/// body is JSON, or the text of a CSV file; `type` and `file` are the kind
/// and the name of a file sent back.
pub fn table_op(app: &AppManifest, scenario: &PageScenario, op: &str, sent: &Value, upload: Option<&Upload>) -> Result<Value, String> {
    let block = scenario.block.clone().ok_or("say which table: the block's id")?;
    let Opened { page, now, range, mut run, user, record, opens, .. } = open(app, scenario)?;
    let b = page.block(&block).ok_or_else(|| format!("the page {} has no block `{block}`", page.name))?;
    let model = s(b, "model").to_string();
    let served = match op {
        "act" => crate::gen::pages::acts(b),
        "export" => crate::gen::pages::exports(b),
        "import" => crate::gen::pages::imports(b),
        other => return Err(format!("`{other}` is not something a table does: act, export or import")),
    };
    let users: Vec<Value> = run.world.rows(super::USER).iter().map(|u| json!({ "id": id_of(u), "name": person(u) })).collect();
    let mut file: Option<(String, String)> = None;
    let (status, body) = if user.is_none() {
        (401, json!({ "message": "Unauthenticated." }))
    } else if !opens {
        (403, json!({ "message": "This action is unauthorized." }))
    } else if !served {
        (404, json!({ "message": "" }))
    } else {
        let reader = Reader { app, page, now, range, user: user.clone(), record: record.clone() };
        let base = reader.base(&mut run, b, &model, false).map_err(|e| format!("the table {block} cannot be read: {e}"))?;
        let sent = sent.as_object().cloned().unwrap_or_default();
        match op {
            "act" => act(&reader, &mut run, b, &model, &base, &sent),
            "export" => match export(&reader, &mut run, b, &model, &base, &sent) {
                Ok((body, kind, name)) => {
                    file = Some((kind, name));
                    (200, body)
                }
                Err(answer) => answer,
            },
            _ => import(&reader, &mut run, b, &model, &sent, upload),
        }
    };
    run.drain();
    let (kind, name) = file.unzip();
    Ok(json!({
        "status": status,
        "body": body,
        "type": kind,
        "file": name,
        "records": run.world.to_json(),
        "pretended": run.pretended,
        "scenario": { "users": users },
    }))
}

// ------------------------------------------------------------------ act

/// What is done to each record chosen.
enum Todo<'a> {
    /// A column changed in place: the field, and its new value.
    Set(String, Value),
    Delete,
    /// An endpoint's action, with the input its rules passed.
    Run(&'a crate::app::ActionInfo, Map<String, Value>),
}

/// `Blocks::act`: the rows given by key, or every one that matches what the
/// table is asked, each done where the policy lets the user do it to that
/// record. A refusal of one stops none of the rest.
fn act(reader: &Reader, run: &mut Run, b: &Value, model: &str, base: &[u64], sent: &Map<String, Value>) -> (u16, Value) {
    let app = reader.app;
    let mut errors = Map::new();
    let mut wrong = |key: &str, message: String| errors.insert(key.to_string(), json!([message]));
    match sent.get("action") {
        None | Some(Value::Null) => {
            wrong("action", "The action field is required.".into());
        }
        Some(Value::String(text)) if text.trim().is_empty() => {
            wrong("action", "The action field is required.".into());
        }
        Some(Value::String(_)) => {}
        Some(_) => {
            wrong("action", "The action field must be a string.".into());
        }
    }
    let ids = list_rule(sent, "ids", 1000, &mut errors);
    if sent.get("all").is_some_and(|v| !boolean(v)) {
        errors.insert("all".into(), json!(["The all field must be true or false."]));
    }
    if sent.get("query").is_some_and(|q| !matches!(q, Value::Array(_) | Value::Object(_))) {
        errors.insert("query".into(), json!(["The query field must be an array."]));
    }
    if !errors.is_empty() {
        return invalid(errors);
    }
    let action = sent["action"].as_str().unwrap_or_default();

    // A column changed in place, an endpoint's action, or a delete.
    let edits: Vec<&Value> = b["columns"].as_array().into_iter().flatten().filter(|c| c["editable"] == json!(true)).collect();
    let endpoints = crate::pages::controller_of(app, model).map(|c| c.endpoints.clone()).unwrap_or_default();
    let (ability, todo) = if let Some(c) = action.strip_prefix("set:").and_then(|field| edits.iter().find(|c| s(c, "field") == field)) {
        let rule = if s(c, "kind") == "boolean" { Rule::new("value", "boolean", true, Kind::Boolean) } else { Rule::new("value", "enum", true, Kind::OneOf(strings(c.get("values")))) };
        match validate(run, &[rule], sent) {
            Ok(passed) => ("update".to_string(), Todo::Set(s(c, "field").to_string(), passed.get("value").cloned().unwrap_or(Value::Null))),
            Err(errors) => return invalid(errors),
        }
    } else {
        let found = b["actions"].as_array().into_iter().flatten().find(|a| s(a, "key") == action && matches!(s(a, "kind"), "delete" | "endpoint"));
        match found.map(|a| s(a, "kind")) {
            Some("delete") => ("delete".to_string(), Todo::Delete),
            Some("endpoint") => {
                // The policy calls it by the endpoint's name.
                let ability = action.to_string();
                let Some(action) = endpoints.iter().find(|e| e.name == action).and_then(|e| app.action(&e.action)) else { return not_found() };
                // The rest of the action's parameters are its input, each checked under `input.`.
                let params = action.params.iter().skip(1);
                let rules: Vec<Rule> = params
                    .clone()
                    .map(|p| {
                        let mut rule = param_rule(run, p);
                        rule.name = format!("input.{}", p.name);
                        rule
                    })
                    .collect();
                let given = sent.get("input").and_then(Value::as_object);
                let flat: Map<String, Value> = given.into_iter().flatten().map(|(k, v)| (format!("input.{k}"), v.clone())).collect();
                let passed = match validate(run, &rules, &flat) {
                    Ok(passed) => passed,
                    Err(errors) => return invalid(errors),
                };
                let input: Map<String, Value> = passed.into_iter().filter_map(|(k, v)| Some((k.strip_prefix("input.")?.to_string(), v))).collect();
                (ability, Todo::Run(action, input))
            }
            _ => return not_found(),
        }
    };

    // The records: the ones that match what the table is asked, or the ones given by key.
    let mut chosen: Vec<u64> = if sent.get("all").is_some_and(truthy) {
        let given = sent.get("query").and_then(Value::as_object).cloned().unwrap_or_default();
        narrowed(reader, run, b, model, base, &given)
    } else {
        base.iter().copied().filter(|id| ids.contains(id)).collect()
    };
    chosen.sort_unstable();

    let (mut done, mut skipped) = (0, 0);
    let mut reasons: Vec<String> = Vec::new();
    let at = format!("block {}", s(b, "id"));
    for id in chosen {
        let Some(row) = run.world.get(model, id).cloned() else { continue };
        if !may(app, model, &ability, reader.user.as_ref(), Some(&row)) {
            skipped += 1;
            continue;
        }
        let result = match &todo {
            Todo::Set(field, value) => run.update(model, id, vec![(field.clone(), value.clone())], &at).map(|_| ()),
            Todo::Delete => run.delete(model, id, &at),
            Todo::Run(action, input) => {
                let mut args = vec![V::Rec(model.to_string(), id)];
                for param in action.params.iter().skip(1) {
                    args.push(run.typed(&param.kind, param.list, input.get(&param.name).unwrap_or(&Value::Null)));
                }
                run.frame("action", &action.name, &action.steps, &action.params, args, action.transaction, "").map(|_| ())
            }
        };
        match result {
            Ok(()) => done += 1,
            Err(failure) if failure.why == Why::Refused => reasons.push(failure.message),
            Err(_) => reasons.push(REFUSED.to_string()),
        }
    }
    let failed = reasons.len();
    let mut unique: Vec<String> = Vec::new();
    for reason in reasons {
        if !unique.contains(&reason) {
            unique.push(reason);
        }
    }
    unique.truncate(3);
    (200, json!({ "done": done, "skipped": skipped, "failed": failed, "reasons": unique }))
}

fn not_found() -> (u16, Value) {
    (404, json!({ "message": "" }))
}

/// A list of keys, as `['array', 'max:n']` and `.* => required` check one;
/// the keys it holds, where it holds them.
fn list_rule(sent: &Map<String, Value>, key: &str, most: usize, errors: &mut Map<String, Value>) -> Vec<u64> {
    match sent.get(key) {
        None => Vec::new(),
        Some(Value::Array(items)) => {
            if items.len() > most {
                errors.insert(key.into(), json!([format!("The {key} field must not have more than {most} items.")]));
            }
            for (n, item) in items.iter().enumerate() {
                if item.is_null() || item.as_str().is_some_and(|t| t.trim().is_empty()) {
                    errors.insert(format!("{key}.{n}"), json!([format!("The {key}.{n} field is required.")]));
                }
            }
            items.iter().filter_map(|item| item.as_u64().or_else(|| item.as_str()?.trim().parse().ok())).collect()
        }
        Some(Value::Object(map)) => map.values().filter_map(|item| item.as_u64().or_else(|| item.as_str()?.trim().parse().ok())).collect(),
        Some(_) => {
            errors.insert(key.into(), json!([format!("The {key} field must be an array.")]));
            Vec::new()
        }
    }
}

/// What Laravel's `boolean` rule takes.
fn boolean(value: &Value) -> bool {
    match value {
        Value::Bool(_) => true,
        Value::Number(n) => matches!(n.as_f64(), Some(x) if x == 0.0 || x == 1.0),
        Value::String(text) => matches!(text.as_str(), "0" | "1"),
        _ => false,
    }
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(text) => !matches!(text.as_str(), "" | "0"),
        _ => false,
    }
}

/// The records of a table that match what it is asked: its search, its
/// filters and its view, as `Blocks::narrow` has them.
fn narrowed(reader: &Reader, run: &mut Run, b: &Value, model: &str, base: &[u64], given: &Map<String, Value>) -> Vec<u64> {
    let term = given.get("search").and_then(Value::as_str).map(str::trim).unwrap_or_default().to_string();
    let filters = given.get("filter").and_then(Value::as_object).cloned().unwrap_or_default();
    let view = given.get("view").and_then(Value::as_str).and_then(|v| b["views"].as_array().into_iter().flatten().find(|x| s(x, "key") == v));
    let in_view: Option<Vec<u64>> = view.and_then(|v| {
        let w = v.get("where")?;
        Some(reader.matching(run, model, w, &format!("view {} of block {}", s(v, "key"), s(b, "id"))).unwrap_or_default())
    });
    base.iter()
        .copied()
        .filter(|id| reader.searched(run, b, model, *id, &term) && reader.filtered(run, b, model, *id, &filters, None) && in_view.as_ref().is_none_or(|list| list.contains(id)))
        .collect()
}

// --------------------------------------------------------------- export

/// `Blocks::export`: the rows that match what the table is asked, or the
/// ones given by key, in its order, with the columns asked for or all of
/// them. A CSV's text is given; a workbook only by its kind and name.
fn export(reader: &Reader, run: &mut Run, b: &Value, model: &str, base: &[u64], sent: &Map<String, Value>) -> Result<(Value, String, String), (u16, Value)> {
    let app = reader.app;
    if !may(app, model, "list", reader.user.as_ref(), None) {
        return Err((403, json!({ "message": "This action is unauthorized." })));
    }
    let exports: Vec<&Value> = b["export"].as_array().into_iter().flatten().collect();
    let keys: Vec<&str> = exports.iter().map(|e| s(e, "key")).collect();
    let mut errors = Map::new();
    let format = sent.get("format").and_then(Value::as_str).filter(|f| !f.trim().is_empty());
    match format {
        None => {
            errors.insert("format".into(), json!(["The format field is required."]));
        }
        Some(f) if !matches!(f, "csv" | "xlsx") => {
            errors.insert("format".into(), json!(["The selected format is invalid."]));
        }
        Some(_) => {}
    }
    let wanted: Option<Vec<String>> = match sent.get("columns") {
        None => None,
        Some(Value::Array(items)) => {
            for (n, item) in items.iter().enumerate() {
                match item.as_str() {
                    None => {
                        errors.insert(format!("columns.{n}"), json!([format!("The columns.{n} field must be a string.")]));
                    }
                    Some(key) if !keys.contains(&key) => {
                        errors.insert(format!("columns.{n}"), json!([format!("The selected columns.{n} is invalid.")]));
                    }
                    Some(_) => {}
                }
            }
            Some(items.iter().filter_map(Value::as_str).map(str::to_string).collect())
        }
        Some(_) => {
            errors.insert("columns".into(), json!(["The columns field must be an array."]));
            None
        }
    };
    let ids = sent.get("ids").map(|_| list_rule(sent, "ids", 1000, &mut errors));
    if !errors.is_empty() {
        return Err(invalid(errors));
    }
    let format = format.unwrap_or("csv");

    let given = sent.get(s(b, "id")).and_then(Value::as_object).cloned().unwrap_or_default();
    let mut rows: Vec<u64> = match &ids {
        Some(ids) => base.iter().copied().filter(|id| ids.contains(id)).collect(),
        None => narrowed(reader, run, b, model, base, &given),
    };
    // In the table's order, or the one it is asked for: the key last, the same way.
    let sorts: Map<String, Value> = b["columns"].as_array().into_iter().flatten().filter_map(|c| Some((c["key"].as_str()?.to_string(), c.get("sort")?.clone()))).collect();
    let sort = match given.get("sort").and_then(Value::as_str) {
        Some(asked) if sorts.contains_key(asked.trim_start_matches('-')) => asked.to_string(),
        _ => s(b, "sort").to_string(),
    };
    let key = sort.trim_start_matches('-');
    let by = super::field_name(app, model, sorts.get(key).and_then(Value::as_str).unwrap_or(key));
    let desc = sort.starts_with('-');
    let get = |id: &u64| V::J(run.world.get(model, *id).and_then(|r| r.get(&by)).cloned().unwrap_or(Value::Null));
    rows.sort_by(|a, b| {
        let order = super::super::values::compare(&get(a), &get(b)).unwrap_or(std::cmp::Ordering::Equal).then(a.cmp(b));
        if desc {
            order.reverse()
        } else {
            order
        }
    });

    // The columns in the table's order, whichever order they were asked in.
    let columns: Vec<&&Value> = exports.iter().filter(|e| wanted.as_ref().is_none_or(|w| w.iter().any(|k| k == s(e, "key")))).collect();
    let name = format!("{}-{}.{format}", crate::gen::pages::file_name(b, model), day_text(reader.now));
    if format == "xlsx" {
        return Ok((Value::Null, "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".into(), name));
    }
    let mut text = String::from("\u{FEFF}");
    text.push_str(&csv_line(&columns.iter().map(|c| s(c, "label").to_string()).collect::<Vec<_>>(), ','));
    for id in rows {
        let cells: Vec<String> = columns.iter().map(|c| csv_cell(&reach(run, app, model, id, s(c, "key")), s(c, "kind"))).collect();
        text.push_str(&csv_line(&cells, ','));
    }
    Ok((Value::String(text), "text/csv; charset=UTF-8".into(), name))
}

/// A value of a record as a CSV holds it: a yes or no and an enum's value as
/// the table words them, a file by its name, tags one after another, pairs
/// as `name: text`, formatted text as plain text, a number as a number, a
/// date as a date. Text a spreadsheet would run as a formula is kept as text
/// by a quote in front of it.
pub fn csv_cell(value: &Value, kind: &str) -> String {
    if value.is_null() || value.as_str() == Some("") {
        return String::new();
    }
    let text = |v: &Value| match v {
        Value::String(t) => t.clone(),
        Value::Null => String::new(),
        Value::Bool(true) => "1".into(),
        Value::Bool(false) => String::new(),
        other => other.to_string(),
    };
    let number = |v: &Value| v.as_f64().or_else(|| v.as_str()?.trim().parse::<f64>().ok());
    let plain = match kind {
        "boolean" => {
            let yes = match value {
                Value::Bool(b) => *b,
                Value::Number(n) => n.as_f64() != Some(0.0),
                Value::String(t) => !matches!(t.as_str(), "" | "0"),
                _ => true,
            };
            return if yes { "Yes" } else { "No" }.into();
        }
        "enum" => {
            let words = text(value).replace(['_', '-'], " ");
            let mut chars = words.chars();
            chars.next().map(|first| first.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
        }
        "file" | "image" => {
            let path = text(value);
            path.rsplit('/').next().unwrap_or(&path).to_string()
        }
        "tags" => value.as_array().map(|items| items.iter().map(text).collect::<Vec<_>>().join(", ")).unwrap_or_else(|| text(value)),
        "keyvalue" => value.as_object().map(|pairs| pairs.iter().map(|(k, v)| format!("{k}: {}", text(v))).collect::<Vec<_>>().join("; ")).unwrap_or_else(|| text(value)),
        "richtext" => plain_text(&text(value)),
        "integer" => return number(value).map(|n| format!("{}", n.trunc() as i64)).unwrap_or_else(|| "0".into()),
        "money" => return at_places(number(value).unwrap_or(0.0), 2),
        "decimal" => return php_float(number(value).unwrap_or(0.0)),
        "date" | "datetime" => {
            return match value.as_str().and_then(parse_date) {
                Some(at) => php_format(at, if kind == "date" { "Y-m-d" } else { "Y-m-d H:i" }),
                None => text(value),
            };
        }
        _ => text(value),
    };
    if plain.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{plain}")
    } else {
        plain
    }
}

/// A float as PHP writes one in text: at fourteen digits, whole without a
/// point, and in powers of ten where it is very large or very small.
pub fn php_float(n: f64) -> String {
    if !n.is_finite() {
        return if n.is_nan() { "NAN".into() } else if n > 0.0 { "INF".into() } else { "-INF".into() };
    }
    if n == 0.0 {
        return if n.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    let scientific = format!("{:.13e}", n);
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if !(-5..14).contains(&exponent) {
        let mantissa = mantissa.trim_end_matches('0');
        let mantissa = if mantissa.ends_with('.') { format!("{mantissa}0") } else { mantissa.to_string() };
        return format!("{mantissa}E{}{}", if exponent < 0 { '-' } else { '+' }, exponent.abs());
    }
    let places = (13 - exponent).max(0) as usize;
    let fixed = format!("{:.*}", places, n);
    if fixed.contains('.') {
        fixed.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        fixed
    }
}

/// Formatted text as the plain text a file holds: its paragraphs and lines
/// apart by a space, the tags gone, the entities read, the spaces one.
pub fn plain_text(html: &str) -> String {
    let mut spaced = String::new();
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        spaced.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let end = after.find('>');
        let tag = end.map(|e| &after[..e]).unwrap_or(after);
        let name: String = tag.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
        let closing = tag.starts_with('/');
        let breaks = (!closing && matches!(name.as_str(), "br" | "hr")) || (closing && matches!(name.as_str(), "p" | "h2" | "h3" | "li" | "blockquote" | "pre"));
        if breaks {
            spaced.push(' ');
        }
        match end {
            Some(e) => rest = &after[e + 1..],
            None => {
                rest = "";
            }
        }
    }
    spaced.push_str(rest);
    let decoded = entities(&spaced);
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The entities HTML text is written with, read as the characters they name.
fn entities(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let end = after.find(';').filter(|e| *e <= 10);
        let named = end.map(|e| &after[..e]);
        let read = named.and_then(|name| match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#039" | "#39" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            _ => {
                let code = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")).map(|h| u32::from_str_radix(h, 16)).or_else(|| name.strip_prefix('#').map(str::parse::<u32>));
                code.and_then(Result::ok).and_then(char::from_u32)
            }
        });
        match (read, end) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &after[e + 1..];
            }
            _ => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// A line of a CSV file as PHP's `fputcsv` writes one: a cell in quotes
/// when it holds the separator, a quote, a line break, a tab or a space,
/// with its quotes doubled.
pub fn csv_line(cells: &[String], separator: char) -> String {
    let mut out = String::new();
    for (n, cell) in cells.iter().enumerate() {
        if n > 0 {
            out.push(separator);
        }
        if cell.contains([separator, '"', '\n', '\r', '\t', ' ']) {
            out.push('"');
            out.push_str(&cell.replace('"', "\"\""));
            out.push('"');
        } else {
            out.push_str(cell);
        }
    }
    out.push('\n');
    out
}

// --------------------------------------------------------------- import

/// `Blocks::import`: records made from the rows of a CSV file, each checked
/// by the rules of the model's own request for a new one; a row that breaks
/// one is left out, with what was wrong with it. Asked only to check, it
/// makes nothing and says which rows would not be made.
fn import(reader: &Reader, run: &mut Run, b: &Value, model: &str, sent: &Map<String, Value>, upload: Option<&Upload>) -> (u16, Value) {
    let app = reader.app;
    if !may(app, model, "create", reader.user.as_ref(), None) {
        return (403, json!({ "message": "This action is unauthorized." }));
    }
    let fields: Vec<&Value> = b["import"]["fields"].as_array().into_iter().flatten().collect();
    let names: Vec<&str> = fields.iter().map(|f| s(f, "name")).collect();

    let mut errors = Map::new();
    match upload {
        None => {
            errors.insert("file".into(), json!(["The file field is required."]));
        }
        Some(file) => {
            let mut wrong = Vec::new();
            if file.content.len() as f64 / 1024.0 > 10240.0 {
                wrong.push("The file field must not be greater than 10240 kilobytes.".to_string());
            }
            // What it holds is text: a CSV, or a file of plain text.
            if file.content.contains(&0) {
                wrong.insert(0, "The file field must be a file of type: csv, txt.".to_string());
            }
            if !wrong.is_empty() {
                errors.insert("file".into(), json!(wrong));
            }
        }
    }
    let mut columns: Vec<(String, usize)> = Vec::new();
    match sent.get("columns") {
        None | Some(Value::Null) => {
            errors.insert("columns".into(), json!(["The columns field is required."]));
        }
        Some(Value::Object(map)) if map.is_empty() => {
            errors.insert("columns".into(), json!(["The columns field is required."]));
        }
        Some(Value::Array(items)) if items.is_empty() => {
            errors.insert("columns".into(), json!(["The columns field is required."]));
        }
        Some(Value::Object(map)) if map.keys().all(|k| names.contains(&k.as_str())) => {
            for (field, index) in map {
                let index = match index {
                    Value::Null => continue,
                    Value::String(t) if t.trim().is_empty() => continue,
                    other => other.as_i64().or_else(|| other.as_str().filter(|t| !t.contains('.')).and_then(|t| t.trim().parse().ok())),
                };
                match index {
                    None => {
                        errors.insert(format!("columns.{field}"), json!([format!("The columns.{field} field must be an integer.")]));
                    }
                    Some(n) if n < 0 => {
                        errors.insert(format!("columns.{field}"), json!([format!("The columns.{field} field must be at least 0.")]));
                    }
                    Some(n) => columns.push((field.clone(), n as usize)),
                }
            }
        }
        Some(_) => {
            errors.insert("columns".into(), json!(["The columns field must be an array."]));
        }
    }
    if sent.get("check").is_some_and(|v| !v.is_null() && !boolean(v)) {
        errors.insert("check".into(), json!(["The check field must be true or false."]));
    }
    if !errors.is_empty() {
        return invalid(errors);
    }
    let check = sent.get("check").is_some_and(truthy);
    let one = |key: &str, message: String| invalid(Map::from_iter([(key.to_string(), json!([message]))]));

    // Each row by its number in the file, as a spreadsheet numbers it: the first names the columns.
    let mut rows = read_csv(&upload.map(|f| f.content.clone()).unwrap_or_default());
    let header: Vec<String> = if rows.is_empty() { Vec::new() } else { rows.remove(0).1 };
    if rows.is_empty() {
        return one("file", "The file has no rows under its first.".into());
    }
    if rows.len() > IMPORT_ROWS {
        return one("file", format!("The file has {} rows; {} can be imported at once. Split it, and import each part.", thousands(rows.len()), thousands(IMPORT_ROWS)));
    }
    for (field, index) in &columns {
        if *index >= header.len() {
            return one(&format!("columns.{field}"), format!("The file has no column {}.", index + 1));
        }
    }

    // The rules of the model's request for a new one, and what its fields are called in them.
    let entity = app.entity(model);
    let request = crate::pages::controller_of(app, model).and_then(|c| app.requests.iter().find(|r| r.api == c.api && Some(&r.name) == c.requests.get("create")));
    let mut rules: Vec<Rule> = match (request, entity) {
        (Some(r), Some(e)) => r.fields.iter().filter_map(|name| field_rule(model, &e.table, e.field(name)?, None)).collect(),
        _ => Vec::new(),
    };
    for rule in &mut rules {
        if let Some(f) = fields.iter().find(|f| s(f, "name") == rule.name) {
            rule.label = Some(s(f, "label").to_lowercase());
        }
    }
    let given: Map<String, Value> = match (b["relation"]["column"].as_str(), &reader.record) {
        (Some(column), Some((_, id))) => Map::from_iter([(column.to_string(), json!(id))]),
        _ => Map::new(),
    };
    let missing: Vec<&str> = fields
        .iter()
        .filter(|f| rules.iter().any(|r| r.name == s(f, "name") && r.required) && !columns.iter().any(|(c, _)| c == s(f, "name")) && !given.contains_key(s(f, "name")))
        .map(|f| s(f, "label"))
        .collect();
    if !missing.is_empty() {
        return one("columns", format!("Every row needs {}: choose the column each is in.", missing.join(", ")));
    }

    let (mut made, mut ready) = (0, 0);
    let mut failures: Vec<Value> = Vec::new();
    let mut found: std::collections::BTreeMap<String, std::collections::BTreeMap<String, Option<u64>>> = Default::default();
    let at = format!("block {}", s(b, "id"));
    for (number, cells) in &rows {
        let mut data = Map::new();
        let mut wrong: Vec<String> = Vec::new();
        for (name, index) in &columns {
            let Some(field) = fields.iter().find(|f| s(f, "name") == name) else { continue };
            let cell = cells.get(*index).map(|c| c.trim()).unwrap_or_default();
            if cell.is_empty() {
                continue;
            }
            match s(field, "kind") {
                "belongs_to" => {
                    let known = found.entry(name.clone()).or_default();
                    match record_called(run, app, s(field, "options"), cell, known) {
                        Some(key) => {
                            data.insert(name.clone(), json!(key));
                        }
                        None => wrong.push(format!("No {} is called “{cell}”.", s(field, "label").to_lowercase())),
                    }
                }
                kind => {
                    data.insert(name.clone(), cell_value(cell, kind, &strings(field.get("values"))));
                }
            }
        }
        let mut sent = given.clone();
        for (k, v) in data {
            sent.entry(k).or_insert(v);
        }
        match validate(run, &rules, &sent) {
            Ok(passed) if wrong.is_empty() => {
                if check {
                    ready += 1;
                    continue;
                }
                match run.create(model, passed.into_iter().collect(), &at) {
                    Ok(_) => {
                        made += 1;
                        continue;
                    }
                    Err(failure) if failure.why == Why::Refused => wrong.push(failure.message),
                    Err(_) => wrong.push(REFUSED.to_string()),
                }
            }
            Ok(_) => {}
            Err(errors) => wrong.extend(errors.values().flat_map(|list| list.as_array().cloned().unwrap_or_default()).filter_map(|m| m.as_str().map(str::to_string))),
        }
        let mut unique: Vec<String> = Vec::new();
        for w in wrong {
            if !unique.contains(&w) {
                unique.push(w);
            }
        }
        failures.push(json!({ "row": number, "cells": cells, "errors": unique }));
    }
    let failed = failures.len();
    failures.truncate(1000);
    (200, json!({ "checked": check, "rows": rows.len(), "made": made, "ready": ready, "failed": failed, "header": header, "failures": failures }))
}

/// A count as `number_format` writes it: `10,000`.
fn thousands(n: usize) -> String {
    super::super::values::number_format(n as f64, 0)
}

/// The key of the record a cell names: by its key, or by what it is called,
/// as written or in any case. What was found is kept for the rows after.
fn record_called(run: &Run, app: &AppManifest, target: &str, cell: &str, found: &mut std::collections::BTreeMap<String, Option<u64>>) -> Option<u64> {
    let said = cell.to_lowercase();
    if let Some(known) = found.get(&said) {
        return *known;
    }
    let mut names: Vec<String> = crate::gen::screens::label_column(app, target).into_iter().collect();
    match app.entity(target) {
        Some(e) => names.extend(e.fields.iter().filter(|f| f.kind == "email").filter_map(|f| f.column.clone())),
        None if target == super::USER => names.push("email".into()),
        None => {}
    }
    names.dedup();
    let rows = run.world.rows(target);
    let mut key = if !cell.is_empty() && cell.bytes().all(|b| b.is_ascii_digit()) {
        cell.parse::<u64>().ok().filter(|id| rows.iter().any(|r| id_of(r) == *id))
    } else {
        None
    };
    for column in &names {
        if key.is_some() {
            break;
        }
        // A column is named by its field: `customer_id` is the field `customer`.
        let field = app.entity(target).and_then(|e| e.fields.iter().find(|f| f.column.as_deref() == Some(column.as_str()))).map(|f| f.name.clone()).unwrap_or_else(|| column.clone());
        let held = |r: &&super::super::world::Row| r.get(&field).and_then(Value::as_str).map(str::to_string);
        let mut ordered: Vec<&super::super::world::Row> = rows.iter().collect();
        ordered.sort_by_key(|r| id_of(r));
        // As written, then lower-cased as the database lowers letters: only those of ASCII.
        key = ordered.iter().find(|r| held(r).as_deref() == Some(cell)).map(|r| id_of(r)).or_else(|| ordered.iter().find(|r| held(r).is_some_and(|h| h.to_ascii_lowercase() == said)).map(|r| id_of(r)));
    }
    found.insert(said, key);
    key
}

/// A cell as its field takes it: yes or no as true or false, an enum's value
/// as it is written or as the table words it, tags between commas or
/// semicolons, a number without the separators and signs a spreadsheet puts
/// in it. Anything else is the cell as it is.
pub fn cell_value(cell: &str, kind: &str, values: &[String]) -> Value {
    match kind {
        "boolean" => match cell.to_lowercase().as_str() {
            "1" | "yes" | "y" | "true" | "on" => json!(true),
            "0" | "no" | "n" | "false" | "off" => json!(false),
            _ => json!(cell),
        },
        "enum" => {
            let plain = |text: &str| text.chars().filter(|c| !(c.is_whitespace() || *c == '_' || *c == '-')).collect::<String>().to_lowercase();
            values.iter().find(|v| plain(v) == plain(cell)).map(|v| json!(v)).unwrap_or_else(|| json!(cell))
        }
        "tags" => {
            let mut tags: Vec<String> = Vec::new();
            for tag in cell.split([',', ';']).map(str::trim).filter(|t| !t.is_empty()) {
                if !tags.iter().any(|t| t == tag) {
                    tags.push(tag.to_string());
                }
            }
            json!(tags)
        }
        "integer" | "decimal" | "money" => {
            let mut number: String = cell.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-')).collect();
            if grouped(&number) {
                number = number.replace(',', "");
            } else if decimal_comma(&number) {
                number = number.replace(',', ".");
            }
            if is_numeric(&number) {
                json!(number)
            } else {
                json!(cell)
            }
        }
        _ => json!(cell),
    }
}

/// `-?\d{1,3}(,\d{3})+(\.\d+)?`: thousands apart by commas.
fn grouped(text: &str) -> bool {
    let body = text.strip_prefix('-').unwrap_or(text);
    let (whole, fraction) = match body.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (body, None),
    };
    if fraction.is_some_and(|f| f.is_empty() || !f.bytes().all(|b| b.is_ascii_digit())) {
        return false;
    }
    let groups: Vec<&str> = whole.split(',').collect();
    groups.len() > 1 && (1..=3).contains(&groups[0].len()) && groups.iter().all(|g| g.bytes().all(|b| b.is_ascii_digit())) && groups[1..].iter().all(|g| g.len() == 3)
}

/// `-?\d+,\d+`: a decimal comma.
fn decimal_comma(text: &str) -> bool {
    let body = text.strip_prefix('-').unwrap_or(text);
    body.split_once(',').is_some_and(|(w, f)| !w.is_empty() && !f.is_empty() && w.bytes().all(|b| b.is_ascii_digit()) && f.bytes().all(|b| b.is_ascii_digit()))
}

/// PHP's `is_numeric`, for what is left of a cell: digits, a point, a sign.
fn is_numeric(text: &str) -> bool {
    let body = text.strip_prefix('-').unwrap_or(text);
    let (whole, fraction) = body.split_once('.').unwrap_or((body, ""));
    !(whole.is_empty() && fraction.is_empty()) && whole.bytes().all(|b| b.is_ascii_digit()) && fraction.bytes().all(|b| b.is_ascii_digit()) && !fraction.contains('.')
}

/// A CSV file's rows, each with its number in the file and its cells. It may
/// be separated by commas, semicolons or tabs, as its first line is; it is
/// read as UTF-8, or as Windows' Western encoding when it is not UTF-8. Rows
/// with nothing in them are left out; the rest keep their number.
pub fn read_csv(bytes: &[u8]) -> Vec<(usize, Vec<String>)> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => bytes.iter().map(|b| windows_1252(*b)).collect(),
    };
    let first = text.split('\n').find(|line| !line.is_empty()).unwrap_or_default();
    let counts = [(',', first.matches(',').count()), (';', first.matches(';').count()), ('\t', first.matches('\t').count())];
    let most = counts.iter().map(|(_, n)| *n).max().unwrap_or(0);
    let separator = counts.iter().find(|(_, n)| *n == most).map(|(c, _)| *c).unwrap_or(',');

    let chars: Vec<char> = text.chars().collect();
    let mut rows = Vec::new();
    let (mut at, mut number) = (0, 0);
    while at < chars.len() {
        number += 1;
        let (cells, next) = csv_record(&chars, at, separator);
        at = next;
        if cells.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        rows.push((number, cells));
    }
    rows
}

/// One record of a CSV, from `at`, as PHP's `fgetcsv` reads it with no
/// escape character: its cells, and where the next record starts.
fn csv_record(chars: &[char], start: usize, separator: char) -> (Vec<String>, usize) {
    let mut cells = Vec::new();
    let mut at = start;
    loop {
        let mut cell = String::new();
        // Spaces before a quote are passed over.
        let mut look = at;
        while look < chars.len() && chars[look] != separator && chars[look] != '\n' && chars[look].is_whitespace() {
            look += 1;
        }
        if look < chars.len() && chars[look] == '"' {
            at = look + 1;
            loop {
                match chars.get(at) {
                    None => break,
                    Some('"') if chars.get(at + 1) == Some(&'"') => {
                        cell.push('"');
                        at += 2;
                    }
                    Some('"') => {
                        at += 1;
                        break;
                    }
                    Some(c) => {
                        cell.push(*c);
                        at += 1;
                    }
                }
            }
            // What follows the closing quote, up to the separator, is kept as it is.
            while at < chars.len() && chars[at] != separator && chars[at] != '\n' {
                cell.push(chars[at]);
                at += 1;
            }
        } else {
            while at < chars.len() && chars[at] != separator && chars[at] != '\n' {
                cell.push(chars[at]);
                at += 1;
            }
        }
        match chars.get(at) {
            Some(c) if *c == separator => {
                cells.push(cell);
                at += 1;
            }
            Some('\n') => {
                cells.push(cell.strip_suffix('\r').map(str::to_string).unwrap_or(cell));
                return (cells, at + 1);
            }
            _ => {
                cells.push(cell.strip_suffix('\r').map(str::to_string).unwrap_or(cell));
                return (cells, at);
            }
        }
    }
}

/// A byte of Windows' Western encoding as the character it stands for. The
/// five bytes it leaves undefined stand for themselves, as mbstring reads them.
fn windows_1252(byte: u8) -> char {
    const HIGH: [u32; 32] = [
        0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x8D, 0x017D, 0x8F, //
        0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x9D, 0x017E, 0x0178,
    ];
    match byte {
        0x80..=0x9F => char::from_u32(HIGH[usize::from(byte - 0x80)]).unwrap_or('?'),
        other => char::from(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_csv_is_written_as_fputcsv_writes_it() {
        let cells: Vec<String> = ["plain", "two words", "a, b", "say \"hi\"", "", "line\nbreak"].iter().map(|c| c.to_string()).collect();
        assert_eq!(csv_line(&cells, ','), "plain,\"two words\",\"a, b\",\"say \"\"hi\"\"\",,\"line\nbreak\"\n");
    }

    #[test]
    fn a_csv_is_read_as_fgetcsv_reads_it() {
        let rows = read_csv(b"\xEF\xBB\xBFName;Note\n\nCaf\xC3\xA9;\"a;b\"\n  \"x\"\"y\" ;z\r\n\"two\nlines\";w\n");
        assert_eq!(rows, vec![(1, vec!["Name".into(), "Note".into()]), (3, vec!["Café".into(), "a;b".into()]), (4, vec!["x\"y ".into(), "z".into()]), (5, vec!["two\nlines".into(), "w".into()])]);
        // Not UTF-8: read as Windows' Western encoding.
        assert_eq!(read_csv(b"Name\nCaf\xE9 \x80 \x81\n")[1].1, vec!["Café € \u{81}".to_string()]);
    }

    #[test]
    fn a_cell_is_taken_as_its_field_takes_it() {
        let values = vec!["to_ship".to_string(), "paid".to_string()];
        assert_eq!(cell_value("To ship", "enum", &values), json!("to_ship"));
        assert_eq!(cell_value("Yes", "boolean", &[]), json!(true));
        assert_eq!(cell_value("1,234.50", "money", &[]), json!("1234.50"));
        assert_eq!(cell_value("12,5", "decimal", &[]), json!("12.5"));
        assert_eq!(cell_value("€ 7", "money", &[]), json!("7"));
        assert_eq!(cell_value("abc", "integer", &[]), json!("abc"));
        assert_eq!(cell_value("new; sale, new", "tags", &[]), json!(["new", "sale"]));
    }

    #[test]
    fn a_value_is_written_in_a_csv_as_the_table_words_it() {
        assert_eq!(csv_cell(&json!("to_ship"), "enum"), "To ship");
        assert_eq!(csv_cell(&json!(true), "boolean"), "Yes");
        assert_eq!(csv_cell(&json!(12.5), "money"), "12.50");
        assert_eq!(csv_cell(&json!("12.50"), "decimal"), "12.5");
        assert_eq!(csv_cell(&json!("=SUM(A1)"), "text"), "'=SUM(A1)");
        assert_eq!(csv_cell(&json!("2026-01-15 09:30:12"), "datetime"), "2026-01-15 09:30");
        assert_eq!(csv_cell(&json!("products/photo/a.jpg"), "image"), "a.jpg");
        assert_eq!(csv_cell(&json!({"size": "L", "fit": "slim"}), "keyvalue"), "size: L; fit: slim");
        assert_eq!(csv_cell(&json!("<p>One &amp; two</p><p>three</p>"), "richtext"), "One & two three");
        assert_eq!(php_float(0.1 + 0.2), "0.3");
        assert_eq!(php_float(1e20), "1.0E+20");
        assert_eq!(php_float(100.0), "100");
    }
}
