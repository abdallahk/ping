//! `highlevel try`: a dry run of one way into the app.
//!
//! An endpoint, a job, an action or a record's event is played from the
//! entries alone, against a pretend database held in memory. The run goes
//! through what the generated code goes through, in the same order: the
//! token, the record in the address, the policy, the validation, the steps,
//! what they set off, the answer. It reports each thing as it happens and
//! what the app would have written, sent and queued.
//!
//! Nothing is touched: no database, no queue, no mail, no PHP. A function
//! that cannot run this way (a native one, or one that reaches outside the
//! app) is stood in for, and the report says so.

mod fns;
pub mod bell;
/// A notification's email as Laravel writes it: the Rust kit's own, so the
/// dry run writes what the apps send.
#[path = "gen/kit/rust/letter.rs"]
mod letter;
pub mod page;
mod paginator;
mod steps;
mod rich;
pub mod schedule;
pub mod users;
mod values;
mod world;

pub use fns::{call, played, render_call, render_tests, sample_records, test, TEST_MOMENT};
pub use steps::{MAIL_FROM, RANDOM_TEXT};
pub use values::http_reply;

/// A value as a query carries it: text, a yes or no as 1 or 0, and lists and
/// maps of the same.
fn as_query(value: Value) -> Value {
    match value {
        Value::Number(n) => Value::String(n.to_string()),
        Value::Bool(b) => Value::String(if b { "1" } else { "0" }.into()),
        Value::Array(items) => Value::Array(items.into_iter().map(as_query).collect()),
        Value::Object(map) => Value::Object(map.into_iter().map(|(k, v)| (k, as_query(v))).collect()),
        other => other,
    }
}

/// The token a dry run gives for one that would be new and random: an app
/// gives `{id}|` and forty letters and digits, then their CRC-32.
pub const TOKEN: &str = "dry-run-token";

/// The id a dry run gives a row that would get a new uuid, such as a kept
/// notification.
pub const UUID: &str = "dry-run-uuid";

use crate::app::{allows_guests, Allow, ActionInfo, AppManifest, CommandInfo, EventInfo, FieldInfo, JobInfo, ParamInfo, Route, AUTH_CONTROLLER};
use serde_json::{json, Map, Value};
use steps::{Failure, Run, Why};
use values::{as_text, date_text, day_text, iso_text, loose_eq, parse_date, slug, V};
use world::{id_of, sample_of, World, USER};

/// What to play, and from where.
#[derive(Debug, Default)]
pub struct Scenario {
    /// `POST /api/v1/orders/1/pay`, `job PruneDrafts`, `action PayOrder`,
    /// `event OrderCreated 1`, `command job:prune-drafts --queue`, `schedule`.
    pub entry: Vec<String>,
    /// Who is calling: `guest`, a user's id, or a role.
    pub who: Option<String>,
    /// What is sent: the body, the query, or the arguments by name.
    pub data: Option<Value>,
    /// The records to start from, model by model, in place of the sample ones.
    pub records: Option<Value>,
    /// What a function that cannot run here is taken to return, by its name.
    pub pretend: Option<Value>,
    /// The moment it is played at.
    pub now: Option<String>,
    /// Whether a queued job runs as it is handed over, as on Laravel's `sync`
    /// queue, rather than once the work is done.
    pub sync_queue: bool,
}

