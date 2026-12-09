//! The conformance suite: the dry runs' cases, played over HTTP against a
//! running app in any language. Every case starts from the same records at
//! the same moment, and what the app answers, the records it keeps, and what
//! a write sets off (the mail it sends, the jobs it starts and the events it
//! announces) are held to what the dry run answers, keeps and sets off. The
//! app's commands are run through the host, and its scheduler is asked what
//! is due at moments that show when each task runs, in its own time zone.
//! Each action's own tests are played through the host as well, each from
//! the records it starts from, as the user it is played as.

use crate::app::AppManifest;
use crate::dry::bell::{self, STORED};
use crate::dry::{play, Scenario, TEST_MOMENT, TOKEN, UUID};
use crate::gen::screens::has_bell;
use serde_json::{json, Map, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

/// The users every app has: not an entity of the app's own.
const USERS: &str = "User";

/// Where a host runs one of the app's commands: `{"name", "args"}`, answered
/// with `{"exit", "output"}`.
pub const COMMAND: &str = "/__highlevel/command";
/// Where a host runs the scheduler at a minute: `{"at"}`, answered with the
/// tasks that started and those of them that failed, `{"due": [name, …],
/// "failed": [name, …]}`.
pub const DUE: &str = "/__highlevel/due";
/// Where a host runs one of the app's actions, as a user: `{"action",
/// "args", "as"}`, each argument as an action's test gives it (a record by
/// its id), the user by id or none. It answers 200 with `{"returns": …}`, a
/// record given back as its id and a list of them as their ids; or, where
/// the action refuses, with the status it refuses with and `{"message"}`.
pub const ACTION: &str = "/__highlevel/action";

/// One request, and what the dry run answers it with.
#[derive(Debug, Clone)]
pub struct Case {
    /// `POST /api/v1/orders/1/pay as Ada Lovelace (admin)`.
    pub name: String,
    pub method: String,
    pub path: String,
    /// The user it is sent as; none for a guest.
    pub who: Option<u64>,
    /// How the user is known: by a token, or signed in on the web pages.
    pub by: By,
    /// What is sent: the body, or the query of a `GET`.
    pub data: Value,
    pub status: u64,
    pub body: Want,
    /// The records afterwards, model by model.
    pub records: Value,
    /// The functions the dry run stood in for: the app runs them for real.
    pub pretended: Vec<String>,
    /// The records it starts from: the sample, or the pages' larger one.
    pub from: From,
    /// Whether an action serves the endpoint, rather than a resource.
    pub action: bool,
    /// A form sent as `multipart/form-data`, files and all, in place of JSON.
    pub form: Option<Vec<(String, Part)>>,
    /// The kind of file the answer is, and the name it is downloaded as.
    pub file: Option<(String, String)>,
    /// What a write sets off, as the dry run sets it off: `{mail, jobs,
    /// events}`. None where it is not held: a read.
    pub set_off: Option<Value>,
    /// A request sent once this one is held, on the records it left, and
    /// held as any case is: a user the command made, signing in.
    pub then: Option<Box<Case>>,
}

/// A part of a form: a text, or a file by its name and what it holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Text(String),
    File(String, Vec<u8>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum By {
    /// A token, as the API is called.
    Token,
    /// Signed in, as a page and its blocks are asked for.
    Web,
    /// Signed in, and asked for as the browser asks for a page once the app
    /// is loaded: an Inertia visit, which takes HTML or Inertia's JSON.
    Page,
    /// Signed in, and loaded in full, as the browser loads an address typed in.
    Browser,
}

/// What a browser accepts for a page it loads in full: `Accept`.
const BROWSER: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";
/// What Inertia accepts for a visit.
const INERTIA: &str = "text/html, application/xhtml+xml";

/// What the body must be.
#[derive(Debug, Clone, PartialEq)]
pub enum Want {
    /// What the dry run gives, as `fits` holds it.
    Body(Value),
    /// Nothing: a block the user may not see.
    Empty,
    /// Anything: only the status is held.
    Any,
    /// Laravel's error page, as it renders one to a browser: HTML with this
    /// title, whose body says this (`403 This action is unauthorized.`).
    Page { title: String, says: String },
}

impl Want {
    /// Laravel's page for what a policy refuses (errors::403), which says why.
    fn refused_page() -> Want {
        Want::Page { title: "Forbidden".into(), says: format!("403 {REFUSED}") }
    }

    /// Laravel's page for what is not there (errors::404), whatever it was.
    fn missing_page() -> Want {
        Want::Page { title: "Not Found".into(), says: "404 Not Found".into() }
    }
}

/// Laravel's words for what a policy refuses.
const REFUSED: &str = "This action is unauthorized.";

#[derive(Debug, Clone, PartialEq)]
pub enum From {
    /// Three records of every model.
    Sample,
    /// The records the pages' tests start from: more of them, made over a year.
    Pages,
    /// The sample as it is at another moment, the clock held there: the
    /// scheduler is asked about a minute with records made just before it.
    At(i64),
    /// The records a test of an action starts from, at the moment it is
    /// played: the sample, with what the test gives in place of it.
    Given { records: Value, now: String },
}

impl Case {
    /// A request that can change records: the app starts again from the records after it.
    pub fn writes(&self) -> bool {
        self.method != "GET"
    }
}

/// Every endpoint, as a guest and as each user of the sample, sending what
/// fits; then a record that is not there, and a write with nothing sent.
pub fn cases(app: &AppManifest) -> Vec<Case> {
    let mut out = Vec::new();
    for route in &app.routes {
        let start = out.len();
        let path = route.path.replace("{id}", "1");
        let entry = vec![route.method.clone(), path.clone()];
        let Ok(first) = play(app, &scenario(app, &entry, Some("guest".into()), None)) else { continue };
        let mut callers: Vec<(Option<u64>, String)> = vec![(None, "a guest".into())];
        for user in first["scenario"]["users"].as_array().into_iter().flatten() {
            if let (Some(id), Some(name)) = (user["id"].as_u64(), user["name"].as_str()) {
                callers.push((Some(id), name.to_string()));
            }
        }
        for (who, name) in callers {
            let played = if who.is_none() { Ok(first.clone()) } else { play(app, &scenario(app, &entry, who.map(|id| id.to_string()), None)) };
            if let Some(case) = played.ok().and_then(|p| case_of(format!("{} {path} as {name}", route.method), &route.method, &path, &p)) {
                out.push(case);
            }
        }
        // By the first user let in, or a guest where none is.
        if route.path.contains("{id}") {
            let missing = route.path.replace("{id}", "999");
            let entry = vec![route.method.clone(), missing.clone()];
            if let Some(case) = play(app, &scenario(app, &entry, None, None)).ok().and_then(|p| case_of(format!("{} {missing}, which is not there", route.method), &route.method, &missing, &p)) {
                out.push(case);
            }
        }
        // A list, read each way it can be, by the first user let in.
        if route.operation == "list" {
            for (how, ask) in list_asks(app, route) {
                if let Some(case) = play(app, &scenario(app, &entry, None, Some(ask))).ok().and_then(|p| case_of(format!("{} {path}, {how}", route.method), &route.method, &path, &p)) {
                    out.push(case);
                }
            }
        }
        // Values a language could read its own way: each is taken, or refused, as in every language.
        if let Some(sent) = first["scenario"]["data"].as_object().filter(|_| matches!(route.method.as_str(), "POST" | "PATCH" | "PUT")) {
            for (how, changed) in odd_values(app, route, sent) {
                let mut data = sent.clone();
                data.extend(changed);
                if let Some(case) = play(app, &scenario(app, &entry, None, Some(Value::Object(data)))).ok().and_then(|p| case_of(format!("{} {path} {how}", route.method), &route.method, &path, &p)) {
                    out.push(case);
                }
            }
        }
        if matches!(route.method.as_str(), "POST" | "PATCH" | "PUT") && first["scenario"]["data"].as_object().is_some_and(|d| !d.is_empty()) {
            if let Some(case) = play(app, &scenario(app, &entry, None, Some(json!({})))).ok().and_then(|p| case_of(format!("{} {path} with nothing sent", route.method), &route.method, &path, &p)) {
                out.push(case);
            }
        }
        for case in &mut out[start..] {
            case.action = route.action.is_some();
        }
    }
    out
}

/// What a list of the API is asked, to read it each way it can be: by each
/// filter, with a value one of the sample records holds; sorted by each
/// column, both ways; searched for a word one of them holds; and a second
/// page.
pub fn list_asks(app: &AppManifest, route: &crate::app::Route) -> Vec<(String, Value)> {
    let records = crate::dry::sample_records(app);
    let second = &records[&route.entity][1];
    let word = |value: &Value| value.as_str().and_then(|t| t.split(|c: char| !c.is_alphanumeric()).find(|w| w.chars().count() >= 3)).map(str::to_lowercase);
    let entity = app.entity(&route.entity);
    let mut out = Vec::new();
    for name in &route.filters {
        let Some(field) = entity.and_then(|e| e.field(name)) else { continue };
        let value = match (field.kind.as_str(), &second[name]) {
            (_, Value::Null) => continue,
            ("boolean", held) => json!(if held == &json!(true) { "1" } else { "0" }),
            ("datetime", Value::String(held)) => json!(held.get(..10).unwrap_or(held)),
            (_, held) => held.clone(),
        };
        out.push((format!("filtered by {name}"), json!({ name: value })));
    }
    for sort in &route.sorts {
        out.push((format!("sorted by {sort}"), json!({"sort": sort})));
        out.push((format!("sorted by {sort}, last first"), json!({"sort": format!("-{sort}")})));
    }
    if route.search {
        if let Some(term) = entity.and_then(|e| e.searchable.iter().find_map(|f| word(&second[f]))) {
            out.push((format!("searched for {term}"), json!({"search": term})));
        }
        // A search that finds several records: in the engine's order, sorted with a tie broken
        // by id, and a page at a time, with links that keep the search.
        if let Some(term) = entity.and_then(|e| records[&route.entity].as_array().and_then(|rows| shared_term(&e.searchable, rows))) {
            out.push((format!("searched for {term}, which several hold"), json!({"search": term})));
            if let Some(sort) = route.sorts.first() {
                out.push((format!("searched for {term}, sorted by {sort}, last first"), json!({"search": term, "sort": format!("-{sort}")})));
            }
            out.push((format!("searched for {term}, 1 a page, the second"), json!({"search": term, "per_page": 1, "page": 2})));
        }
    }
    out.push(("2 a page, the second".into(), json!({"per_page": 2, "page": 2})));
    out
}

/// Three letters or digits that more than one record holds in a field it is
/// searched by, held by the most; none where no two records share any.
fn shared_term(searchable: &[String], rows: &[Value]) -> Option<String> {
    let texts: Vec<Vec<String>> = rows.iter().map(|row| searchable.iter().filter_map(|f| row[f].as_str().map(str::to_lowercase)).collect()).collect();
    let mut best: Option<(usize, String)> = None;
    for text in texts.iter().flatten() {
        let chars: Vec<char> = text.chars().collect();
        for three in chars.windows(3).filter(|w| w.iter().all(|c| c.is_alphanumeric())) {
            let term: String = three.iter().collect();
            let holders = texts.iter().filter(|held| held.iter().any(|t| t.contains(&term))).count();
            if holders > 1 && best.as_ref().is_none_or(|(most, _)| holders > *most) {
                best = Some((holders, term));
            }
        }
    }
    best.map(|(_, term)| term)
}

/// What a write is sent in place of what fits, where a language could read
/// it its own way: a moment with an offset, which is kept as it is in UTC; a
/// date in words, or on a day that is not on the calendar, which are refused;
/// an email address that Laravel's own rule and the others' would read apart;
/// and a password longer than bcrypt reads, which is refused.
fn odd_values(app: &AppManifest, route: &crate::app::Route, sent: &Map<String, Value>) -> Vec<(String, Map<String, Value>)> {
    let one = |key: &str, value: Value| Map::from_iter([(key.to_string(), value)]);
    let mut out = Vec::new();
    let entity = app.entity(&route.entity);
    for key in sent.keys() {
        let field = entity.and_then(|e| e.fields.iter().find(|f| f.column.as_deref() == Some(key.as_str())));
        // An address: one with no dot in its host is taken; one in quotes, or with two dots in a row, is not.
        if field.is_some_and(|f| f.kind == "email") || (key == "email" && sent.contains_key("password")) {
            out.push((format!("with {key} at a host with no dot"), one(key, json!("ada@localhost"))));
            out.push((format!("with {key} in quotes"), one(key, json!("\"ada lovelace\"@example.com"))));
            out.push((format!("with {key} with two dots in a row"), one(key, json!("ada..lovelace@example.com"))));
        }
        let Some(field) = field else { continue };
        if matches!(field.kind.as_str(), "date" | "datetime") {
            out.push((format!("with {key} at an offset"), one(key, json!("2026-01-15T09:30:00+02:00"))));
            out.push((format!("with {key} in words"), one(key, json!("5 January 2026"))));
            out.push((format!("with {key} on a day not on the calendar"), one(key, json!("2026-02-30"))));
        }
    }
    if sent.contains_key("password") && sent.contains_key("password_confirmation") {
        for (how, password) in [("of 73 bytes", "a".repeat(73)), ("of 40 letters and 80 bytes", "é".repeat(40)), ("of 72 bytes", "a".repeat(72))] {
            out.push((format!("with a password {how}"), Map::from_iter([("password".to_string(), json!(password)), ("password_confirmation".to_string(), json!(password))])));
        }
        // Every rule of it is checked, in the order Laravel checks them.
        out.push(("with a short password that is not confirmed".into(), Map::from_iter([("password".to_string(), json!("short")), ("password_confirmation".to_string(), json!("other"))])));
    }
    out
}

/// A case from what the dry run played: who it was, what was sent and what came of it.
fn case_of(name: String, method: &str, path: &str, played: &Value) -> Option<Case> {
    let outcome = &played["outcome"];
    Some(Case {
        name,
        method: method.to_string(),
        path: path.to_string(),
        who: played["scenario"]["as"]["id"].as_u64(),
        data: played["scenario"]["data"].clone(),
        by: By::Token,
        status: outcome["status"].as_u64()?,
        body: Want::Body(outcome["body"].clone()),
        records: played["records"].clone(),
        pretended: played["pretended"].as_array().into_iter().flatten().filter_map(|p| p["function"].as_str().map(str::to_string)).collect(),
        from: From::Sample,
        action: false,
        form: None,
        file: None,
        set_off: (method != "GET").then(|| played["set_off"].clone()),
        then: None,
    })
}

/// Every page and each of its blocks: a guest is let in only by a page open
/// to anyone, and each user of the sample is let in or refused as
/// `page data` says, and reads what it reads.
pub fn page_cases(app: &AppManifest) -> Vec<Case> {
    let records = crate::dry::page::test_records(app);
    // With a bell, every page is given where the user's notifications are and how many are unread.
    let kept: Vec<Value> = page_records(app)[STORED].as_array().cloned().unwrap_or_default();
    // Its link is a path, as `route(…, [], false)` writes it: an address in full does not fit.
    let shared = |who: u64| {
        has_bell(app).then(|| {
            let mut shared = bell::shared(&kept, Some(who), &bell::url(app));
            shared["url"] = path_as_is(&bell::url(app));
            shared
        })
    };
    let read = |page: &str, who: Option<String>| {
        let scenario = crate::dry::page::PageScenario { page: page.to_string(), who, records: Some(records.clone()), now: Some(TEST_MOMENT.to_string()), ..Default::default() };
        crate::dry::page::page_data(app, &scenario)
    };
    let get = |name: String, path: &str, who: Option<u64>, by: By, status: u64, body: Want| Case {
        name,
        method: "GET".into(),
        path: path.to_string(),
        who,
        by,
        data: Value::Null,
        status,
        body,
        records: Value::Null,
        pretended: Vec::new(),
        from: From::Pages,
        action: false,
        form: None,
        file: None,
        set_off: None,
        then: None,
    };
    let unauthenticated = || Want::Body(json!({"message": "Unauthenticated."}));
    let refused = || Want::Body(json!({"message": REFUSED}));
    let mut out = Vec::new();
    // The first page refused to someone is also loaded in full, and asked for as JSON.
    let mut refused_whole = false;
    for page in &app.pages {
        let Ok(first) = read(&page.name, None) else { continue };
        let Some(url) = first["url"].as_str().map(str::to_string) else { continue };
        let component = crate::gen::pages::place(app, page).map(|p| p.page).unwrap_or_default();
        let blocks: Vec<String> = page.server_blocks().iter().filter_map(|b| b["id"].as_str()).map(str::to_string).collect();
        if page.is_public() {
            // A page open to anyone opens for a visitor, each block as its model's policy lets a guest read it.
            let seen = read(&page.name, Some("guest".into())).unwrap_or(Value::Null);
            out.push(get(format!("page {} as a guest", page.name), &url, None, By::Page, 200, Want::Body(json!({"component": component}))));
            for (block, read) in seen["blocks"].as_object().into_iter().flatten() {
                let want = if read.get("hidden").is_some() { Want::Empty } else { Want::Body(read["data"].clone()) };
                out.push(get(format!("page {}, block {block}, as a guest", page.name), &format!("{url}/data/{block}"), None, By::Web, 200, want));
            }
        } else {
            out.push(get(format!("page {} as a guest", page.name), &url, None, By::Web, 401, unauthenticated()));
            for block in &blocks {
                out.push(get(format!("page {}, block {block}, as a guest", page.name), &format!("{url}/data/{block}"), None, By::Web, 401, unauthenticated()));
            }
        }
        let mut opener: Option<(u64, String)> = None;
        for user in first["scenario"]["users"].as_array().into_iter().flatten() {
            let (Some(id), Some(name)) = (user["id"].as_u64(), user["name"].as_str()) else { continue };
            let seen = read(&page.name, Some(id.to_string())).unwrap_or(Value::Null);
            let label = |what: &str| format!("page {}{what} as {name}", page.name);
            // Refused: Laravel's error page to the browser, and its words to a block, which asks for JSON.
            if seen["opens"] != true {
                out.push(get(label(""), &url, Some(id), By::Page, 403, Want::refused_page()));
                if !refused_whole {
                    out.push(get(label(", loaded in full,"), &url, Some(id), By::Browser, 403, Want::refused_page()));
                    out.push(get(label(", asked for as JSON,"), &url, Some(id), By::Web, 403, refused()));
                    refused_whole = true;
                }
                for block in &blocks {
                    out.push(get(label(&format!(", block {block},")), &format!("{url}/data/{block}"), Some(id), By::Web, 403, refused()));
                }
                continue;
            }
            opener.get_or_insert((id, name.to_string()));
            let mut drawn = json!({"component": component});
            if !seen["record"].is_null() {
                drawn["props"]["record"] = seen["record"].clone();
            }
            if let Some(notifications) = shared(id) {
                drawn["props"]["notifications"] = notifications;
            }
            out.push(get(label(""), &url, Some(id), By::Page, 200, Want::Body(drawn)));
            for (block, read) in seen["blocks"].as_object().into_iter().flatten() {
                let want = if read.get("hidden").is_some() { Want::Empty } else { Want::Body(read["data"].clone()) };
                out.push(get(label(&format!(", block {block},")), &format!("{url}/data/{block}"), Some(id), By::Web, 200, want));
            }
        }
        // A record that is not there, by the first user the page opens to: Laravel's error page
        // to the browser, which says only that it is not there, and the record named in JSON.
        if let (Some(model), Some((id, name))) = (page.record(), &opener) {
            let missing = crate::pages::url(app, page).replace("{record}", "999");
            let label = |what: &str| format!("page {} for a record that is not there{what}, as {name}", page.name);
            out.push(get(label(""), &missing, Some(*id), By::Page, 404, Want::missing_page()));
            let named = json!({"message": format!("No query results for model [{model}] 999")});
            out.push(get(label(", asked for as JSON"), &missing, Some(*id), By::Web, 404, Want::Body(named)));
        }
        // Each table, read each way it can be, by the first user it is shown to.
        for b in page.server_blocks().into_iter().filter(|b| b["type"] == "table") {
            let block = b["id"].as_str().unwrap_or_default();
            let shown = first["scenario"]["users"].as_array().into_iter().flatten().filter_map(|u| Some((u["id"].as_u64()?, u["name"].as_str()?.to_string()))).find(|(id, _)| {
                read(&page.name, Some(id.to_string())).is_ok_and(|seen| seen["opens"] == true && seen["blocks"][block].get("hidden").is_none())
            });
            let Some((id, name)) = shown else { continue };
            for (how, ask) in crate::dry::page::table_asks(app, b, &records) {
                let scenario = crate::dry::page::PageScenario {
                    page: page.name.clone(),
                    who: Some(id.to_string()),
                    records: Some(records.clone()),
                    now: Some(TEST_MOMENT.to_string()),
                    query: Some(json!({ block: ask })),
                    block: Some(block.to_string()),
                    ..Default::default()
                };
                let Ok(seen) = crate::dry::page::page_data(app, &scenario) else { continue };
                let path = format!("{url}/data/{block}?{}", nested(block, &ask));
                out.push(get(format!("page {}, block {block}, {how}, as {name}", page.name), &path, Some(id), By::Web, 200, Want::Body(seen["blocks"][block]["data"].clone())));
            }
        }
    }
    // An address no route has, asked for as JSON, which Laravel names. To a
    // browser, each kit answers it with its own error page.
    if !out.is_empty() {
        let said = json!({"message": format!("The route {} could not be found.", NOWHERE.trim_start_matches('/'))});
        out.push(get("an address no route has, asked for as JSON".into(), NOWHERE, None, By::Web, 404, Want::Body(said)));
    }
    out
}

/// An address no app has a route for.
const NOWHERE: &str = "/nowhere";

/// What each table does beyond reading, asked by the first user it is shown
/// to: each of its actions on rows chosen, one on every row that matches, a
/// column changed in place, and what is refused; its rows as a CSV file and
/// as a workbook; and records made from a CSV file's rows, only checked and
/// for real. An action is also asked by each other user who opens the page,
/// whom the policy may let do it to some rows and not to others.
pub fn table_cases(app: &AppManifest) -> Vec<Case> {
    use crate::dry::page::{page_data, table_op, PageScenario, Upload};
    let records = crate::dry::page::test_records(app);
    // The notifications the host starts with, where the app has a bell: the dry run is not given them.
    let kept: Vec<Value> = page_records(app)[STORED].as_array().cloned().unwrap_or_default();
    let scenario = |page: &str, who: Option<u64>, block: Option<&str>| PageScenario {
        page: page.to_string(),
        who: who.map(|id| id.to_string()),
        records: Some(records.clone()),
        now: Some(TEST_MOMENT.to_string()),
        block: block.map(str::to_string),
        sync_queue: true,
        ..Default::default()
    };
    let mut out = Vec::new();
    for page in &app.pages {
        let Ok(first) = page_data(app, &scenario(&page.name, None, None)) else { continue };
        let Some(url) = first["url"].as_str().map(str::to_string) else { continue };
        let users: Vec<(u64, String)> = first["scenario"]["users"].as_array().into_iter().flatten().filter_map(|u| Some((u["id"].as_u64()?, u["name"].as_str()?.to_string()))).collect();
        for b in page.server_blocks().into_iter().filter(|b| b["type"] == "table") {
            let block = b["id"].as_str().unwrap_or_default();
            let (acts, exports, imports) = (crate::gen::pages::acts(b), crate::gen::pages::exports(b), crate::gen::pages::imports(b));
            if !(acts || exports || imports) {
                continue;
            }
            // Who opens the page, and the rows of the table each of them is shown.
            let opened: Vec<(u64, String, Option<Value>)> = users
                .iter()
                .filter_map(|(id, name)| {
                    let seen = page_data(app, &scenario(&page.name, Some(*id), Some(block))).ok().filter(|seen| seen["opens"] == true)?;
                    let rows = seen["blocks"][block].get("hidden").is_none().then(|| seen["blocks"][block]["data"]["rows"].clone());
                    Some((*id, name.clone(), rows))
                })
                .collect();
            let Some((who, name, rows)) = opened.iter().find_map(|(id, name, rows)| Some((*id, name.clone(), rows.clone()?))) else { continue };
            let label = |how: &str, name: &str| format!("page {}, block {block}, {how}, as {name}", page.name);
            let play = |who: u64, op: &str, sent: &Value, upload: Option<&Upload>| table_op(app, &scenario(&page.name, Some(who), Some(block)), op, sent, upload).ok();
            let case = |name: String, method: &str, path: String, who: u64, data: Value, form: Option<Vec<(String, Part)>>, played: Value| -> Option<Case> {
                let file = played["type"].as_str().map(|kind| (kind.to_string(), played["file"].as_str().unwrap_or_default().to_string()));
                // A workbook is held by its kind and its name: what is in it is the dry run's own to say.
                let body = if file.as_ref().is_some_and(|(kind, _)| !kind.starts_with("text/")) { Want::Any } else { Want::Body(played["body"].clone()) };
                let writes = method != "GET";
                let mut records = if writes { played["records"].clone() } else { Value::Null };
                if writes && app.stores_notifications() {
                    let made = records[STORED].as_array().cloned().unwrap_or_default();
                    records[STORED] = Value::Array(kept.iter().cloned().chain(made).collect());
                }
                Some(Case {
                    name,
                    method: method.to_string(),
                    path,
                    who: Some(who),
                    by: By::Web,
                    data,
                    status: played["status"].as_u64()?,
                    body,
                    records,
                    pretended: played["pretended"].as_array().into_iter().flatten().filter_map(|p| p["function"].as_str().map(str::to_string)).collect(),
                    from: From::Pages,
                    action: false,
                    form,
                    file,
                    set_off: writes.then(|| played["set_off"].clone()),
                    then: None,
                })
            };
            // The rows chosen: the first three the table shows, the last on its page, and one that is not there.
            let shown: Vec<u64> = rows.as_array().into_iter().flatten().filter_map(|r| r["id"].as_u64()).collect();
            let mut chosen: Vec<u64> = shown.iter().take(3).copied().collect();
            if let Some(last) = shown.last().filter(|last| !chosen.contains(last)) {
                chosen.push(*last);
            }
            chosen.push(999);

            if acts {
                let path = format!("{url}/act/{block}");
                let mut asked: Vec<(String, u64, String, Value)> = vec![
                    ("acted on with nothing sent".into(), who, name.clone(), json!({})),
                    ("acted on by an action it does not have".into(), who, name.clone(), json!({"action": "launch", "ids": chosen})),
                ];
                let edits: Vec<&Value> = b["columns"].as_array().into_iter().flatten().filter(|c| c["editable"] == json!(true)).collect();
                let mut first_action: Option<Value> = None;
                for a in b["actions"].as_array().into_iter().flatten() {
                    let key = a["key"].as_str().unwrap_or_default();
                    let mut sent = json!({"action": key, "ids": chosen});
                    match a["kind"].as_str().unwrap_or_default() {
                        "set" => {
                            let Some(c) = a["field"].as_str().and_then(|f| edits.iter().find(|c| c["field"] == json!(f))) else { continue };
                            let value = if c["kind"] == "boolean" { json!(true) } else { c["values"].as_array().and_then(|v| v.get(1).or(v.first())).cloned().unwrap_or(Value::Null) };
                            sent["value"] = value;
                            asked.push((format!("{key} on rows chosen"), who, name.clone(), sent.clone()));
                            let mut wrong = sent.clone();
                            wrong["value"] = json!("nonsense");
                            asked.push((format!("{key} to a value it does not take"), who, name.clone(), wrong));
                        }
                        "endpoint" => {
                            let fields: Vec<&Value> = a["fields"].as_array().into_iter().flatten().collect();
                            if !fields.is_empty() {
                                asked.push((format!("{key} on rows chosen, with nothing to go on"), who, name.clone(), sent.clone()));
                                let input: Map<String, Value> = fields.iter().filter_map(|f| Some((f["name"].as_str()?.to_string(), action_input(f)))).collect();
                                sent["input"] = Value::Object(input);
                            }
                            asked.push((format!("{key} on rows chosen"), who, name.clone(), sent.clone()));
                        }
                        "delete" => asked.push((format!("{key} on rows chosen"), who, name.clone(), sent.clone())),
                        _ => continue,
                    }
                    if first_action.is_none() || (a["kind"] != "delete" && first_action.as_ref().is_some_and(|f| f["action"] == "delete")) {
                        first_action = Some(sent);
                    }
                }
                if let Some(sent) = first_action {
                    let key = sent["action"].as_str().unwrap_or_default().to_string();
                    // On every row that matches: the first view, or else a search, or else all of them.
                    let query = match b["views"].as_array().and_then(|v| v.first()).and_then(|v| v["key"].as_str()) {
                        Some(view) => json!({"view": view}),
                        None => json!({}),
                    };
                    let mut all = sent.clone();
                    all.as_object_mut().map(|o| o.remove("ids"));
                    all["all"] = json!(true);
                    all["query"] = query.clone();
                    let how = match query["view"].as_str() {
                        Some(view) => format!("{key} on every row in the view {view}"),
                        None => format!("{key} on every row"),
                    };
                    asked.push((how, who, name.clone(), all));
                    for (other, other_name, _) in opened.iter().filter(|(id, _, _)| *id != who) {
                        asked.push((format!("{key} on rows chosen"), *other, other_name.clone(), sent.clone()));
                    }
                }
                for (how, by, by_name, sent) in asked {
                    if let Some(c) = play(by, "act", &sent, None).and_then(|played| case(label(&how, &by_name), "POST", path.clone(), by, sent, None, played)) {
                        out.push(c);
                    }
                }
            }

            if exports {
                let keys: Vec<String> = b["export"].as_array().into_iter().flatten().filter_map(|e| e["key"].as_str().map(str::to_string)).collect();
                let mut asked: Vec<(String, Value)> = vec![
                    ("exported as a CSV file".into(), json!({"format": "csv"})),
                    ("exported as an Excel workbook".into(), json!({"format": "xlsx"})),
                    ("exported in a format it does not write".into(), json!({"format": "pdf"})),
                ];
                if keys.len() > 1 {
                    let two = json!([keys[keys.len() - 1], keys[0]]);
                    asked.push(("exported as a CSV file, two columns of the rows chosen".into(), json!({"format": "csv", "columns": two, "ids": chosen})));
                }
                // As the table is asked: in a view or searched, and sorted another way.
                let mut ask = Map::new();
                if let Some(view) = b["views"].as_array().and_then(|v| v.first()).and_then(|v| v["key"].as_str()) {
                    ask.insert("view".into(), json!(view));
                }
                let standard = b["sort"].as_str().unwrap_or_default().trim_start_matches('-').to_string();
                if let Some(sort) = b["columns"].as_array().into_iter().flatten().filter_map(|c| c["sort"].as_str().and(c["key"].as_str())).find(|k| *k != standard) {
                    ask.insert("sort".into(), json!(sort));
                }
                if !ask.is_empty() {
                    asked.push(("exported as a CSV file, as the table is asked".into(), json!({"format": "csv", block: ask})));
                }
                for (how, sent) in asked {
                    let query: Vec<String> = sent.as_object().into_iter().flatten().map(|(k, v)| nested(k, v)).collect();
                    let path = format!("{url}/export/{block}?{}", query.join("&"));
                    if let Some(c) = play(who, "export", &sent, None).and_then(|played| case(label(&how, &name), "GET", path, who, Value::Null, None, played)) {
                        out.push(c);
                    }
                }
            }

            if imports {
                let path = format!("{url}/import/{block}");
                let fields: Vec<&Value> = b["import"]["fields"].as_array().into_iter().flatten().collect();
                let file_name = format!("{}.csv", crate::gen::pages::file_name(b, b["model"].as_str().unwrap_or_default()));
                let mapping: Vec<(String, usize)> = fields.iter().enumerate().filter_map(|(n, f)| Some((f["name"].as_str()?.to_string(), n))).collect();
                let header: Vec<String> = fields.iter().map(|f| f["label"].as_str().unwrap_or_default().to_string()).chain(["Ignored".to_string()]).collect();
                let line = |cells: &[String], separator: char| crate::dry::page::csv_line(cells, separator);
                let row = |variant: usize| -> Vec<String> { fields.iter().map(|f| import_cell(app, f, variant, &records)).chain(["x".to_string()]).collect() };
                let mut text = String::from("\u{FEFF}");
                text.push_str(&line(&header, ','));
                text.push_str(&line(&row(0), ','));
                text.push_str(&line(&row(1), ','));
                text.push('\n');
                text.push_str(&line(&row(2), ','));
                text.push_str(&line(&row(3), ','));
                // In Windows' Western encoding, between semicolons, as a spreadsheet saves one in Europe.
                let mut western = line(&header, ';');
                western.push_str(&line(&row(4), ';'));
                let western: Vec<u8> = western.chars().map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?')).collect();
                let required = fields.iter().find(|f| f["required"] == json!(true)).and_then(|f| f["name"].as_str());
                let mut asked: Vec<(String, Vec<(String, usize)>, bool, Option<Vec<u8>>)> = vec![
                    ("imported with nothing sent".into(), Vec::new(), false, None),
                    ("imported from a CSV file, only checked".into(), mapping.clone(), true, Some(text.clone().into_bytes())),
                    ("imported from a CSV file".into(), mapping.clone(), false, Some(text.clone().into_bytes())),
                    ("imported from a CSV file in Windows' Western encoding".into(), mapping.clone(), false, Some(western)),
                    ("imported from a CSV file with nothing under its first row".into(), mapping.clone(), false, Some(line(&header, ',').into_bytes())),
                ];
                if let Some(required) = required {
                    let without: Vec<(String, usize)> = mapping.iter().filter(|(f, _)| f != required).cloned().collect();
                    asked.push((format!("imported from a CSV file with no column for {required}"), without, false, Some(text.clone().into_bytes())));
                }
                if let Some((field, _)) = mapping.first() {
                    let mut past = mapping.clone();
                    past[0] = (field.clone(), header.len());
                    asked.push(("imported from a CSV file, a column past its last".into(), past, false, Some(text.clone().into_bytes())));
                }
                for (how, columns, check, content) in asked {
                    let mut sent = Map::new();
                    let mut form: Vec<(String, Part)> = Vec::new();
                    if !columns.is_empty() {
                        sent.insert("columns".into(), Value::Object(columns.iter().map(|(f, n)| (f.clone(), json!(n.to_string()))).collect()));
                        form.extend(columns.iter().map(|(f, n)| (format!("columns[{f}]"), Part::Text(n.to_string()))));
                    }
                    if check {
                        sent.insert("check".into(), json!("1"));
                        form.push(("check".into(), Part::Text("1".into())));
                    }
                    let upload = content.map(|content| Upload { name: file_name.clone(), content });
                    if let Some(file) = &upload {
                        form.push(("file".into(), Part::File(file.name.clone(), file.content.clone())));
                    }
                    let sent = Value::Object(sent);
                    if let Some(c) = play(who, "import", &sent, upload.as_ref()).and_then(|played| case(label(&how, &name), "POST", path.clone(), who, sent.clone(), Some(form), played)) {
                        out.push(c);
                    }
                }
            }
        }
    }
    out
}

/// The records a page's case starts from: those the pages' tests start
/// from, and, where the app has a bell, the notifications kept for it.
pub fn page_records(app: &AppManifest) -> Value {
    let mut records = crate::dry::page::test_records(app);
    if has_bell(app) {
        let now = bell::moment(TEST_MOMENT);
        records[STORED] = Value::Array(bell::sample(app, &records, now));
    }
    records
}

/// The bell in the header, where the app has one, asked as the browser asks
/// it, from the notifications the pages' cases start with: the list, as a
/// guest and as each user (more than a page of them, none at all), its
/// unread ones, its second page, and an `unread` that is not a yes or no;
/// all marked read, as a guest and as each user; one marked read, unread
/// again, read when it is already, with nothing sent, as a guest, as a user
/// whose it is not, and one that is not there; and one deleted, as its user,
/// as a guest, as a user whose it is not, one kept for a record of another
/// kind with the user's id, and one that is not there. After a write, the
/// notifications kept are held to the dry run's with the other records, and
/// nothing is set off.
pub fn bell_cases(app: &AppManifest) -> Vec<Case> {
    if !has_bell(app) {
        return Vec::new();
    }
    let records = page_records(app);
    let now = bell::moment(TEST_MOMENT);
    let kept: Vec<Value> = records[STORED].as_array().cloned().unwrap_or_default();
    let users = bell::users(&records);
    let (Some((first, first_name)), Some((second, second_name))) = (users.first().cloned(), users.get(1).cloned()) else { return Vec::new() };
    let url = bell::url(app);
    let case = |name: String, method: &str, path: &str, who: Option<u64>, data: Value, (status, body): (u16, Value), after: Option<Vec<Value>>| {
        let records = match after {
            Some(rows) => {
                let mut after = records.clone();
                after[STORED] = Value::Array(bell::sorted(rows));
                after
            }
            None if method != "GET" => records.clone(),
            None => Value::Null,
        };
        Case {
            name,
            method: method.to_string(),
            path: path.to_string(),
            who,
            by: By::Web,
            data,
            status: u64::from(status),
            body: Want::Body(body),
            records,
            pretended: Vec::new(),
            from: From::Pages,
            action: false,
            form: None,
            file: None,
            set_off: (method != "GET").then(|| json!({"mail": [], "jobs": [], "events": []})),
            then: None,
        }
    };
    let unauthenticated = || (401, json!({"message": "Unauthenticated."}));
    let mut out = Vec::new();

    // The list.
    out.push(case(format!("GET {url} as a guest"), "GET", &url, None, Value::Null, unauthenticated(), None));
    for (id, name) in &users {
        out.push(case(format!("GET {url} as {name}"), "GET", &url, Some(*id), Value::Null, bell::list(&kept, *id, &json!({})), None));
    }
    let first_page = bell::list(&kept, first, &json!({}));
    let asks = [
        ("the unread ones", json!({"unread": "1"})),
        ("the second page", json!({"cursor": first_page.1["next"]})),
        ("unread as true, which is not a yes or no to Laravel", json!({"unread": "true"})),
    ];
    for (how, ask) in asks {
        let answer = bell::list(&kept, first, &ask);
        out.push(case(format!("GET {url}, {how}, as {first_name}"), "GET", &url, Some(first), ask, answer, None));
    }

    // All marked read.
    out.push(case(format!("PATCH {url} as a guest"), "PATCH", &url, None, json!({}), unauthenticated(), None));
    for (id, name) in &users {
        let mut rows = kept.clone();
        let answer = bell::read_all(&mut rows, *id, now);
        out.push(case(format!("PATCH {url} as {name}"), "PATCH", &url, Some(*id), json!({}), answer, Some(rows)));
    }

    // One of the first user's: the first listed that is unread, and the first that is read.
    let listed: Vec<&Value> = first_page.1["items"].as_array().into_iter().flatten().collect();
    let find = |read: bool| listed.iter().find(|i| i["read"] == read).and_then(|i| i["id"].as_str()).unwrap_or_default().to_string();
    let (unread, read) = (find(false), find(true));
    let missing = "00000000-0000-4000-8000-000000000000";
    let one = |id: &str| format!("{url}/{id}");
    let mark = |who: u64, id: &str, sent: Value| {
        let mut rows = kept.clone();
        let answer = bell::mark(&mut rows, who, id, &sent, now);
        (sent, answer, rows)
    };
    let marks = [
        (format!("PATCH {}, read, as a guest", one(&unread)), None, unread.clone(), json!({"read": true})),
        (format!("PATCH {}, read, as {first_name}", one(&unread)), Some(first), unread.clone(), json!({"read": true})),
        (format!("PATCH {}, unread again, sent as \"0\", as {first_name}", one(&read)), Some(first), read.clone(), json!({"read": "0"})),
        (format!("PATCH {}, read when it is read already, sent as 1, as {first_name}", one(&read)), Some(first), read.clone(), json!({"read": 1})),
        (format!("PATCH {} with nothing sent, as {first_name}", one(&unread)), Some(first), unread.clone(), json!({})),
        (format!("PATCH {}, read, as {second_name}, whose it is not", one(&unread)), Some(second), unread.clone(), json!({"read": true})),
        (format!("PATCH {}, which is not there", one(missing)), Some(first), missing.to_string(), json!({"read": true})),
    ];
    for (name, who, id, sent) in marks {
        let (sent, answer, rows) = match who {
            Some(who) => mark(who, &id, sent),
            None => (sent, unauthenticated(), kept.clone()),
        };
        out.push(case(name, "PATCH", &one(&id), who, sent, answer, Some(rows)));
    }

    // One deleted; and one kept for a record of another kind with the first user's id, which is no user's.
    let other = kept.iter().find(|r| r["notifiable_type"] != bell::USER_TYPE).and_then(|r| r["id"].as_str()).unwrap_or(missing).to_string();
    let forgets = [
        (format!("DELETE {} as a guest", one(&unread)), None, unread.clone()),
        (format!("DELETE {} as {first_name}", one(&unread)), Some(first), unread.clone()),
        (format!("DELETE {} as {second_name}, whose it is not", one(&unread)), Some(second), unread.clone()),
        (format!("DELETE {}, kept for a record of another kind with the id of {first_name}", one(&other)), Some(first), other.clone()),
        (format!("DELETE {}, which is not there", one(missing)), Some(first), missing.to_string()),
    ];
    for (name, who, id) in forgets {
        let mut rows = kept.clone();
        let answer = match who {
            Some(who) => bell::forget(&mut rows, who, &id),
            None => unauthenticated(),
        };
        out.push(case(name, "DELETE", &one(&id), who, Value::Null, answer, Some(rows)));
    }
    out
}

/// What an action's field is given in a case: a plausible value of its kind.
fn action_input(field: &Value) -> Value {
    match field["kind"].as_str().unwrap_or_default() {
        "integer" => json!(2),
        "decimal" | "money" => json!("19.50"),
        "boolean" => json!(true),
        "date" => json!("2026-01-20"),
        "datetime" => json!("2026-01-20 09:30:00"),
        "email" => json!("someone@example.com"),
        "enum" => field["values"].as_array().and_then(|v| v.first()).cloned().unwrap_or(json!("")),
        _ => json!("Oak shelf"),
    }
}

/// A cell of a CSV file to import, for a field: rows that are taken (0, 1
/// and 3, the last naming a record as the first does, in capitals, and so
/// a copy of the first), a row that breaks each rule it can (2), and a row
/// in Windows' Western encoding (4).
fn import_cell(app: &AppManifest, field: &Value, variant: usize, records: &Value) -> String {
    let kind = field["kind"].as_str().unwrap_or_default();
    let values: Vec<&str> = field["values"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let pick = |cells: [&str; 5]| cells[variant.min(4)].to_string();
    match kind {
        "belongs_to" => {
            let target = field["options"].as_str().unwrap_or_default();
            let rows: Vec<&Value> = records[target].as_array().into_iter().flatten().collect();
            let column = crate::gen::screens::label_column(app, target).unwrap_or_else(|| "name".into());
            let named = app.entity(target).and_then(|e| e.fields.iter().find(|f| f.column.as_deref() == Some(column.as_str()))).map(|f| f.name.clone()).unwrap_or(column);
            let called = |row: Option<&&Value>| row.and_then(|r| r[&named].as_str()).unwrap_or_default().to_string();
            match variant {
                0 => called(rows.first()),
                1 => rows.get(1).and_then(|r| r["id"].as_u64()).map(|id| id.to_string()).unwrap_or_default(),
                2 => "Nobody".into(),
                3 => called(rows.first()).to_uppercase(),
                _ => called(rows.get(2).or(rows.first())).to_lowercase(),
            }
        }
        "enum" => {
            let worded = |v: &str| {
                let words = v.replace(['_', '-'], " ");
                let mut chars = words.chars();
                chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
            };
            match variant {
                0 => worded(values.get(1).or(values.first()).copied().unwrap_or_default()),
                2 => "lost".into(),
                _ => values.first().copied().unwrap_or_default().to_string(),
            }
        }
        "email" => pick(["imported.one@example.com", "IMPORTED.TWO@example.com", "not an address", "imported.one@example.com", "cafe@example.com"]),
        "money" | "decimal" => pick(["1,234.50", "12,5", "abc", "1,234.50", "7"]),
        "integer" => pick(["3", "1,000", "x", "3", "4"]),
        "boolean" => pick(["Yes", "0", "maybe", "Yes", "no"]),
        "date" => pick(["2026-01-10", "2026-01-11", "not a date", "2026-01-10", "2026-01-12"]),
        "datetime" => pick(["2026-01-10 08:30", "2026-01-11 09:00:00", "soon", "2026-01-10 08:30", "2026-01-12 10:15"]),
        "tags" => match variant {
            2 => "unknown".into(),
            1 => values.last().copied().unwrap_or("one").to_string(),
            _ => values.iter().take(2).copied().collect::<Vec<_>>().join("; "),
        },
        "longtext" => pick(["A note\nover two lines", "A note, with a comma", "Fine", "A note\nover two lines", "Crème brûlée"]),
        "richtext" => pick(["Plain words", "", "x", "Plain words", "Café"]),
        _ => pick(["Imported \"one\", with care", "Imported two", "", "Imported \"one\", with care", "Café crème"]),
    }
}

/// A query as PHP and the ports read nested ones: `records[filter][status][]=paid`.
pub fn nested(key: &str, value: &Value) -> String {
    fn put(key: String, value: &Value, out: &mut Vec<String>) {
        match value {
            Value::Object(map) => map.iter().for_each(|(k, v)| put(format!("{key}[{k}]"), v, out)),
            Value::Array(items) => items.iter().enumerate().for_each(|(i, v)| match v {
                Value::Object(_) | Value::Array(_) => put(format!("{key}[{i}]"), v, out),
                _ => put(format!("{key}[]"), v, out),
            }),
            Value::Null => {}
            other => out.push(format!("{}={}", encode(&key), encode(&plain(other)))),
        }
    }
    let mut out = Vec::new();
    put(key.to_string(), value, &mut out);
    out.join("&")
}

/// Each of the app's commands, run through the host as artisan runs it, by
/// the name artisan knows it by: as it is, and with `--queue`. What it exits
/// with and what it prints (as plain text) must fit, and so must the records
/// afterwards and what it set off. A command whose job is given values,
/// which a command does not give, is not played.
pub fn command_cases(app: &AppManifest) -> Vec<Case> {
    let mut out = Vec::new();
    for command in &app.commands {
        if app.job(&command.job).is_none_or(|job| !job.params.is_empty()) {
            continue;
        }
        for args in [vec![], vec!["--queue"]] {
            let mut entry = vec!["command".to_string(), command.signature.clone()];
            entry.extend(args.iter().map(|arg| arg.to_string()));
            let Ok(played) = play(app, &scenario(app, &entry, None, None)) else { continue };
            let outcome = &played["outcome"];
            // A command that fails prints what its language prints of the failure: only its exit is held.
            let body = match outcome["output"].as_str() {
                Some(output) => json!({"exit": outcome["exit"], "output": output}),
                None => json!({"exit": outcome["exit"]}),
            };
            let data = json!({"name": command.signature, "args": args});
            out.push(control(format!("command {}", entry[1..].join(" ")), COMMAND, data, body, &played, From::Sample));
        }
    }
    out
}

/// `highlevel:user`, the command every app has, run through the host: a new
/// user made with a role and a password, who then signs in to the API where
/// it has token auth; a sample user given another role; a user made with a
/// password made at random, which is held as any the app makes; and a role
/// the policies do not name, refused. The users afterwards are held as any
/// records are, without the password's hash.
pub fn user_cases(app: &AppManifest) -> Vec<Case> {
    use crate::dry::users::NAME;
    let roles = app.roles();
    let played = |args: &[String]| {
        let mut entry = vec!["command".to_string(), NAME.to_string()];
        entry.extend(args.iter().cloned());
        let played = play(app, &scenario(app, &entry, None, None)).ok()?;
        let outcome = &played["outcome"];
        let body = json!({"exit": outcome["exit"], "output": outcome["output"]});
        let shown: Vec<String> = args.iter().map(|arg| if arg.starts_with("--password=") { "--password=…".to_string() } else { arg.clone() }).collect();
        let case = control(format!("command {NAME} {}", shown.join(" ")), COMMAND, json!({"name": NAME, "args": args}), body, &played, From::Sample);
        Some((case, played))
    };
    let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    let mut out = Vec::new();
    let (email, password) = ("margaret@example.com", "hamilton-apollo-11");
    let mut made = words(&[email, "--name=Margaret Hamilton"]);
    if let Some(role) = roles.first() {
        made.push(format!("--role={role}"));
    }
    made.push(format!("--password={password}"));
    if let Some((mut case, played)) = played(&made) {
        // The user made signs in, with the password given, where an API takes tokens.
        let login = app.routes.iter().find(|r| r.controller == crate::app::AUTH_CONTROLLER && r.operation == "login");
        if let Some(login) = login {
            let entry = vec![login.method.clone(), login.path.clone()];
            let asked = Scenario { records: Some(played["records"].clone()), ..scenario(app, &entry, None, Some(json!({"email": email, "password": password}))) };
            if let Some(then) = play(app, &asked).ok().and_then(|p| case_of(format!("{} {} as {email}", login.method, login.path), &login.method, &login.path, &p)) {
                case.name.push_str(", then signing in");
                case.then = Some(Box::new(then));
            }
        }
        out.push(case);
    }
    // A sample user given another role: the second, or the first where there is one role.
    if let Some(role) = roles.get(1).or(roles.first()) {
        let sample = crate::dry::sample_records(app);
        let other = sample["User"].as_array().into_iter().flatten().find(|u| u["role"].as_str() != Some(role.as_str())).and_then(|u| u["email"].as_str());
        if let Some((case, _)) = other.and_then(|other| played(&[other.to_string(), format!("--role={role}")])) {
            out.push(case);
        }
    }
    if let Some((case, _)) = played(&words(&["katherine@example.com"])) {
        out.push(case);
    }
    if let Some((case, _)) = played(&words(&[email, "--role=owner"])) {
        out.push(case);
    }
    out
}

/// The scheduler, asked what is due at the minutes that show when each task
/// runs (see `schedule::moments`): the first minute each is due after the
/// test moment, the hour before and after it and the same minute the next
/// day; and where a task's zone changes its clocks, the same around the last
/// minute it is due before each change in the year (the clocks put forward
/// and put back) and the first after it. The host runs
/// the scheduler at that minute, as `schedule:run` does, from the sample as
/// it is then: the tasks that start must fit, and those of them that fail
/// (none, in the shop: only a native fails its jobs), and so must the
/// records afterwards and what their jobs set off.
pub fn schedule_cases(app: &AppManifest) -> Vec<Case> {
    let Some(from) = crate::dry::schedule::parse_date(TEST_MOMENT) else { return Vec::new() };
    let mut out = Vec::new();
    for at in crate::dry::schedule::moments(app, from) {
        let now = crate::dry::schedule::date_text(at);
        let played = play(app, &Scenario { entry: vec!["schedule".into()], now: Some(now.clone()), sync_queue: true, pretend: stood_in(None, host_secrets(app)), ..Scenario::default() });
        let Ok(played) = played else { continue };
        let body = json!({"due": played["outcome"]["due"], "failed": played["outcome"]["failed"]});
        let day = played["scenario"]["today"].as_str().and_then(crate::dry::schedule::parse_date).map(|day| WEEKDAYS[(day / 86_400 + 4).rem_euclid(7) as usize]).unwrap_or_default();
        out.push(control(format!("the scheduler at {day} {} UTC", &now[..16]), DUE, json!({"at": now}), body, &played, From::At(at)));
    }
    out
}

const WEEKDAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

/// Each test written on an action, played through the host as the dry run
/// plays it: from the records it starts from, at its moment, as its user,
/// given what the dry run gave it, each job handed to the queue run as it is
/// handed over. What the action gives back must fit (a record by its id),
/// or the status and message it refuses with; and so must the records
/// afterwards and what it set off. A test that is not played is named, with
/// why: one that stands in for what the app asks of another server or of
/// the app's own native functions, which the host does not, and one of an
/// action given a list.
pub fn action_cases(app: &AppManifest) -> Vec<Result<Case, (String, String)>> {
    let mut out = Vec::new();
    for action in &app.actions {
        for test in &action.tests {
            let name = format!("action {}: {}", action.name, test.name);
            let reason = if action.params.iter().any(|p| p.list) {
                Some("an action given a list is not run through the host yet")
            } else if test.pretend.as_ref().is_some_and(|p| !p.is_empty()) {
                Some("a test that stands in for what an action asks of another server, or of a native function, is played by the app's own tests only")
            } else {
                None
            };
            if let Some(reason) = reason {
                out.push(Err((name, reason.to_string())));
                continue;
            }
            let scenario = Scenario {
                entry: vec!["action".into(), action.name.clone()],
                who: test.who.clone(),
                data: Some(Value::Object(test.given.clone())),
                records: test.records.clone().map(Value::Object),
                pretend: stood_in(None, host_secrets(app)),
                now: Some(test.now.clone().unwrap_or_else(|| TEST_MOMENT.to_string())),
                sync_queue: true,
            };
            let played = match play(app, &scenario) {
                Ok(played) => played,
                Err(error) => {
                    out.push(Err((name, format!("the dry run could not play it: {error}"))));
                    continue;
                }
            };
            // What it asks of another server is answered by none: the dry run and the host answer it differently.
            let asks = played["pretended"].as_array().into_iter().flatten().filter_map(|p| p["function"].as_str()).any(|f| f.starts_with("http.") || app.service(f).is_some());
            if asks {
                out.push(Err((name, "a test of an action that asks another server, or a native function, is played by the app's own tests only".to_string())));
                continue;
            }
            let outcome = &played["outcome"];
            let (status, body) = match outcome["kind"].as_str() {
                Some("returned") => (200, Want::Body(json!({"returns": returned(app, action.returns.as_ref(), &outcome["value"])}))),
                _ if outcome["broke"] == true => (500, Want::Any),
                _ => (outcome["status"].as_u64().unwrap_or(422), Want::Body(json!({"message": outcome["message"]}))),
            };
            let data = json!({"action": action.name, "args": played["scenario"]["data"], "as": played["scenario"]["as"]["id"]});
            let mut case = control(name, ACTION, data, Value::Null, &played, From::Given { records: played["scenario"]["records"].clone(), now: played["scenario"]["now"].as_str().unwrap_or(TEST_MOMENT).to_string() });
            case.status = status;
            case.body = body;
            out.push(Ok(case));
        }
    }
    out
}

/// What an action gives back, as the host answers it: a record as its id,
/// a list of them as their ids; anything else as it is.
fn returned(app: &AppManifest, ty: Option<&crate::app::TypeInfo>, value: &Value) -> Value {
    let Some(ty) = ty.filter(|ty| ty.kind == USERS || app.entity(&ty.kind).is_some()) else { return value.clone() };
    match value {
        Value::Array(items) if ty.list => Value::Array(items.iter().map(|item| item["id"].clone()).collect()),
        Value::Null => Value::Null,
        record => record["id"].clone(),
    }
}

/// A case asked of the host itself: what it is sent, what it must answer,
/// and what the dry run kept and set off.
fn control(name: String, path: &str, data: Value, body: Value, played: &Value, from: From) -> Case {
    Case {
        name,
        method: "POST".into(),
        path: path.into(),
        who: None,
        by: By::Token,
        data,
        status: 200,
        body: Want::Body(body),
        records: played["records"].clone(),
        pretended: played["pretended"].as_array().into_iter().flatten().filter_map(|p| p["function"].as_str().map(str::to_string)).collect(),
        from,
        action: false,
        form: None,
        file: None,
        set_off: Some(played["set_off"].clone()),
        then: None,
    }
}

/// A request played as a host plays it: at the test moment, each job handed
/// to the queue run as it is handed over, as on Laravel's `sync` queue; and
/// the secrets the host sets itself read as it sets them.
fn scenario(app: &AppManifest, entry: &[String], who: Option<String>, data: Option<Value>) -> Scenario {
    Scenario { entry: entry.to_vec(), who, data, now: Some(TEST_MOMENT.to_string()), sync_queue: true, pretend: stood_in(None, host_secrets(app)), ..Scenario::default() }
}

/// The secrets of the app's that every host sets itself, with what it sets
/// them to: the app's name and address, which its emails print. A step that
/// reads one reads that; the host stands in every other secret by its name,
/// as the dry run does.
pub fn host_secrets(app: &AppManifest) -> Map<String, Value> {
    let (name, address) = crate::dry::MAIL_FROM;
    let secrets = app.secrets();
    [("APP_NAME", name), ("APP_URL", address)].into_iter().filter(|(key, _)| secrets.iter().any(|s| s == key)).map(|(key, value)| (key.to_string(), json!(value))).collect()
}

/// What a case stands in, with the secrets the host sets itself read as it sets them.
fn stood_in(given: Option<Value>, host: Map<String, Value>) -> Option<Value> {
    if host.is_empty() {
        return given;
    }
    let mut pretend = given.and_then(|g| g.as_object().cloned()).unwrap_or_default();
    pretend.insert("secret.get".into(), Value::Object(host));
    Some(Value::Object(pretend))
}

// ---------------------------------------------------------------- records

/// The records as the host puts them in: table by table, a row's columns
/// as the entries name them. A user is given the password every test signs
/// in with, and is verified.
pub fn tables(app: &AppManifest, records: &Value) -> Value {
    Value::Array(
        places(app)
            .into_iter()
            .map(|(model, connection, table)| {
                let rows: Vec<Value> = records[&model].as_array().into_iter().flatten().filter_map(Value::as_object).map(|row| Value::Object(columns(app, &model, row, true))).collect();
                json!({"connection": connection, "table": table, "rows": rows})
            })
            .collect(),
    )
}

/// Every model's table and the connection it is on, in the order their rows
/// can be put in: users first; and last, where the app keeps notifications,
/// the table Laravel keeps them in.
fn places(app: &AppManifest) -> Vec<(String, Option<String>, String)> {
    let mut out = vec![(USERS.to_string(), None, "users".to_string())];
    // A record after the ones it points to, as their keys let them be put in.
    out.extend(app.seeding_order().into_iter().map(|e| (e.name.clone(), e.named_connection().map(str::to_string), e.table.clone())));
    if app.stores_notifications() {
        out.push((STORED.to_string(), None, bell::TABLE.to_string()));
    }
    out
}

/// A record of the dry run as its row: each field under its column. A
/// notification kept is its row already.
fn columns(app: &AppManifest, model: &str, row: &Map<String, Value>, starting: bool) -> Map<String, Value> {
    if model == STORED {
        return row.clone();
    }
    let mut out = Map::new();
    let get = |key: &str| row.get(key).cloned().unwrap_or(Value::Null);
    match app.entity(model) {
        Some(entity) => {
            out.insert("id".into(), get("id"));
            for field in &entity.fields {
                if let Some(column) = &field.column {
                    out.insert(column.clone(), get(&field.name));
                }
            }
            for stamp in ["created_at", "updated_at"] {
                if let Some(value) = row.get(stamp) {
                    out.insert(stamp.into(), value.clone());
                }
            }
        }
        None => {
            for key in ["id", "name", "email"] {
                out.insert(key.into(), get(key));
            }
            if app.uses_roles() {
                out.insert("role".into(), get("role"));
            }
            if starting {
                out.insert("password".into(), json!("password"));
                out.insert("email_verified_at".into(), json!(TEST_MOMENT));
            }
        }
    }
    out
}

/// Whether a stored row holds what the dry run's row holds: a yes or no
/// kept as 1 or 0, and a list or a map kept as JSON text, are the same.
pub fn stored_fits(want: &Value, got: &Value) -> bool {
    match (want, got) {
        (Value::Object(want), Value::Object(got)) => want.iter().all(|(key, value)| stored_fits(value, got.get(key).unwrap_or(&Value::Null))),
        (Value::Bool(b), Value::Number(n)) => n.as_f64() == Some(f64::from(u8::from(*b))),
        (Value::Bool(b), Value::String(s)) => s == if *b { "1" } else { "0" },
        (Value::Array(_) | Value::Object(_), Value::String(text)) => match serde_json::from_str::<Value>(text) {
            Ok(parsed) => empty(want) && empty(&parsed) || fits(want, &parsed),
            Err(_) => false,
        },
        _ => fits(want, got),
    }
}

fn empty(value: &Value) -> bool {
    matches!(value, Value::Array(a) if a.is_empty()) || matches!(value, Value::Object(o) if o.is_empty())
}

// ---------------------------------------------------------------- playing

/// A running app, as the suite reaches it: the host's address and each user's token.
pub struct Host {
    pub address: String,
    tokens: Map<String, Value>,
    /// The version of the app's assets, as Inertia asks for it.
    version: String,
}

impl Host {
    /// Wait for the host to answer, up to `wait`.
    pub fn reach(address: &str, wait: Duration) -> Result<Host, String> {
        let until = Instant::now() + wait;
        loop {
            match TcpStream::connect(address) {
                Ok(_) => return Ok(Host { address: address.to_string(), tokens: Map::new(), version: String::new() }),
                Err(e) if Instant::now() >= until => return Err(format!("{address} did not answer: {e}")),
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
        }
    }

    /// Start again from the given records at the test moment: from an empty
    /// database the first time, from emptied tables after.
    pub fn start(&mut self, app: &AppManifest, records: &Value, fresh: bool) -> Result<(), String> {
        self.start_at(app, records, fresh, TEST_MOMENT)
    }

    /// Start again from the given records, the clock held at `now`.
    pub fn start_at(&mut self, app: &AppManifest, records: &Value, fresh: bool, now: &str) -> Result<(), String> {
        let asked = json!({"now": now, "fresh": fresh, "tables": tables(app, records)});
        let answer = self.post("/__highlevel/start", &asked)?;
        if answer.status != 200 {
            return Err(format!("the host could not start (it answered {}): {}", answer.status, short(&answer.json())));
        }
        let answer = answer.json();
        self.tokens = answer["tokens"].as_object().cloned().unwrap_or_default();
        self.version = answer["version"].as_str().unwrap_or_default().to_string();
        Ok(())
    }

    /// The rows of every model's table, by model.
    pub fn records(&self, app: &AppManifest) -> Result<Map<String, Value>, String> {
        let places = places(app);
        let asked = json!({"tables": places.iter().map(|(_, connection, table)| json!({"connection": connection, "table": table})).collect::<Vec<_>>()});
        let answer = self.post("/__highlevel/records", &asked)?;
        if answer.status != 200 {
            return Err(format!("the host could not give its records (it answered {})", answer.status));
        }
        let tables = answer.json()["tables"].as_array().cloned().unwrap_or_default();
        Ok(places.into_iter().zip(tables).map(|((model, _, _), rows)| (model, rows)).collect())
    }

    /// What the app set off since it started again or was last asked: the
    /// mail it sent, the jobs it started and the events it announced.
    pub fn told(&self) -> Result<Value, String> {
        let answer = self.post("/__highlevel/told", &json!({}))?;
        if answer.status != 200 {
            return Err(format!("the host does not say what the app set off (it answered {} to /__highlevel/told)", answer.status));
        }
        Ok(answer.json())
    }

    /// One case, sent as the dry run sent it.
    pub fn send(&self, case: &Case) -> Result<Answer, String> {
        let token = case.who.filter(|_| case.by == By::Token).and_then(|id| self.tokens.get(&id.to_string())).and_then(Value::as_str).map(|t| format!("Bearer {t}"));
        let user = case.who.filter(|_| case.by != By::Token).map(|id| id.to_string());
        let mut headers: Vec<(&str, &str)> = Vec::new();
        if let Some(token) = &token {
            headers.push(("Authorization", token));
        }
        if let Some(user) = &user {
            headers.push(("X-Highlevel-As", user));
        }
        match case.by {
            By::Page => headers.extend([("Accept", INERTIA), ("X-Inertia", "true"), ("X-Inertia-Version", self.version.as_str()), ("X-Requested-With", "XMLHttpRequest")]),
            By::Browser => headers.push(("Accept", BROWSER)),
            By::Token | By::Web => {}
        }
        if let Some(form) = &case.form {
            let (kind, body) = multipart(form);
            headers.push(("Content-Type", &kind));
            send(&self.address, &case.method, &case.path, &headers, Some(&body))
        } else if case.writes() {
            headers.push(("Content-Type", "application/json"));
            let body = if case.data.is_null() { "{}".to_string() } else { case.data.to_string() };
            send(&self.address, &case.method, &case.path, &headers, Some(body.as_bytes()))
        } else {
            let query = query(&case.data);
            let path = if query.is_empty() { case.path.clone() } else { format!("{}?{query}", case.path) };
            send(&self.address, &case.method, &path, &headers, None)
        }
    }

    fn post(&self, path: &str, body: &Value) -> Result<Answer, String> {
        send(&self.address, "POST", path, &[("Content-Type", "application/json")], Some(body.to_string().as_bytes()))
    }
}

/// A form as a browser sends one with a file in it: its kind, with the line
/// between its parts, and its body.
pub fn multipart(form: &[(String, Part)]) -> (String, Vec<u8>) {
    let boundary = "----highlevel-conform-7MA4YWxkTrZu0gW";
    let mut body = Vec::new();
    for (name, part) in form {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        match part {
            Part::Text(text) => {
                body.extend_from_slice(format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes());
                body.extend_from_slice(text.as_bytes());
            }
            Part::File(file, content) => {
                body.extend_from_slice(format!("Content-Disposition: form-data; name=\"{name}\"; filename=\"{file}\"\r\nContent-Type: text/csv\r\n\r\n").as_bytes());
                body.extend_from_slice(content);
            }
        }
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

/// The name a file is downloaded as, from its `Content-Disposition`.
/// What an HTML page is titled and what its body says, as a person reads
/// them: without the markup, each run of spaces one space, the entities read.
fn page_words(page: &str) -> (String, String) {
    let between = |from: &str, to: &str| {
        let start = page.find(from).map(|at| at + from.len())?;
        page[start..].find(to).map(|end| &page[start..start + end])
    };
    let read = |html: &str| {
        let mut text = String::new();
        let mut in_tag = false;
        for c in html.chars() {
            match c {
                '<' => in_tag = true,
                '>' if in_tag => {
                    in_tag = false;
                    text.push(' ');
                }
                _ if !in_tag => text.push(c),
                _ => {}
            }
        }
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#039;", "'").replace("&amp;", "&")
    };
    let title = between("<title>", "</title>").map(read).unwrap_or_default();
    let body = between("<body", "</body>").and_then(|body| body.find('>').map(|at| &body[at + 1..])).map(read).unwrap_or_default();
    (title, body)
}

fn download_name(disposition: &str) -> Option<String> {
    disposition.split(';').map(str::trim).find_map(|part| part.strip_prefix("filename=")).map(|name| name.trim_matches('"').to_string())
}

/// The test binary cargo built for an integration test, from what
/// `cargo test --no-run --message-format=json` says it built.
pub fn built_test(messages: &str, name: &str) -> Option<std::path::PathBuf> {
    messages.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok()).find_map(|message| {
        let target = &message["target"];
        let tested = message["reason"] == "compiler-artifact" && target["name"] == name && target["kind"].as_array().is_some_and(|kinds| kinds.iter().any(|kind| kind == "test"));
        message["executable"].as_str().filter(|_| tested).map(std::path::PathBuf::from)
    })
}

/// The last lines of a text, such as a host's log.
pub fn tail(text: &str, lines: usize) -> String {
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

/// Play every case against the host, and hold each to its dry run. `only`
/// keeps the cases whose name has it; `aside` says why a case is not played,
/// where the app does not serve it yet; `told` hears of each case as it ends.
pub fn run(app: &AppManifest, host: &mut Host, only: Option<&str>, aside: impl Fn(&Case) -> Option<String>, mut told: impl FnMut(&Value)) -> Result<Value, String> {
    let mut all = cases(app);
    all.extend(page_cases(app));
    all.extend(table_cases(app));
    all.extend(bell_cases(app));
    all.extend(command_cases(app));
    all.extend(user_cases(app));
    all.extend(schedule_cases(app));
    // Why cases were set aside, each reason with how many it kept from being played.
    let mut set_aside: Vec<(String, usize)> = Vec::new();
    let mut count = |reason: String| match set_aside.iter_mut().find(|(r, _)| *r == reason) {
        Some((_, count)) => *count += 1,
        None => set_aside.push((reason, 1)),
    };
    for tested in action_cases(app) {
        match tested {
            Ok(case) => all.push(case),
            Err((name, reason)) if only.is_none_or(|text| name.contains(text)) => count(reason),
            Err(_) => {}
        }
    }
    let all: Vec<Case> = all.into_iter().filter(|c| only.is_none_or(|text| c.name.contains(text))).collect();
    let all: Vec<Case> = all
        .into_iter()
        .filter(|case| match aside(case) {
            Some(reason) => {
                count(reason);
                false
            }
            None => true,
        })
        .collect();
    let mut started: Option<From> = None;
    let mut changed = false;
    let mut results = Vec::new();
    for case in &all {
        if started.as_ref() != Some(&case.from) || changed {
            match &case.from {
                From::Sample => host.start(app, &crate::dry::sample_records(app), started.is_none())?,
                From::Pages => host.start(app, &page_records(app), started.is_none())?,
                From::At(at) => host.start_at(app, &crate::dry::schedule::sample_at(app, *at), started.is_none(), &crate::dry::schedule::date_text(*at))?,
                From::Given { records, now } => host.start_at(app, records, started.is_none(), now)?,
            }
            started = Some(case.from.clone());
            changed = false;
        }
        changed = changed || case.writes();
        let mut problems = held(app, host, case)?;
        if let Some(then) = &case.then {
            problems.extend(held(app, host, then)?.into_iter().map(|p| format!("then, {}: {p}", then.name)));
        }
        let result = json!({"case": case.name, "ok": problems.is_empty(), "problems": problems, "pretended": case.pretended});
        told(&result);
        results.push(result);
    }
    let failed = results.iter().filter(|r| r["ok"] != true).count();
    let set_aside: Vec<Value> = set_aside.into_iter().map(|(reason, cases)| json!({"reason": reason, "cases": cases})).collect();
    Ok(json!({"ok": failed == 0, "address": host.address, "played": results.len(), "failed": failed, "set_aside": set_aside, "cases": results}))
}

/// What differs between what the host answers a case, keeps and sets off,
/// and what the dry run answers, keeps and sets off.
fn held(app: &AppManifest, host: &Host, case: &Case) -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    match host.send(case) {
        Ok(answer) => {
            let mut got = answer.json();
            // Tasks due at once start at once in Go and in Rust: they are held in any order.
            if case.path == DUE {
                for key in ["due", "failed"] {
                    if let (Want::Body(want), Some(names)) = (&case.body, got[key].as_array_mut()) {
                        let order = |name: &Value| want[key].as_array().and_then(|want| want.iter().position(|w| w == name)).unwrap_or(usize::MAX);
                        names.sort_by_key(order);
                    }
                }
            }
            if answer.status != case.status {
                problems.push(format!("it answered {} where {} was expected: {}", answer.status, case.status, short(&got)));
            } else {
                match &case.body {
                    Want::Body(want) => difference(want, &got, "", &mut problems),
                    Want::Empty if !(got.is_null() || empty(&got)) => problems.push(format!("it read {} where the block was to be hidden", short(&got))),
                    Want::Empty | Want::Any => {}
                    Want::Page { title, says } => {
                        let kind = answer.header("content-type").unwrap_or_default();
                        if !kind.to_lowercase().starts_with("text/html") {
                            problems.push(format!("it sent {kind:?} where an error page was expected: {}", short(&got)));
                        } else {
                            let (named, read) = page_words(&String::from_utf8_lossy(&answer.body));
                            if named != *title {
                                problems.push(format!("the error page is titled {named:?} where {title:?} was expected"));
                            }
                            if read != *says {
                                problems.push(format!("the error page says {read:?} where {says:?} was expected"));
                            }
                        }
                    }
                }
                // A file: of its kind, and called what it is called.
                if let Some((kind, name)) = &case.file {
                    let plain = |text: &str| text.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
                    let given = answer.header("content-type").unwrap_or_default();
                    if plain(&given) != plain(kind) {
                        problems.push(format!("it sent a file of the kind {given:?} where {kind:?} was expected"));
                    }
                    let called = answer.header("content-disposition").and_then(|d| download_name(&d)).unwrap_or_default();
                    if called != *name {
                        problems.push(format!("it sent the file as {called:?} where {name:?} was expected"));
                    }
                }
            }
        }
        Err(e) => problems.push(e),
    }
    if case.writes() {
        let kept = host.records(app)?;
        for (model, _, _) in places(app) {
            let want: Vec<Value> = case.records[&model].as_array().into_iter().flatten().filter_map(Value::as_object).map(|row| Value::Object(columns(app, &model, row, false))).collect();
            let got = kept.get(&model).and_then(Value::as_array).cloned().unwrap_or_default();
            if want.len() != got.len() {
                problems.push(format!("{model} has {} records where {} were expected", got.len(), want.len()));
                continue;
            }
            if model == STORED {
                kept_notifications(&want, &got, &mut problems);
                continue;
            }
            for (w, g) in want.iter().zip(&got) {
                row_difference(&model, w, g, &mut problems);
            }
        }
    }
    if let Some(want) = &case.set_off {
        match host.told() {
            Ok(got) => set_off_difference(want, &got, &mut problems),
            Err(e) => problems.push(e),
        }
    }
    Ok(problems)
}

/// Where a row kept differs from the dry run's.
fn row_difference(model: &str, want: &Value, got: &Value, problems: &mut Vec<String>) {
    for (column, value) in want.as_object().into_iter().flatten() {
        let kept = got.get(column).unwrap_or(&Value::Null);
        if !stored_fits(value, kept) {
            problems.push(format!("{model} #{}: {column} is kept as {} where {} was expected", want["id"], short(kept), short(value)));
        }
    }
}

/// Whether a row kept holds what the dry run's holds, column by column.
fn row_fits(want: &Value, got: &Value) -> bool {
    want.as_object().into_iter().flatten().all(|(column, value)| stored_fits(value, got.get(column).unwrap_or(&Value::Null)))
}

/// The notifications kept, held to the dry run's: one it knows by its id,
/// and each new one, whose id is new and random, by what it holds. The rows
/// come back in the order of their ids, so a new one is found wherever it is.
fn kept_notifications(want: &[Value], got: &[Value], problems: &mut Vec<String>) {
    let mut left: Vec<&Value> = got.iter().collect();
    let (new, known): (Vec<&Value>, Vec<&Value>) = want.iter().partition(|row| row["id"] == UUID);
    for w in known {
        match left.iter().position(|g| fits(&w["id"], &g["id"])) {
            Some(at) => row_difference(STORED, w, left.remove(at), problems),
            None => problems.push(format!("{STORED} #{} is not kept where it was expected", w["id"])),
        }
    }
    for w in new {
        match left.iter().position(|g| row_fits(w, g)) {
            Some(at) => {
                left.remove(at);
            }
            None => problems.push(format!("no {STORED} kept fits the new one expected: {}; kept and not known: {}", short(w), short(&Value::Array(left.iter().map(|g| (*g).clone()).collect())))),
        }
    }
}

/// Where what the app set off differs from what the dry run sets off: the
/// events announced and the jobs started, each in order, and the mail sent,
/// each email whole, its text and its HTML word for word. A function of the
/// app's own that sends mail, which the dry run stands in for, may send any.
fn set_off_difference(want: &Value, got: &Value, problems: &mut Vec<String>) {
    let list = |value: &Value, key: &str| value[key].as_array().cloned().unwrap_or_default();
    for (key, what, show) in [("events", "announced", event_text as fn(&Value) -> String), ("jobs", "started", job_text)] {
        let (want, got) = (list(want, key), list(got, key));
        if !(want.len() == got.len() && want.iter().zip(&got).all(|(w, g)| fits(w, g))) {
            problems.push(format!("it {what} {} where {} {} expected", texts(&got, show), texts(&want, show), if want.len() == 1 { "was" } else { "were" }));
        }
    }
    let (want, got) = (list(want, "mail"), list(got, "mail"));
    if !mail_fits(&want, &got) {
        match worded_differently(&want, &got) {
            Some(differences) => problems.extend(differences),
            None => problems.push(format!("it sent {} where {} {} expected", texts(&got, mail_text), texts(&want, mail_text), if want.len() == 1 { "was" } else { "were" })),
        }
    }
}

/// Where the mail sent is the mail expected but for its words: where each
/// email's text and HTML first differ from what was expected. None where
/// more than the words differ.
fn worded_differently(want: &[Value], got: &[Value]) -> Option<Vec<String>> {
    if want.len() != got.len() || want.iter().any(|w| w.get("native").is_some()) {
        return None;
    }
    let unworded = |mail: &Value| {
        let mut mail = mail.clone();
        if let Some(fields) = mail.as_object_mut() {
            fields.remove("text");
            fields.remove("html");
        }
        mail
    };
    let mut differences = Vec::new();
    for (w, g) in want.iter().zip(got) {
        if fits(w, g) {
            continue;
        }
        if !fits(&unworded(w), &unworded(g)) {
            return None;
        }
        for (key, what) in [("text", "text"), ("html", "HTML")] {
            if !fits(&w[key], &g[key]) {
                differences.push(format!("{}: its {what} {}", mail_text(w), first_difference(&w[key], &g[key])));
            }
        }
    }
    Some(differences)
}

/// Where a text first differs from the one expected: the line, and what it
/// says there.
fn first_difference(want: &Value, got: &Value) -> String {
    let (Some(want), Some(got)) = (want.as_str(), got.as_str()) else {
        return format!("is {} where {} was expected", short(got), short(want));
    };
    let (mut wanted, mut said) = (want.split('\n'), got.split('\n'));
    for number in 1.. {
        match (wanted.next(), said.next()) {
            (Some(w), Some(g)) if w == g => continue,
            (None, None) => break,
            (w, g) => {
                let at = w.unwrap_or("").chars().zip(g.unwrap_or("").chars()).take_while(|(a, b)| a == b).count();
                let around = |line: Option<&str>| match line {
                    Some(line) => format!("{:?}", line.chars().skip(at.saturating_sub(30)).take(80).collect::<String>()),
                    None => "nothing".to_string(),
                };
                return format!("has {} on line {number} where {} was expected", around(g), around(w));
            }
        }
    }
    "differs".to_string()
}

/// Whether the mail sent is the mail the dry run sends, in order. Where a
/// function of the app's own sends mail, any number of emails fit.
fn mail_fits(want: &[Value], got: &[Value]) -> bool {
    // fit[i][j]: the first i wanted fit the first j sent.
    let mut fit = vec![vec![false; got.len() + 1]; want.len() + 1];
    fit[0][0] = true;
    for i in 0..=want.len() {
        for j in 0..=got.len() {
            if i == 0 && j == 0 {
                continue;
            }
            fit[i][j] = i > 0
                && match want[i - 1].get("native") {
                    Some(_) => fit[i - 1][j] || (j > 0 && fit[i][j - 1]),
                    None => j > 0 && fit[i - 1][j - 1] && fits(&want[i - 1], &got[j - 1]),
                };
        }
    }
    fit[want.len()][got.len()]
}

fn texts(items: &[Value], show: fn(&Value) -> String) -> String {
    if items.is_empty() {
        return "nothing".to_string();
    }
    items.iter().map(show).collect::<Vec<_>>().join(", ")
}

fn event_text(event: &Value) -> String {
    format!("{} #{}", event["event"].as_str().unwrap_or("?"), event["record"])
}

fn job_text(job: &Value) -> String {
    let args: Vec<String> = job["args"].as_array().into_iter().flatten().map(|arg| arg.to_string()).collect();
    format!("{}({}){}", job["job"].as_str().unwrap_or("?"), args.join(", "), if job["queued"] == true { " on the queue" } else { " in place" })
}

fn mail_text(mail: &Value) -> String {
    if let Some(native) = mail["native"].as_str() {
        return format!("whatever {native} sends");
    }
    let to: Vec<&str> = mail["to"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let mut text = format!("{:?} to {}: {}", mail["subject"].as_str().unwrap_or(""), to.join(" and "), short(&mail["lines"]));
    if let Some(action) = mail["action"].as_object() {
        text.push_str(&format!(" [{}: {}]", action.get("text").and_then(Value::as_str).unwrap_or(""), action.get("url").and_then(Value::as_str).unwrap_or("")));
    }
    text
}

/// The report, as a person reads it: the cases that failed, and a count.
pub fn render(report: &Value) -> String {
    let mut out = String::new();
    for case in report["cases"].as_array().into_iter().flatten().filter(|c| c["ok"] != true) {
        out.push_str(&format!("✗ {}\n", case["case"].as_str().unwrap_or("")));
        for problem in case["problems"].as_array().into_iter().flatten() {
            out.push_str(&format!("    {}\n", problem.as_str().unwrap_or("")));
        }
        let pretended: Vec<&str> = case["pretended"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        if !pretended.is_empty() {
            out.push_str(&format!("    (the dry run stood in for {}; the app ran them)\n", pretended.join(", ")));
        }
    }
    let played = report["played"].as_u64().unwrap_or(0);
    let failed = report["failed"].as_u64().unwrap_or(0);
    for aside in report["set_aside"].as_array().into_iter().flatten() {
        let cases = aside["cases"].as_u64().unwrap_or(0);
        out.push_str(&format!("{cases} {} set aside: {}\n", if cases == 1 { "case" } else { "cases" }, aside["reason"].as_str().unwrap_or("")));
    }
    out.push_str(&if failed == 0 { format!("{played} cases played against {}: each fits its dry run.\n", report["address"].as_str().unwrap_or("")) } else { format!("{failed} of {played} cases did not fit their dry run.\n") });
    out
}

// ---------------------------------------------------------------- holding

/// What a path a case wants as it is starts with: see [`path_as_is`].
const AS_IS: &str = "dry-run-path:";

/// A path a case wants as it is, where `fits` would take an address in full
/// for it: the bell's link, which pages are given as `route(…, [], false)`
/// writes it, `/_notifications`.
pub fn path_as_is(path: &str) -> Value {
    Value::String(format!("{AS_IS}{path}"))
}

/// Whether what the app gave fits what the dry run gives: the same, but a
/// moment written either way, an address in full (unless the path is wanted
/// as it is) or signed for a while, and a relation by its key where the dry
/// run names the relation. What the dry run leaves out of a record is not
/// held.
pub fn fits(want: &Value, got: &Value) -> bool {
    match (want, got) {
        (Value::Object(want), _) if !want.is_empty() => {
            let Value::Object(got) = got else { return false };
            want.iter().all(|(key, value)| {
                let found = got.get(key).or_else(|| got.get(&format!("{key}_id"))).unwrap_or(&Value::Null);
                fits(value, found)
            })
        }
        (Value::Array(want), Value::Array(got)) => want.len() == got.len() && want.iter().zip(got).all(|(w, g)| fits(w, g)),
        (Value::String(want), Value::String(got)) if want == TOKEN => token(got),
        (Value::String(want), Value::String(got)) if want == UUID => uuid(got),
        (Value::String(want), Value::String(got)) if want.starts_with(AS_IS) => want[AS_IS.len()..] == *got,
        (Value::String(want), Value::String(got)) if want.contains(crate::dry::users::RANDOM) => made_at_random(want, got),
        (Value::String(want), Value::String(got)) if want.contains(&crate::dry::RANDOM_TEXT[..8]) => want == got || random_fits(want, got),
        (Value::String(want), Value::String(got)) => want == got || same_moment(want, got) || same_place(want, got),
        (Value::Number(_), _) | (_, Value::Number(_)) => match (number(want), number(got)) {
            (Some(w), Some(g)) => (w - g).abs() < 1e-9,
            _ => false,
        },
        _ => want == got,
    }
}

/// Whether a text is what the dry run says, with a password the app made at
/// random where the dry run stands in for one.
fn made_at_random(want: &str, got: &str) -> bool {
    let Some((before, after)) = want.split_once(crate::dry::users::RANDOM) else { return want == got };
    got.strip_prefix(before).and_then(|rest| rest.strip_suffix(after)).is_some_and(crate::dry::users::made_at_random)
}

/// Whether a text is what the dry run says, with letters and digits the app
/// made at random (`str.random`) wherever the dry run gives its own: as
/// many of them, in the same place.
fn random_fits(want: &str, got: &str) -> bool {
    let (want, got, cycle) = (want.as_bytes(), got.as_bytes(), crate::dry::RANDOM_TEXT.as_bytes());
    if want.len() != got.len() {
        return false;
    }
    let mut at = 0;
    while at < want.len() {
        if want[at..].starts_with(&cycle[..8]) {
            let mut run = 0;
            while at + run < want.len() && want[at + run] == cycle[run % cycle.len()] {
                run += 1;
            }
            if !got[at..at + run].iter().all(u8::is_ascii_alphanumeric) {
                return false;
            }
            at += run;
        } else if want[at] != got[at] {
            return false;
        } else {
            at += 1;
        }
    }
    true
}

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// A uuid, as Laravel gives a notification kept: five groups of hexadecimal
/// digits, of 8, 4, 4, 4 and 12, between dashes.
fn uuid(text: &str) -> bool {
    let groups: Vec<&str> = text.split('-').collect();
    groups.iter().map(|g| g.len()).eq([8, 4, 4, 4, 12]) && groups.iter().all(|g| g.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// A token as Laravel Sanctum makes one: `{id}|`, forty letters and digits,
/// and their CRC-32 in hexadecimal.
fn token(text: &str) -> bool {
    let Some((id, rest)) = text.split_once('|') else { return false };
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) || rest.len() != 48 || !rest.is_ascii() {
        return false;
    }
    let (random, check) = rest.split_at(40);
    random.bytes().all(|b| b.is_ascii_alphanumeric()) && check == format!("{:08x}", crc32(random.as_bytes()))
}

/// CRC-32 (IEEE), as PHP's `hash('crc32b', …)` gives it.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// `2026-01-15 09:00:00` and `2026-01-15T09:00:00.000000Z` are the same moment.
fn same_moment(one: &str, other: &str) -> bool {
    match (moment(one), moment(other)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// A moment to the second, in UTC, from the ways the languages write one.
fn moment(text: &str) -> Option<(String, String)> {
    let bytes = text.as_bytes();
    if bytes.len() < 10 || !(bytes[..4].iter().all(u8::is_ascii_digit) && bytes[4] == b'-' && bytes[7] == b'-') {
        return None;
    }
    let date = text[..10].to_string();
    let rest = &text[10..];
    if rest.is_empty() {
        return Some((date, "00:00:00".into()));
    }
    let rest = rest.strip_prefix('T').or_else(|| rest.strip_prefix(' '))?;
    if rest.len() < 8 {
        return None;
    }
    let time = rest[..8].to_string();
    // What follows the seconds: a fraction, then UTC (`Z`, `+00:00`) or nothing.
    let tail = rest[8..].trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    if !matches!(tail, "" | "Z" | "+00:00" | "+0000" | "UTC") {
        return None;
    }
    Some((date, time))
}

/// `/orders/1` and `http://127.0.0.1:8123/orders/1`, or the same signed for a while.
fn same_place(path: &str, url: &str) -> bool {
    if !path.starts_with('/') {
        return false;
    }
    let Some(after) = url.split_once("://").map(|(_, rest)| rest) else { return false };
    let Some(at) = after.find('/') else { return false };
    let full = &after[at..];
    full == path || (full.contains("signature=") && full.split('?').next() == Some(path))
}

// ---------------------------------------------------------------- HTTP

/// An answer, as the app sent it.
#[derive(Debug, Clone)]
pub struct Answer {
    pub status: u64,
    pub body: Vec<u8>,
    pub headers: Vec<(String, String)>,
}

impl Answer {
    /// A header of the answer, by its name in any case.
    pub fn header(&self, name: &str) -> Option<String> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.clone())
    }

    pub fn json(&self) -> Value {
        if self.body.iter().all(u8::is_ascii_whitespace) {
            return Value::Null;
        }
        serde_json::from_slice(&self.body).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&self.body).into_owned()))
    }
}

/// Send one request to `host:port` and read the whole answer. It accepts
/// JSON, unless the headers say what it accepts.
pub fn send(address: &str, method: &str, path: &str, headers: &[(&str, &str)], body: Option<&[u8]>) -> Result<Answer, String> {
    let mut stream = TcpStream::connect(address).map_err(|e| format!("{address} cannot be reached: {e}"))?;
    stream.set_read_timeout(Some(Duration::from_secs(60))).ok();
    let mut request = format!("{method} {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n");
    if !headers.iter().any(|(key, _)| key.eq_ignore_ascii_case("Accept")) {
        request.push_str("Accept: application/json\r\n");
    }
    for (key, value) in headers {
        request.push_str(&format!("{key}: {value}\r\n"));
    }
    let body = body.unwrap_or_default();
    if !body.is_empty() || !matches!(method, "GET" | "HEAD") {
        request.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes()).and_then(|_| stream.write_all(body)).map_err(|e| format!("{method} {path}: {e}"))?;

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).map_err(|e| format!("{method} {path}: {e}"))?;
    let status = line.split_whitespace().nth(1).and_then(|s| s.parse().ok()).ok_or_else(|| format!("{method} {path}: no status in `{}`", line.trim()))?;
    let mut headers = Vec::new();
    loop {
        line.clear();
        reader.read_line(&mut line).map_err(|e| format!("{method} {path}: {e}"))?;
        let text = line.trim_end();
        if text.is_empty() {
            break;
        }
        if let Some((key, value)) = text.split_once(':') {
            headers.push((key.trim().to_string(), value.trim().to_string()));
        }
    }
    let chunked = headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("transfer-encoding") && v.eq_ignore_ascii_case("chunked"));
    let length = headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("content-length")).and_then(|(_, v)| v.parse::<usize>().ok());
    let mut body = Vec::new();
    if chunked {
        loop {
            line.clear();
            reader.read_line(&mut line).map_err(|e| format!("{method} {path}: {e}"))?;
            let size = usize::from_str_radix(line.trim().split(';').next().unwrap_or("0"), 16).unwrap_or(0);
            if size == 0 {
                break;
            }
            let mut chunk = vec![0; size];
            reader.read_exact(&mut chunk).map_err(|e| format!("{method} {path}: {e}"))?;
            body.extend_from_slice(&chunk);
            line.clear();
            reader.read_line(&mut line).ok();
        }
    } else if let Some(length) = length {
        body.resize(length, 0);
        reader.read_exact(&mut body).map_err(|e| format!("{method} {path}: {e}"))?;
    } else {
        reader.read_to_end(&mut body).map_err(|e| format!("{method} {path}: {e}"))?;
    }
    Ok(Answer { status, body, headers })
}

/// A query string from what a `GET` sends: `status=paid&sort=-total`.
pub fn query(data: &Value) -> String {
    let Some(map) = data.as_object() else { return String::new() };
    let mut parts = Vec::new();
    for (key, value) in map {
        match value {
            Value::Array(items) => parts.extend(items.iter().map(|item| format!("{}[]={}", encode(key), encode(&plain(item))))),
            Value::Null => {}
            other => parts.push(format!("{}={}", encode(key), encode(&plain(other)))),
        }
    }
    parts.join("&")
}

fn plain(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Bool(true) => "1".into(),
        Value::Bool(false) => "0".into(),
        other => other.to_string(),
    }
}

fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// What is wrong between what the dry run gives and what the app gave, for the report.
pub fn difference(want: &Value, got: &Value, at: &str, out: &mut Vec<String>) {
    match (want, got) {
        (Value::Object(want), Value::Object(got)) if !want.is_empty() => {
            for (key, value) in want {
                let found = got.get(key).or_else(|| got.get(&format!("{key}_id"))).unwrap_or(&Value::Null);
                difference(value, found, &format!("{at}.{key}"), out);
            }
        }
        (Value::Array(w), Value::Array(g)) if w.len() == g.len() => {
            for (i, (w, g)) in w.iter().zip(g).enumerate() {
                difference(w, g, &format!("{at}[{i}]"), out);
            }
        }
        _ if fits(want, got) => {}
        (Value::String(w), _) if w.starts_with(AS_IS) => {
            out.push(format!("{}: {} where the path {} was expected", if at.is_empty() { "the body" } else { at.trim_start_matches('.') }, short(got), short(&json!(w[AS_IS.len()..]))));
        }
        // A file's text: the first line that differs.
        (Value::String(w), Value::String(g)) if w.contains('\n') || g.contains('\n') => {
            let (wl, gl): (Vec<&str>, Vec<&str>) = (w.split('\n').collect(), g.split('\n').collect());
            let n = wl.iter().zip(&gl).position(|(a, b)| a != b).unwrap_or(wl.len().min(gl.len()));
            let line = |lines: &[&str]| lines.get(n).map(|l| short(&json!(l))).unwrap_or_else(|| "nothing".into());
            out.push(format!("{}: line {} is {} where {} was expected", if at.is_empty() { "the body" } else { at.trim_start_matches('.') }, n + 1, line(&gl), line(&wl)));
        }
        _ => out.push(format!("{}: {} where {} was expected", if at.is_empty() { "the body" } else { at.trim_start_matches('.') }, short(got), short(want))),
    }
}

fn short(value: &Value) -> String {
    let text = if value.is_null() { "nothing".to_string() } else { value.to_string() };
    if text.chars().count() > 120 {
        format!("{}…", text.chars().take(120).collect::<String>())
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn shop() -> AppManifest {
        let project = crate::project::Project::locate(Some(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/shop")))).unwrap();
        let (source, diags) = crate::source::load(&project.sources().unwrap());
        assert!(diags.is_empty(), "{diags:?}");
        crate::app::from_source(&source).unwrap()
    }

    #[test]
    fn every_endpoint_and_page_is_a_case_for_each_caller() {
        let app = shop();
        let cases = cases(&app);
        let named = |name: &str| cases.iter().find(|c| c.name == name).unwrap_or_else(|| panic!("no case {name}"));
        // A guest is turned away, the owner is let in, a user who is neither is refused.
        assert_eq!(named("POST /api/v1/orders/1/pay as a guest").status, 401);
        assert_eq!(named("POST /api/v1/orders/1/pay as Ada Lovelace (admin)").status, 200);
        assert_eq!(named("POST /api/v1/orders/1/pay as Grace Hopper (staff)").status, 403);
        let missing = named("GET /api/v1/orders/999, which is not there");
        assert_eq!((missing.status, missing.who), (404, Some(1)));
        assert_eq!(missing.body, Want::Body(json!({"message": "No query results for model [Order] 999"})));
        let empty = named("POST /api/v1/orders with nothing sent");
        assert_eq!((empty.status, &empty.data), (422, &json!({})));
        assert!(cases.iter().all(|c| c.by == By::Token && c.from == From::Sample));

        let pages = page_cases(&app);
        let named = |name: &str| pages.iter().find(|c| c.name == name).unwrap_or_else(|| panic!("no case {name}"));
        let guest = named("page Order.list as a guest");
        assert_eq!((guest.path.as_str(), guest.status), ("/orders", 401));
        let drawn = named("page Order.list as Ada Lovelace (admin)");
        assert_eq!((drawn.by, drawn.status), (By::Page, 200));
        // With the bell's link, as a path, and how many of the user's notifications are unread.
        let bell = json!({"url": path_as_is("/_notifications"), "unread": 15});
        assert_eq!(drawn.body, Want::Body(json!({"component": "highlevel/orders/index", "props": {"notifications": bell}})));
        let read = named("page Order.list, block records, as Ada Lovelace (admin)");
        assert_eq!((read.path.as_str(), read.by), ("/orders/data/records", By::Web));
        assert!(matches!(&read.body, Want::Body(data) if data["total"].is_u64()));
        // A block the user may not see reads nothing.
        assert_eq!(named("page Overview, block visits, as Grace Hopper (staff)").body, Want::Empty);
        // A page refused is Laravel's error page to an Inertia visit and to a browser loading it in
        // full, and its words to a caller that asks for JSON; once, for the first page refused.
        let refused = named("page PageView.list as Grace Hopper (staff)");
        assert_eq!((refused.by, refused.status, &refused.body), (By::Page, 403, &Want::refused_page()));
        let whole = named("page PageView.list, loaded in full, as Grace Hopper (staff)");
        assert_eq!((whole.by, whole.status, &whole.body), (By::Browser, 403, &Want::refused_page()));
        let asked = named("page PageView.list, asked for as JSON, as Grace Hopper (staff)");
        assert_eq!((asked.by, &asked.body), (By::Web, &Want::Body(json!({"message": "This action is unauthorized."}))));
        // A page open to anyone: a visitor opens it, and reads each block as a guest may.
        let open = named("page Catalog as a guest");
        assert_eq!((open.path.as_str(), open.who, open.by, open.status), ("/catalog", None, By::Page, 200));
        assert_eq!(open.body, Want::Body(json!({"component": "highlevel/pages/catalog"})));
        let counted = named("page Catalog, block products, as a guest");
        assert_eq!((counted.path.as_str(), counted.who, counted.status), ("/catalog/data/products", None, 200));
        assert!(matches!(&counted.body, Want::Body(read) if read["value"] == json!(8)), "{:?}", counted.body);
        // Orders are for signed-in users: the block reads nothing for a visitor, and its count for a user.
        assert_eq!(named("page Catalog, block orders, as a guest").body, Want::Empty);
        assert!(matches!(named("page Catalog, block orders, as Ada Lovelace (admin)").body, Want::Body(_)));
        assert_eq!(pages.iter().filter(|c| c.by == By::Browser).count(), 1);
        // A record that is not there: the page that says so, and the record named in JSON.
        let missing = named("page Order.record for a record that is not there, as Ada Lovelace (admin)");
        assert_eq!((missing.path.as_str(), missing.by, missing.status, &missing.body), ("/orders/999", By::Page, 404, &Want::missing_page()));
        let named_missing = named("page Order.record for a record that is not there, asked for as JSON, as Ada Lovelace (admin)");
        assert_eq!((named_missing.by, &named_missing.body), (By::Web, &Want::Body(json!({"message": "No query results for model [Order] 999"}))));
        let nowhere = named("an address no route has, asked for as JSON");
        assert_eq!((nowhere.path.as_str(), nowhere.who, nowhere.status), ("/nowhere", None, 404));
        assert_eq!(nowhere.body, Want::Body(json!({"message": "The route nowhere could not be found."})));

        // A table is read each way it can be, and each filter and search narrows its rows without emptying them.
        let total = |name: &str| match &named(name).body {
            Want::Body(data) => data["total"].as_u64().unwrap(),
            other => panic!("{name}: {other:?}"),
        };
        let all = total("page Order.list, block records, sorted by total, as Ada Lovelace (admin)");
        let narrowed: Vec<&Case> = pages.iter().filter(|c| c.name.starts_with("page Order.list, block records, ") && (c.name.contains("filtered") || c.name.contains("searched"))).collect();
        let hows: Vec<&str> = narrowed.iter().map(|c| c.name.trim_start_matches("page Order.list, block records, ").trim_end_matches(", as Ada Lovelace (admin)")).collect();
        assert_eq!(hows, ["searched for 1002", "searched for grace, a customer's", "filtered by status", "filtered by customer", "filtered by total", "filtered by created_at, one day", "filtered by created_at"]);
        for case in narrowed {
            let n = total(&case.name);
            assert!(n > 0 && n < all, "{}: {n} of {all}", case.name);
        }
        assert!(named("page Order.list, block records, sorted by total, last first, as Ada Lovelace (admin)").path.ends_with("?records%5Bsort%5D=-total"));
        for how in ["in the view drafts", "grouped by customer", "10 a page, the second"] {
            named(&format!("page Order.list, block records, {how}, as Ada Lovelace (admin)"));
        }
        assert!(pages.iter().all(|c| c.from == From::Pages && !c.writes()));
    }

    #[test]
    fn each_table_is_asked_what_it_does_beyond_reading() {
        let app = shop();
        let cases = table_cases(&app);
        if std::env::var("HIGHLEVEL_SHOW_CASES").is_ok() {
            for c in &cases {
                eprintln!("{} {} {} -> {}\n  sent {}\n  {:?}\n", c.method, c.path, c.name, c.status, c.data, c.body);
            }
        }
        let named = |name: &str| cases.iter().find(|c| c.name == name).unwrap_or_else(|| panic!("no case {name}"));
        let body = |name: &str| match &named(name).body {
            Want::Body(body) => body.clone(),
            other => panic!("{name}: {other:?}"),
        };
        assert!(cases.iter().all(|c| c.by == By::Web && c.from == From::Pages));

        // Paying orders: some are, some are refused by the action, and a user who owns none of them is let do none.
        let paid = body("page Order.list, block records, pay on rows chosen, as Ada Lovelace (admin)");
        assert_eq!(paid["done"].as_u64().unwrap() + paid["failed"].as_u64().unwrap(), 4, "{paid}");
        assert!(paid["reasons"].as_array().unwrap().iter().any(|r| r.as_str().unwrap().ends_with("is not a draft.")), "{paid}");
        let theirs = body("page Order.list, block records, pay on rows chosen, as Grace Hopper (staff)");
        assert!(theirs["skipped"].as_u64().unwrap() > 0, "{theirs}");
        assert_eq!(named("page Order.list, block records, acted on by an action it does not have, as Ada Lovelace (admin)").status, 404);
        let unsent = named("page Order.list, block records, add_item on rows chosen, with nothing to go on, as Ada Lovelace (admin)");
        assert_eq!(unsent.status, 422);
        assert_eq!(body(&unsent.name)["errors"]["input.unit_price"], json!(["The input.unit price field is required."]));
        assert_eq!(body("page Order.list, block records, set:status to a value it does not take, as Ada Lovelace (admin)")["errors"]["value"], json!(["The selected value is invalid."]));
        // A customer that orders point to stays: the database refuses.
        assert_eq!(body("page Customer.list, block records, delete on every row, as Ada Lovelace (admin)")["reasons"], json!(["The database would not allow it."]));

        // A CSV file starts with the mark of UTF-8, names its columns, and words its values as the table does.
        let csv = named("page Order.list, block records, exported as a CSV file, as Ada Lovelace (admin)");
        assert_eq!(csv.file, Some(("text/csv; charset=UTF-8".into(), "orders-2026-01-15.csv".into())));
        let text = body(&csv.name);
        let text = text.as_str().unwrap();
        assert!(text.starts_with("\u{FEFF}Number,\"Customer email\",Status,Customer,Total,Note,Placed\n"), "{text}");
        let orders = crate::dry::page::test_records(&app)["Order"].as_array().map_or(0, Vec::len);
        assert_eq!(text.lines().count(), 1 + orders);
        let workbook = named("page Order.list, block records, exported as an Excel workbook, as Ada Lovelace (admin)");
        assert_eq!((workbook.status, &workbook.body), (200, &Want::Any));
        assert_eq!(named("page Order.list, block records, exported in a format it does not write, as Ada Lovelace (admin)").status, 422);

        // Rows are made, or left out with what is wrong with each, by their number in the file.
        let checked = body("page Order.list, block records, imported from a CSV file, only checked, as Ada Lovelace (admin)");
        assert_eq!((checked["rows"].as_u64(), checked["made"].as_u64(), checked["ready"].as_u64()), (Some(4), Some(0), Some(3)), "{checked}");
        assert_eq!(checked["failures"][0]["row"], json!(5), "{checked}");
        let errors = checked["failures"][0]["errors"].as_array().unwrap();
        assert!(errors.contains(&json!("No customer is called “Nobody”.")), "{errors:?}");
        assert!(errors.contains(&json!("The number field is required.")), "{errors:?}");
        let made = named("page Order.list, block records, imported from a CSV file, as Ada Lovelace (admin)");
        let imported = body(&made.name);
        // The copy of the first row is a number taken by then.
        assert_eq!((imported["made"].as_u64(), imported["failed"].as_u64()), (Some(2), Some(2)), "{imported}");
        assert_eq!(made.records["Order"].as_array().unwrap().len(), orders + 2);
        assert!(made.form.as_ref().is_some_and(|f| f.iter().any(|(k, p)| k == "file" && matches!(p, Part::File(name, _) if name == "orders.csv"))));
        let western = named("page Customer.list, block records, imported from a CSV file in Windows' Western encoding, as Ada Lovelace (admin)");
        assert!(western.records["Customer"].as_array().unwrap().iter().any(|c| c["name"] == json!("Café crème")), "{:?}", western.body);
        assert_eq!(body("page Order.list, block records, imported from a CSV file with no column for number, as Ada Lovelace (admin)")["errors"]["columns"], json!(["Every row needs Number: choose the column each is in."]));
    }

    #[test]
    fn the_bell_is_asked_as_the_browser_asks_it() {
        let app = shop();
        let cases = bell_cases(&app);
        if std::env::var("HIGHLEVEL_SHOW_CASES").is_ok() {
            for c in &cases {
                eprintln!("{} {} {} -> {}\n  sent {}\n  {:?}\n", c.method, c.path, c.name, c.status, c.data, c.body);
            }
        }
        assert_eq!(cases.len(), 23);
        assert!(cases.iter().all(|c| c.by == By::Web && c.from == From::Pages && c.path.starts_with("/_notifications")));
        let named = |name: &str| cases.iter().find(|c| c.name == name).unwrap_or_else(|| panic!("no case {name}"));
        let body = |case: &Case| match &case.body {
            Want::Body(body) => body.clone(),
            other => panic!("{}: {other:?}", case.name),
        };
        let kept = |case: &Case| case.records[STORED].as_array().cloned().unwrap_or_default();
        let start = page_records(&app)[STORED].as_array().cloned().unwrap();

        // A guest is turned away; a user reads their own, more than a page of them, or none.
        assert_eq!((named("GET /_notifications as a guest").status, body(named("GET /_notifications as a guest"))), (401, json!({"message": "Unauthenticated."})));
        let ada = body(named("GET /_notifications as Ada Lovelace (admin)"));
        assert_eq!((ada["items"].as_array().map(Vec::len), ada["unread"].as_u64()), (Some(20), Some(15)), "{ada}");
        assert_eq!(body(named("GET /_notifications as Alan Turing")), json!({"items": [], "next": null, "unread": 0}));
        let second = named("GET /_notifications, the second page, as Ada Lovelace (admin)");
        assert_eq!(second.data["cursor"], ada["next"]);
        assert_eq!(body(second)["items"].as_array().map(Vec::len), Some(3));
        assert_eq!(named("GET /_notifications, unread as true, which is not a yes or no to Laravel, as Ada Lovelace (admin)").status, 422);
        assert!(cases.iter().filter(|c| !c.writes()).all(|c| c.records.is_null()));

        // A write is held to the notifications kept after it: each read, one fewer, or as they were.
        let all_read = named("PATCH /_notifications as Ada Lovelace (admin)");
        assert_eq!(body(all_read), json!({"unread": 0}));
        assert!(kept(all_read).iter().filter(|r| r["notifiable_id"] == 1 && r["notifiable_type"] == bell::USER_TYPE).all(|r| r["read_at"].is_string()));
        let gone = cases.iter().find(|c| c.method == "DELETE" && c.name.ends_with(" as Ada Lovelace (admin)")).unwrap();
        assert_eq!((gone.status, kept(gone).len()), (200, start.len() - 1));
        for c in cases.iter().filter(|c| c.writes() && c.status != 200) {
            assert_eq!(kept(c), start, "{}", c.name);
        }
        let theirs = cases.iter().find(|c| c.method == "DELETE" && c.name.ends_with("whose it is not")).unwrap();
        let id = theirs.path.rsplit('/').next().unwrap();
        assert_eq!((theirs.status, body(theirs)), (404, json!({"message": format!("No query results for model [DatabaseNotification] {id}")})));
        let nothing = cases.iter().find(|c| c.name.starts_with("PATCH") && c.name.contains("with nothing sent")).unwrap();
        assert_eq!(body(nothing)["errors"], json!({"read": ["The read field is required."]}));

        // The host is given the notifications as rows of their own table, after every model's.
        let tables = tables(&app, &page_records(&app));
        let last = tables.as_array().unwrap().last().unwrap();
        assert_eq!((last["table"].as_str(), last["rows"].as_array().map(Vec::len)), (Some("notifications"), Some(start.len())));
        assert_eq!(last["rows"][0], start[0]);
    }

    #[test]
    fn each_command_is_run_and_the_scheduler_asked_when_each_task_runs() {
        let app = shop();
        let commands = command_cases(&app);
        let names: Vec<&str> = commands.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["command job:prune-drafts", "command job:prune-drafts --queue"]);
        assert_eq!((commands[1].path.as_str(), &commands[1].data), (COMMAND, &json!({"name": "job:prune-drafts", "args": ["--queue"]})));
        assert_eq!(commands[0].body, Want::Body(json!({"exit": 0, "output": "PruneDrafts ran.\n"})));
        assert_eq!(commands[1].set_off.as_ref().unwrap()["jobs"], json!([{"job": "PruneDrafts", "args": [], "queued": true}]));

        let due = schedule_cases(&app);
        assert_eq!(due.len(), 24);
        let at = |name: &str| due.iter().find(|c| c.name == format!("the scheduler at {name} UTC")).unwrap_or_else(|| panic!("{name}"));
        // Monday at 09:00 in London: 09:00 UTC in the winter, 08:00 in the summer, the week the clocks change.
        let summer = at("Monday 2026-03-30 08:00");
        assert_eq!((summer.path.as_str(), &summer.data), (DUE, &json!({"at": "2026-03-30 08:00:00"})));
        assert_eq!(summer.body, Want::Body(json!({"due": ["highlevel:PruneDrafts:2"], "failed": []})));
        assert_eq!(summer.set_off.as_ref().unwrap()["jobs"], json!([{"job": "PruneDrafts", "args": [], "queued": true}]));
        assert!(matches!(summer.from, From::At(_)));
        assert_eq!(at("Monday 2026-03-23 09:00").body, Want::Body(json!({"due": ["highlevel:PruneDrafts:2"], "failed": []})));
        // And 09:00 UTC again from the week the clocks are put back.
        assert_eq!(at("Monday 2026-10-19 08:00").body, Want::Body(json!({"due": ["highlevel:PruneDrafts:2"], "failed": []})));
        assert_eq!(at("Monday 2026-10-26 09:00").body, Want::Body(json!({"due": ["highlevel:PruneDrafts:2"], "failed": []})));
        for idle in ["Monday 2026-03-23 08:00", "Monday 2026-03-30 09:00", "Tuesday 2026-03-31 08:00", "Friday 2026-01-16 01:00", "Monday 2026-10-19 09:00", "Monday 2026-10-26 08:00", "Tuesday 2026-10-27 09:00"] {
            assert_eq!(at(idle).body, Want::Body(json!({"due": [], "failed": []})), "{idle}");
        }
        assert_eq!(at("Friday 2026-01-16 02:00").set_off.as_ref().unwrap()["jobs"], json!([{"job": "PruneDrafts", "args": [], "queued": false}]));
        // Each starts from the sample as it is then.
        let records = summer.records["Order"].as_array().unwrap();
        assert!(records.iter().all(|order| order["created_at"].as_str().is_some_and(|made| made.starts_with("2026-03-2"))), "{records:?}");
    }

    #[test]
    fn a_user_is_made_with_a_role_and_signs_in_and_a_role_not_named_is_refused() {
        let app = shop();
        let cases = user_cases(&app);
        let names: Vec<&str> = cases.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "command highlevel:user margaret@example.com --name=Margaret Hamilton --role=admin --password=…, then signing in",
                "command highlevel:user ada@example.com --role=staff",
                "command highlevel:user katherine@example.com",
                "command highlevel:user margaret@example.com --role=owner",
            ]
        );
        let made = &cases[0];
        assert_eq!(made.data, json!({"name": "highlevel:user", "args": ["margaret@example.com", "--name=Margaret Hamilton", "--role=admin", "--password=hamilton-apollo-11"]}));
        assert_eq!(made.body, Want::Body(json!({"exit": 0, "output": "Made the user margaret@example.com, with the name Margaret Hamilton and the role admin.\n"})));
        let users = made.records["User"].as_array().unwrap();
        assert_eq!((users.len(), &users[3]["email"], &users[3]["role"]), (4, &json!("margaret@example.com"), &json!("admin")));
        // Then signs in with the password given, on the records the command left.
        let then = made.then.as_ref().unwrap();
        assert_eq!((then.method.as_str(), then.path.as_str(), then.who), ("POST", "/api/v1/auth/login", None));
        assert_eq!(then.data, json!({"email": "margaret@example.com", "password": "hamilton-apollo-11"}));
        assert_eq!((then.status, &then.body), (200, &Want::Body(json!({"data": {"token": TOKEN, "user": {"id": 4, "name": "Margaret Hamilton", "email": "margaret@example.com", "role": "admin"}}}))));

        assert_eq!(cases[1].body, Want::Body(json!({"exit": 0, "output": "The user ada@example.com now has the role staff.\n"})));
        assert_eq!(cases[1].records["User"][0]["role"], "staff");
        // A password made at random is any the apps make.
        let Want::Body(random) = &cases[2].body else { panic!() };
        let said = random["output"].as_str().unwrap();
        let made_by_php = said.replace(crate::dry::users::RANDOM, "onPZsRC0OaLP6mNEOYga");
        assert!(fits(random, &json!({"exit": 0, "output": made_by_php})));
        assert!(!fits(random, &json!({"exit": 0, "output": said.replace(crate::dry::users::RANDOM, "short")})));
        assert_eq!(cases[3].body, Want::Body(json!({"exit": 1, "output": "`owner` is not a role of the app: its policies name admin and staff. Nothing was changed.\n"})));
        assert_eq!(cases[3].records["User"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn a_path_wanted_as_it_is_fits_no_address_in_full() {
        let want = json!({"url": path_as_is("/_notifications")});
        assert!(fits(&want, &json!({"url": "/_notifications"})));
        assert!(!fits(&want, &json!({"url": "http://127.0.0.1:8123/_notifications"})));
        let mut out = Vec::new();
        difference(&want, &json!({"url": "http://127.0.0.1:8123/_notifications"}), "", &mut out);
        assert_eq!(out, vec![r#"url: "http://127.0.0.1:8123/_notifications" where the path "/_notifications" was expected"#]);
        // A path not wanted as it is still fits an address in full.
        assert!(fits(&json!("/_notifications"), &json!("http://127.0.0.1:8123/_notifications")));
    }

    #[test]
    fn a_moment_fits_however_a_language_writes_it() {
        assert!(fits(&json!("2026-01-15 09:00:00"), &json!("2026-01-15T09:00:00.000000Z")));
        assert!(fits(&json!("2026-01-15T09:00:00.000000Z"), &json!("2026-01-15T09:00:00Z")));
        assert!(fits(&json!("2026-01-15"), &json!("2026-01-15T00:00:00+00:00")));
        assert!(!fits(&json!("2026-01-15 09:00:00"), &json!("2026-01-15T09:00:01Z")));
        // A moment in another zone is not taken for UTC.
        assert!(!fits(&json!("2026-01-15 09:00:00"), &json!("2026-01-15T09:00:00+02:00")));
    }

    #[test]
    fn a_record_fits_on_what_the_dry_run_holds() {
        let want = json!({"id": 1, "total": "120.00", "customer": 1});
        assert!(fits(&want, &json!({"id": 1, "total": "120.00", "customer_id": 1, "note": "x"})));
        assert!(fits(&json!({"total": 120}), &json!({"total": "120.00"})));
        assert!(!fits(&want, &json!({"id": 1, "total": "120.01", "customer_id": 1})));
        assert!(!fits(&json!([1, 2]), &json!([1, 2, 3])));
        let mut out = Vec::new();
        difference(&json!({"data": {"status": "paid"}}), &json!({"data": {"status": "draft"}}), "", &mut out);
        assert_eq!(out, vec![r#"data.status: "draft" where "paid" was expected"#]);
    }

    #[test]
    fn each_action_test_is_asked_of_the_host_as_the_dry_run_plays_it() {
        let app = shop();
        let cases = action_cases(&app);
        let played: Vec<&Case> = cases.iter().filter_map(|case| case.as_ref().ok()).collect();
        let named = |name: &str| played.iter().find(|case| case.name == name).unwrap_or_else(|| panic!("{name}"));
        let added = named("action AddItem: a line adds to the total");
        assert_eq!((added.path.as_str(), added.status), (ACTION, 200));
        assert_eq!(added.data["action"], "AddItem");
        assert_eq!((&added.data["args"]["order"], &added.data["args"]["unit_price"]), (&json!(1), &json!("19.50")));
        // A record it gives back is answered as its id; the host starts from the rows the test gives.
        assert!(matches!(&added.body, Want::Body(body) if body["returns"].is_u64()), "{:?}", added.body);
        assert!(matches!(&added.from, From::Given { records, .. } if records["Order"][0]["status"] == "draft"), "{:?}", added.from);
        // A `fail` step is answered with its status and message.
        let refused = named("action PayOrder: an order that is already paid is refused");
        assert_eq!((refused.status, &refused.body), (409, &Want::Body(json!({"message": "Order A-1 is not a draft."}))));
        // Anything else it gives back is answered as it is, and what it set off is held.
        let shipped = named("action ShipPaidOrders: paid orders are shipped and their owners told");
        assert_eq!(shipped.body, Want::Body(json!({"returns": 2})));
        assert!(shipped.set_off.is_some());
        // A test whose action calls a native function, as paying starts the receipt's job, is the app's own tests' to play.
        let aside: Vec<&String> = cases.iter().filter_map(|case| case.as_ref().err()).map(|(name, _)| name).collect();
        assert_eq!(aside, ["action PayOrder: a draft with a line is paid"]);
        // Rows are put in after the ones they belong to, whatever order the entries give.
        let order: Vec<&str> = app.seeding_order().iter().map(|e| e.name.as_str()).collect();
        let at = |name: &str| order.iter().position(|n| *n == name).unwrap();
        assert!(at("Order") < at("OrderItem"), "{order:?}");
    }

    #[test]
    fn a_random_text_fits_any_letters_and_digits_as_long() {
        let random = crate::dry::RANDOM_TEXT;
        let want = json!(format!("https://localhost/invitations/{random}{random}"));
        let made = |with: &str| json!(format!("https://localhost/invitations/{with}"));
        assert!(fits(&want, &made("Zq8r2LmN0pQr5tUv7xYa3bCd")));
        assert!(fits(&want, &made(&format!("{random}{random}"))));
        assert!(!fits(&want, &made("Zq8r2LmN0pQr5tUv7xYa3bC")), "a letter short");
        assert!(!fits(&want, &made("Zq8r2LmN-pQr5tUv7xYa3bCd")), "not a letter or digit");
        assert!(!fits(&want, &json!(format!("https://localhost/invites/{random}{random}"))), "the rest is held as it is");
    }

    #[test]
    fn a_token_fits_in_the_form_sanctum_makes() {
        assert!(fits(&json!(TOKEN), &json!("4|z2wBKytxZDYpL6UdtClYeOmtvWXOXNF9PhvROGm81965c26a")));
        // The check digits are those of the forty before them.
        assert!(!fits(&json!(TOKEN), &json!("4|z2wBKytxZDYpL6UdtClYeOmtvWXOXNF9PhvROGm81965c26b")));
        assert!(!fits(&json!(TOKEN), &json!("z2wBKytxZDYpL6UdtClYeOmtvWXOXNF9PhvROGm8")));
    }

    #[test]
    fn a_write_holds_what_it_set_off() {
        let app = shop();
        let cases = cases(&app);
        let named = |name: &str| cases.iter().find(|c| c.name == name).unwrap_or_else(|| panic!("no case {name}"));
        // Paying tells the customer by mail, and starts the receipt, whose own mail is the app's to say.
        let paid = named("POST /api/v1/orders/1/pay as Ada Lovelace (admin)").set_off.clone().unwrap();
        assert_eq!(paid["mail"][0]["subject"], "Order A-1001 is paid");
        assert_eq!(paid["mail"][0]["to"], json!(["ada@example.com"]));
        assert_eq!(paid["mail"][0]["action"]["text"], "See the order");
        // The email whole, as Laravel writes it: its text and its HTML.
        let text = paid["mail"][0]["text"].as_str().unwrap();
        assert!(text.starts_with("Laravel: http://localhost\n\n# Hello!\n\nHello Ada Lovelace,\n\nWe received 120.00 for order A-1001.\n\nSee the order: https://shop.test/orders/1\n\nRegards,\nLaravel\n\n"), "{text}");
        assert!(text.ends_with("\n\n© 2026 Laravel. All rights reserved.\n"), "{text}");
        let html = paid["mail"][0]["html"].as_str().unwrap();
        assert!(html.starts_with("<!DOCTYPE html PUBLIC") && html.contains(">See the order</a>") && html.ends_with("</html>"), "{html}");
        assert_eq!(paid["mail"][1], json!({"native": "send_receipt"}));
        assert_eq!(paid["jobs"], json!([{"job": "SendReceipt", "args": [1], "queued": true}]));
        // A new order is announced, and its listener starts the receipt.
        let made = named("POST /api/v1/orders as Ada Lovelace (admin)").set_off.clone().unwrap();
        assert_eq!(made["events"], json!([{"event": "OrderCreated", "record": 4}]));
        assert_eq!(made["jobs"][0]["job"], "SendReceipt");
        // Refused, it sets nothing off; and a read is not asked.
        assert_eq!(named("POST /api/v1/orders/1/pay as a guest").set_off, Some(json!({"mail": [], "jobs": [], "events": []})));
        assert_eq!(named("GET /api/v1/orders as a guest").set_off, None);
        // A notification kept is a row of Laravel's table, its id new.
        let kept: Vec<Value> = cases.iter().chain(&table_cases(&app)).flat_map(|c| c.records[STORED].as_array().cloned().unwrap_or_default()).filter(|row| row["id"] == UUID).collect();
        assert!(!kept.is_empty(), "no case keeps a notification");
        assert!(kept.iter().all(|row| row["notifiable_type"] == bell::USER_TYPE && row["read_at"].is_null() && row["data"]["notice"]["title"].is_string()), "{kept:?}");
    }

    #[test]
    fn an_email_is_held_word_for_word() {
        let mail = |text: &str| json!({"to": ["ada@example.com"], "subject": "Paid", "lines": ["Hi."], "action": null, "text": text, "html": null});
        let sent = |mail: Value| json!({"mail": [mail], "jobs": [], "events": []});
        let mut problems = Vec::new();
        set_off_difference(&sent(mail("Laravel\n\nHi.\n")), &sent(mail("Laravel\n\nHi.\n")), &mut problems);
        assert!(problems.is_empty(), "{problems:?}");
        // Where only the words differ, where they first do.
        set_off_difference(&sent(mail("Laravel\n\nHi.\n")), &sent(mail("Laravel\n\nHello.\n")), &mut problems);
        assert_eq!(problems, [r#""Paid" to ada@example.com: ["Hi."]: its text has "Hello." on line 3 where "Hi." was expected"#]);
        problems.clear();
        let mut html = mail("Hi.");
        html["html"] = json!("<p>Hi.</p>");
        set_off_difference(&sent(html), &sent(mail("Hi.")), &mut problems);
        assert_eq!(problems, [r#""Paid" to ada@example.com: ["Hi."]: its HTML is nothing where "<p>Hi.</p>" was expected"#]);
        // Where more differs, the mail as a whole.
        problems.clear();
        let mut other = mail("Hello.");
        other["subject"] = json!("Shipped");
        set_off_difference(&sent(mail("Hi.")), &sent(other), &mut problems);
        assert_eq!(problems, [r#"it sent "Shipped" to ada@example.com: ["Hi."] where "Paid" to ada@example.com: ["Hi."] was expected"#]);
        assert_eq!(first_difference(&json!("a\nb"), &json!("a")), "has nothing on line 2 where \"b\" was expected");
    }

    #[test]
    fn a_function_of_the_apps_own_may_send_any_mail() {
        let mail = |subject: &str| json!({"to": ["ada@example.com"], "subject": subject, "lines": ["Hi."], "action": null});
        let native = json!({"native": "send_receipt"});
        assert!(mail_fits(&[mail("Paid"), native.clone()], &[mail("Paid")]));
        assert!(mail_fits(&[mail("Paid"), native.clone()], &[mail("Paid"), mail("Receipt"), mail("Receipt")]));
        assert!(mail_fits(&[native.clone(), mail("Paid")], &[mail("Receipt"), mail("Paid")]));
        // What the dry run says is sent is held, in order.
        assert!(!mail_fits(&[mail("Paid"), native], &[mail("Receipt")]));
        assert!(!mail_fits(&[mail("Paid"), mail("Shipped")], &[mail("Shipped"), mail("Paid")]));
        assert!(!mail_fits(&[], &[mail("Paid")]));
    }

    #[test]
    fn a_notification_kept_is_found_whatever_its_new_id() {
        let row = |id: &str, number: &str| json!({"id": id, "data": {"number": number}, "read_at": null});
        let want = [row(UUID, "A-1"), row(UUID, "A-2"), row("0001", "A-0")];
        // Kept in the order of their ids, what they hold as JSON text.
        let mut got = vec![row("0001", "A-0"), row("9e0b7f8a-1d2c-4b3a-8e5f-6a7b8c9d0e1f", "A-2"), row("f1b6d2a4-0c55-4a3e-9d61-2b8f0e7c4a10", "A-1")];
        got[2]["data"] = json!("{\"number\":\"A-1\"}");
        let mut problems = Vec::new();
        kept_notifications(&want, &got, &mut problems);
        assert!(problems.is_empty(), "{problems:?}");
        kept_notifications(&[row(UUID, "A-3")], &got[1..2], &mut problems);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(fits(&json!(UUID), &json!("9E0B7F8A-1D2C-4B3A-8E5F-6A7B8C9D0E1F")));
        assert!(!fits(&json!(UUID), &json!("9e0b7f8a1d2c4b3a8e5f6a7b8c9d0e1f")));
    }

    #[test]
    fn a_stored_row_fits_with_its_json_and_its_ones_and_noughts() {
        assert!(stored_fits(&json!({"paid": true, "labels": ["new"], "specs": {}}), &json!({"paid": 1, "labels": "[\"new\"]", "specs": "[]"})));
        assert!(!stored_fits(&json!({"paid": true}), &json!({"paid": 0})));
    }

    #[test]
    fn an_address_fits_in_full_or_signed() {
        assert!(fits(&json!("/files/a.jpg"), &json!("http://127.0.0.1:8123/files/a.jpg")));
        assert!(fits(&json!("/files/a.jpg"), &json!("http://127.0.0.1:8123/files/a.jpg?expires=1&signature=ab")));
        assert!(!fits(&json!("/files/a.jpg"), &json!("http://127.0.0.1:8123/files/b.jpg")));
    }

    #[test]
    fn a_nested_query_is_written_as_php_reads_it() {
        assert_eq!(nested("records", &json!({"filter": {"status": ["paid"], "total": {"min": "50"}}, "sort": "-total"})), "records%5Bfilter%5D%5Bstatus%5D%5B%5D=paid&records%5Bfilter%5D%5Btotal%5D%5Bmin%5D=50&records%5Bsort%5D=-total");
    }

    #[test]
    fn a_query_is_written_as_the_frameworks_read_it() {
        assert_eq!(query(&json!({"status": ["paid", "draft"], "sort": "-total", "search": "ada lovelace"})), "status[]=paid&status[]=draft&sort=-total&search=ada%20lovelace");
    }

    #[test]
    fn the_rust_host_is_the_test_binary_cargo_built() {
        // What `cargo test --no-run --test highlevel --message-format=json-render-diagnostics` prints, cut short.
        let messages = [
            r#"{"reason":"compiler-artifact","package_id":"path+file:///app#0.1.0","target":{"kind":["lib"],"crate_types":["lib"],"name":"app","src_path":"/app/src/lib.rs","test":true},"filenames":["/build/debug/deps/libapp-1.rlib"],"executable":null,"fresh":true}"#,
            r#"{"reason":"compiler-artifact","package_id":"path+file:///app#0.1.0","target":{"kind":["bin"],"crate_types":["bin"],"name":"highlevel","src_path":"/app/src/main.rs","test":true},"filenames":["/build/debug/highlevel"],"executable":"/build/debug/highlevel","fresh":true}"#,
            "not json: Compiling app v0.1.0",
            r#"{"reason":"compiler-artifact","package_id":"path+file:///app#0.1.0","target":{"kind":["test"],"crate_types":["bin"],"name":"highlevel","src_path":"/app/tests/highlevel/main.rs","test":true},"filenames":["/build/debug/deps/highlevel-8f05"],"executable":"/build/debug/deps/highlevel-8f05","fresh":false}"#,
            r#"{"reason":"build-finished","success":true}"#,
        ]
        .join("\n");
        assert_eq!(built_test(&messages, "highlevel"), Some(std::path::PathBuf::from("/build/debug/deps/highlevel-8f05")));
        assert_eq!(built_test(&messages, "welcome"), None);
        assert_eq!(built_test("", "highlevel"), None);
    }

    #[test]
    fn a_log_is_told_by_its_last_lines() {
        assert_eq!(tail("one\ntwo\nthree\n", 2), "two\nthree");
        assert_eq!(tail("one", 5), "one");
        assert_eq!(tail("", 3), "");
    }

    /// An error page is read for its title and its words, whatever its markup.
    #[test]
    fn an_error_page_is_read_as_a_person_reads_it() {
        let page = include_str!("gen/kit/shared/error_page.html").replace("{title}", "Forbidden").replace("{code}", "403").replace("{message}", "Ada&#039;s &lt;order&gt; &amp; more");
        assert_eq!(page_words(&page), ("Forbidden".to_string(), "403 Ada's <order> & more".to_string()));
        assert_eq!(page_words("<p>No page</p>"), (String::new(), String::new()));
    }
}
