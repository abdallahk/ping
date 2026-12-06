//! The OpenAPI document of each API version. It is worked out from the
//! manifest alone, so it is the same whatever language the app is generated in.

use serde_json::{json, Map, Value};

use super::GenFile;
use crate::app::{ApiInfo, AppManifest, EntityInfo, FieldInfo, RequestInfo, ResourceInfo, Route};
use crate::names::{studly, table_name};

/// Where a version's document is written, from the project root.
pub fn path(version: &str) -> String {
    format!("openapi/{version}.json")
}

pub fn generate(app: &AppManifest) -> Vec<GenFile> {
    app.apis
        .iter()
        .map(|api| {
            let text = serde_json::to_string_pretty(&document(app, api)).unwrap_or_default();
            GenFile::new(path(&api.version), text + "\n").of("routes", &api.version)
        })
        .collect()
}

fn reference(kind: &str, name: &str) -> Value {
    json!({ "$ref": format!("#/components/{kind}/{name}") })
}

/// A type that may also be null.
fn nullable(mut schema: Value) -> Value {
    if let Some(Value::String(ty)) = schema.get("type").cloned() {
        schema["type"] = json!([ty, "null"]);
    }
    schema
}

fn number(text: &Option<String>) -> Option<Value> {
    let text = text.as_deref()?;
    text.parse::<i64>().map(Value::from).ok().or_else(|| text.parse::<f64>().map(Value::from).ok())
}

fn described(mut schema: Value, app: &AppManifest, key: &str) -> Value {
    if let Some(text) = app.term(key) {
        schema["description"] = Value::from(text);
    }
    schema
}

/// A field as a response shows it.
fn shown(app: &AppManifest, e: Option<&EntityInfo>, entity: &str, name: &str) -> Value {
    let Some(f) = e.and_then(|e| e.field(name)) else {
        return match name {
            "id" => json!({ "type": "integer" }),
            "created_at" | "updated_at" => json!({ "type": ["string", "null"], "format": "date-time" }),
            "role" => json!({ "type": ["string", "null"] }),
            "email" => json!({ "type": "string", "format": "email" }),
            _ => json!({ "type": "string" }),
        };
    };
    let schema = match f.kind.as_str() {
        "integer" | "belongs_to" => json!({ "type": "integer" }),
        // A decimal is sent as text, so that no digit is lost on the way: "19.90".
        "decimal" | "money" => json!({ "type": "string", "format": "decimal" }),
        "boolean" => json!({ "type": "boolean" }),
        "date" => json!({ "type": "string", "format": "date" }),
        "datetime" => json!({ "type": "string", "format": "date-time" }),
        "email" => json!({ "type": "string", "format": "email" }),
        "enum" => json!({ "type": "string", "enum": f.values }),
        _ => json!({ "type": "string" }),
    };
    let schema = if f.optional { nullable(schema) } else { schema };
    described(schema, app, &format!("{entity}.{name}"))
}

/// A field as a request takes it, with the limits its validation applies.
fn taken(app: &AppManifest, entity: &str, f: &FieldInfo) -> Value {
    let mut schema = match f.kind.as_str() {
        "integer" | "belongs_to" => json!({ "type": "integer" }),
        "decimal" | "money" => json!({ "type": "number" }),
        "boolean" => json!({ "type": "boolean" }),
        "date" => json!({ "type": "string", "format": "date" }),
        "datetime" => json!({ "type": "string", "format": "date-time" }),
        "email" => json!({ "type": "string", "format": "email", "maxLength": 255 }),
        "enum" => json!({ "type": "string", "enum": f.values }),
        "text" => json!({ "type": "string", "maxLength": 255 }),
        _ => json!({ "type": "string" }),
    };
    let text = matches!(f.kind.as_str(), "text" | "longtext" | "email");
    let (low, high) = if text { ("minLength", "maxLength") } else { ("minimum", "maximum") };
    if f.kind != "enum" && f.kind != "belongs_to" {
        if let Some(min) = number(&f.min) {
            schema[low] = min;
        }
        if let Some(max) = number(&f.max) {
            schema[high] = max;
        }
    }
    if let Some(default) = &f.default {
        schema["default"] = default.clone();
    }
    let schema = if f.optional { nullable(schema) } else { schema };
    described(schema, app, &format!("{entity}.{}", f.name))
}

