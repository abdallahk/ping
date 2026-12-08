//! A Postman collection of an API version, made from its OpenAPI document,
//! so that the two always say the same.
//!
//! Each tag is a folder and each operation a request in it, with its path's
//! values as variables, its query's as switched-off parameters, and a body
//! made from its schema. The collection signs in once: signing in, or
//! registering, keeps the token it answers with for every other request.

use serde_json::{json, Map, Value};

/// Where Laravel's own server answers, until the person says otherwise.
pub const BASE_URL: &str = "http://localhost:8000";

const SCHEMA: &str = "https://schema.getpostman.com/json/collection/v2.1.0/collection.json";
const METHODS: [&str; 5] = ["get", "post", "put", "patch", "delete"];

pub fn collection(doc: &Value) -> Value {
    let tags: Vec<&Value> = doc["tags"].as_array().map(|t| t.iter().collect()).unwrap_or_default();
    let mut folders: Vec<(String, Option<String>, Vec<Value>)> = tags.iter().map(|t| (t["name"].as_str().unwrap_or("").to_string(), t["description"].as_str().map(str::to_string), Vec::new())).collect();
    let signs_in = doc["components"]["securitySchemes"]["token"].is_object();
    for (path, item) in doc["paths"].as_object().into_iter().flatten() {
        for method in METHODS {
            let Some(op) = item.get(method) else { continue };
            let tag = op["tags"][0].as_str().unwrap_or("").to_string();
            let request = request(doc, path, method, op, signs_in);
            match folders.iter_mut().find(|(name, _, _)| *name == tag) {
                Some((_, _, items)) => items.push(request),
                None => folders.push((tag, None, vec![request])),
            }
        }
    }
    let item: Vec<Value> = folders
        .into_iter()
        .filter(|(_, _, items)| !items.is_empty())
        .map(|(name, description, items)| {
            let mut folder = json!({ "name": name, "item": items });
            if let Some(description) = description {
                folder["description"] = Value::from(description);
            }
            folder
        })
        .collect();
    let title = doc["info"]["title"].as_str().unwrap_or("API");
    let version = doc["info"]["version"].as_str().unwrap_or("");
    let mut out = json!({
        "info": {
            "name": format!("{title} {version}").trim().to_string(),
            "description": "Made by Highlevel from the app's OpenAPI document. Set `baseUrl` to where the app answers.",
            "schema": SCHEMA,
        },
        "item": item,
        "variable": [{ "key": "baseUrl", "value": BASE_URL, "type": "string" }],
    });
    if signs_in {
        out["auth"] = json!({ "type": "bearer", "bearer": [{ "key": "token", "value": "{{token}}", "type": "string" }] });
        if let Some(variables) = out["variable"].as_array_mut() {
            variables.push(json!({ "key": "token", "value": "", "type": "string" }));
        }
    }
    out
}

fn request(doc: &Value, path: &str, method: &str, op: &Value, signs_in: bool) -> Value {
    let parameters: Vec<&Value> = op["parameters"].as_array().map(|p| p.iter().collect()).unwrap_or_default();
    let segments: Vec<String> = path.trim_start_matches('/').split('/').map(|s| s.strip_prefix('{').and_then(|s| s.strip_suffix('}')).map_or_else(|| s.to_string(), |name| format!(":{name}"))).collect();
    let mut variables = Vec::new();
    let mut query = Vec::new();
    for p in &parameters {
        let name = p["name"].as_str().unwrap_or("");
        let value = example(doc, &p["schema"], 0);
        let mut entry = json!({ "key": name, "value": text_of(&value) });
        if let Some(description) = p["description"].as_str() {
            entry["description"] = Value::from(description);
        }
        match p["in"].as_str() {
            Some("path") => variables.push(entry),
            Some("query") => {
                // What a list may be asked for is there to switch on, not sent unasked.
                if p["required"] != true {
                    entry["disabled"] = Value::Bool(true);
                }
                query.push(entry);
            }
            _ => {}
        }
    }
    let shown_query: Vec<String> = query.iter().filter(|q| q["disabled"] != true).map(|q| format!("{}={}", q["key"].as_str().unwrap_or(""), q["value"].as_str().unwrap_or(""))).collect();
    let raw = format!("{{{{baseUrl}}}}/{}{}", segments.join("/"), if shown_query.is_empty() { String::new() } else { format!("?{}", shown_query.join("&")) });
    let mut url = json!({ "raw": raw, "host": ["{{baseUrl}}"], "path": segments });
    if !query.is_empty() {
        url["query"] = Value::Array(query);
    }
    if !variables.is_empty() {
        url["variable"] = Value::Array(variables);
    }
    let mut header = vec![json!({ "key": "Accept", "value": "application/json" })];
    let mut req = json!({ "method": method.to_uppercase(), "header": [], "url": url });
    let content = &op["requestBody"]["content"];
    if let Some(schema) = content.get("application/json").map(|c| &c["schema"]) {
        header.push(json!({ "key": "Content-Type", "value": "application/json" }));
        let body = serde_json::to_string_pretty(&example(doc, schema, 0)).unwrap_or_default();
        req["body"] = json!({ "mode": "raw", "raw": body, "options": { "raw": { "language": "json" } } });
    } else if let Some(schema) = content.get("multipart/form-data").map(|c| &c["schema"]) {
        // A file goes as a form does: each field a part, and a file a file to pick.
        let schema = resolved(doc, schema);
        let form: Vec<Value> = schema["properties"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(key, field)| {
                let field = resolved(doc, field);
                if field["format"] == "binary" {
                    json!({ "key": key, "type": "file", "src": [] })
                } else {
                    json!({ "key": key, "type": "text", "value": text_of(&example(doc, field, 1)) })
                }
            })
            .collect();
        req["body"] = json!({ "mode": "formdata", "formdata": form });
    }
    req["header"] = Value::Array(header);
    let mut said = Vec::new();
    for key in ["summary", "description"] {
        if let Some(text) = op[key].as_str() {
            said.push(text.to_string());
        }
    }
    if !said.is_empty() {
        req["description"] = Value::from(said.join("\n\n"));
    }
    // Signing in and registering need no token; the rest take the collection's.
    if signs_in && op["security"] == json!([]) {
        req["auth"] = json!({ "type": "noauth" });
    }
    let name = op["summary"].as_str().unwrap_or(path).to_string();
    let mut item = json!({ "name": name, "request": req, "response": [] });
    if signs_in && matches!(op["operationId"].as_str(), Some("login" | "register")) {
        item["event"] = json!([{
            "listen": "test",
            "script": {
                "type": "text/javascript",
                "exec": [
                    "// Keep the token for the collection's other requests.",
                    "const token = pm.response.json()?.data?.token;",
                    "if (token) pm.collectionVariables.set('token', token);",
                ],
            },
        }]);
    }
    item
}

