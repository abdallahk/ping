//! What a tool's answer costs an agent.
//!
//! A command's `--json` answer is everything it knows. Over MCP the tools
//! with large answers give a summary by default and everything with
//! `verbose: true`; what was left out is named in `more`. Every answer also
//! has a few lines of text saying what happened, for clients that read text
//! rather than `structuredContent`, so the data is never sent twice.

use serde_json::{json, Map, Value};

/// The tools whose answer is summarised unless `verbose` is given.
pub const BRIEF: &[&str] =
    &["status", "plan", "apply", "try", "fn_call", "openapi", "routes", "functions", "components", "ui_show", "page_data", "diff"];

/// The most items of a list a summary keeps.
const ITEMS: usize = 40;

/// The most lines of a file's difference said in the text of `diff`.
const HUNK_LINES: usize = 120;

/// The answer as an agent gets it by default: the same data, with what is
/// rarely needed left out. A refusal is never shortened.
pub fn shape(tool: &str, input: &Map<String, Value>, mut data: Value) -> Value {
    if !BRIEF.contains(&tool) || data["ok"] == false || data.get("error").is_some() {
        return data;
    }
    let mut more: Vec<String> = Vec::new();
    match tool {
        "status" => {
            if let Some(pending) = data.get_mut("pending").filter(|p| p.is_object()) {
                files(pending, &mut more, "pending.summary");
            }
        }
        "plan" | "apply" => files(&mut data, &mut more, "summary"),
        "try" | "fn_call" => {
            let mut left = false;
            if let Some(scenario) = data.get_mut("scenario").and_then(Value::as_object_mut) {
                left |= scenario.shift_remove("records").is_some();
                scenario.shift_remove("users");
            }
            if let Some(object) = data.as_object_mut() {
                left |= object.shift_remove("records").is_some();
            }
            if left {
                more.push("the records before and after (effects.writes says what changed)".into());
            }
            // A mail's HTML is the layout around its text: kilobytes, said already by `text`.
            let mut html = false;
            for mail in data["set_off"]["mail"].as_array_mut().into_iter().flatten() {
                if let Some(mail) = mail.as_object_mut() {
                    html |= mail.shift_remove("html").is_some_and(|h| !h.is_null());
                }
            }
            if html {
                more.push("each mail's HTML (its `text` says the same)".into());
            }
        }
        "openapi" if input.get("postman") == Some(&Value::Bool(true)) => {
            data = postman(&data);
            more.push("each request's URL, headers, body and script".into());
        }
        "openapi" => {
            data = openapi(&data);
            more.push("each operation's parameters, bodies and answers, and the schemas' properties".into());
        }
        "routes" => {
            if let Some(routes) = data.get_mut("routes").and_then(Value::as_array_mut) {
                for route in routes.iter_mut() {
                    *route = Value::String(route_line(route));
                }
                more.push("each route's controller, middleware, fields, filters and sorts".into());
            }
        }
        "functions" => {
            if let Some(list) = data.get_mut("functions").and_then(Value::as_array_mut) {
                // A few, asked for by prefix, are shown whole.
                if list.len() > 12 {
                    for f in list.iter_mut() {
                        *f = Value::String(signature(f));
                    }
                    more.push("each function's parameters and what it returns as data; `reference` with a function's name explains one".into());
                }
            }
        }
        "diff" => {
            if let Some(list) = data.get_mut("changes").and_then(Value::as_array_mut) {
                for c in list.iter_mut() {
                    if let (Some(change), Some(registry), Some(name)) = (c["change"].as_str(), c["registry"].as_str(), c["name"].as_str()) {
                        let keys: Vec<&str> = c["keys"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                        let keys = if keys.is_empty() { String::new() } else { format!(": {}", keys.join(", ")) };
                        *c = Value::String(format!("{change} {registry}/{name}{keys}"));
                    }
                }
            }
        }
        "components" if input.get("name").is_none_or(Value::is_null) => {
            if let Some(list) = data.get_mut("components").and_then(Value::as_array_mut) {
                for c in list.iter_mut() {
                    if let Some(c) = c.as_object_mut() {
                        c.retain(|k, _| matches!(k.as_str(), "name" | "group" | "about"));
                    }
                }
                more.push("every component's props; `components` with a name gives one with its props".into());
            }
        }
        "ui_show" => {
            if let Some(ui) = data.get_mut("ui").and_then(Value::as_object_mut) {
                if ui.shift_remove("effective").is_some() {
                    more.push("every design token with the kit's value (`tokens` holds the ones the app sets)".into());
                }
                if let Some(shape) = ui.get_mut("shape").and_then(Value::as_object_mut) {
                    shape.shift_remove("densities");
                    shape.shift_remove("presets");
                }
            }
        }
        "page_data" => {
            let mut cut = 0;
            if let Some(blocks) = data.get_mut("blocks") {
                cut = cap(blocks, 5);
            }
            if let Some(scenario) = data.get_mut("scenario").and_then(Value::as_object_mut) {
                scenario.shift_remove("users");
            }
            if cut > 0 {
                more.push(format!("{cut} rows past the first five of a list"));
            }
        }
        _ => {}
    }
    // A list already cut down to a line an item is kept whole.
    let cut = if matches!(tool, "routes" | "functions" | "diff") { 0 } else { cap(&mut data, ITEMS) };
    if cut > 0 {
        more.push(format!("{cut} items past the first {ITEMS} of a list"));
    }
    if !more.is_empty() {
        if let Some(object) = data.as_object_mut() {
            object.insert("more".into(), json!(format!("Left out: {}. Pass `verbose: true` for all of it.", more.join("; "))));
        }
    }
    data
}

/// A plan's files: all of them when there are a few; otherwise every file
/// that is changed, deleted or in conflict, and the new ones counted.
fn files(plan: &mut Value, more: &mut Vec<String>, counted: &str) {
    let Some(list) = plan.get("files").and_then(Value::as_array) else { return };
    if list.len() <= 30 {
        return;
    }
    let created = list.iter().filter(|f| f["action"] == "create").count();
    let kept: Vec<Value> = list.iter().filter(|f| f["action"] != "create").cloned().collect();
    plan["files"] = Value::Array(kept);
    more.push(format!("the {created} new files (counted in `{counted}`)"));
}

/// Cut every list in a value to its first `most` items; how many went.
fn cap(value: &mut Value, most: usize) -> usize {
    match value {
        Value::Array(items) => {
            let cut = items.len().saturating_sub(most);
            items.truncate(most);
            cut + items.iter_mut().map(|v| cap(v, most)).sum::<usize>()
        }
        Value::Object(map) => map.values_mut().map(|v| cap(v, most)).sum(),
        _ => 0,
    }
}

fn route_line(route: &Value) -> String {
    let s = |key: &str| route[key].as_str().unwrap_or_default().to_string();
    format!("{} {}  {} {}  {}", s("method"), s("path"), s("model"), s("operation"), s("allowed"))
}

/// A function as one line: `str.limit(text: text, length: integer) → text: Cut to a length`.
fn signature(f: &Value) -> String {
    let params: Vec<String> = f["params"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| format!("{}: {}", p["name"].as_str().unwrap_or_default(), p["type"].as_str().unwrap_or_default()))
        .collect();
    let returns = match &f["returns"] {
        Value::String(t) => format!(" → {t}"),
        Value::Object(r) => format!(" → {}", r.get("type").and_then(Value::as_str).unwrap_or_default()),
        _ => String::new(),
    };
    let kind = match f["kind"].as_str() {
        Some("standard") | None => String::new(),
        Some(kind) => format!(" [{kind}]"),
    };
    let uses = f["uses"].as_str().map(|u| format!(" (needs {u})")).unwrap_or_default();
    let about = f["about"].as_str().filter(|a| !a.is_empty()).map(|a| format!(": {a}")).unwrap_or_default();
    format!("{}({}){returns}{kind}{uses}{about}", f["name"].as_str().unwrap_or_default(), params.join(", "))
}

/// An OpenAPI document as its paths, operations and schema names.
fn openapi(doc: &Value) -> Value {
    let mut paths = Map::new();
    for (path, item) in doc["paths"].as_object().into_iter().flatten() {
        let mut ops = Map::new();
        for (method, op) in item.as_object().into_iter().flatten() {
            let id = op["operationId"].as_str().unwrap_or_default();
            let summary = op["summary"].as_str().map(|s| format!(": {s}")).unwrap_or_default();
            ops.insert(method.clone(), json!(format!("{id}{summary}")));
        }
        paths.insert(path.clone(), Value::Object(ops));
    }
    let schemas: Vec<&String> = doc["components"]["schemas"].as_object().into_iter().flatten().map(|(k, _)| k).collect();
    json!({ "openapi": doc["openapi"], "info": doc["info"], "paths": paths, "schemas": schemas })
}

/// A Postman collection as its folders and their requests, one a line.
fn postman(collection: &Value) -> Value {
    let mut folders = Map::new();
    for folder in collection["item"].as_array().into_iter().flatten() {
        let requests: Vec<Value> = folder["item"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|i| json!(format!("{} {}  {}", i["request"]["method"].as_str().unwrap_or(""), i["request"]["url"]["raw"].as_str().unwrap_or(""), i["name"].as_str().unwrap_or(""))))
            .collect();
        folders.insert(folder["name"].as_str().unwrap_or("").to_string(), Value::Array(requests));
    }
    json!({ "info": collection["info"], "folders": folders, "variable": collection["variable"] })
}

/// How many requests a Postman collection holds, in how many folders, whether shortened or whole.
fn postman_counts(data: &Value) -> (usize, usize) {
    match data["folders"].as_object() {
        Some(folders) => (folders.values().map(|r| r.as_array().map_or(0, Vec::len)).sum(), folders.len()),
        None => {
            let folders = data["item"].as_array().map_or(&[][..], Vec::as_slice);
            (folders.iter().map(|f| f["item"].as_array().map_or(0, Vec::len)).sum(), folders.len())
        }
    }
}

/// A few lines saying what came back, for the text of a result.
pub fn headline(tool: &str, ok: bool, data: &Value) -> String {
    let mut lines: Vec<String> = Vec::new();
    if !ok || data["ok"] == false {
        lines.extend(refusal(data));
        if lines.is_empty() {
            lines.push(format!("`{tool}` was refused."));
        }
        return lines.join("\n");
    }
    match tool {
        "check" => lines.push(format!("The app is valid: {}.", counts(&data["counts"]))),
        "status" => {
            let app = data["app"].as_str().unwrap_or("the app");
            let targets: Vec<&str> = data["targets"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            lines.push(format!("{app} ({}): {}.", targets.join(", "), counts(&data["counts"])));
            lines.push(format!("{} generated files.", data["generated_files"]));
            // What is waiting, as the command line says it: the unchanged files are not news.
            if data["pending"].is_object() {
                let s = &data["pending"]["summary"];
                let n = |key: &str| s[key].as_u64().unwrap_or(0);
                lines.push(if ["create", "update", "delete", "conflict"].iter().all(|k| n(k) == 0) {
                    "Pending: nothing. The generated code matches the app's entries.".to_string()
                } else {
                    format!("Pending: {} to create, {} to update, {} to delete, {} in conflict. `plan` lists them.", n("create"), n("update"), n("delete"), n("conflict"))
                });
            }
            // Why there is no plan, as `plan` would say it.
            for e in data["plan_errors"].as_array().into_iter().flatten() {
                lines.push(format!("No plan: {}", e["message"].as_str().unwrap_or_default()));
                if let Some(help) = e["help"].as_str() {
                    lines.push(format!("  = help: {help}"));
                }
            }
            // Generated files edited by hand, with the ways on that `apply` names.
            let escaped: Vec<&str> = data["escaped"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            if !escaped.is_empty() {
                lines.push(format!("Edited by hand since they were generated: {}.", escaped.join(", ")));
                if let Some(help) = data["escaped_help"].as_str() {
                    lines.push(help.to_string());
                }
            }
        }
        "plan" | "apply" => {
            if data["applied"] == true {
                lines.push("Applied.".into());
            }
            lines.push(plan_counts(data));
            for (key, mark, title) in [("schema", "destructive", "Schema"), ("api", "breaking", "API")] {
                let changes: Vec<String> = data[key]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|c| format!("{}{}", c["text"].as_str().unwrap_or_default(), if c[mark] == true { format!(" ({mark})") } else { String::new() }))
                    .collect();
                if !changes.is_empty() {
                    lines.push(format!("{title}: {}", shortened(&changes, 12)));
                }
            }
            for next in data["next"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                lines.push(format!("Next: {next}"));
            }
        }
        "try" | "fn_call" => lines.extend(tried(data)),
        "fn_test" => lines.push(format!("{} passed, {} failed.", data["passed"], data["failed"])),
        "diff" if data["path"].is_string() => {
            let path = data["path"].as_str().unwrap_or_default();
            let theirs = data["compared_with"].as_str().unwrap_or_default();
            if let Some(note) = data["note"].as_str() {
                lines.push(format!("{note}, so the file is compared with what Highlevel would write now."));
            }
            lines.push(if hunks(data).is_none() {
                format!("{path} is {theirs}.")
            } else {
                format!("{path} is not {theirs}: the difference is below, `-` lines Highlevel's, `+` lines the file's.")
            });
            if data["pending"] == true {
                lines.push("Changes to the entries not yet applied change it too: `next: true` compares it with them.".into());
            }
        }
        "diff" => {
            let changes: Vec<&str> = data["changes"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            if changes.is_empty() {
                lines.push("No entry differs from the app as last applied.".into());
            } else {
                let mut by: Vec<(&str, usize)> = Vec::new();
                for change in &changes {
                    let what = change.split(' ').next().unwrap_or_default();
                    match by.iter_mut().find(|(w, _)| *w == what) {
                        Some((_, n)) => *n += 1,
                        None => by.push((what, 1)),
                    }
                }
                let by: Vec<String> = by.iter().map(|(w, n)| format!("{n} {w}")).collect();
                lines.push(format!("{} entries differ from the app as last applied: {}. One a line in `changes`.", changes.len(), by.join(", ")));
            }
        }
        "routes" => lines.push(format!("{} routes, one a line: method, path, model, operation, who is allowed.", data["routes"].as_array().map_or(0, Vec::len))),
        "openapi" if data["info"]["schema"].as_str().is_some_and(|s| s.contains("getpostman.com")) => {
            let (requests, folders) = postman_counts(data);
            lines.push(format!("Postman collection {}: {requests} requests in {folders} folders. Import it into Postman; set `baseUrl` to where the app answers.", data["info"]["name"].as_str().unwrap_or_default()));
        }
        "openapi" => lines.push(format!(
            "OpenAPI {}, {} {}: {} paths, {} schemas.",
            data["openapi"].as_str().unwrap_or_default(),
            data["info"]["title"].as_str().unwrap_or_default(),
            data["info"]["version"].as_str().unwrap_or_default(),
            data["paths"].as_object().map_or(0, Map::len),
            data["schemas"].as_array().map_or_else(|| data["components"]["schemas"].as_object().map_or(0, Map::len), Vec::len),
        )),
        "ui_show" => {
            let ui = &data["ui"];
            let screens: Vec<&str> = ui["screens"].as_array().into_iter().flatten().filter_map(|s| s["model"].as_str()).collect();
            let set: usize = ui["tokens"].as_object().into_iter().flatten().map(|(_, mode)| mode.as_object().map_or(0, Map::len)).sum();
            lines.push(format!(
                "Pages on the {} kit, from API {}: {}. {set} design tokens set; navigation: {}.",
                ui["kit"].as_str().unwrap_or("react"),
                ui["api"].as_str().unwrap_or("v1"),
                if screens.is_empty() { "no models yet".to_string() } else { screens.join(", ") },
                ui["nav"]["layout"].as_str().unwrap_or("sidebar"),
            ));
        }
        "page_data" => {
            let who = data["as"]["name"].as_str().map(|n| format!(" as {n}")).unwrap_or_else(|| " as nobody signed in".into());
            let head = format!("{} at {}{who}", data["page"].as_str().unwrap_or_default(), data["url"].as_str().unwrap_or_default());
            if data["opens"] == false {
                lines.push(format!("{head}: it does not open: {}", data["why"].as_str().unwrap_or_default()));
            } else {
                let blocks: Vec<String> = data["blocks"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(id, b)| {
                        let value = b["data"]["value"].as_number().map(|v| format!(" = {v}")).unwrap_or_default();
                        let hidden = if b["hidden"] == true || b.get("why").is_some_and(|w| w.is_string()) { " (hidden)" } else { "" };
                        format!("{id} ({}){value}{hidden}", b["type"].as_str().unwrap_or("block"))
                    })
                    .collect();
                lines.push(format!("{head}: {}.", blocks.join(", ")));
            }
        }
        _ => {
            // An edit: what it did, the files it wrote and what it has to say.
            let done = ["added", "removed", "renamed", "changed", "moved", "written", "formatted"]
                .iter()
                .find_map(|key| data[*key].as_str().map(|what| format!("{}{} {what}", key[..1].to_uppercase(), &key[1..])));
            match done {
                Some(done) => {
                    let files: Vec<String> = data["files"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
                    lines.push(if files.is_empty() { format!("{done}.") } else { format!("{done}: {}.", files.join(", ")) });
                    let deleted: Vec<String> = data["deleted"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
                    if !deleted.is_empty() {
                        lines.push(format!("Deleted: {}.", deleted.join(", ")));
                    }
                }
                None => lines.push(outline(data)),
            }
        }
    }
    for note in data["notes"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        lines.push(format!("Note: {note}"));
    }
    if let Some(more) = data["more"].as_str() {
        lines.push(more.to_string());
    }
    lines.join("\n")
}

/// A file's difference as `diff` gives it, for the end of the text: the
/// hunks themselves, which are short, for a client that reads the text
/// alone. They are the file's own lines, so nothing in them is told in tool
/// terms. None when the file is as it was written.
pub fn hunks(data: &Value) -> Option<String> {
    let lines: Vec<&str> = data["diff"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if !data["path"].is_string() || data["same"] == true || lines.is_empty() {
        return None;
    }
    let mut out = lines.iter().take(HUNK_LINES).copied().collect::<Vec<_>>().join("\n");
    if lines.len() > HUNK_LINES {
        out.push_str(&format!("\n… and {} more lines, in `diff`.", lines.len() - HUNK_LINES));
    }
    Some(out)
}

/// What `doctor` found: per language, each step still to do or not
/// checked, with its fix; what is done is in the data.
pub fn doctor(data: &Value) -> String {
    let mut lines = Vec::new();
    for lang in data["languages"].as_array().into_iter().flatten() {
        let items: Vec<&Value> = lang["items"].as_array().into_iter().flatten().filter(|i| i["state"] != "done").collect();
        let name = lang["lang"].as_str().unwrap_or_default();
        if items.is_empty() {
            lines.push(format!("{name}: everything the app needs around its code is in place."));
            continue;
        }
        let todo = items.iter().filter(|i| i["state"] == "todo").count();
        lines.push(format!("{name}: {todo} to do, {} not checked.", items.len() - todo));
        for i in items {
            let mark = if i["state"] == "todo" { "✗" } else { "?" };
            lines.push(format!("  {mark} {}", i["what"].as_str().unwrap_or_default()));
            if let Some(fix) = i["fix"].as_str() {
                lines.push(format!("      {fix}"));
            }
        }
    }
    lines.join("\n")
}

/// What a refusal says: its message, or each problem with its place and fix.
fn refusal(data: &Value) -> Vec<String> {
    let mut lines = Vec::new();
    // A refusal that says itself in full, as the command line does.
    if let Some(help) = data["help"].as_str() {
        lines.push(help.to_string());
    } else if let Some(error) = data["error"].as_str() {
        lines.push(format!("error: {error}"));
    }
    for e in data["errors"].as_array().into_iter().flatten() {
        lines.push(format!("error: {}", e.as_str().map(String::from).unwrap_or_else(|| e.to_string())));
    }
    let diagnostics = data["diagnostics"].as_array().cloned().unwrap_or_default();
    for d in &diagnostics {
        let code = d["code"].as_str().map(|c| format!("[{c}]")).unwrap_or_default();
        lines.push(format!("error{code}: {}", d["message"].as_str().unwrap_or_default()));
        // The place as the command line gives it: a file that is not there yet is not named.
        let file = d["file"].as_str().unwrap_or_default();
        let file = match (d["line"].as_u64(), d["col"].as_u64()) {
            (Some(line), Some(col)) if !file.is_empty() => format!("{file}:{line}:{col}"),
            _ => file.to_string(),
        };
        let at = d["at"].as_str().unwrap_or_default();
        match (file.is_empty(), at.is_empty()) {
            (true, true) => {}
            (_, true) => lines.push(format!("  --> {file}")),
            (true, false) => lines.push(format!("  --> {at}")),
            (false, false) => lines.push(format!("  --> {file}: {at}")),
        }
        if let Some(help) = d["help"].as_str() {
            lines.push(format!("  = help: {help}"));
        }
    }
    if !diagnostics.is_empty() {
        let n = diagnostics.len();
        lines.push(format!("{n} {} found. Nothing was changed.", if n == 1 { "problem" } else { "problems" }));
    }
    // A dry run that was played but failed still says how it went.
    if data["outcome"].is_object() {
        lines.extend(tried(data));
    }
    lines
}

/// The head of a dry run: the status first, then what it gave back and what it would have done.
fn tried(data: &Value) -> Vec<String> {
    let entry = &data["entry"];
    let outcome = &data["outcome"];
    let title = match entry["kind"].as_str() {
        Some("http") => format!("{} {}", entry["method"].as_str().unwrap_or_default(), entry["address"].as_str().unwrap_or_default()),
        Some("function") => entry["function"].as_str().unwrap_or_default().to_string(),
        Some(kind) => {
            let name = entry[kind].as_str().map(String::from).unwrap_or_else(|| entry["event"].as_str().unwrap_or_default().to_string());
            format!("{kind} {name}")
        }
        None => String::new(),
    };
    let caller = match &data["scenario"]["as"] {
        Value::Object(who) => who.get("name").and_then(Value::as_str).map(|n| format!(" as {n}")).unwrap_or_default(),
        // A request with no one signed in; a function or a job is called by nobody.
        Value::Null if entry["kind"] == "http" => " as nobody signed in".to_string(),
        _ => String::new(),
    };
    let mut lines = Vec::new();
    match outcome["kind"].as_str() {
        Some("response") => {
            lines.push(format!("{} {title}{caller}", outcome["status"]));
            if !outcome["body"].is_null() {
                let body = outcome["body"].to_string();
                lines.push(format!("Body: {}", clip(&body, 300)));
            }
        }
        Some("returned") => {
            lines.push(format!("{title}{caller}: gives back {}", outcome["shown"].as_str().map(String::from).unwrap_or_else(|| clip(&outcome["value"].to_string(), 300))));
        }
        Some("failed") => {
            let status = outcome["status"].as_u64().map(|s| format!("{s} ")).unwrap_or_default();
            lines.push(format!("{status}{title}{caller}: fails: {}", outcome["message"].as_str().unwrap_or_default()));
        }
        Some(other) => lines.push(format!("{title}{caller}: {other}")),
        None => lines.push(format!("{title}{caller}")),
    }
    let effects = &data["effects"];
    let mut would = Vec::new();
    for w in effects["writes"].as_array().into_iter().flatten() {
        would.push(format!("{} {} #{}", w["what"].as_str().unwrap_or_default(), w["model"].as_str().unwrap_or_default(), w["id"]));
    }
    for t in effects["told"].as_array().into_iter().flatten() {
        would.push(format!("{} to {}", t["notification"].as_str().unwrap_or("a mail"), t["to"].as_str().unwrap_or_default()));
    }
    for j in effects["jobs"].as_array().into_iter().flatten() {
        would.push(format!("job {}", j["job"].as_str().unwrap_or_default()));
    }
    if !would.is_empty() {
        lines.push(format!("Would have: {}.", shortened(&would, 8)));
    }
    let pretended: Vec<String> = data["pretended"].as_array().into_iter().flatten().filter_map(|p| p["function"].as_str()).map(String::from).collect();
    if !pretended.is_empty() {
        lines.push(format!("Stood in for: {}.", pretended.join(", ")));
    }
    lines
}

fn counts(counts: &Value) -> String {
    let parts: Vec<String> = counts
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, n)| n.as_u64().is_some_and(|n| n > 0))
        .map(|(k, n)| {
            let what = k.replace('_', " ");
            // The counts are named in the plural: `1 model`, `2 models`.
            let what = if n == 1 { what.trim_end_matches('s').to_string() } else { what };
            format!("{n} {what}")
        })
        .collect();
    if parts.is_empty() {
        "nothing in it yet".into()
    } else {
        parts.join(", ")
    }
}

fn plan_counts(plan: &Value) -> String {
    let s = &plan["summary"];
    let n = |key: &str| s[key].as_u64().unwrap_or(0);
    let mut out = format!("{} to create, {} to update, {} to delete, {} unchanged", n("create"), n("update"), n("delete"), n("unchanged"));
    if n("conflict") > 0 {
        out.push_str(&format!(", {} in conflict", n("conflict")));
    }
    out.push('.');
    out
}

fn shortened(items: &[String], most: usize) -> String {
    let mut out = items.iter().take(most).cloned().collect::<Vec<_>>().join("; ");
    if items.len() > most {
        out.push_str(&format!("; and {} more", items.len() - most));
    }
    out
}

fn clip(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_string();
    }
    format!("{}…", text.chars().take(most).collect::<String>())
}

/// Any other answer in one line: its scalars, and how many of each list.
fn outline(data: &Value) -> String {
    let Some(map) = data.as_object() else { return clip(&data.to_string(), 300) };
    let parts: Vec<String> = map
        .iter()
        .filter(|(k, _)| !matches!(k.as_str(), "ok" | "more" | "notes"))
        .map(|(k, v)| match v {
            Value::Array(items) => format!("{k}: {}", items.len()),
            Value::Object(m) => format!("{k}: {} keys", m.len()),
            Value::String(s) => format!("{k}: {}", clip(s, 80)),
            other => format!("{k}: {other}"),
        })
        .collect();
    if parts.is_empty() {
        "Done.".into()
    } else {
        parts.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dry_run_is_summarised_and_its_status_comes_first() {
        let data = json!({
            "ok": true,
            "entry": {"kind": "http", "method": "POST", "address": "/api/v1/orders/1/pay"},
            "scenario": {"as": {"id": 1, "name": "Ada"}, "users": [{"id": 1}], "records": {"Order": [{"id": 1}]}},
            "outcome": {"kind": "response", "status": 200, "body": {"data": {"id": 1}}},
            "effects": {"writes": [{"what": "updated", "model": "Order", "id": 1}], "told": [], "jobs": [{"job": "SendReceipt"}]},
            "pretended": [{"function": "send_receipt"}],
            "records": {"Order": [{"id": 1}]},
            "set_off": {"mail": [{"to": ["ada@example.com"], "subject": "Paid", "text": "Hi Ada.", "html": "<html>…</html>"}]},
        });
        let shaped = shape("try", &Map::new(), data);
        assert!(shaped["records"].is_null() && shaped["scenario"]["records"].is_null() && shaped["scenario"]["users"].is_null());
        assert!(shaped["set_off"]["mail"][0].get("html").is_none() && shaped["set_off"]["mail"][0]["text"] == "Hi Ada.");
        assert!(shaped["more"].as_str().unwrap().contains("each mail's HTML") && shaped["more"].as_str().unwrap().contains("verbose: true"));
        let text = headline("try", true, &shaped);
        assert_eq!(text.lines().next().unwrap(), "200 POST /api/v1/orders/1/pay as Ada");
        assert!(text.contains("Would have: updated Order #1; job SendReceipt."), "{text}");
        assert!(text.contains("Stood in for: send_receipt."), "{text}");
    }

    #[test]
    fn a_large_plan_lists_what_changes_and_counts_what_is_new() {
        let mut files: Vec<Value> = (0..40).map(|i| json!({"path": format!("app/F{i}.php"), "action": "create"})).collect();
        files.push(json!({"path": "app/Models/Order.php", "action": "update"}));
        let data = json!({"ok": true, "files": files, "schema": [{"text": "drop column orders.note", "destructive": true}], "api": [],
            "summary": {"create": 40, "update": 1, "delete": 0, "unchanged": 3, "conflict": 0}});
        let shaped = shape("plan", &Map::new(), data);
        assert_eq!(shaped["files"], json!([{"path": "app/Models/Order.php", "action": "update"}]));
        let text = headline("plan", true, &shaped);
        assert!(text.starts_with("40 to create, 1 to update, 0 to delete, 3 unchanged."), "{text}");
        assert!(text.contains("Schema: drop column orders.note (destructive)"), "{text}");
        // A small plan is left whole.
        let small = json!({"ok": true, "files": [{"path": "a", "action": "create"}], "summary": {}});
        assert_eq!(shape("plan", &Map::new(), small.clone()), small);
    }

    #[test]
    fn a_refusal_is_never_cut_and_says_where_and_how_to_fix() {
        let data = json!({"ok": false, "diagnostics": [{"code": "action", "message": "unknown standard function `is.not_equal`", "file": "highlevel/actions/Pay.json", "at": "Pay: steps.1", "help": null}]});
        assert_eq!(shape("plan", &Map::new(), data.clone()), data);
        let text = headline("add_action", false, &data);
        assert_eq!(text, "error[action]: unknown standard function `is.not_equal`\n  --> highlevel/actions/Pay.json: Pay: steps.1\n1 problem found. Nothing was changed.");
        // A file the refused edit would have made is not named; a line is given where it is known.
        let data = json!({"ok": false, "diagnostics": [
            {"code": "model", "message": "unknown type `txt`", "file": "", "at": "Order: fields.note", "help": "did you mean `text`?"},
            {"code": "json", "message": "expected `,`", "file": "highlevel/models/Order.json", "at": "", "line": 3, "col": 7, "help": null},
        ]});
        let text = headline("add_model", false, &data);
        assert!(text.contains("unknown type `txt`\n  --> Order: fields.note\n  = help: did you mean `text`?\n"), "{text}");
        assert!(text.contains("expected `,`\n  --> highlevel/models/Order.json:3:7\n2 problems found."), "{text}");
    }

    #[test]
    fn a_status_with_no_plan_says_why() {
        let data = json!({"ok": true, "app": "shop", "targets": ["php"], "counts": {"models": 1, "jobs": 0}, "generated_files": 3, "pending": null,
            "plan_errors": [{"code": "schema", "message": "new field `orders.note` is required but has no default", "help": "make it optional"}]});
        assert_eq!(headline("status", true, &data), "shop (php): 1 model.\n3 generated files.\nNo plan: new field `orders.note` is required but has no default\n  = help: make it optional");
    }

    #[test]
    fn a_status_says_what_is_pending_and_not_what_is_unchanged() {
        let status = |summary: Value| json!({"ok": true, "app": "shop", "targets": ["go"], "counts": {"models": 1}, "generated_files": 56, "pending": {"summary": summary}});
        let text = headline("status", true, &status(json!({"create": 0, "update": 0, "delete": 0, "unchanged": 55, "conflict": 0})));
        assert_eq!(text, "shop (go): 1 model.\n56 generated files.\nPending: nothing. The generated code matches the app's entries.");
        let text = headline("status", true, &status(json!({"create": 2, "update": 1, "delete": 0, "unchanged": 52, "conflict": 1})));
        assert!(text.ends_with("\nPending: 2 to create, 1 to update, 0 to delete, 1 in conflict. `plan` lists them."), "{text}");
    }

    #[test]
    fn a_files_difference_is_given_whole_up_to_a_limit() {
        let lines: Vec<String> = (0..HUNK_LINES + 5).map(|i| format!("+line {i}")).collect();
        let text = hunks(&json!({"path": "a.go", "same": false, "diff": lines})).unwrap();
        assert!(text.starts_with("+line 0\n+line 1\n") && text.ends_with("\n… and 5 more lines, in `diff`."), "{text}");
        assert_eq!(hunks(&json!({"path": "a.go", "same": true, "diff": []})), None);
        // Only a file's difference: the whole project's is in the data.
        assert_eq!(hunks(&json!({"diff": ["+x"]})), None);
    }

    #[test]
    fn an_edit_says_what_it_did() {
        let data = json!({"ok": true, "files": ["highlevel/models/Order.json"], "deleted": [], "added": "model Order", "notes": ["a note"]});
        assert_eq!(headline("add_model", true, &data), "Added model Order: highlevel/models/Order.json.\nNote: a note");
    }
}