fn object(properties: Map<String, Value>, required: Vec<String>) -> Value {
    let mut schema = json!({ "type": "object", "properties": properties });
    if !required.is_empty() {
        schema["required"] = json!(required);
    }
    schema
}

fn resource_schema(app: &AppManifest, r: &ResourceInfo) -> Value {
    let entity = app.entity(&r.entity);
    let mut properties = Map::new();
    for path in &r.fields {
        match path.split_once('.') {
            None => {
                properties.insert(path.clone(), shown(app, entity, &r.entity, path));
            }
            // `customer.name`: one field of the record a relation points to.
            Some((head, rest)) => {
                let relation = entity.and_then(|e| e.field(head));
                let target = relation.and_then(|f| f.target.clone()).unwrap_or_default();
                let optional = relation.is_some_and(|f| f.optional);
                let inner = shown(app, app.entity(&target), &target, rest);
                // Every field of a relation that is not set is null.
                let inner = if optional { nullable(inner) } else { inner };
                let slot = properties.entry(head.to_string()).or_insert_with(|| json!({ "type": "object", "properties": {} }));
                slot["properties"][rest] = inner;
            }
        }
    }
    let required: Vec<String> = properties.keys().cloned().collect();
    described(object(properties, required), app, &r.entity)
}

fn request_schema(app: &AppManifest, r: &RequestInfo) -> Value {
    let entity = app.entity(&r.entity);
    let mut properties = Map::new();
    let mut required = Vec::new();
    for f in r.fields.iter().filter_map(|name| entity?.field(name)) {
        let Some(column) = &f.column else { continue };
        if r.operation == "create" && !f.optional && f.default.is_none() {
            required.push(column.clone());
        }
        properties.insert(column.clone(), taken(app, &r.entity, f));
    }
    object(properties, required)
}

fn user_schema(app: &AppManifest) -> Value {
    let mut properties = Map::new();
    let mut names = vec!["id", "name", "email"];
    if app.uses_roles() {
        names.push("role");
    }
    for name in &names {
        properties.insert(name.to_string(), shown(app, None, "User", name));
    }
    object(properties, names.iter().map(|n| n.to_string()).collect())
}

fn words(name: &str) -> String {
    crate::names::snake(name).replace('_', " ")
}

fn data(schema: Value) -> Value {
    json!({ "type": "object", "properties": { "data": schema }, "required": ["data"] })
}

fn body(schema: Value) -> Value {
    json!({ "content": { "application/json": { "schema": schema } } })
}

fn answer(description: &str, schema: Value) -> Value {
    json!({ "description": description, "content": body(schema)["content"] })
}

/// A query parameter for one of a list's filters.
fn filter(e: Option<&EntityInfo>, name: &str) -> Value {
    let field = e.and_then(|e| e.field(name));
    let schema = match field.map(|f| f.kind.as_str()).unwrap_or_default() {
        "integer" | "belongs_to" => json!({ "type": "integer" }),
        "decimal" | "money" => json!({ "type": "number" }),
        "boolean" => json!({ "type": "boolean" }),
        "date" | "datetime" => json!({ "type": "string", "format": "date" }),
        "enum" => json!({ "type": "string", "enum": field.map(|f| f.values.clone()).unwrap_or_default() }),
        _ => json!({ "type": "string" }),
    };
    let what = match field.and_then(|f| f.target.as_deref()) {
        Some(target) => format!("Only records whose `{name}` is the {} with this id.", words(target)),
        None => format!("Only records with this `{name}`."),
    };
    json!({ "name": name, "in": "query", "required": false, "description": what, "schema": schema })
}