/// A schema, with a reference followed to what it names.
fn resolved<'a>(doc: &'a Value, schema: &'a Value) -> &'a Value {
    match schema["$ref"].as_str().and_then(|r| r.strip_prefix("#/")) {
        Some(at) => doc.pointer(&format!("/{at}")).unwrap_or(&Value::Null),
        None => schema,
    }
}

/// A value a schema takes, to start from: its default, its first choice, or one of its type.
fn example(doc: &Value, schema: &Value, depth: usize) -> Value {
    let schema = resolved(doc, schema);
    if depth > 6 {
        return Value::Null;
    }
    if let Some(value) = schema.get("default") {
        return value.clone();
    }
    if let Some(first) = schema["enum"].as_array().and_then(|e| e.first()) {
        return first.clone();
    }
    let kind = match &schema["type"] {
        Value::String(kind) => kind.as_str(),
        Value::Array(kinds) => kinds.iter().filter_map(Value::as_str).find(|k| *k != "null").unwrap_or("null"),
        _ if schema["properties"].is_object() => "object",
        _ => "string",
    };
    let at_least = |fallback: f64| schema["minimum"].as_f64().map_or(fallback, |m| m.max(fallback));
    match kind {
        "object" => {
            let mut out = Map::new();
            for (key, field) in schema["properties"].as_object().into_iter().flatten() {
                let value = example(doc, field, depth + 1);
                out.insert(key.clone(), if value == "" { named(key).map_or(value, Value::from) } else { value });
            }
            Value::Object(out)
        }
        "array" => {
            let item = example(doc, &schema["items"], depth + 1);
            if item.is_null() {
                json!([])
            } else {
                json!([item])
            }
        }
        "integer" => json!(at_least(1.0) as i64),
        "number" => json!(at_least(1.0)),
        "boolean" => json!(true),
        "null" => Value::Null,
        _ => Value::from(match schema["format"].as_str() {
            Some("email") => "ada@example.com",
            Some("date-time") => "2026-01-15T09:30:00Z",
            Some("date") => "2026-01-15",
            Some("time") => "09:30",
            Some("uri") => "https://example.com",
            Some("uuid") => "00000000-0000-4000-8000-000000000000",
            _ => "",
        }),
    }
}

/// What a field of a well-known name is filled in with, so that signing in
/// and registering can be sent as they come.
fn named(key: &str) -> Option<&'static str> {
    Some(match key {
        "name" => "Ada Lovelace",
        "password" | "password_confirmation" => "password",
        "device_name" => "postman",
        _ => return None,
    })
}