enum Entry<'a> {
    Http { route: &'a Route, id: Option<u64>, concrete: String, query: Map<String, Value> },
    Job(&'a JobInfo),
    Action(&'a ActionInfo),
    Event(&'a EventInfo, Option<u64>),
    /// A command, and whether it hands its job to the queue (`--queue`).
    Command(&'a CommandInfo, bool),
    /// `highlevel:user`, which every app has: a user made, or changed.
    User(users::Asked),
    /// The scheduler, at the moment played.
    Schedule,
}

const METHODS: [&str; 5] = ["GET", "POST", "PUT", "PATCH", "DELETE"];

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if text.get(i + 1..i + 3).is_some_and(|hex| u8::from_str_radix(hex, 16).is_ok()) => {
                out.push(u8::from_str_radix(&text[i + 1..i + 3], 16).unwrap_or(b'?'));
                i += 2;
            }
            other => out.push(other),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn find_route<'a>(app: &'a AppManifest, method: &str, path: &str) -> Result<(&'a Route, Option<String>), String> {
    let wanted: Vec<&str> = path.trim_matches('/').split('/').collect();
    let mut found: Option<(&Route, Option<String>, usize)> = None;
    for route in app.routes.iter().filter(|r| r.method.eq_ignore_ascii_case(method)) {
        let parts: Vec<&str> = route.path.trim_matches('/').split('/').collect();
        if parts.len() != wanted.len() {
            continue;
        }
        let mut id = None;
        let mut open = 0;
        let fits = parts.iter().zip(&wanted).all(|(part, given)| {
            if part.starts_with('{') {
                open += 1;
                id = Some(given.to_string());
                true
            } else {
                part == given
            }
        });
        // A path that is written out wins over one with a place for an id: `orders/revenue` over `orders/{id}`.
        if fits && found.as_ref().is_none_or(|(_, _, best)| open < *best) {
            found = Some((route, id, open));
        }
    }
    match found {
        Some((route, id, _)) => Ok((route, id)),
        None => {
            let same: Vec<String> = app.routes.iter().filter(|r| r.path.trim_matches('/') == path.trim_matches('/')).map(|r| r.method.clone()).collect();
            Err(if same.is_empty() {
                format!("no endpoint answers {method} {path}. `highlevel routes` lists them")
            } else {
                format!("{path} answers {}, not {method}", same.join(", "))
            })
        }
    }
}

/// The words of an entry. A word with spaces in it is split, as a shell
/// splits it, quotes and all; an option given its value is one word, as the
/// shell gave it: `--name=Ada Lovelace`.
fn words_of(given: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for word in given {
        if word.starts_with("--") && word.contains('=') {
            out.push(word.clone());
            continue;
        }
        let mut current: Option<String> = None;
        let mut quote: Option<char> = None;
        for c in word.chars() {
            match (quote, c) {
                (Some(q), c) if c == q => quote = None,
                (Some(_), c) => current.get_or_insert_with(String::new).push(c),
                (None, '"' | '\'') => {
                    quote = Some(c);
                    current.get_or_insert_with(String::new);
                }
                (None, c) if c.is_whitespace() => out.extend(current.take()),
                (None, c) => current.get_or_insert_with(String::new).push(c),
            }
        }
        out.extend(current);
    }
    out
}

fn entry_of<'a>(app: &'a AppManifest, words: &[String]) -> Result<Entry<'a>, String> {
    let owned = words_of(words);
    let words: Vec<&str> = owned.iter().map(String::as_str).collect();
    let usage = "say what to try: `POST /api/v1/orders/1/pay`, `job <Name>`, `action <Name>`, `event <Name> [id]`, `command <name> [--queue]` or `schedule`";
    let Some(first) = words.first() else { return Err(usage.to_string()) };
    let named = |kind: &str| words.get(1).copied().ok_or_else(|| format!("which {kind}? `highlevel try {kind} <Name>`"));
    match *first {
        method if METHODS.contains(&method.to_ascii_uppercase().as_str()) => {
            let Some(address) = words.get(1) else { return Err(format!("which path? `highlevel try {method} /api/v1/…`")) };
            let (path, query) = address.split_once('?').unwrap_or((address, ""));
            let (route, id) = find_route(app, method, path)?;
            let mut asked = Map::new();
            for pair in query.split('&').filter(|pair| !pair.is_empty()) {
                let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
                asked.insert(decode(key), json!(decode(value)));
            }
            // An id that is no number is the id of no record.
            let id = id.filter(|id| !id.starts_with('{')).map(|id| id.parse::<u64>().unwrap_or(0));
            Ok(Entry::Http { route, id, concrete: format!("/{}", path.trim_matches('/')), query: asked })
        }
        "job" => {
            let name = named("job")?;
            app.job(name).map(Entry::Job).ok_or_else(|| format!("there is no job `{name}`"))
        }
        "action" => {
            let name = named("action")?;
            app.action(name).map(Entry::Action).ok_or_else(|| format!("there is no action `{name}`"))
        }
        "event" => {
            let name = named("event")?;
            let id = words.get(2).map(|id| id.parse::<u64>().unwrap_or(0));
            app.event(name).map(|event| Entry::Event(event, id)).ok_or_else(|| format!("there is no event `{name}`"))
        }
        // By the name artisan knows it by, or its entry's.
        "command" => {
            let name = named("command")?;
            if name == users::NAME {
                return users::asked(&owned[2..]).map(Entry::User);
            }
            let command = app.commands.iter().find(|c| c.signature == name || c.name == name).ok_or_else(|| format!("there is no command `{name}`"))?;
            let mut queue = false;
            for option in &words[2..] {
                match *option {
                    "--queue" => queue = true,
                    other => return Err(format!("`{}` takes no `{other}`. It takes: --queue", command.signature)),
                }
            }
            Ok(Entry::Command(command, queue))
        }
        "schedule" => Ok(Entry::Schedule),
        _ => Err(usage.to_string()),
    }
}

// ------------------------------------------------------------ who calls

fn lets_in(allow: &Allow, user: Option<&world::Row>, record: Option<&world::Row>) -> bool {
    match allow {
        Allow::Public => true,
        Allow::Authenticated => user.is_some(),
        Allow::Role { role } => user.and_then(|u| u.get("role")).and_then(Value::as_str) == Some(role.as_str()),
        Allow::Owner { field } => match (user, record) {
            (Some(user), Some(record)) => record.get(field).and_then(Value::as_u64) == Some(id_of(user)),
            _ => false,
        },
    }
}

fn who_text(allow: &Allow) -> String {
    match allow {
        Allow::Public => "anyone".to_string(),
        Allow::Authenticated => "a signed-in user".to_string(),
        Allow::Role { role } => format!("{} {role}", if role.starts_with(['a', 'e', 'i', 'o']) { "an" } else { "a" }),
        Allow::Owner { .. } => "its owner".to_string(),
    }
}

fn person(user: &world::Row) -> String {
    let name = user.get("name").and_then(Value::as_str).unwrap_or("User");
    match user.get("role").and_then(Value::as_str) {
        Some(role) => format!("{name} ({role})"),
        None => name.to_string(),
    }
}

/// The user a run is played as. With nobody named, the first one the rule lets in.
fn caller_of(world: &World, who: Option<&str>, rule: Option<&[Allow]>, record: Option<&world::Row>, needs_user: bool) -> Result<Option<u64>, String> {
    let users = world.rows(USER);
    match who.map(str::trim) {
        Some("guest" | "nobody" | "none" | "anyone") => Ok(None),
        Some(who) if who.parse::<u64>().is_ok() => {
            let id = who.parse::<u64>().unwrap_or(0);
            world.get(USER, id).map(|_| Some(id)).ok_or_else(|| format!("no user has the id {id}"))
        }
        Some(role) => users
            .iter()
            .find(|u| u.get("role").and_then(Value::as_str) == Some(role))
            .map(|u| Some(id_of(u)))
            .ok_or_else(|| format!("no user has the role `{role}`. Say `--as guest`, a user's id, or one of the roles the records have")),
        None => {
            let Some(rule) = rule else { return Ok(if needs_user { users.first().map(id_of) } else { None }) };
            if allows_guests(rule) && !needs_user {
                return Ok(None);
            }
            let allowed = users.iter().find(|user| rule.iter().any(|allow| lets_in(allow, Some(user), record)));
            Ok(allowed.or(users.first()).map(id_of))
        }
    }
}

/// A value Laravel's `boolean` rule takes: true or false, and 1 or 0 as a
/// whole number or as text, nothing else. `1.0`, " 1", "01", "true" and
/// "on" are refused, as PHP refuses them.
pub(crate) fn laravel_boolean(value: &Value) -> bool {
    match value {
        Value::Bool(_) => true,
        Value::Number(n) => matches!(n.as_i64(), Some(0 | 1)),
        Value::String(text) => matches!(text.as_str(), "0" | "1"),
        _ => false,
    }
}

// ----------------------------------------------------------- validation

enum Kind {
    Integer,
    Numeric,
    Text(Option<usize>),
    Email,
    Boolean,
    Date,
    OneOf(Vec<String>),
    Exists(String),
    /// Formatted text, cleaned when it is kept.
    Html,
    /// A list of words, from these if any are given.
    Tags(Vec<String>),
    /// Names, each with a text.
    Pairs,
    /// An upload: sent here as its name, or as `{"name", "size"}` in kilobytes.
    /// It is kept under `{table}/{field}/`, and takes only these extensions.
    File { accept: Vec<String>, folder: String },
}

struct Rule {
    name: String,
    /// What the console shows as its type.
    shown: String,
    required: bool,
    nullable: bool,
    kind: Kind,
    min: Option<f64>,
    max: Option<f64>,
    /// The model and field it must be the only one in, and the record that may keep its own.
    unique: Option<(String, String, Option<u64>)>,
    /// What its messages call it, where that is not its name with spaces for underscores.
    label: Option<String>,
}

impl Rule {
    fn new(name: &str, shown: &str, required: bool, kind: Kind) -> Rule {
        Rule { name: name.to_string(), shown: shown.to_string(), required, nullable: !required, kind, min: None, max: None, unique: None, label: None }
    }

    fn describe(&self, place: &str) -> Value {
        let mut out = json!({ "name": self.name, "type": self.shown, "required": self.required, "in": place });
        if let Kind::OneOf(values) = &self.kind {
            out["values"] = json!(values);
        }
        out
    }
}

/// Check what was sent, as Laravel's validator does. Gives the values that
/// passed, or what is wrong with each field.
fn validate(run: &Run, rules: &[Rule], sent: &Map<String, Value>) -> Result<Map<String, Value>, Map<String, Value>> {
    let mut passed = Map::new();
    let mut errors = Map::new();
    for rule in rules {
        let attr = rule.label.clone().unwrap_or_else(|| rule.name.replace('_', " "));
        // An item of a list goes by its own name, which a label does not reach.
        let named = rule.name.replace('_', " ");
        // An empty text is sent as nothing at all, as Laravel's middleware makes it.
        static NOTHING: Value = Value::Null;
        let value = sent.get(&rule.name).map(|v| if matches!(v, Value::String(s) if s.trim().is_empty()) { &NOTHING } else { v });
        let mut wrong: Vec<String> = Vec::new();
        // What is kept when it differs from what was sent, and what is wrong with each item of a list.
        let mut kept: Option<Value> = None;
        let mut items_wrong: Vec<(String, String)> = Vec::new();
        let empty_list = matches!(value, Some(Value::Array(items)) if items.is_empty());
        match value {
            None | Some(Value::Null) if rule.required => wrong.push(format!("The {attr} field is required.")),
            _ if empty_list && (rule.required || !rule.nullable) => wrong.push(format!("The {attr} field is required.")),
            None => {}
            // Sent as nothing: kept as nothing where that is allowed.
            Some(Value::Null) if rule.nullable => {
                passed.insert(rule.name.clone(), Value::Null);
            }
            Some(Value::Null) => wrong.push(format!("The {attr} field is required.")),
            Some(value) => {
                let number = match value {
                    Value::Number(n) => n.as_f64(),
                    Value::String(s) => s.trim().parse::<f64>().ok(),
                    _ => None,
                };
                let whole = number.filter(|n| n.fract() == 0.0 && !matches!(value, Value::String(s) if s.contains('.')));
                let text = value.as_str();
                let mut size: Option<(f64, &str)> = None;
                match &rule.kind {
                    Kind::Integer if whole.is_none() => wrong.push(format!("The {attr} field must be an integer.")),
                    Kind::Numeric if number.is_none() => wrong.push(format!("The {attr} field must be a number.")),
                    Kind::Integer | Kind::Numeric => size = number.map(|n| (n, "")),
                    Kind::Text(most) => match text {
                        None => wrong.push(format!("The {attr} field must be a string.")),
                        Some(text) => {
                            size = Some((text.chars().count() as f64, " characters"));
                            if most.is_some_and(|most| text.chars().count() > most) && rule.max.is_none() {
                                wrong.push(format!("The {attr} field must not be greater than {} characters.", most.unwrap_or(0)));
                            }
                        }
                    },
                    Kind::Email => {
                        let fine = text.is_some_and(values::is_email);
                        if !fine {
                            wrong.push(format!("The {attr} field must be a valid email address."));
                        } else if text.is_some_and(|t| t.chars().count() > 255) {
                            wrong.push(format!("The {attr} field must not be greater than 255 characters."));
                        }
                    }
                    Kind::Boolean => {
                        if !laravel_boolean(value) {
                            wrong.push(format!("The {attr} field must be true or false."));
                        }
                    }
                    Kind::Date => {
                        if text.and_then(parse_date).is_none() {
                            wrong.push(format!("The {attr} field must be a valid date."));
                        }
                    }
                    Kind::OneOf(values) => {
                        if !values.iter().any(|v| Some(v.as_str()) == text) {
                            wrong.push(format!("The selected {attr} is invalid."));
                        }
                    }
                    Kind::Exists(model) => match whole {
                        None => wrong.push(format!("The {attr} field must be an integer.")),
                        Some(id) if run.world.get(model, id as u64).is_none() => wrong.push(format!("The selected {attr} is invalid.")),
                        Some(_) => {}
                    },
                    Kind::Html => match text {
                        None => wrong.push(format!("The {attr} field must be a string.")),
                        Some(html) => kept = Some(Value::String(rich::clean(html))),
                    },
                    Kind::Tags(values) => match value {
                        Value::Array(items) => {
                            let count = items.len() as f64;
                            if let Some(min) = rule.min.filter(|min| count < *min) {
                                wrong.push(format!("The {attr} field must have at least {} items.", as_text(&V::num(min))));
                            }
                            if let Some(max) = rule.max.filter(|max| count > *max) {
                                wrong.push(format!("The {attr} field must not have more than {} items.", as_text(&V::num(max))));
                            }
                            for (n, item) in items.iter().enumerate() {
                                let at = format!("{}.{n}", rule.name);
                                let shown = format!("{named}.{n}");
                                match item.as_str() {
                                    None => items_wrong.push((at, format!("The {shown} field must be a string."))),
                                    Some(tag) => {
                                        if items.iter().filter(|other| other.as_str() == Some(tag)).count() > 1 {
                                            items_wrong.push((at.clone(), format!("The {shown} field has a duplicate value.")));
                                        }
                                        if tag.chars().count() > 50 {
                                            items_wrong.push((at.clone(), format!("The {shown} field must not be greater than 50 characters.")));
                                        }
                                        if !values.is_empty() && !values.iter().any(|v| v == tag) {
                                            items_wrong.push((at, format!("The selected {shown} is invalid.")));
                                        }
                                    }
                                }
                            }
                        }
                        Value::Object(_) => wrong.push(format!("The {attr} field must be a list.")),
                        _ => wrong.push(format!("The {attr} field must be an array.")),
                    },
                    Kind::Pairs => {
                        let pairs: Vec<(String, &Value)> = match value {
                            Value::Object(map) => map.iter().map(|(k, v)| (k.clone(), v)).collect(),
                            Value::Array(items) => items.iter().enumerate().map(|(n, v)| (n.to_string(), v)).collect(),
                            _ => {
                                wrong.push(format!("The {attr} field must be an array."));
                                Vec::new()
                            }
                        };
                        for (key, v) in pairs {
                            let shown = format!("{named}.{key}");
                            match v {
                                Value::Null => {}
                                Value::String(t) if t.chars().count() > 255 => items_wrong.push((format!("{}.{key}", rule.name), format!("The {shown} field must not be greater than 255 characters."))),
                                Value::String(_) => {}
                                _ => items_wrong.push((format!("{}.{key}", rule.name), format!("The {shown} field must be a string."))),
                            }
                        }
                    }
                    // Each rule of a file is checked, as Laravel checks them: that
                    // it is one, what it holds, and its size.
                    Kind::File { accept, folder } => match upload(value) {
                        None => {
                            wrong.push(format!("The {attr} field must be a file."));
                            if !accept.is_empty() {
                                wrong.push(format!("The {attr} field must be a file of type: {}.", accept.join(", ")));
                            }
                        }
                        Some((name, kilobytes)) => {
                            let (stem, client) = match name.rsplit_once('.') {
                                Some((stem, ext)) => (stem, ext.to_lowercase()),
                                None => (name.as_str(), String::new()),
                            };
                            let guessed = crate::source::told_extension(&client);
                            if !accept.is_empty() && !accepts_file(accept, &client, guessed.as_deref()) {
                                wrong.push(format!("The {attr} field must be a file of type: {}.", accept.join(", ")));
                            }
                            size = Some((kilobytes, " kilobytes"));
                            let stem = slug(stem);
                            let stem = if stem.is_empty() { "file".to_string() } else { stem.chars().take(80).collect() };
                            let ext = guessed.unwrap_or(client);
                            // Kept in a folder of its own, which the app names at random.
                            kept = Some(json!(if ext.is_empty() { format!("{folder}/dry-run/{stem}") } else { format!("{folder}/dry-run/{stem}.{ext}") }));
                        }
                    },
                }
                if let (true, Some((size, unit))) = (wrong.is_empty() || matches!(rule.kind, Kind::File { .. }), size) {
                    if let Some(min) = rule.min.filter(|min| size < *min) {
                        wrong.push(format!("The {attr} field must be at least {}{unit}.", as_text(&V::num(min))));
                    }
                    if let Some(max) = rule.max.filter(|max| size > *max) {
                        wrong.push(format!("The {attr} field must not be greater than {}{unit}.", as_text(&V::num(max))));
                    }
                }
                if let (true, Some((model, field, own))) = (wrong.is_empty(), &rule.unique) {
                    let taken = run.world.rows(model).iter().any(|row| Some(id_of(row)) != *own && row.get(field).is_some_and(|theirs| loose_eq(&V::J(theirs.clone()), &V::J(value.clone()))));
                    if taken {
                        wrong.push(format!("The {attr} has already been taken."));
                    }
                }
                if wrong.is_empty() && items_wrong.is_empty() {
                    passed.insert(rule.name.clone(), kept.take().unwrap_or_else(|| value.clone()));
                }
            }
        }
        if !wrong.is_empty() {
            errors.insert(rule.name.clone(), json!(wrong));
        }
        for (at, message) in items_wrong {
            match errors.get_mut(&at).and_then(Value::as_array_mut) {
                Some(list) => list.push(json!(message)),
                None => {
                    errors.insert(at, json!([message]));
                }
            }
        }
    }
    if errors.is_empty() {
        Ok(passed)
    } else {
        Err(errors)
    }
}

/// A file as a dry run is sent one: its name, or its name and size in kilobytes.
fn upload(value: &Value) -> Option<(String, f64)> {
    match value {
        Value::String(name) => Some((name.rsplit(['/', '\\']).next().unwrap_or(name).to_string(), 1.0)),
        Value::Object(file) => {
            let name = file.get("name")?.as_str()?;
            let size = file.get("size").and_then(Value::as_f64).unwrap_or(1.0);
            Some((name.rsplit(['/', '\\']).next().unwrap_or(name).to_string(), size))
        }
        _ => None,
    }
}

/// Whether a file is one of the kinds a field takes, as Laravel's `mimes`
/// rule has it: by what it holds, with jpg and jpeg one kind, and a PHP
/// script never, by its name, unless PHP is taken.
fn accepts_file(accept: &[String], client: &str, guessed: Option<&str>) -> bool {
    let takes = |ext: &str| accept.iter().any(|a| a.eq_ignore_ascii_case(ext));
    let scripts = ["php", "php3", "php4", "php5", "php7", "php8", "phtml", "phar"];
    if !takes("php") && scripts.contains(&client.trim()) {
        return false;
    }
    guessed.is_some_and(|ext| takes(ext) || (ext == "jpg" && takes("jpeg")))
}

fn invalid(errors: Map<String, Value>) -> (u16, Value) {
    let all: Vec<&str> = errors.values().flat_map(|list| list.as_array().into_iter().flatten()).filter_map(Value::as_str).collect();
    let message = match all.len() {
        0 | 1 => all.first().copied().unwrap_or_default().to_string(),
        2 => format!("{} (and 1 more error)", all[0]),
        n => format!("{} (and {} more errors)", all[0], n - 1),
    };
    (422, json!({ "message": message, "errors": errors }))
}

/// The rule a field of a model is held to when it is sent to `create` or `update`.
fn field_rule(model: &str, table: &str, field: &FieldInfo, update: Option<u64>) -> Option<Rule> {
    let column = field.column.as_deref()?;
    let (shown, kind) = match field.kind.as_str() {
        "enum" => ("enum".to_string(), Kind::OneOf(field.values.clone())),
        "belongs_to" => {
            let target = field.target.clone().unwrap_or_default();
            (format!("{target} id"), Kind::Exists(target))
        }
        "integer" => ("integer".into(), Kind::Integer),
        "decimal" | "money" => (field.kind.clone(), Kind::Numeric),
        "email" => ("email".into(), Kind::Email),
        "text" => ("text".into(), Kind::Text(Some(255))),
        "boolean" => ("boolean".into(), Kind::Boolean),
        "date" | "datetime" => (field.kind.clone(), Kind::Date),
        "richtext" => ("richtext".into(), Kind::Html),
        "tags" => ("tags".into(), Kind::Tags(field.values.clone())),
        "keyvalue" => ("keyvalue".into(), Kind::Pairs),
        "file" | "image" => {
            (field.kind.clone(), Kind::File { accept: field.accepts(), folder: format!("{table}/{column}") })
        }
        _ => (field.kind.clone(), Kind::Text(None)),
    };
    let scalar = !matches!(field.kind.as_str(), "enum" | "belongs_to" | "richtext" | "keyvalue");
    let bound = |text: &Option<String>| text.as_ref().filter(|_| scalar).and_then(|n| n.parse::<f64>().ok());
    // Ten megabytes for a file unless the field says.
    let max = if field.is_file() { bound(&field.max).or(Some(10240.0)) } else { bound(&field.max) };
    // Tags or pairs that start with something may be emptied.
    let emptied = matches!(field.kind.as_str(), "tags" | "keyvalue") && field.default.is_some();
    Some(Rule {
        name: column.to_string(),
        shown,
        required: update.is_none() && !field.optional && field.default.is_none(),
        nullable: field.optional || emptied,
        kind,
        min: bound(&field.min),
        max,
        unique: field.unique.then(|| (model.to_string(), field.name.clone(), update)),
        label: None,
    })
}

/// The rule a parameter of an action is held to when an endpoint takes it as input.
fn param_rule(run: &Run, param: &ParamInfo) -> Rule {
    let record = param.kind == USER || run.app.entity(&param.kind).is_some();
    let (shown, kind) = match param.kind.as_str() {
        model if record => (format!("{model} id"), Kind::Exists(model.to_string())),
        "integer" => ("integer".to_string(), Kind::Integer),
        "decimal" | "money" => (param.kind.clone(), Kind::Numeric),
        "boolean" => ("boolean".into(), Kind::Boolean),
        "date" | "datetime" => (param.kind.clone(), Kind::Date),
        "email" => ("email".into(), Kind::Email),
        "text" => ("text".into(), Kind::Text(Some(255))),
        other => (other.to_string(), Kind::Text(None)),
    };
    Rule::new(&param.name, &shown, !param.optional, kind)
}

// ------------------------------------------------------------- answers

/// One field of a record as Laravel sends it: a moment in ISO form, a decimal as text.
fn sent_value(run: &Run, model: &str, id: u64, name: &str) -> Value {
    let Some(row) = run.world.get(model, id) else { return Value::Null };
    let moment = |value: Option<&Value>| value.and_then(Value::as_str).and_then(parse_date).map(|at| json!(iso_text(at))).unwrap_or(Value::Null);
    if matches!(name, "created_at" | "updated_at") {
        return moment(row.get(name));
    }
    let kind = run.app.entity(model).and_then(|e| e.field(name)).map(|f| f.kind.as_str()).unwrap_or_default();
    match kind {
        "datetime" => moment(row.get(name)),
        // A file is its name and a link to it, as `Files::link` gives them.
        "file" | "image" => match row.get(name).and_then(Value::as_str).filter(|p| !p.is_empty()) {
            Some(path) => json!({ "name": path.rsplit('/').next().unwrap_or(path), "url": format!("/highlevel/files/{path}") }),
            None => Value::Null,
        },
        // No tags, or no pairs, are an empty list or an empty object.
        "tags" | "keyvalue" if row.get(name).is_none_or(Value::is_null) => if kind == "tags" { json!([]) } else { json!({}) },
        "belongs_to" | "has_many" => match run.field(&V::Rec(model.to_string(), id), name) {
            V::Rec(target, other) => whole_record(run, &target, other),
            V::List(items) => Value::Array(items.iter().map(|item| answer_json(run, item)).collect()),
            _ => Value::Null,
        },
        _ => match run.field(&V::Rec(model.to_string(), id), name) {
            V::J(value) => value,
            _ => Value::Null,
        },
    }
}

/// A record with every column, as a model answers when no resource shapes it.
fn whole_record(run: &Run, model: &str, id: u64) -> Value {
    let Some(row) = run.world.get(model, id) else { return Value::Null };
    let mut out = Map::new();
    for key in row.keys() {
        let field = run.app.entity(model).and_then(|e| e.field(key));
        match field {
            Some(f) if f.kind == "belongs_to" => {
                out.insert(f.column.clone().unwrap_or_else(|| format!("{key}_id")), row[key].clone());
            }
            _ => {
                out.insert(key.clone(), sent_value(run, model, id, key));
            }
        }
    }
    Value::Object(out)
}

fn answer_json(run: &Run, value: &V) -> Value {
    match value {
        V::J(value) => value.clone(),
        V::Rec(model, id) => whole_record(run, model, *id),
        V::List(items) => Value::Array(items.iter().map(|item| answer_json(run, item)).collect()),
    }
}

/// A record in the shape a resource gives it: its fields, and those of what it belongs to.
fn shaped(run: &Run, model: &str, id: u64, fields: &[String]) -> Value {
    let mut out = Map::new();
    for path in fields {
        match path.split_once('.') {
            None => {
                out.insert(path.clone(), sent_value(run, model, id, path));
            }
            Some((head, rest)) => {
                let inner = match run.field(&V::Rec(model.to_string(), id), head) {
                    V::Rec(target, other) => sent_value(run, &target, other, rest),
                    _ => Value::Null,
                };
                let entry = out.entry(head.to_string()).or_insert_with(|| json!({}));
                if let Value::Object(map) = entry {
                    map.insert(rest.to_string(), inner);
                }
            }
        }
    }
    Value::Object(out)
}

fn refused(failure: &Failure) -> (u16, Value) {
    match failure.why {
        Why::Broken => (500, json!({ "message": "Server Error" })),
        _ => (failure.status, json!({ "message": failure.message })),
    }
}

// ------------------------------------------------------------ endpoints

struct Http<'r, 'a> {
    run: &'r mut Run<'a>,
    route: &'a Route,
    id: Option<u64>,
    sent: Map<String, Value>,
    /// Why the code would have thrown, when it would have.
    broke: Option<String>,
}

fn lower_model(model: &str) -> String {
    crate::names::snake(model).replace('_', " ")
}

impl<'r, 'a> Http<'r, 'a> {
    fn gate(&mut self, at: &str, step: &str, result: impl Into<String>) {
        self.run.say(at, "done", json!({ "kind": "gate", "step": step, "result": result.into() }));
    }

    fn turn_away(&mut self, at: &str, step: &str, status: u16, result: impl Into<String>) {
        self.run.say(at, "refused", json!({ "kind": "gate", "step": step, "result": result.into(), "status": status }));
    }

    fn answer(&mut self, status: u16, what: &str, body: Value) -> (u16, Value) {
        self.run.say("answer", "done", json!({ "kind": "answer", "step": "Answers", "result": format!("{status} {what}"), "status": status }));
        (status, body)
    }

    fn fails(&mut self, failure: Failure) -> (u16, Value) {
        if failure.why == Why::Broken {
            self.broke = Some(failure.message.clone());
        }
        refused(&failure)
    }

    fn checked(&mut self, rules: &[Rule], sent: &Map<String, Value>) -> Result<Map<String, Value>, (u16, Value)> {
        match validate(self.run, rules, sent) {
            Ok(passed) => {
                if !rules.is_empty() {
                    let names: Vec<&str> = passed.keys().map(String::as_str).collect();
                    self.gate("input", "Checks what is sent", if names.is_empty() { "nothing is sent, and nothing has to be".to_string() } else { format!("{} fit", names.join(", ")) });
                }
                Ok(passed)
            }
            Err(errors) => {
                let first = errors.values().find_map(|list| list[0].as_str()).unwrap_or_default().to_string();
                self.turn_away("input", "Checks what is sent", 422, first);
                Err(invalid(errors))
            }
        }
    }

    fn rules(&self) -> Vec<Rule> {
        let app = self.run.app;
        let route = self.route;
        if route.controller == AUTH_CONTROLLER {
            let text = |name: &str, required: bool| Rule::new(name, "text", required, Kind::Text(Some(255)));
            return match route.operation.as_str() {
                "login" => vec![Rule::new("email", "email", true, Kind::Email), Rule::new("password", "text", true, Kind::Text(None)), text("device_name", false)],
                "register" => {
                    let mut email = Rule::new("email", "email", true, Kind::Email);
                    email.unique = Some((USER.to_string(), "email".to_string(), None));
                    let mut password = Rule::new("password", "text", true, Kind::Text(None));
                    password.min = Some(8.0);
                    vec![text("name", true), email, password, Rule::new("password_confirmation", "text", false, Kind::Text(None)), text("device_name", false)]
                }
                _ => Vec::new(),
            };
        }
        let entity = app.entity(&route.entity);
        let controller = app.controllers.iter().find(|c| c.api == route.api && c.name == route.controller);
        if let Some(action) = route.action.as_deref().and_then(|name| app.action(name)) {
            let on_record = route.path.contains('{');
            return action.params.iter().skip(usize::from(on_record)).map(|param| param_rule(self.run, param)).collect();
        }
        match route.operation.as_str() {
            "list" => {
                let mut rules = Vec::new();
                for name in &route.filters {
                    let field = entity.and_then(|e| e.field(name));
                    let (shown, kind) = match field.map(|f| f.kind.as_str()).unwrap_or_default() {
                        "enum" => ("enum", Kind::OneOf(field.map(|f| f.values.clone()).unwrap_or_default())),
                        "integer" => ("integer", Kind::Integer),
                        "belongs_to" => ("id", Kind::Integer),
                        "decimal" | "money" => ("number", Kind::Numeric),
                        // PHP holds a boolean filter to `in:0,1,true,false`, the words among them.
                        "boolean" => ("boolean", Kind::OneOf(["0", "1", "true", "false"].map(String::from).to_vec())),
                        "date" | "datetime" => ("date", Kind::Date),
                        _ => ("text", Kind::Text(None)),
                    };
                    rules.push(Rule::new(name, shown, false, kind));
                }
                if !route.sorts.is_empty() {
                    let ways: Vec<String> = route.sorts.iter().flat_map(|s| [s.clone(), format!("-{s}")]).collect();
                    // Any other value is passed over, not refused.
                    let mut sort = Rule::new("sort", "enum", false, Kind::Text(None));
                    sort.shown = format!("one of {}", ways.join(", "));
                    rules.push(sort);
                }
                if route.search {
                    rules.push(Rule::new("search", "text", false, Kind::Text(Some(255))));
                }
                rules.push(Rule::new("per_page", "integer", false, Kind::Text(None)));
                rules.push(Rule::new("page", "integer", false, Kind::Text(None)));
                rules
            }
            op @ ("create" | "update") => {
                let request = controller.and_then(|c| c.requests.get(op)).and_then(|name| app.requests.iter().find(|r| r.api == route.api && r.name == *name));
                let own = if op == "update" { Some(self.id.unwrap_or(0)) } else { None };
                request.map(|r| r.fields.iter().filter_map(|name| field_rule(&route.entity, &entity?.table, entity?.field(name)?, own)).collect()).unwrap_or_default()
            }
            _ => Vec::new(),
        }
    }

    /// Values that make a plausible request, for the fields that have to be sent.
    fn plausible(&self) -> Map<String, Value> {
        let run = &*self.run;
        let route = self.route;
        let mut out = Map::new();
        if route.controller == AUTH_CONTROLLER {
            let taken = |email: &str| run.world.rows(USER).iter().any(|u| u.get("email").and_then(Value::as_str) == Some(email));
            match route.operation.as_str() {
                "login" => {
                    let email = run.world.rows(USER).first().and_then(|u| u.get("email")).cloned().unwrap_or(json!("ada@example.com"));
                    out.insert("email".into(), email);
                    out.insert("password".into(), json!("password"));
                }
                "register" => {
                    let email = ["katherine@example.com", "edsger@example.com", "barbara@example.com"].into_iter().find(|e| !taken(e)).unwrap_or("someone@example.com");
                    out.insert("name".into(), json!("Katherine Johnson"));
                    out.insert("email".into(), json!(email));
                    out.insert("password".into(), json!("a-long-password"));
                    out.insert("password_confirmation".into(), json!("a-long-password"));
                }
                _ => {}
            }
            return out;
        }
        let entity = run.app.entity(&route.entity);
        let field_of = |column: &str| entity.and_then(|e| e.fields.iter().find(|f| f.column.as_deref() == Some(column)));
        let first_id = |model: &str| run.world.rows(model).first().map(|row| json!(id_of(row))).unwrap_or(Value::Null);
        let fresh = |rule: &Rule| -> Value {
            if let Kind::Exists(model) = &rule.kind {
                return first_id(model);
            }
            // A file is sent as its name, with a kind the field takes.
            if let Kind::File { accept, .. } = &rule.kind {
                let ext = accept.first().map(String::as_str).unwrap_or(if rule.shown == "image" { "jpg" } else { "pdf" });
                return json!(format!("{}.{ext}", rule.name.replace('_', "-")));
            }
            let field = field_of(&rule.name);
            let (name, kind, values) = match field {
                Some(f) => (f.name.as_str(), f.kind.as_str(), f.values.as_slice()),
                None => (rule.name.as_str(), rule.shown.as_str(), &[][..]),
            };
            // A value that must be the only one is tried until no record has it.
            (3..40)
                .map(|n| sample_of(name, kind, values, n, run.now))
                .find(|value| rule.unique.as_ref().is_none_or(|(model, field, _)| !run.world.rows(model).iter().any(|row| row.get(field) == Some(value))))
                .unwrap_or(Value::Null)
        };
        let rules = self.rules();
        match route.operation.as_str() {
            "list" => {}
            "update" => {
                // One change, so that there is something to see: another value of the first field that can take one.
                let current = self.id.and_then(|id| run.world.get(&route.entity, id));
                let pick = rules.iter().find(|r| matches!(r.kind, Kind::OneOf(_))).or_else(|| rules.iter().find(|r| matches!(r.kind, Kind::Text(_)) && r.unique.is_none())).or(rules.first());
                if let Some(rule) = pick {
                    let now = field_of(&rule.name).and_then(|f| current?.get(&f.name));
                    let value = match &rule.kind {
                        Kind::OneOf(values) => values.iter().map(|v| json!(v)).find(|v| Some(v) != now).unwrap_or(Value::Null),
                        _ => fresh(rule),
                    };
                    out.insert(rule.name.clone(), value);
                }
            }
            _ => {
                for rule in rules.iter().filter(|r| r.required) {
                    out.insert(rule.name.clone(), fresh(rule));
                }
            }
        }
        out
    }

    fn user(&self) -> Option<world::Row> {
        self.run.caller.and_then(|id| self.run.world.get(USER, id).cloned())
    }

    fn play(&mut self) -> (u16, Value) {
        let app = self.run.app;
        let route = self.route;
        let user = self.user();
        if route.middleware.iter().any(|m| m == "Throttle") {
            self.gate("throttle", "Not too often", "a dry run does not count the tries");
        }
        let signing = route.controller == AUTH_CONTROLLER;
        match (&user, route.auth.as_str()) {
            (None, "token") => {
                self.turn_away("auth", "Signed in", 401, "no token is sent");
                return (401, json!({ "message": "Unauthenticated." }));
            }
            (Some(user), "token") => self.gate("auth", "Signed in", format!("{} is signed in", person(user))),
            (Some(user), _) if !signing => self.gate("auth", "Open to anyone", format!("{} is signed in, though nobody has to be", person(user))),
            (None, _) if !signing => self.gate("auth", "Open to anyone", "nobody is signed in, and nobody has to be"),
            _ => {}
        }
        if signing {
            return self.sign();
        }
        let model = route.entity.as_str();
        let named = lower_model(model);
        let on_record = route.path.contains('{');
        if on_record {
            let found = self.id.and_then(|id| self.run.world.get(model, id).map(|_| id));
            let step = format!("Finds the {named}");
            match found {
                Some(id) => {
                    let name = self.run.name_of(&V::Rec(model.to_string(), id));
                    self.gate("find", &step, name);
                }
                None => {
                    let id = self.id.unwrap_or(0);
                    self.turn_away("find", &step, 404, format!("no {named} has the id {id}"));
                    return (404, json!({ "message": format!("No query results for model [{model}] {id}") }));
                }
            }
        }
        let record = self.id.filter(|_| on_record).and_then(|id| self.run.world.get(model, id).cloned());
        let rule = app.policies.iter().find(|p| p.entity == model).and_then(|p| p.rules.get(&route.operation));
        let open = rule.is_some_and(|r| allows_guests(r));
        let through = rule.and_then(|r| r.iter().find(|allow| lets_in(allow, user.as_ref(), record.as_ref())));
        match (through, open) {
            (None, _) => {
                let why = match rule {
                    None => "the policy has no rule for it, so nobody may".to_string(),
                    Some(rule) => {
                        let who = user.as_ref().map(person).unwrap_or_else(|| "nobody signed in".to_string());
                        format!("{who} is not {}", rule.iter().map(who_text).collect::<Vec<_>>().join(" or "))
                    }
                };
                self.turn_away("allow", "Allowed", 403, why);
                return (403, json!({ "message": "This action is unauthorized." }));
            }
            (Some(allow), false) => self.gate("allow", "Allowed", format!("as {}", who_text(allow))),
            _ => {}
        }

        let rules = self.rules();
        let sent = self.sent.clone();
        if let Some(action) = route.action.as_deref() {
            let Some(action) = app.action(action) else { return self.fails(Failure::broken(format!("there is no action `{action}`"))) };
            let passed = match self.checked(&rules, &sent) {
                Ok(passed) => passed,
                Err(answer) => return answer,
            };
            let mut args = Vec::new();
            if on_record {
                args.push(V::Rec(model.to_string(), self.id.unwrap_or(0)));
            }
            for param in action.params.iter().skip(usize::from(on_record)) {
                args.push(self.run.typed(&param.kind, param.list, passed.get(&param.name).unwrap_or(&Value::Null)));
            }
            let result = match self.run.frame("action", &action.name, &action.steps, &action.params, args, action.transaction, "") {
                Ok(result) => result,
                Err(failure) => return self.fails(failure),
            };
            let Some(returns) = &action.returns else { return self.answer(204, "nothing", Value::Null) };
            if returns.optional && result.is_nothing() {
                return self.answer(200, "nothing", json!({ "data": null }));
            }
            // What the action gives back is answered in the shape its type has in this API.
            let resource = app.resources.iter().find(|r| r.api == route.api && r.entity == returns.kind && (r.entity != route.entity || app.controllers.iter().any(|c| c.api == route.api && c.name == route.controller && c.resource == r.name)));
            let data = match (&result, resource) {
                (V::Rec(of, id), Some(resource)) => shaped(self.run, of, *id, &resource.fields),
                (V::List(items), Some(resource)) => Value::Array(items.iter().map(|item| match item {
                    V::Rec(of, id) => shaped(self.run, of, *id, &resource.fields),
                    other => answer_json(self.run, other),
                }).collect()),
                (other, _) => answer_json(self.run, other),
            };
            let what = match &result {
                V::Rec(..) => self.run.name_of(&result),
                V::List(items) => format!("{} of them", items.len()),
                other => values::show(other),
            };
            return self.answer(200, &what, json!({ "data": data }));
        }

        let fields = route.fields.clone();
        match route.operation.as_str() {
            "list" => {
                let passed = match self.checked(&rules, &sent) {
                    Ok(passed) => passed,
                    Err(answer) => return answer,
                };
                let entity = app.entity(model);
                let mut rows: Vec<&world::Row> = self.run.world.rows(model).iter().collect();
                let total_before = rows.len();
                for name in &route.filters {
                    let Some(value) = passed.get(name).filter(|v| !v.is_null()) else { continue };
                    let kind = entity.and_then(|e| e.field(name)).map(|f| f.kind.as_str()).unwrap_or_default();
                    // A date or a moment asked for is a day: the records of that day, in UTC.
                    if matches!(kind, "date" | "datetime") {
                        let day = |v: &Value| v.as_str().and_then(values::parse_date).map(|at| at.div_euclid(86_400));
                        let wanted = day(value);
                        rows.retain(|row| row.get(name).and_then(day).is_some_and(|held| Some(held) == wanted));
                        continue;
                    }
                    let wanted = if kind == "boolean" { V::bool(matches!(value, Value::Bool(true)) || matches!(value.as_str(), Some("1" | "true")) || value.as_f64() == Some(1.0)) } else { V::J(value.clone()) };
                    rows.retain(|row| row.get(name).is_some_and(|held| !held.is_null() && loose_eq(&V::J(held.clone()), &wanted)));
                }
                let search = passed.get("search").and_then(Value::as_str).filter(|_| route.search).map(str::to_lowercase);
                if let (Some(search), Some(entity)) = (&search, entity) {
                    rows.retain(|row| entity.searchable.iter().any(|field| row.get(field).is_some_and(|held| as_text(&V::J(held.clone())).to_lowercase().contains(search))));
                }
                let sort = passed.get("sort").and_then(Value::as_str).unwrap_or_default();
                let column = sort.trim_start_matches('-');
                let sorted = route.sorts.iter().any(|s| s == column);
                // Records come in the order of their ids, and a tie after a sort is broken by id.
                // A search with no sort comes in the order its engine gives: Scout's collection
                // engine, which the tests use, gives the newest first.
                rows.sort_by_key(|row| id_of(row));
                if search.is_some() && !sorted {
                    rows.reverse();
                }
                if sorted {
                    rows.sort_by(|a, b| {
                        let value = |row: &world::Row| V::J(row.get(column).cloned().unwrap_or(Value::Null));
                        let found = values::compare(&value(a), &value(b)).unwrap_or(std::cmp::Ordering::Equal);
                        if sort.starts_with('-') {
                            found.reverse()
                        } else {
                            found
                        }
                    });
                }
                let whole = |key: &str, otherwise: i64| passed.get(key).and_then(|v| v.as_i64().or_else(|| v.as_str()?.trim().parse::<i64>().ok())).unwrap_or(otherwise);
                let per_page = whole("per_page", 25).clamp(1, 100) as usize;
                let page = whole("page", 1).max(1) as usize;
                let total = rows.len();
                let ids: Vec<u64> = rows.into_iter().skip((page - 1) * per_page).take(per_page).map(id_of).collect();
                let data: Vec<Value> = ids.iter().map(|id| shaped(self.run, model, *id, &fields)).collect();
                let mut read = format!("{} of {total_before} {}", total, if total_before == 1 { "record" } else { "records" });
                if search.is_some() {
                    read.push_str(", by a plain match on the text: the app asks its search engine");
                }
                self.gate("work", "Reads a page", read);
                let path = format!("/{}", self.route.path.trim_matches('/'));
                let (links, meta) = paginator::paginated(&path, &self.sent, page, per_page, ids.len(), total);
                let count = data.len();
                self.answer(200, &format!("{count} on this page"), json!({ "data": data, "links": links, "meta": meta }))
            }
            "show" => {
                let id = self.id.unwrap_or(0);
                let body = shaped(self.run, model, id, &fields);
                let name = self.run.name_of(&V::Rec(model.to_string(), id));
                self.answer(200, &name, json!({ "data": body }))
            }
            "create" => {
                let passed = match self.checked(&rules, &sent) {
                    Ok(passed) => passed,
                    Err(answer) => return answer,
                };
                let id = match self.run.create(model, passed.into_iter().collect(), "work") {
                    Ok(id) => id,
                    Err(failure) => {
                        self.run.say("work", "failed", json!({ "step": format!("Stores the new {named}"), "result": failure.message }));
                        return self.fails(failure);
                    }
                };
                let name = self.run.name_of(&V::Rec(model.to_string(), id));
                self.gate("work", &format!("Stores the new {named}"), format!("{name} is stored"));
                let body = shaped(self.run, model, id, &fields);
                self.answer(201, &name, json!({ "data": body }))
            }
            "update" => {
                let passed = match self.checked(&rules, &sent) {
                    Ok(passed) => passed,
                    Err(answer) => return answer,
                };
                let id = self.id.unwrap_or(0);
                let changes = match self.run.update(model, id, passed.into_iter().collect(), "work") {
                    Ok(changes) => changes,
                    Err(failure) => {
                        self.run.say("work", "failed", json!({ "step": "Saves what changed", "result": failure.message }));
                        return self.fails(failure);
                    }
                };
                let what: Vec<String> = changes.iter().map(|(field, pair)| format!("{field} {} → {}", values::show(&V::J(pair[0].clone())), values::show(&V::J(pair[1].clone())))).collect();
                self.gate("work", "Saves what changed", if what.is_empty() { "nothing differs, so nothing is written".to_string() } else { what.join(", ") });
                let body = shaped(self.run, model, id, &fields);
                let name = self.run.name_of(&V::Rec(model.to_string(), id));
                self.answer(200, &name, json!({ "data": body }))
            }
            "delete" => {
                let id = self.id.unwrap_or(0);
                let name = self.run.name_of(&V::Rec(model.to_string(), id));
                if let Err(failure) = self.run.delete(model, id, "work") {
                    self.run.say("work", "failed", json!({ "step": format!("Deletes the {named}"), "result": failure.message }));
                    return self.fails(failure);
                }
                self.gate("work", &format!("Deletes the {named}"), format!("{name} is deleted"));
                self.answer(204, "nothing", Value::Null)
            }
            other => self.fails(Failure::broken(format!("a dry run does not know the operation `{other}`"))),
        }
    }

    /// Signing in and out: `register`, `login`, `logout`, `me`.
    fn sign(&mut self) -> (u16, Value) {
        let rules = self.rules();
        let sent = self.sent.clone();
        let roles = self.run.app.uses_roles();
        let profile = |user: &world::Row| {
            let mut out = json!({ "id": user.get("id"), "name": user.get("name"), "email": user.get("email") });
            if roles {
                out["role"] = user.get("role").cloned().unwrap_or(Value::Null);
            }
            out
        };
        let token = TOKEN;
        match self.route.operation.as_str() {
            "register" => {
                let mut passed = match validate(self.run, &rules, &sent) {
                    Ok(passed) => passed,
                    Err(errors) => Map::from_iter([("errors".to_string(), Value::Object(errors))]),
                };
                let mut errors = passed.remove("errors").and_then(|e| e.as_object().cloned()).unwrap_or_default();
                // Every rule of the password is checked, in Laravel's order: that it is confirmed,
                // then its length; and bcrypt reads 72 bytes of it, so a longer one is refused.
                if let Some(password) = sent.get("password").and_then(Value::as_str).filter(|p| !p.is_empty()) {
                    let mut said: Vec<Value> = errors.get("password").and_then(Value::as_array).cloned().unwrap_or_default();
                    if sent.get("password_confirmation") != sent.get("password") {
                        said.insert(0, json!("The password field confirmation does not match."));
                    }
                    if password.len() > 72 {
                        said.push(json!("The password field must not be greater than 72 bytes."));
                    }
                    if !said.is_empty() {
                        errors.insert("password".into(), Value::Array(said));
                    }
                }
                if !errors.is_empty() {
                    let first = errors.values().find_map(|list| list[0].as_str()).unwrap_or_default().to_string();
                    self.turn_away("input", "Checks what is sent", 422, first);
                    return invalid(errors);
                }
                self.gate("input", "Checks what is sent", "name, email and password fit");
                let values = vec![("name".to_string(), passed["name"].clone()), ("email".to_string(), passed["email"].clone())];
                let id = match self.run.create(USER, values, "work") {
                    Ok(id) => id,
                    Err(failure) => return self.fails(failure),
                };
                let user = self.run.world.get(USER, id).cloned().unwrap_or_default();
                self.gate("work", "Creates the user", format!("User #{id}, with the password kept as a hash"));
                self.gate("token", "Issues a token", "a dry run gives a made-up one");
                self.answer(201, "a token and the user", json!({ "data": { "token": token, "user": profile(&user) } }))
            }
            "login" => {
                let passed = match self.checked(&rules, &sent) {
                    Ok(passed) => passed,
                    Err(answer) => return answer,
                };
                let user = self.run.world.rows(USER).iter().find(|u| u.get("email") == passed.get("email")).cloned();
                let Some(user) = user else {
                    self.turn_away("match", "The email and the password match", 422, "no user has this email");
                    return (422, json!({ "message": "These credentials do not match our records.", "errors": { "email": ["These credentials do not match our records."] } }));
                };
                self.gate("match", "The email and the password match", format!("{} has this email; the password is taken as right, since a dry run keeps none", person(&user)));
                self.gate("token", "Issues a token", "a dry run gives a made-up one");
                self.answer(200, "a token and the user", json!({ "data": { "token": token, "user": profile(&user) } }))
            }
            "logout" => {
                self.gate("token", "Ends this token", "the token the request came with");
                self.answer(204, "nothing", Value::Null)
            }
            _ => {
                let user = self.user().unwrap_or_default();
                self.answer(200, "the user", json!({ "data": profile(&user) }))
            }
        }
    }
}

// ------------------------------------------------------------- the run

fn object(value: &Option<Value>, what: &str) -> Result<Map<String, Value>, String> {
    match value {
        None | Some(Value::Null) => Ok(Map::new()),
        Some(Value::Object(map)) => Ok(map.clone()),
        Some(_) => Err(format!("{what} is a JSON object")),
    }
}

/// The arguments of a job or an action, from what was given by name; a
/// plausible value for each one that has to be there and was not given.
fn arguments(run: &Run, params: &[ParamInfo], given: &Map<String, Value>, used: &mut Map<String, Value>) -> Result<Vec<V>, String> {
    if let Some(unknown) = given.keys().find(|key| !params.iter().any(|p| p.name == **key)) {
        return Err(format!("it takes no `{unknown}`. It takes: {}", if params.is_empty() { "nothing".to_string() } else { params.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ") }));
    }
    let mut out = Vec::new();
    for param in params {
        let record = param.kind == USER || run.app.entity(&param.kind).is_some();
        let value = match given.get(&param.name) {
            Some(value) => value.clone(),
            None if param.optional => Value::Null,
            None if param.list => json!([]),
            None if record => run.world.rows(&param.kind).first().map(|row| json!(id_of(row))).unwrap_or(Value::Null),
            None => sample_of(&param.name, &param.kind, &[], 3, run.now),
        };
        if record && !param.list && !value.is_null() && value.as_u64().and_then(|id| run.world.get(&param.kind, id)).is_none() {
            return Err(format!("no {} has the id {value}, which `{}` was given", param.kind, param.name));
        }
        if !value.is_null() || given.contains_key(&param.name) {
            used.insert(param.name.clone(), value.clone());
        }
        out.push(run.typed(&param.kind, param.list, &value));
    }
    Ok(out)
}

fn params_json(run: &Run, params: &[ParamInfo]) -> Vec<Value> {
    params
        .iter()
        .map(|p| {
            let record = p.kind == USER || run.app.entity(&p.kind).is_some();
            json!({ "name": p.name, "type": if record { format!("{} id", p.kind) } else { p.kind.clone() }, "required": !p.optional, "in": "arguments" })
        })
        .collect()
}

/// Play a scenario. The `Err` is a scenario that cannot be played at all: an
/// endpoint that does not exist, records that are not records.
pub fn play(app: &AppManifest, scenario: &Scenario) -> Result<Value, String> {
    let now = match &scenario.now {
        Some(text) => parse_date(text).ok_or_else(|| format!("`{text}` is not a moment. Write it as 2026-03-14 or 2026-03-14 09:30"))?,
        None => std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0),
    };
    let mut world = world::sample(app, now);
    world::give(app, &mut world, &object(&scenario.records, "--records")?, now)?;
    let before = world.to_json();
    let pretend = object(&scenario.pretend, "--pretend")?;
    let given = object(&scenario.data, "--data")?;
    let entry = entry_of(app, &scenario.entry)?;
    let who = scenario.who.as_deref();

    let mut run = Run::new(app, world, now, None, pretend);
    run.sync_queue = scenario.sync_queue;
    let mut used = Map::new();
    let described;
    let outcome;
    match entry {
        Entry::Http { route, id, concrete, query } => {
            let model = route.entity.as_str();
            let on_record = route.path.contains('{');
            // With no id in the address, the first record of the model is the one.
            let id = if on_record { id.or_else(|| run.world.rows(model).first().map(id_of)) } else { None };
            let record = id.and_then(|id| run.world.get(model, id));
            let rule = app.policies.iter().find(|p| p.entity == model).and_then(|p| p.rules.get(&route.operation));
            run.caller = caller_of(&run.world, who, rule.map(Vec::as_slice), record, route.auth == "token")?;
            let mut http = Http { run: &mut run, route, id, sent: Map::new(), broke: None };
            let mut sent = if scenario.data.is_some() { Map::new() } else { http.plausible() };
            sent.extend(query);
            // A query is text, however it is given: `{"per_page": 2}` arrives as `per_page=2`.
            if route.method == "GET" {
                sent.extend(given.into_iter().map(|(key, value)| (key, as_query(value))));
            } else {
                sent.extend(given);
            }
            http.sent = sent.clone();
            let inputs: Vec<Value> = http.rules().iter().map(|rule| rule.describe(if route.method == "GET" { "query" } else { "body" })).collect();
            let (status, body) = http.play();
            let broke = http.broke.take();
            used = sent;
            let concrete = match id {
                Some(id) => route.path.replace("{id}", &id.to_string()),
                None => concrete,
            };
            described = json!({ "kind": "http", "method": route.method, "path": route.path, "address": concrete, "model": model, "operation": route.operation, "id": id, "inputs": inputs });
            outcome = match broke {
                Some(why) => json!({ "kind": "response", "status": status, "body": body, "broke": why }),
                None => json!({ "kind": "response", "status": status, "body": body }),
            };
        }
        Entry::Job(job) => {
            run.caller = caller_of(&run.world, who, None, None, false)?;
            let args = arguments(&run, &job.params, &given, &mut used)?;
            run.say("trigger", "done", json!({ "kind": "trigger", "step": format!("{} is started", job.name) }));
            described = json!({ "kind": "job", "job": job.name, "inputs": params_json(&run, &job.params) });
            outcome = match run.job(&job.name, args, "", "in place") {
                Ok(_) => json!({ "kind": "done" }),
                Err(failure) => json!({ "kind": "failed", "message": failure.message, "status": failure.status, "broke": failure.why == Why::Broken }),
            };
        }
        Entry::Action(action) => {
            run.caller = caller_of(&run.world, who, None, None, false)?;
            let args = arguments(&run, &action.params, &given, &mut used)?;
            described = json!({ "kind": "action", "action": action.name, "inputs": params_json(&run, &action.params) });
            outcome = match run.frame("action", &action.name, &action.steps, &action.params, args, action.transaction, "") {
                Ok(value) => json!({ "kind": "returned", "value": answer_json(&run, &value), "shown": run.show(&value) }),
                Err(failure) => json!({ "kind": "failed", "message": failure.message, "status": failure.status, "broke": failure.why == Why::Broken }),
            };
        }
        Entry::Event(event, id) => {
            run.caller = caller_of(&run.world, who, None, None, false)?;
            let model = event.entity.as_str();
            let id = id.or_else(|| given.get("id").and_then(Value::as_u64)).or_else(|| run.world.rows(model).first().map(id_of));
            let Some(id) = id.filter(|id| run.world.get(model, *id).is_some()) else {
                return Err(format!("no {model} has the id {}", id.unwrap_or(0)));
            };
            used.insert("id".into(), json!(id));
            let record = V::Rec(model.to_string(), id);
            let named = run.name_of(&record);
            run.say("trigger", "done", json!({ "kind": "trigger", "step": format!("{model} {}", event.on), "result": named }));
            described = json!({ "kind": "event", "event": event.name, "model": model, "on": event.on, "id": id, "inputs": [{ "name": "id", "type": format!("{model} id"), "required": true, "in": "arguments" }] });
            let mut failed = None;
            for listener in app.listeners.iter().filter(|l| l.event == event.name) {
                if listener.run == "sync" {
                    if let Err(failure) = run.job(&listener.job, vec![record.clone()], "", "in place") {
                        failed = Some(failure);
                        break;
                    }
                } else {
                    run.say(&listener.job, "queued", json!({ "kind": "job", "result": "handed to the queue" }));
                    if let Err(failure) = run.enqueue(&listener.job, vec![record.clone()], "") {
                        failed = Some(failure);
                        break;
                    }
                }
            }
            outcome = match failed {
                Some(failure) => json!({ "kind": "failed", "message": failure.message, "status": failure.status, "broke": failure.why == Why::Broken }),
                None => json!({ "kind": "done" }),
            };
        }
        // As the command the app's entry writes does: its job run here, or
        // handed to the queue, and a line to say which. A job the `sync`
        // queue runs as it is handed over fails the command as one run here
        // does; on a queue of workers it fails by itself, once the command
        // has said it was handed over.
        Entry::Command(command, queue) => {
            run.caller = caller_of(&run.world, who, None, None, false)?;
            let line = if queue { format!("{} --queue", command.signature) } else { command.signature.clone() };
            run.say("trigger", "done", json!({ "kind": "trigger", "step": format!("{line} is run") }));
            described = json!({ "kind": "command", "command": command.signature, "job": command.job, "inputs": [{ "name": "--queue", "type": "boolean", "required": false, "in": "options" }] });
            if queue {
                used.insert("--queue".into(), json!(true));
            }
            let ran = match app.job(&command.job) {
                Some(job) if !job.params.is_empty() => Err(Failure::broken(format!("the job {} is given values a command does not give", job.name))),
                _ if queue => {
                    run.say(&command.job, "queued", json!({ "kind": "job", "result": "handed to the queue" }));
                    run.enqueue(&command.job, Vec::new(), "").map(|()| format!("{} was handed to the queue.\n", command.job))
                }
                _ => run.job(&command.job, Vec::new(), "", "in place").map(|_| format!("{} ran.\n", command.job)),
            };
            outcome = match ran {
                Ok(output) => json!({ "kind": "command", "exit": 0, "output": output }),
                Err(failure) => json!({ "kind": "command", "exit": 1, "message": failure.message }),
            };
        }
        // As the command every app has does: a user made, or the user with the email changed.
        Entry::User(asked) => {
            run.caller = caller_of(&run.world, who, None, None, false)?;
            run.say("trigger", "done", json!({ "kind": "trigger", "step": format!("{} is run", users::line(&asked)) }));
            let option = |name: &str, kind: &str| json!({ "name": name, "type": kind, "required": false, "in": "options" });
            let roles = app.roles();
            let role = if roles.is_empty() { "text".to_string() } else { format!("one of {}", roles.join(", ")) };
            described = json!({ "kind": "command", "command": users::NAME, "inputs": [{ "name": "email", "type": "email", "required": true, "in": "arguments" }, option("--name", "text"), option("--role", &role), option("--password", "text")] });
            for (key, value) in [("email", &asked.email), ("--name", &asked.name), ("--role", &asked.role)] {
                if let Some(value) = value {
                    used.insert(key.into(), json!(value));
                }
            }
            if asked.password.is_some() {
                used.insert("--password".into(), json!("…"));
            }
            let (exit, output) = users::play(&mut run, &asked);
            outcome = json!({ "kind": "command", "exit": exit, "output": output });
        }
        // As `schedule:run` does at the minute played: each task due then,
        // on its own zone's clock, runs its job here or hands it to the
        // queue, in the order the app keeps them. A task whose job fails
        // there (run here, or by the `sync` queue as it is handed over)
        // fails, as Laravel reports it (`ScheduledTaskFailed`), and the
        // scheduler goes on to the next.
        Entry::Schedule => {
            let due = schedule::due(app, now);
            described = json!({
                "kind": "schedule",
                "at": date_text(now),
                "tasks": app.schedules.iter().map(|s| json!({ "when": s.when, "cron": s.cron, "timezone": s.timezone, "job": s.job, "run": s.run })).collect::<Vec<_>>(),
            });
            let (mut names, mut failed) = (Vec::new(), Vec::new());
            for (name, task) in due {
                run.say("trigger", "done", json!({ "kind": "trigger", "step": format!("{name} is due: {}{}", task.when, if task.timezone == app.timezone { String::new() } else { format!(", in {}", task.timezone) }) }));
                let ran = if task.run == "sync" {
                    run.job(&task.job, Vec::new(), "", "in place").map(drop)
                } else {
                    run.say(&task.job, "queued", json!({ "kind": "job", "result": "handed to the queue" }));
                    run.enqueue(&task.job, Vec::new(), "")
                };
                if let Err(failure) = ran {
                    run.say("trigger", "failed", json!({ "kind": "trigger", "step": format!("{name} fails, and the scheduler goes on"), "result": failure.message }));
                    failed.push(name.clone());
                }
                names.push(name);
            }
            outcome = json!({ "kind": "schedule", "due": names, "failed": failed });
        }
    }
    run.drain();

    let caller = run.caller.and_then(|id| run.world.get(USER, id).or_else(|| before[USER].as_array()?.iter().filter_map(Value::as_object).find(|u| id_of(u) == id)));
    let caller = caller.map(|user| json!({ "id": id_of(user), "name": person(user) }));
    let users: Vec<Value> = before[USER].as_array().into_iter().flatten().filter_map(Value::as_object).map(|user| json!({ "id": id_of(user), "name": person(user) })).collect();
    Ok(json!({
        "ok": true,
        "entry": described,
        "scenario": {
            "as": caller,
            "data": used,
            "now": date_text(now),
            "today": day_text(now),
            "users": users,
            "records": before,
        },
        "outcome": outcome,
        "trace": run.trace,
        "effects": {
            "writes": run.writes,
            "told": run.told,
            "jobs": run.jobs,
            "logs": run.logs,
            "other": run.other,
        },
        "pretended": run.pretended,
        "records": run.world.to_json(),
        "set_off": run.set_off(),
    }))
}

// ------------------------------------------------------------- in words

/// The report of a dry run as text, for the terminal.
pub fn render(result: &Value) -> String {
    let mut out = String::new();
    let entry = &result["entry"];
    let title = match entry["kind"].as_str() {
        Some("http") => format!("{} {}", entry["method"].as_str().unwrap_or_default(), entry["address"].as_str().unwrap_or_default()),
        Some("job") => format!("job {}", entry["job"].as_str().unwrap_or_default()),
        Some("action") => format!("action {}", entry["action"].as_str().unwrap_or_default()),
        Some("command") => format!("command {}", entry["command"].as_str().unwrap_or_default()),
        Some("schedule") => format!("the schedule at {} UTC", entry["at"].as_str().unwrap_or_default()),
        _ => format!("event {} for {} #{}", entry["event"].as_str().unwrap_or_default(), entry["model"].as_str().unwrap_or_default(), entry["id"]),
    };
    let caller = result["scenario"]["as"]["name"].as_str().map(|name| format!("as {name}")).unwrap_or_else(|| "as nobody signed in".to_string());
    // A request's status leads, for a reader scanning down the runs.
    let status = result["outcome"]["status"].as_u64().filter(|_| entry["kind"] == "http").map(|s| format!("{s} ")).unwrap_or_default();
    out.push_str(&format!("{status}{title}   {caller}\n"));
    let sent = &result["scenario"]["data"];
    if sent.as_object().is_some_and(|map| !map.is_empty()) {
        out.push_str(&format!("  with {sent}\n"));
    }
    out.push('\n');
    for event in result["trace"].as_array().into_iter().flatten() {
        let at = event["at"].as_str().unwrap_or_default();
        let state = event["state"].as_str().unwrap_or_default();
        let depth = at.matches('>').count() + usize::from(at.contains(':'));
        let indent = "  ".repeat(depth + 1);
        let kind = event["kind"].as_str().unwrap_or_default();
        let result = event["result"].as_str().unwrap_or_default();
        let name = at.rsplit('>').next().unwrap_or(at);
        let round = event["round"].as_str().map(|round| format!(" [{round}]")).unwrap_or_default();
        match (kind, state) {
            ("action" | "job", "entered") => {
                let given: Vec<&str> = event["given"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                let how = event["how"].as_str().filter(|how| !how.is_empty()).map(|how| format!(", {how}")).unwrap_or_default();
                out.push_str(&format!("{indent}{name}({}){how}\n", given.join(", ")));
            }
            ("action" | "job", "done") => {}
            ("action" | "job", "undone" | "failed") => out.push_str(&format!("{indent}  ✗ {name} fails{}\n", if state == "undone" { ": its writes are undone" } else { "" })),
            ("job" | "notification", _) => out.push_str(&format!("{indent}· {name}: {result}\n")),
            _ => {
                let mark = match state {
                    "done" | "returned" => "✓",
                    "skipped" => "–",
                    "stopped" => "■",
                    _ => "✗",
                };
                let step = event["step"].as_str().unwrap_or(name);
                let status = event["status"].as_u64().filter(|_| state == "refused").map(|s| format!("{s} ")).unwrap_or_default();
                if result.is_empty() {
                    out.push_str(&format!("{indent}{mark} {step}{round}\n"));
                } else {
                    out.push_str(&format!("{indent}{mark} {step}{round}\n{indent}    {status}{result}\n"));
                }
            }
        }
    }
    out.push('\n');
    let outcome = &result["outcome"];
    match outcome["kind"].as_str() {
        Some("response") => {
            out.push_str(&format!("Answers {}\n", outcome["status"]));
            if !outcome["body"].is_null() {
                let body = serde_json::to_string_pretty(&outcome["body"]).unwrap_or_default();
                out.push_str(&body.lines().map(|line| format!("  {line}\n")).collect::<String>());
            }
            if let Some(why) = outcome["broke"].as_str() {
                out.push_str(&format!("  The code would throw here: {why}.\n"));
            }
        }
        Some("returned") => out.push_str(&format!("Gives back {}\n", outcome["shown"].as_str().unwrap_or_default())),
        Some("failed") => out.push_str(&format!("Fails: {}\n", outcome["message"].as_str().unwrap_or_default())),
        Some("command") => match outcome["output"].as_str() {
            Some(output) => out.push_str(&format!("Exits with {}, saying\n{}", outcome["exit"], output.lines().map(|line| format!("  {line}\n")).collect::<String>())),
            None => out.push_str(&format!("Exits with {}: {}\n", outcome["exit"], outcome["message"].as_str().unwrap_or_default())),
        },
        Some("schedule") => {
            let due: Vec<&str> = outcome["due"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            out.push_str(&if due.is_empty() { "Nothing is due\n".to_string() } else { format!("Due: {}\n", due.join(", ")) });
            let failed: Vec<&str> = outcome["failed"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            if !failed.is_empty() {
                out.push_str(&format!("Failed: {}\n", failed.join(", ")));
            }
        }
        _ => out.push_str("Done\n"),
    }
    let effects = &result["effects"];
    let list = |key: &str| effects[key].as_array().cloned().unwrap_or_default();
    let mut would = Vec::new();
    for write in list("writes") {
        let undone = if write["undone"] == true { " (undone)" } else { "" };
        would.push(format!("{} {} #{}{undone}", write["what"].as_str().unwrap_or_default(), write["model"].as_str().unwrap_or_default(), write["id"]));
    }
    for told in list("told") {
        let what = told["notification"].as_str().unwrap_or("a mail");
        let state = if told["state"] == "dropped" { " (never sent: the writes were undone)" } else { "" };
        let subject = told["subject"].as_str().map(|s| format!(": “{s}”")).unwrap_or_default();
        would.push(format!("{what} to {}{subject}{state}", told["to"].as_str().unwrap_or_default()));
    }
    for job in list("jobs") {
        let how = job["how"].as_str().unwrap_or_default();
        let state = match job["state"].as_str() {
            Some("done") => String::new(),
            Some(other) => format!(" ({other}: {})", job["message"].as_str().unwrap_or_default()),
            None => String::new(),
        };
        would.push(format!("job {} {how}{state}", job["job"].as_str().unwrap_or_default()).trim_end().to_string());
    }
    for log in list("logs") {
        would.push(format!("log {}: “{}”", log["level"].as_str().unwrap_or_default(), log["message"].as_str().unwrap_or_default()));
    }
    if !would.is_empty() {
        out.push_str("\nIn the app this would have\n");
        out.push_str(&would.iter().map(|line| format!("  {line}\n")).collect::<String>());
    }
    let pretended = result["pretended"].as_array().cloned().unwrap_or_default();
    if !pretended.is_empty() {
        out.push_str("\nStood in for\n");
        for p in pretended {
            let returns = p.get("returns").map(|v| format!(" → {v}")).unwrap_or_default();
            out.push_str(&format!("  {}{returns}. {}\n", p["function"].as_str().unwrap_or_default(), p["why"].as_str().unwrap_or_default()));
        }
    }
    out.push_str("\nA dry run: nothing was written, sent or queued.\n");
    out
}

#[cfg(test)]
mod tests;