fn operation(app: &AppManifest, api: &ApiInfo, route: &Route) -> Value {
    let entity = app.entity(&route.entity);
    let controller = app.controllers.iter().find(|c| c.api == route.api && c.name == route.controller);
    let shape = controller.map(|c| reference("schemas", &c.resource));
    let input = |op: &str| controller.and_then(|c| c.requests.get(op)).map(|name| reference("schemas", name));
    let one = words(&route.entity);
    let many = words(&table_name(&route.entity));
    let signed_in = data(json!({
        "type": "object",
        "properties": { "token": { "type": "string" }, "user": reference("schemas", "User") },
        "required": ["token", "user"],
    }));

    let (id, summary) = match route.operation.as_str() {
        "list" => (format!("list{}", studly(&table_name(&route.entity))), format!("List {many}")),
        "show" => (format!("show{}", route.entity), format!("Show one {one}")),
        "create" => (format!("create{}", route.entity), format!("Create one {one}")),
        "update" => (format!("update{}", route.entity), format!("Change one {one}")),
        "delete" => (format!("delete{}", route.entity), format!("Delete one {one}")),
        "register" => ("register".to_string(), "Create an account and sign in".to_string()),
        "login" => ("login".to_string(), "Sign in".to_string()),
        "logout" => ("logout".to_string(), "Sign out".to_string()),
        _ => ("me".to_string(), "The signed-in user".to_string()),
    };
    let auth = route.controller == crate::app::AUTH_CONTROLLER;

    let mut parameters = Vec::new();
    if route.path.contains("{id}") {
        parameters.push(json!({ "name": "id", "in": "path", "required": true, "schema": { "type": "integer" } }));
    }
    if route.operation == "list" {
        if route.search {
            let fields = entity.map(|e| e.searchable.join(", ")).unwrap_or_default();
            parameters.push(json!({
                "name": "search", "in": "query", "required": false,
                "description": format!("Only records that match this text. Looks in: {fields}. The best match comes first unless `sort` is given."),
                "schema": { "type": "string", "maxLength": 255 },
            }));
        }
        for name in &route.filters {
            parameters.push(filter(entity, name));
        }
        if !route.sorts.is_empty() {
            let values: Vec<String> = route.sorts.iter().flat_map(|s| [s.clone(), format!("-{s}")]).collect();
            parameters.push(json!({
                "name": "sort", "in": "query", "required": false,
                "description": "The field to order by; a leading `-` reverses the order.",
                "schema": { "type": "string", "enum": values },
            }));
        }
        parameters.push(json!({
            "name": "per_page", "in": "query", "required": false,
            "schema": { "type": "integer", "minimum": 1, "maximum": 100, "default": 25 },
        }));
        parameters.push(json!({ "name": "page", "in": "query", "required": false, "schema": { "type": "integer", "minimum": 1, "default": 1 } }));
    }

    let mut responses = Map::new();
    let record = || data(shape.clone().unwrap_or_else(|| json!({})));
    match route.operation.as_str() {
        "list" => {
            let page = json!({
                "type": "object",
                "properties": {
                    "data": { "type": "array", "items": shape.clone().unwrap_or_else(|| json!({})) },
                    "links": { "type": "object" },
                    "meta": reference("schemas", "PageMeta"),
                },
                "required": ["data", "links", "meta"],
            });
            responses.insert("200".into(), answer(&format!("One page of {many}."), page));
        }
        "show" => drop(responses.insert("200".into(), answer(&format!("The {one}."), record()))),
        "create" => drop(responses.insert("201".into(), answer(&format!("The {one} that was created."), record()))),
        "update" => drop(responses.insert("200".into(), answer(&format!("The {one} as it is now."), record()))),
        "delete" => drop(responses.insert("204".into(), json!({ "description": format!("The {one} is gone.") }))),
        "register" => drop(responses.insert("201".into(), answer("The new account, and a token for it.", signed_in.clone()))),
        "login" => drop(responses.insert("200".into(), answer("A token, and the user it belongs to.", signed_in.clone()))),
        "logout" => drop(responses.insert("204".into(), json!({ "description": "The token no longer works." }))),
        _ => drop(responses.insert("200".into(), answer("The user the token belongs to.", data(reference("schemas", "User"))))),
    }
    if route.auth == "token" {
        responses.insert("401".into(), reference("responses", "Unauthenticated"));
    }
    if !auth && route.allowed != "public" {
        responses.insert("403".into(), reference("responses", "Forbidden"));
    }
    if route.path.contains("{id}") {
        responses.insert("404".into(), reference("responses", "NotFound"));
    }
    let checked = matches!(route.operation.as_str(), "create" | "update" | "register" | "login")
        || (route.operation == "list" && (route.search || !route.filters.is_empty()));
    if checked {
        responses.insert("422".into(), reference("responses", "Invalid"));
    }
    if route.middleware.iter().any(|m| m == crate::app::THROTTLE) {
        responses.insert("429".into(), reference("responses", "TooManyRequests"));
    }

    let mut op = json!({
        "operationId": id,
        "tags": [if auth { "Auth" } else { route.entity.as_str() }],
        "summary": summary,
    });
    if !auth {
        op["description"] = Value::from(format!("Allowed: {}.", route.allowed));
    }
    if api.auth == "token" {
        op["security"] = match route.auth.as_str() {
            "token" => json!([{ "token": [] }]),
            // A guest is let in; a token that is sent still says who is calling.
            "optional" => json!([{}, { "token": [] }]),
            _ => json!([]),
        };
    }
    if !parameters.is_empty() {
        op["parameters"] = Value::Array(parameters);
    }
    let credentials = |extra: Value| {
        let mut properties = json!({
            "email": { "type": "string", "format": "email" },
            "password": { "type": "string" },
            "device_name": { "type": "string", "maxLength": 255, "description": "A name for this sign-in, such as `phone`." },
        });
        let mut required = vec!["email", "password"];
        if let (Some(properties), Value::Object(extra)) = (properties.as_object_mut(), extra) {
            for (key, value) in extra {
                required.push(if key == "name" { "name" } else { "password_confirmation" });
                properties.insert(key, value);
            }
        }
        json!({ "type": "object", "properties": properties, "required": required })
    };
    let request = match route.operation.as_str() {
        "create" | "update" => input(&route.operation),
        "login" => Some(credentials(json!({}))),
        "register" => Some(credentials(json!({
            "name": { "type": "string", "maxLength": 255 },
            "password_confirmation": { "type": "string", "description": "The password again." },
        }))),
        _ => None,
    };
    if let Some(schema) = request {
        let mut request = body(schema);
        request["required"] = Value::Bool(true);
        op["requestBody"] = request;
    }
    op["responses"] = Value::Object(responses);
    op
}