fn text_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::{load, Files};

    fn shop() -> Value {
        let mut files = Files::new();
        files.insert(
            "highlevel/app.json".into(),
            r#"[
                {"kind": "app", "name": "shop", "primitives": {"search": "database"}, "apis": [{"version": "v1", "auth": "token"}]},
                {"kind": "model", "name": "Customer", "fields": [{"name": "name", "type": "text"}, {"name": "email", "type": "email"}]},
                {"kind": "model", "name": "Order", "searchable": ["note"], "fields": [
                    {"name": "status", "type": "enum", "values": ["draft", "paid"], "default": "draft"},
                    {"name": "total", "type": "money", "min": 0},
                    {"name": "note", "type": "longtext", "optional": true},
                    {"name": "customer", "type": "belongs_to", "model": "Customer"}]},
                {"kind": "policy", "name": "OrderPolicy", "model": "Order", "rules": {"list": ["public"], "create": ["role:admin"], "show": ["authenticated"]}},
                {"kind": "request", "name": "StoreOrderRequest", "api": "v1", "model": "Order", "operation": "create", "fields": ["status", "total", "note", "customer"]},
                {"kind": "resource", "name": "OrderResource", "api": "v1", "model": "Order", "fields": ["id", "status", "total", "note", "customer.name"]},
                {"kind": "controller", "name": "OrderController", "api": "v1", "model": "Order", "operations": ["list", "show", "create"],
                 "resource": "OrderResource", "requests": {"create": "StoreOrderRequest"}, "filters": ["status", "customer"], "sorts": ["total"]},
                {"kind": "glossary", "terms": {"Order": "A purchase."}}
            ]"#
            .into(),
        );
        let (source, problems) = load(&files);
        assert!(problems.is_empty(), "{problems:?}");
        let app = crate::app::from_source(&source).unwrap();
        collection(&crate::gen::openapi::document(&app, &app.apis[0]))
    }

    fn named<'a>(items: &'a Value, name: &str) -> &'a Value {
        items.as_array().unwrap().iter().find(|i| i["name"] == name).unwrap_or_else(|| panic!("no {name} in {items}"))
    }

    #[test]
    fn each_tag_is_a_folder_and_each_operation_a_request_in_it() {
        let c = shop();
        assert_eq!(c["info"]["name"], "shop API v1");
        assert_eq!(c["info"]["schema"], SCHEMA);
        let folders: Vec<&str> = c["item"].as_array().unwrap().iter().map(|f| f["name"].as_str().unwrap()).collect();
        assert_eq!(folders, ["Auth", "Order"]);
        assert_eq!(named(&c["item"], "Order")["description"], "A purchase.");
        assert_eq!(c["variable"], json!([{ "key": "baseUrl", "value": BASE_URL, "type": "string" }, { "key": "token", "value": "", "type": "string" }]));
        assert_eq!(c["auth"]["bearer"][0]["value"], "{{token}}");

        let orders = &named(&c["item"], "Order")["item"];
        let list = &named(orders, "List orders")["request"];
        assert_eq!(list["method"], "GET");
        assert_eq!(list["url"]["raw"], "{{baseUrl}}/api/v1/orders");
        assert_eq!(list["url"]["path"], json!(["api", "v1", "orders"]));
        let query: Vec<(&str, bool)> = list["url"]["query"].as_array().unwrap().iter().map(|q| (q["key"].as_str().unwrap(), q["disabled"] == true)).collect();
        assert_eq!(query, [("search", true), ("status", true), ("customer", true), ("sort", true), ("per_page", true), ("page", true)]);
    }

    #[test]
    fn a_request_has_its_path_values_body_and_sign_in() {
        let c = shop();
        let orders = &named(&c["item"], "Order")["item"];
        let show = &named(orders, "Show one order")["request"];
        assert_eq!(show["url"]["raw"], "{{baseUrl}}/api/v1/orders/:id");
        assert_eq!(show["url"]["variable"], json!([{ "key": "id", "value": "1" }]));
        assert!(show.get("auth").is_none(), "the collection's token is used");

        let create = &named(orders, "Create one order")["request"];
        assert_eq!(create["header"], json!([{ "key": "Accept", "value": "application/json" }, { "key": "Content-Type", "value": "application/json" }]));
        let body: Value = serde_json::from_str(create["body"]["raw"].as_str().unwrap()).unwrap();
        assert_eq!(body, json!({ "status": "draft", "total": 1.0, "note": "", "customer_id": 1 }));
        assert_eq!(create["description"], "Create one order\n\nAllowed: role:admin.");

        let auth = &named(&c["item"], "Auth")["item"];
        let login = named(auth, "Sign in");
        assert_eq!(login["request"]["auth"], json!({ "type": "noauth" }));
        let sent: Value = serde_json::from_str(login["request"]["body"]["raw"].as_str().unwrap()).unwrap();
        assert_eq!(sent, json!({ "email": "ada@example.com", "password": "password", "device_name": "postman" }));
        assert!(login["event"][0]["script"]["exec"].as_array().unwrap().iter().any(|l| l.as_str().unwrap().contains("pm.collectionVariables.set('token', token)")));
        assert!(named(auth, "The signed-in user").get("event").is_none());
    }
}