/// The whole document for one API version.
pub fn document(app: &AppManifest, api: &ApiInfo) -> Value {
    let routes: Vec<&Route> = app.routes.iter().filter(|r| r.api == api.version).collect();

    let mut paths = Map::new();
    for route in &routes {
        let item = paths.entry(route.path.clone()).or_insert_with(|| json!({}));
        item[route.method.to_lowercase()] = operation(app, api, route);
    }

    let mut schemas = Map::new();
    if api.auth == "token" {
        schemas.insert("User".into(), user_schema(app));
    }
    for r in app.resources.iter().filter(|r| r.api == api.version) {
        schemas.insert(r.name.clone(), resource_schema(app, r));
    }
    for r in app.requests.iter().filter(|r| r.api == api.version) {
        schemas.insert(r.name.clone(), request_schema(app, r));
    }
    schemas.insert(
        "PageMeta".into(),
        json!({
            "type": "object",
            "properties": {
                "current_page": { "type": "integer" },
                "per_page": { "type": "integer" },
                "last_page": { "type": "integer" },
                "total": { "type": "integer" },
                "from": { "type": ["integer", "null"] },
                "to": { "type": ["integer", "null"] },
            },
            "required": ["current_page", "per_page", "last_page", "total"],
        }),
    );
    schemas.insert(
        "Error".into(),
        json!({ "type": "object", "properties": { "message": { "type": "string" } }, "required": ["message"] }),
    );
    schemas.insert(
        "Invalid".into(),
        json!({
            "type": "object",
            "properties": {
                "message": { "type": "string" },
                "errors": {
                    "type": "object",
                    "description": "What is wrong with each field, by field name.",
                    "additionalProperties": { "type": "array", "items": { "type": "string" } },
                },
            },
            "required": ["message", "errors"],
        }),
    );

    let error = |description: &str| answer(description, reference("schemas", "Error"));
    let mut responses = Map::new();
    if api.auth == "token" {
        responses.insert("Unauthenticated".into(), error("No token was sent, or it no longer works."));
    }
    responses.insert("Forbidden".into(), error("The caller is not allowed to do this."));
    responses.insert("NotFound".into(), error("There is no such record."));
    responses.insert("Invalid".into(), answer("What was sent is not valid.", reference("schemas", "Invalid")));
    responses.insert("TooManyRequests".into(), error("Too many attempts; try again in a minute."));

    let mut tags = Vec::new();
    if api.auth == "token" {
        tags.push(json!({ "name": "Auth", "description": "Signing in and out." }));
    }
    for route in &routes {
        if route.controller != crate::app::AUTH_CONTROLLER && !tags.iter().any(|t| t["name"] == route.entity.as_str()) {
            tags.push(described(json!({ "name": route.entity }), app, &route.entity));
        }
    }

    let mut components = json!({ "schemas": schemas, "responses": responses });
    if api.auth == "token" {
        components["securitySchemes"] = json!({
            "token": {
                "type": "http",
                "scheme": "bearer",
                "description": format!("The token `POST /api/{}/auth/login` answers with.", api.version),
            }
        });
    }
    json!({
        "openapi": "3.1.0",
        "info": { "title": format!("{} API", app.name), "version": api.version, "x-generator": "highlevel" },
        "tags": tags,
        "paths": paths,
        "components": components,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::{load, Files};

    #[test]
    fn the_document_describes_the_api() {
        let mut files = Files::new();
        files.insert(
            "highlevel/app.json".into(),
            r#"[
                {"kind": "app", "name": "shop", "primitives": {"search": "database"}, "apis": [{"version": "v1", "auth": "token"}]},
                {"kind": "model", "name": "Customer", "fields": [{"name": "name", "type": "text"}]},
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
                {"kind": "glossary", "terms": {"Order": "A purchase.", "Order.total": "What the customer pays."}}
            ]"#
            .into(),
        );
        let (source, problems) = load(&files);
        assert!(problems.is_empty(), "{problems:?}");
        let app = crate::app::from_source(&source).unwrap();
        let doc = document(&app, &app.apis[0]);

        let list = &doc["paths"]["/api/v1/orders"]["get"];
        assert_eq!(list["operationId"], "listOrders");
        let names: Vec<&str> = list["parameters"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["search", "status", "customer", "sort", "per_page", "page"]);
        assert_eq!(list["parameters"][3]["schema"]["enum"], json!(["total", "-total"]));
        // Guests may list, so no token is needed, and none can be missing.
        assert_eq!(list["security"], json!([{}, { "token": [] }]));
        assert!(list["responses"].get("401").is_none() && list["responses"].get("422").is_some());

        let create = &doc["paths"]["/api/v1/orders"]["post"];
        assert_eq!(create["requestBody"]["content"]["application/json"]["schema"]["$ref"], "#/components/schemas/StoreOrderRequest");
        assert_eq!(create["description"], "Allowed: role:admin.");
        let keys: Vec<&String> = create["responses"].as_object().unwrap().keys().collect();
        assert_eq!(keys, ["201", "401", "403", "422"]);
        assert_eq!(doc["paths"]["/api/v1/orders/{id}"]["get"]["parameters"][0]["in"], "path");

        // A request names columns and what is required; a response names fields.
        let input = &doc["components"]["schemas"]["StoreOrderRequest"];
        assert_eq!(input["required"], json!(["total", "customer_id"]));
        assert_eq!(input["properties"]["total"], json!({ "type": "number", "minimum": 0, "description": "What the customer pays." }));
        assert_eq!(input["properties"]["note"]["type"], json!(["string", "null"]));
        let shape = &doc["components"]["schemas"]["OrderResource"];
        assert_eq!(shape["description"], "A purchase.");
        assert_eq!(shape["properties"]["total"]["type"], "string");
        assert_eq!(shape["properties"]["customer"]["properties"]["name"]["type"], "string");

        assert_eq!(doc["paths"]["/api/v1/auth/login"]["post"]["security"], json!([]));
        assert_eq!(doc["components"]["schemas"]["User"]["required"], json!(["id", "name", "email", "role"]));
    }
}
