//! Validation: the rules that make whole classes of bugs impossible to express.
//!
//! Everything here runs before any code is generated. The entries are
//! written one by one and refer to each other by name, so most of the work
//! is making sure every reference resolves. If `check` passes, the emitters
//! can assume every name resolves and every rule holds.

use crate::cadence;
use crate::diag::{Diagnostic, Span};
use crate::source::{Entry, JobDecl, ModelDecl, Source, FIELD_TYPES, IMAGES, SCALARS};
use serde_json::Value;
use std::collections::HashSet;

pub const LANGUAGES: [&str; 3] = ["php", "go", "rust"];
pub const PRIMITIVES: [&str; 9] =
    ["queue", "scheduler", "cache", "storage", "mail", "auth", "realtime", "http", "search"];
/// Search engines of Laravel Scout that the emitters know how to set up.
const SEARCH_ENGINES: [&str; 3] = ["database", "collection", "meilisearch"];
/// Field types a search can look in.
const SEARCHABLE: [&str; 5] = ["text", "longtext", "richtext", "email", "enum"];
const RESERVED_FIELDS: [&str; 3] = ["id", "created_at", "updated_at"];
/// Database drivers Laravel ships with.
pub const DB_DRIVERS: [&str; 5] = ["sqlite", "mysql", "mariadb", "pgsql", "sqlsrv"];
pub const OPERATIONS: [&str; 5] = ["list", "show", "create", "update", "delete"];
const MOMENTS: [&str; 3] = ["created", "updated", "deleted"];

mod pages;
mod steps;

pub fn check(source: &Source) -> Vec<Diagnostic> {
    let mut c = Ck { src: source, d: Vec::new() };
    c.app();
    c.models();
    c.policies();
    c.services();
    c.jobs();
    c.actions();
    c.notifications();
    c.events_and_listeners();
    c.commands();
    c.api_entries();
    c.schedules();
    c.glossary();
    c.ui();
    c.pages();
    c.forms();
    c.modules();
    c.d
}

/// "did you mean" for a mistyped name.
pub fn suggest<'a>(name: &str, options: impl Iterator<Item = &'a str>) -> Option<String> {
    let name = name.to_lowercase();
    let mut best: Option<(usize, &str)> = None;
    for option in options {
        let lower = option.to_lowercase();
        // A longer or shorter form of the same word counts as near:
        // `minimum` for `min`, `str.slugify` for `str.slug`.
        let (short, long) = if lower.len() < name.len() { (&lower, &name) } else { (&name, &lower) };
        let longer = short.len() >= 3 && long.starts_with(short.as_str()) && !long[short.len()..].starts_with(['_', '.']);
        let dist = match distance(&name, &lower) {
            near @ 0..=2 => near,
            _ if longer => 3,
            _ => continue,
        };
        if best.is_none_or(|(b, _)| dist < b) {
            best = Some((dist, option));
        }
    }
    best.map(|(_, o)| format!("did you mean `{o}`?"))
}

fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut prev = row[0];
        row[0] = i;
        for j in 1..=b.len() {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            let next = (row[j] + 1).min(row[j - 1] + 1).min(prev + cost);
            prev = row[j];
            row[j] = next;
        }
    }
    row[b.len()]
}

fn is_upper_name(name: &str) -> bool {
    name.chars().next().is_some_and(|c| c.is_ascii_uppercase()) && name.chars().all(|c| c.is_ascii_alphanumeric())
}

fn is_lower_name(name: &str) -> bool {
    name.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// One way to be allowed an operation, as a policy writes it.
pub fn parse_who(text: &str) -> Result<crate::app::Allow, String> {
    use crate::app::Allow;
    match text.split_once(':') {
        None if text == "public" => Ok(Allow::Public),
        None if text == "authenticated" => Ok(Allow::Authenticated),
        Some(("role", role)) if is_lower_name(role) => Ok(Allow::Role { role: role.to_string() }),
        Some(("owner", field)) if is_lower_name(field) => Ok(Allow::Owner { field: field.to_string() }),
        _ => Err(format!("`{text}` does not say who is allowed")),
    }
}

struct Ck<'a> {
    src: &'a Source,
    d: Vec<Diagnostic>,
}

impl<'a> Ck<'a> {
    fn err(&mut self, code: &'static str, file: &str, at: impl Into<String>, msg: impl Into<String>) {
        self.d.push(Diagnostic::new(code, &Span::new(file, at), msg));
    }

    fn err_help(
        &mut self,
        code: &'static str,
        file: &str,
        at: impl Into<String>,
        msg: impl Into<String>,
        help: impl Into<String>,
    ) {
        self.d.push(Diagnostic::new(code, &Span::new(file, at), msg).help(help));
    }

    fn unknown(&mut self, code: &'static str, file: &str, at: impl Into<String>, what: &str, name: &str, options: Vec<&str>) {
        let diag = Diagnostic::new(code, &Span::new(file, at), format!("unknown {what} `{name}`"));
        self.d.push(match suggest(name, options.into_iter()) {
            Some(hint) => diag.help(hint),
            None => diag,
        });
    }

    /// A relation to a model there is not: a near name, or the way to make it.
    fn unknown_target(&mut self, file: &str, at: String, target: &str) {
        let diag = Diagnostic::new("type", &Span::new(file, at), format!("unknown model `{target}`"));
        let make = format!("`highlevel add model {target} name:text` makes it, with the fields it needs");
        self.d.push(match suggest(target, self.model_names().into_iter()) {
            Some(hint) => diag.help(format!("{hint} If it is a new model, {make}.")),
            None => diag.help(format!("there is no model `{target}` yet: {make}, before the relation to it")),
        });
    }

    fn model_names(&self) -> Vec<&'a str> {
        let mut names: Vec<&str> = self.src.models.iter().map(|m| m.name.as_str()).collect();
        names.push("User");
        names
    }

    /// A class-like entry name: capitalised, and once only in its registry.
    fn class_name(&mut self, seen: &mut HashSet<String>, what: &str, file: &str, name: &str, key: String) {
        if !is_upper_name(name) {
            self.err("name", file, name, format!("{what} names start with a capital letter and hold only letters and digits"));
        }
        if !seen.insert(key) {
            self.err("name", file, name, format!("{what} `{name}` is declared twice"));
        }
    }

    fn domain(&mut self, file: &str, name: &str, domain: &Option<String>) {
        if let Some(domain) = domain {
            if !is_upper_name(domain) {
                self.err_help(
                    "name",
                    file,
                    format!("{name}: domain"),
                    format!("`{domain}` is not a domain name"),
                    "a domain is one capitalised word, such as `Sales` or `CustomerCare`",
                );
            }
        }
    }

    fn run_mode(&mut self, file: &str, at: String, run: &Option<String>) {
        if let Some(run) = run {
            if run != "sync" && run != "async" {
                self.err_help("job", file, at, format!("unknown run mode `{run}`"), "run modes: sync, async");
            }
        }
    }

    /// Whatever starts a job may override its run mode; the result must still be runnable.
    fn trigger_mode(&mut self, file: &str, at: String, run: &Option<String>, job: &JobDecl) {
        let mode = run.as_deref().unwrap_or(job.mode());
        if mode == "async" && !self.src.primitive("queue") {
            self.err_help(
                "job",
                file,
                at,
                format!("`{}` is started async here, but the app has no `queue` primitive", job.name),
                "add `\"queue\": \"database\"` to the app's primitives, or set `\"run\": \"sync\"`",
            );
        } else if mode == "sync" && job.timeout.is_none() {
            self.err_help(
                "job",
                file,
                at,
                format!("`{}` is started sync here, but it declares no time limit", job.name),
                format!("add `\"timeout\": 30` to job {}", job.name),
            );
        }
    }

    // ---------------------------------------------------------------- app

    fn app(&mut self) {
        let Some(app) = &self.src.app else {
            self.err_help(
                "app",
                "highlevel/app.json",
                "",
                "the project has no app entry",
                "add `{\"kind\": \"app\", \"name\": \"your_app\"}` to highlevel/app.json",
            );
            return;
        };
        let file = app.file.as_str();
        if !is_lower_name(&app.name) {
            self.err("name", file, "name", "the app name begins with a letter (a to z), then lowercase letters, digits and _");
        }
        if let Some(pin) = app.highlevel.as_ref().filter(|pin| !pin.as_str().is_some_and(|p| crate::project::minor(p).is_some())) {
            let said = match pin.as_str() {
                Some(text) => format!("`{text}` is not a minor version of Highlevel"),
                None => format!("`{pin}` is not a string: the minor version of Highlevel is written in quotes"),
            };
            self.err_help(
                "app",
                file,
                crate::project::PIN,
                said,
                format!(
                    "`highlevel` is the minor version of Highlevel the project is pinned to, its two first numbers as a string: `\"highlevel\": \"{}\"` for this one",
                    crate::project::shown_minor(crate::project::this_minor())
                ),
            );
        }
        for target in &app.targets {
            if !LANGUAGES.contains(&target.as_str()) {
                self.err_help("app", file, "targets", format!("unknown target language `{target}`"), "targets: php, go, rust");
            }
        }
        for name in app.primitives.keys() {
            if name == "db" {
                self.err_help(
                    "app",
                    file,
                    "primitives.db",
                    "databases are declared under `connections`, not `primitives`",
                    "for example `\"connections\": {\"default\": \"sqlite\"}`",
                );
            } else if !PRIMITIVES.contains(&name.as_str()) {
                self.unknown("app", file, format!("primitives.{name}"), "primitive", name, PRIMITIVES.to_vec());
            }
        }
        if let Some(engine) = app.primitives.get("search") {
            if !SEARCH_ENGINES.contains(&engine.as_str()) {
                self.unknown("app", file, "primitives.search".to_string(), "search engine", engine, SEARCH_ENGINES.to_vec());
            }
        }
        for (name, driver) in &app.connections {
            if !is_lower_name(name) {
                self.err("name", file, format!("connections.{name}"), "connection names are lowercase with underscores");
            }
            if !DB_DRIVERS.contains(&driver.as_str()) {
                self.unknown("app", file, format!("connections.{name}"), "database driver", driver, DB_DRIVERS.to_vec());
            }
        }
        let mut seen = HashSet::new();
        for api in &app.apis {
            let at = format!("apis.{}", api.version);
            let well_formed = api.version.strip_prefix('v').is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
            if !well_formed {
                self.err_help("api", file, at.clone(), format!("`{}` is not an API version", api.version), "versions are written v1, v2, …");
            }
            if !seen.insert(api.version.as_str()) {
                self.err("api", file, at.clone(), format!("API version `{}` is declared twice", api.version));
            }
            if api.auth != "token" && api.auth != "none" {
                self.err_help("api", file, at.clone(), format!("unknown auth `{}`", api.auth), "auth: token, none");
            }
            if api.register && api.auth != "token" {
                self.err_help(
                    "api",
                    file,
                    at,
                    "`register` needs token auth: there is nothing to sign in to",
                    "set `\"auth\": \"token\"` or remove `register`",
                );
            }
        }
    }

    fn api_exists(&mut self, file: &str, name: &str, api: &str) {
        let versions: Vec<&str> =
            self.src.app.iter().flat_map(|a| a.apis.iter().map(|v| v.version.as_str())).collect();
        if !versions.contains(&api) {
            let diag = Diagnostic::new("api", &Span::new(file, format!("{name}: api")), format!("unknown API version `{api}`"));
            self.d.push(match suggest(api, versions.into_iter()) {
                Some(hint) => diag.help(hint),
                None => diag.help(format!("add `{{\"version\": \"{api}\", \"auth\": \"token\"}}` to `apis` in the app entry")),
            });
        }
    }

    /// The model an entry is about; `None` after reporting that it does not exist.
    fn model_of(&mut self, file: &str, name: &str, model: &str) -> Option<&'a Entry<ModelDecl>> {
        let found = self.src.model(model);
        if found.is_none() {
            if model == "User" {
                self.err("type", file, format!("{name}: model"), "`User` is built in; this cannot be declared for it");
            } else {
                self.unknown("type", file, format!("{name}: model"), "model", model, self.model_names());
            }
        }
        found
    }

    // ------------------------------------------------------------- models

    fn models(&mut self) {
        let mut seen = HashSet::new();
        let connections: Vec<&str> =
            self.src.app.iter().flat_map(|a| a.connections.keys().map(String::as_str)).collect();
        for m in &self.src.models {
            let file = m.file.as_str();
            if m.name == "User" {
                self.err_help(
                    "name",
                    file,
                    "User",
                    "`User` is built in and cannot be redeclared",
                    "relate to it with a `belongs_to` field whose model is `User`",
                );
            }
            self.class_name(&mut seen, "model", file, &m.name, m.name.clone());
            self.domain(file, &m.name, &m.domain);
            if let Some(name) = &m.connection {
                if !connections.contains(&name.as_str()) {
                    let diag = Diagnostic::new(
                        "app",
                        &Span::new(file, format!("{}: connection", m.name)),
                        format!("unknown database connection `{name}`"),
                    );
                    self.d.push(match suggest(name, connections.iter().copied()) {
                        Some(hint) => diag.help(hint),
                        None => diag.help(format!(
                            "declare it in the app entry: `\"connections\": {{\"{name}\": \"pgsql\"}}`"
                        )),
                    });
                }
            }
            self.fields(m);
            self.searchable(m);
        }
    }

    fn searchable(&mut self, m: &'a Entry<ModelDecl>) {
        if m.searchable.is_empty() {
            return;
        }
        let file = m.file.as_str();
        let at = format!("{}: searchable", m.name);
        if !self.src.primitive("search") {
            self.err_help(
                "app",
                file,
                at.clone(),
                format!("`{}` is searchable, but the app does not declare `search`", m.name),
                "add `\"search\": \"database\"` to `primitives` in the app entry; engines: database, collection, meilisearch",
            );
        }
        let mut seen = HashSet::new();
        for name in &m.searchable {
            let options: Vec<&str> =
                m.fields.iter().filter(|f| SEARCHABLE.contains(&f.kind.as_str())).map(|f| f.name.as_str()).collect();
            match m.field(name) {
                None => self.unknown("type", file, at.clone(), "field", name, options),
                Some(f) if !SEARCHABLE.contains(&f.kind.as_str()) => self.err_help(
                    "type",
                    file,
                    at.clone(),
                    format!("`{name}` is {}; a search looks in text", f.kind),
                    format!("searchable fields are text, longtext, richtext, email or enum{}", if options.is_empty() { String::new() } else { format!(": {}", options.join(", ")) }),
                ),
                Some(_) => {}
            }
            if !seen.insert(name.as_str()) {
                self.err("name", file, at.clone(), format!("`{name}` is listed twice"));
            }
        }
    }

    fn fields(&mut self, m: &'a Entry<ModelDecl>) {
        let file = m.file.as_str();
        let mut seen = HashSet::new();
        for f in &m.fields {
            let at = format!("{}: fields.{}", m.name, f.name);
            if RESERVED_FIELDS.contains(&f.name.as_str()) {
                self.err("name", file, at.clone(), format!("`{}` is a reserved field name; every model has it already", f.name));
            }
            if !is_lower_name(&f.name) {
                self.err("name", file, at.clone(), "field names are lowercase with underscores");
            }
            if !seen.insert(f.name.as_str()) {
                self.err("name", file, at.clone(), format!("field `{}` is declared twice", f.name));
            }
            let has_rules = f.unique || f.default.is_some() || f.min.is_some() || f.max.is_some();
            match f.kind.as_str() {
                "belongs_to" => {
                    match f.model.as_deref() {
                        None => self.err_help("type", file, at.clone(), "a relation needs the model it points to", "add `\"model\": \"Customer\"`"),
                        Some(target) if target != "User" && self.src.model(target).is_none() => {
                            self.unknown_target(file, at.clone(), target);
                        }
                        Some(_) => {}
                    }
                    if has_rules || !f.values.is_empty() {
                        self.err("type", file, at, "a relation cannot take a default, values or rules");
                    }
                }
                "has_many" => {
                    match f.model.as_deref() {
                        None => self.err_help("type", file, at.clone(), "a relation needs the model it points to", "add `\"model\": \"OrderItem\"`"),
                        Some(target) => match self.src.model(target) {
                            None => self.unknown_target(file, at.clone(), target),
                            Some(other) => {
                                let inverse = other
                                    .fields
                                    .iter()
                                    .any(|of| of.kind == "belongs_to" && of.model.as_deref() == Some(m.name.as_str()));
                                if !inverse {
                                    self.err_help(
                                        "type",
                                        file,
                                        at.clone(),
                                        format!("`{target}` has no relation back to `{}`", m.name),
                                        format!(
                                            "add a `belongs_to` field to {target}: `highlevel add field {target} {}:{}`",
                                            crate::names::snake(&m.name),
                                            m.name
                                        ),
                                    );
                                }
                            }
                        },
                    }
                    if f.optional || has_rules || !f.values.is_empty() {
                        self.err("type", file, at, "a to-many relation takes no `optional`, values, rules or default");
                    }
                }
                "enum" => {
                    if f.values.is_empty() {
                        self.err_help("type", file, at.clone(), "an enum needs its values", "add `\"values\": [\"draft\", \"paid\"]`");
                    }
                    let mut seen_values = HashSet::new();
                    for v in &f.values {
                        if !seen_values.insert(v) {
                            self.err("type", file, at.clone(), format!("enum value `{v}` is listed twice"));
                        }
                    }
                    if f.min.is_some() || f.max.is_some() {
                        self.err("type", file, at.clone(), "`min` and `max` do not apply to an enum");
                    }
                    if let Some(default) = &f.default {
                        if !default.as_str().is_some_and(|v| f.values.iter().any(|x| x == v)) {
                            self.err_help(
                                "type",
                                file,
                                format!("{at}.default"),
                                "the default is not one of the enum's values",
                                format!("values: {}", f.values.join(", ")),
                            );
                        }
                    }
                }
                scalar if SCALARS.contains(&scalar) => {
                    if f.model.is_some() || !f.values.is_empty() {
                        self.err("type", file, at.clone(), format!("`model` and `values` do not apply to `{scalar}`"));
                    }
                    if let Some(default) = &f.default {
                        if !literal_fits(default, scalar) || matches!(scalar, "date" | "datetime") {
                            self.err("type", file, format!("{at}.default"), format!("this default does not fit the type `{scalar}`"));
                        }
                    }
                    if matches!(scalar, "boolean" | "date" | "datetime") && (f.min.is_some() || f.max.is_some()) {
                        self.err("type", file, at.clone(), format!("`min` and `max` do not apply to `{scalar}`"));
                    }
                    if f.unique && matches!(scalar, "longtext" | "boolean") {
                        self.err("type", file, at, format!("a `{scalar}` field cannot be unique"));
                    }
                }
                kind if FIELD_TYPES.contains(&kind) => self.rich_field(file, &at, f),
                other if other == "User" || self.src.model(other).is_some() => self.err_help(
                    "type",
                    file,
                    at,
                    format!("`{other}` is a model, not a field type"),
                    format!("write a relation: `\"type\": \"belongs_to\", \"model\": \"{other}\"`"),
                ),
                other => {
                    let types = format!("types: {}, {}, enum, belongs_to, has_many", SCALARS.join(", "), FIELD_TYPES.join(", "));
                    let kinds = SCALARS.iter().chain(&FIELD_TYPES).chain(&["enum", "belongs_to", "has_many"]).copied();
                    let help = match suggest(other, kinds) {
                        Some(hint) => format!("{hint} {types}"),
                        None => types,
                    };
                    self.err_help("type", file, at, format!("unknown type `{other}`"), help)
                }
            }
        }
    }

    /// A field of one of the types that are stored but not passed around:
    /// rich text, tags, key-value pairs, files and images.
    fn rich_field(&mut self, file: &str, at: &str, f: &crate::source::FieldDecl) {
        let kind = f.kind.as_str();
        let is_file = matches!(kind, "file" | "image");
        if f.model.is_some() {
            self.err("type", file, at.to_string(), format!("`model` does not apply to `{kind}`"));
        }
        if !f.values.is_empty() && kind != "tags" {
            self.err("type", file, at.to_string(), format!("`values` does not apply to `{kind}`"));
        }
        let mut seen = HashSet::new();
        for v in &f.values {
            if v.trim().is_empty() || !seen.insert(v.as_str()) {
                self.err("type", file, format!("{at}.values"), format!("`{v}` is empty or listed twice"));
            }
        }
        if f.unique {
            self.err("type", file, at.to_string(), format!("a `{kind}` field cannot be unique"));
        }
        // `min` and `max` count tags, and bound a file's size in kilobytes.
        let whole = |n: &Option<serde_json::Number>| n.as_ref().map(|n| n.as_u64());
        match kind {
            "tags" => {
                if matches!(whole(&f.min), Some(None)) || matches!(whole(&f.max), Some(None)) {
                    self.err("type", file, at.to_string(), "`min` and `max` count the tags: whole numbers, 0 or more");
                }
                if let (Some(Some(min)), Some(Some(max))) = (whole(&f.min), whole(&f.max)) {
                    if min > max {
                        self.err("type", file, at.to_string(), format!("`min` ({min}) is more than `max` ({max})"));
                    }
                }
            }
            _ if is_file => {
                if f.min.is_some() {
                    self.err_help("type", file, at.to_string(), "`min` does not apply to a file", "`max` bounds its size, in kilobytes");
                }
                if matches!(whole(&f.max), Some(None) | Some(Some(0))) {
                    self.err("type", file, at.to_string(), "`max` is a file's size in kilobytes: a whole number above 0");
                }
            }
            _ => {
                if f.min.is_some() || f.max.is_some() {
                    self.err("type", file, at.to_string(), format!("`min` and `max` do not apply to `{kind}`"));
                }
            }
        }
        if !f.accept.is_empty() && !is_file {
            self.err("type", file, at.to_string(), format!("`accept` does not apply to `{kind}`; it names the kinds of file a `file` or `image` takes"));
        }
        let mut accepted = HashSet::new();
        for a in &f.accept {
            let ext = a.to_lowercase();
            let plain = !ext.is_empty() && ext.len() <= 10 && ext.chars().all(|c| c.is_ascii_alphanumeric());
            if !plain {
                self.err_help("type", file, format!("{at}.accept"), format!("`{a}` is not a file extension"), "write extensions without a dot: \"pdf\", \"docx\"");
            } else if kind == "image" && !IMAGES.contains(&ext.as_str()) {
                self.err_help(
                    "type",
                    file,
                    format!("{at}.accept"),
                    format!("`{ext}` is not a picture a browser shows"),
                    format!("images: {}; anything else is a `file`, which is downloaded rather than shown", IMAGES.join(", ")),
                );
            }
            if !accepted.insert(ext.clone()) {
                self.err("type", file, format!("{at}.accept"), format!("`{ext}` is listed twice"));
            }
            // A file is told by what it holds, so a kind no file is told to be takes none.
            if plain && ext != "jpeg" {
                match crate::source::told_extension(&ext) {
                    None => self.err_help(
                        "type",
                        file,
                        format!("{at}.accept"),
                        format!("no file is ever taken as `{ext}`: a file is told by what it holds, and a script is no kind of file"),
                        "a file field does not take scripts",
                    ),
                    Some(told) if told != ext && !f.accept.iter().any(|a| a.eq_ignore_ascii_case(&told)) => self.err_help(
                        "type",
                        file,
                        format!("{at}.accept"),
                        format!("no file is ever taken as `{ext}`: a file is told by what it holds, and a `.{ext}` file is told as `{told}`"),
                        format!("accept \"{told}\" instead"),
                    ),
                    Some(told) if told != ext => self.err_help(
                        "type",
                        file,
                        format!("{at}.accept"),
                        format!("`{ext}` is never what a file is told to be; `{told}` takes it"),
                        format!("take \"{ext}\" out"),
                    ),
                    Some(_) => {}
                }
            }
        }
        if let Some(default) = &f.default {
            let fits = match kind {
                "richtext" => default.is_string(),
                "tags" => default.as_array().is_some_and(|items| {
                    items.iter().all(|i| i.as_str().is_some_and(|s| f.values.is_empty() || f.values.iter().any(|v| v == s)))
                }),
                "keyvalue" => default.as_object().is_some_and(|map| map.values().all(|v| v.is_string())),
                _ => false,
            };
            if is_file {
                self.err("type", file, format!("{at}.default"), "a file has no default; it is uploaded");
            } else if !fits {
                let shape = match kind {
                    "tags" if !f.values.is_empty() => "a list of its values",
                    "tags" => "a list of texts: [\"new\"]",
                    "keyvalue" => "an object of texts: {\"color\": \"red\"}",
                    _ => "a text",
                };
                self.err_help("type", file, format!("{at}.default"), format!("this default does not fit the type `{kind}`"), format!("write {shape}"));
            }
        }
        if is_file && !self.src.primitive("storage") {
            self.err_help(
                "app",
                file,
                at.to_string(),
                format!("`{}` holds a file, but the app does not declare `storage`", f.name),
                "add `\"storage\": \"local\"` to `primitives` in the app entry; files go to Laravel's default disk",
            );
        }
    }

    // ----------------------------------------------------------- policies

    fn policies(&mut self) {
        let mut seen = HashSet::new();
        let mut guarded = HashSet::new();
        for p in &self.src.policies {
            let file = p.file.as_str();
            self.class_name(&mut seen, "policy", file, &p.name, p.name.clone());
            self.domain(file, &p.name, &p.domain);
            let Some(model) = self.model_of(file, &p.name, &p.model) else { continue };
            if !guarded.insert(p.model.as_str()) {
                self.err("policy", file, format!("{}: model", p.name), format!("`{}` already has a policy; a model has one", p.model));
            }
            for (op, who) in &p.rules {
                let at = format!("{}: rules.{op}", p.name);
                // An endpoint of the model's own is guarded by a rule of the same name.
                let endpoint = self.src.controllers.iter().filter(|c| c.entity == p.model).flat_map(|c| &c.endpoints).find(|e| e.name == *op);
                if !OPERATIONS.contains(&op.as_str()) && endpoint.is_none() {
                    let endpoints: Vec<&str> =
                        self.src.controllers.iter().filter(|c| c.entity == p.model).flat_map(|c| &c.endpoints).map(|e| e.name.as_str()).collect();
                    let near = suggest(op, OPERATIONS.iter().copied().chain(endpoints)).map(|hint| format!("{hint} ")).unwrap_or_default();
                    self.err_help(
                        "policy",
                        file,
                        at.clone(),
                        format!("unknown operation `{op}`"),
                        format!(
                            "{near}a rule guards list, show, create, update, delete or one of {}'s endpoints; \
                             `highlevel add endpoint {} {op} <Action> --allow role:admin` adds the endpoint with its rule",
                            p.model, p.model
                        ),
                    );
                }
                let no_record = op == "list" || op == "create" || endpoint.is_some_and(|e| e.on == "collection");
                if who.is_empty() {
                    self.err_help("policy", file, at.clone(), format!("`{op}` lists nobody"), "remove the line to deny it to everyone, or name who is allowed");
                }
                for text in who {
                    match parse_who(text) {
                        Err(message) => self.err_help(
                            "policy",
                            file,
                            at.clone(),
                            message,
                            "write public, authenticated, role:<name> or owner:<field>",
                        ),
                        Ok(crate::app::Allow::Owner { field }) => {
                            let to_user = model
                                .field(&field)
                                .is_some_and(|f| f.kind == "belongs_to" && f.model.as_deref() == Some("User"));
                            if !to_user {
                                self.err_help(
                                    "policy",
                                    file,
                                    at.clone(),
                                    format!("`{field}` is not a relation to User"),
                                    "owner:<field> needs a `belongs_to` field whose model is `User`",
                                );
                            }
                            if no_record {
                                self.err_help(
                                    "policy",
                                    file,
                                    at.clone(),
                                    format!("`owner:…` cannot guard `{op}`"),
                                    "there is no record to own yet; use authenticated or role:<name>",
                                );
                            }
                        }
                        Ok(_) => {}
                    }
                }
            }
        }
    }

    // ----------------------------------------------------- services, jobs

    fn type_name(&mut self, file: &str, at: String, ty: &str) {
        if !SCALARS.contains(&ty) && ty != "User" && self.src.model(ty).is_none() {
            let mut options: Vec<&str> = SCALARS.to_vec();
            options.extend(self.model_names());
            let diag = Diagnostic::new("type", &Span::new(file, at), format!("unknown type `{ty}`"));
            self.d.push(match suggest(ty, options.into_iter()) {
                Some(hint) => diag.help(hint),
                None => diag.help(format!("types: {}, or a model name", SCALARS.join(", "))),
            });
        }
    }

    fn params(&mut self, file: &str, owner: &str, params: &[crate::app::ParamInfo]) {
        let mut seen = HashSet::new();
        for p in params {
            let at = format!("{owner}: params.{}", p.name);
            if !is_lower_name(&p.name) {
                self.err("name", file, at.clone(), "parameter names are lowercase with underscores");
            }
            if !seen.insert(p.name.as_str()) {
                self.err("name", file, at.clone(), format!("parameter `{}` is declared twice", p.name));
            }
            self.type_name(file, at, &p.kind);
        }
    }

    fn services(&mut self) {
        let mut seen = HashSet::new();
        for s in &self.src.services {
            let file = s.file.as_str();
            if !is_lower_name(&s.name) {
                self.err_help(
                    "name",
                    file,
                    s.name.clone(),
                    "function names are lowercase with underscores",
                    "a name with a dot, such as `mail.send`, is a standard function",
                );
            }
            if !seen.insert(s.name.as_str()) {
                self.err_help(
                    "name",
                    file,
                    s.name.clone(),
                    format!("native function `{}` is declared twice", s.name),
                    "a function name is reserved in every language once declared",
                );
            }
            self.params(file, &s.name, &s.params);
            if let Some(returns) = &s.returns {
                self.type_name(file, format!("{}: returns", s.name), &returns.kind);
            }
            for primitive in &s.uses {
                let at = format!("{}: uses", s.name);
                if !PRIMITIVES.contains(&primitive.as_str()) {
                    self.unknown("app", file, at, "primitive", primitive, PRIMITIVES.to_vec());
                } else if !self.src.primitive(primitive) {
                    self.err_help(
                        "app",
                        file,
                        at,
                        format!("`{}` uses `{primitive}`, but the app does not declare it", s.name),
                        format!("add `\"{primitive}\": \"<provider>\"` to the app's primitives"),
                    );
                }
            }
        }
    }

    fn jobs(&mut self) {
        let mut seen = HashSet::new();
        for job in &self.src.jobs {
            let file = job.file.as_str();
            self.class_name(&mut seen, "job", file, &job.name, job.name.clone());
            self.domain(file, &job.name, &job.domain);
            self.params(file, &job.name, &job.params);
            self.run_mode(file, format!("{}: run", job.name), &job.run);
            if job.mode() == "async" && !self.src.primitive("queue") {
                self.err_help(
                    "job",
                    file,
                    job.name.clone(),
                    format!("job `{}` runs async, but the app has no `queue` primitive", job.name),
                    "add `\"queue\": \"database\"` to the app's primitives, or set `\"run\": \"sync\"` on the job",
                );
            }
            if job.mode() == "sync" && job.timeout.is_none() {
                self.err_help(
                    "job",
                    file,
                    job.name.clone(),
                    format!("sync job `{}` declares no time limit", job.name),
                    "a sync job holds up whatever started it; add `\"timeout\": 30`",
                );
            }
            let body = steps::Body { file, name: &job.name, what: "job", returns: None };
            self.body(&body, &job.steps, &job.params);
        }
    }

    // ------------------------------------------------- events, listeners

    fn events_and_listeners(&mut self) {
        let mut seen = HashSet::new();
        let mut moments = HashSet::new();
        for e in &self.src.events {
            let file = e.file.as_str();
            self.class_name(&mut seen, "event", file, &e.name, e.name.clone());
            self.domain(file, &e.name, &e.domain);
            if !MOMENTS.contains(&e.on.as_str()) {
                self.err_help("event", file, format!("{}: on", e.name), format!("unknown moment `{}`", e.on), "moments: created, updated, deleted");
            }
            if self.model_of(file, &e.name, &e.entity).is_some() && !moments.insert((e.entity.as_str(), e.on.as_str())) {
                self.err("event", file, e.name.clone(), format!("`{}` already has an event for `{}`", e.entity, e.on));
            }
        }
        let mut seen = HashSet::new();
        for l in &self.src.listeners {
            let file = l.file.as_str();
            self.class_name(&mut seen, "listener", file, &l.name, l.name.clone());
            self.domain(file, &l.name, &l.domain);
            self.run_mode(file, format!("{}: run", l.name), &l.run);
            let event = self.src.event(&l.event);
            if event.is_none() {
                let options: Vec<&str> = self.src.events.iter().map(|e| e.name.as_str()).collect();
                self.unknown("event", file, format!("{}: event", l.name), "event", &l.event, options);
            }
            let Some(job) = self.src.job(&l.job) else {
                let options: Vec<&str> = self.src.jobs.iter().map(|j| j.name.as_str()).collect();
                self.unknown("job", file, format!("{}: job", l.name), "job", &l.job, options);
                continue;
            };
            if let Some(event) = event {
                let takes_record = job.params.len() == 1 && job.params[0].kind == event.entity && !job.params[0].optional;
                if !takes_record {
                    self.err_help(
                        "event",
                        file,
                        format!("{}: job", l.name),
                        format!("job `{}` cannot be started by `{}`", job.name, event.name),
                        format!("a job started by an event takes the record as its only parameter, of type `{}`", event.entity),
                    );
                }
            }
            self.trigger_mode(file, format!("{}: run", l.name), &l.run, job);
        }
    }

    fn commands(&mut self) {
        let mut seen = HashSet::new();
        let mut signatures = HashSet::new();
        for c in &self.src.commands {
            let file = c.file.as_str();
            self.class_name(&mut seen, "command", file, &c.name, c.name.clone());
            self.domain(file, &c.name, &c.domain);
            let well_formed = c.signature.chars().next().is_some_and(|ch| ch.is_ascii_lowercase())
                && c.signature.chars().all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == ':' || ch == '-');
            if !well_formed {
                self.err_help("name", file, format!("{}: signature", c.name), "this is not a command signature", "for example `job:prune-drafts`");
            }
            if !signatures.insert(c.signature.as_str()) {
                self.err("name", file, format!("{}: signature", c.name), format!("signature `{}` is used twice", c.signature));
            }
            match self.src.job(&c.job) {
                None => {
                    let options: Vec<&str> = self.src.jobs.iter().map(|j| j.name.as_str()).collect();
                    self.unknown("job", file, format!("{}: job", c.name), "job", &c.job, options);
                }
                Some(job) if !job.params.is_empty() => self.err_help(
                    "job",
                    file,
                    format!("{}: job", c.name),
                    format!("job `{}` takes parameters, so a command cannot start it", job.name),
                    "a command starts a job with no parameters",
                ),
                Some(_) => {}
            }
        }
    }

    // ---------------------------------------------------------------- API

    /// The screens: the kit they are drawn for, the API they are drawn from,
    /// where they are served and the tokens they are drawn with.
    fn ui(&mut self) {
        let Some(ui) = &self.src.ui else { return };
        let file = ui.file.as_str();
        if !crate::ui::KITS.contains(&ui.kit.as_str()) {
            if crate::ui::PLANNED_KITS.contains(&ui.kit.as_str()) {
                self.err_help("ui", file, "kit", format!("pages are not generated for the {} kit yet", ui.kit), "kits: react");
            } else {
                self.unknown("ui", file, "kit", "kit", &ui.kit, crate::ui::KITS.to_vec());
            }
        }
        let versions: Vec<&str> = self.src.app.iter().flat_map(|a| a.apis.iter().map(|api| api.version.as_str())).collect();
        let api = match &ui.api {
            Some(v) => {
                if !versions.contains(&v.as_str()) {
                    self.unknown("ui", file, "api", "API", v, versions.clone());
                }
                Some(v.as_str())
            }
            None => versions.first().copied(),
        };
        if api.is_none() {
            self.err_help(
                "ui",
                file,
                "api",
                "the pages are drawn from an API, and the app has none",
                "add one with `highlevel add api v1`",
            );
        }
        let prefix = ui.prefix.as_deref().map(|p| p.trim_matches('/')).unwrap_or_default();
        let segment_ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !prefix.is_empty() && !prefix.split('/').all(segment_ok) {
            self.err_help("ui", file, "prefix", format!("`{prefix}` cannot be a path"), "lowercase words with dashes, separated by `/`: `admin`");
        }
        // Paths the kit and Laravel serve themselves.
        const TAKEN: [&str; 16] = [
            "dashboard", "settings", "login", "logout", "register", "forgot-password", "reset-password", "email",
            "user", "two-factor-challenge", "confirm-password", "verify-email", "up", "storage", "api", "build",
        ];
        let first = prefix.split('/').next().unwrap_or_default();
        if TAKEN.contains(&first) {
            self.err_help("ui", file, "prefix", format!("`/{first}` is a path the starter kit serves already"), "choose another prefix, such as `admin`");
        }
        if prefix.is_empty() {
            for c in self.src.controllers.iter().filter(|c| Some(c.api.as_str()) == api) {
                let segment = crate::names::url_segment(&c.entity);
                if TAKEN.contains(&segment.as_str()) {
                    self.err_help(
                        "ui",
                        file,
                        "prefix",
                        format!("the pages of {} would be at `/{segment}`, which the starter kit serves already", c.entity),
                        "serve the pages under a prefix: `\"prefix\": \"admin\"`",
                    );
                }
            }
        }
        for mode in crate::ui::MODES {
            for (name, value) in ui.tokens.mode(mode).into_iter().flatten() {
                let at = format!("tokens.{mode}.{name}");
                if !crate::ui::name_ok(name) {
                    self.err_help("ui", file, at.clone(), format!("`{name}` cannot be a token name"), "lowercase letters, digits and dashes, without the leading `--`: `primary`, `chart-1`");
                }
                if let Some(problem) = crate::ui::value_problem(value) {
                    self.err("ui", file, at, problem);
                }
            }
        }
        use crate::ui::{APPEARANCES, COLLAPSIBLE, LAYOUTS, VARIANTS};
        let nav = &ui.nav;
        if !LAYOUTS.contains(&nav.layout.as_str()) {
            self.unknown("ui", file, "nav.layout", "layout", &nav.layout, LAYOUTS.to_vec());
        }
        if !VARIANTS.contains(&nav.variant.as_str()) {
            self.unknown("ui", file, "nav.variant", "sidebar variant", &nav.variant, VARIANTS.to_vec());
        }
        if !COLLAPSIBLE.contains(&nav.collapsible.as_str()) {
            self.unknown("ui", file, "nav.collapsible", "collapsible", &nav.collapsible, COLLAPSIBLE.to_vec());
        }
        // What `nav.bottom` moves to the foot of the sidebar is in the navigation, once.
        let listed = crate::ui::NavNames::of(self.src);
        for (i, key) in nav.bottom.iter().enumerate() {
            let at = format!("nav.bottom[{i}]");
            if nav.bottom[..i].contains(key) {
                self.err_help("ui", file, at, format!("`{key}` is at the bottom twice"), "name it once");
            } else if let Err((what, name, options)) = listed.check(key) {
                self.unknown("ui", file, at, what, &name, options.iter().map(String::as_str).collect());
            }
        }
        let look = &ui.appearance;
        if !APPEARANCES.contains(&look.default.as_str()) {
            self.unknown("ui", file, "appearance.default", "appearance", &look.default, APPEARANCES.to_vec());
        } else if !look.dark && look.default == "dark" {
            self.err_help(
                "ui",
                file,
                "appearance.default",
                "the app starts dark, and has no dark mode",
                "start it `light`, or turn dark mode on: `\"dark\": true`",
            );
        }
        self.icons(file);
        self.brand(file);
    }

    /// Each key of `icons` names something the app has, and each icon is
    /// lucide's or the app's own.
    fn icons(&mut self, file: &str) {
        let Some(ui) = &self.src.ui else { return };
        let named = crate::icons::Named::of(self.src);
        let names = crate::icons::Names::of(self.src);
        let mut found = Vec::new();
        for (key, icon) in &ui.icons {
            let at = format!("icons.{key}");
            match crate::icons::Slot::parse(key) {
                Err(_) => found.push((at.clone(), format!("`{key}` is not something an icon marks"), Some(format!("a key names {}", crate::icons::SLOTS)), None)),
                Ok(slot) => match named.check(&slot) {
                    Ok(()) => {}
                    Err(crate::icons::Miss::Unknown { what, name, options }) => found.push((at.clone(), what, None, Some((name, options)))),
                    Err(crate::icons::Miss::Not { what, help }) => found.push((at.clone(), what, Some(help), None)),
                },
            }
            if let Some((what, help)) = names.problem(icon) {
                found.push((at, what, Some(help), None));
            }
        }
        for (name, svg) in &self.src.assets.own {
            let at = crate::icons::own_path(name);
            let app = self.src.app.as_ref().map(|a| a.name.clone()).unwrap_or_default();
            if let Some(problem) = crate::icons::own_name_problem(name, &names, &app) {
                found.push((at.clone(), problem, Some(format!("rename the file in {}/", crate::icons::DIR)), None));
            }
            if let Some(problem) = crate::icons::own_problem(svg) {
                found.push((at, problem, Some(format!("bring it in again with `highlevel ui icon --add {name} <file>`")), None));
            }
        }
        for (at, what, help, unknown) in found {
            match (help, unknown) {
                (_, Some((name, options))) => self.unknown("ui", file, at, &what, &name, options.iter().map(String::as_str).collect()),
                (Some(help), None) => self.err_help("ui", file, at, what, help),
                (None, None) => self.err("ui", file, at, what),
            }
        }
    }

    /// The brand: one mark, drawn from something there is.
    fn brand(&mut self, file: &str) {
        let Some(ui) = &self.src.ui else { return };
        let brand = ui.brand.clone();
        let marks = [brand.letters.is_some(), brand.icon.is_some(), brand.image.is_some()].iter().filter(|m| **m).count();
        if marks > 1 {
            self.err_help("ui", file, "brand", "the brand has more than one mark", "keep one of `letters`, `icon` and `image`");
        }
        if let Some(name) = &brand.name {
            if name.chars().count() > 60 || name.chars().any(char::is_control) {
                self.err("ui", file, "brand.name", "the brand's name is longer than 60 characters, or holds a line break");
            }
        }
        if let Some(letters) = &brand.letters {
            let n = letters.chars().count();
            if n == 0 || n > 2 || letters.chars().any(|c| c.is_whitespace() || c.is_control()) {
                self.err_help("ui", file, "brand.letters", format!("`{letters}` cannot be a mark"), "one or two letters, without spaces: `S`, `Hl`");
            }
        }
        if let Some(icon) = &brand.icon {
            if let Some((what, help)) = crate::icons::Names::of(self.src).problem(icon) {
                self.err_help("ui", file, "brand.icon", what, help);
            }
        }
        if brand.image_dark.is_some() && brand.image.is_none() {
            self.err_help("ui", file, "brand.image_dark", "the brand has an image for dark mode and none for light", "name the light one in `image`");
        }
        for (key, name) in [("brand.image", &brand.image), ("brand.image_dark", &brand.image_dark)] {
            let Some(name) = name else { continue };
            if !crate::brand::image_name_ok(name) {
                self.err_help("ui", file, key, format!("`{name}` is not an image of the brand"), "images are SVG files in highlevel/brand/, named by file: `mark.svg`; bring one in with `highlevel ui brand --image <file>`");
                continue;
            }
            match self.src.assets.images.get(name) {
                None => self.err_help("ui", file, key, format!("highlevel/brand/{name} is not there"), "bring the image in with `highlevel ui brand --image <file>`"),
                Some(svg) => {
                    if let Some(problem) = crate::brand::svg_problem(svg) {
                        self.err("ui", file, key, format!("highlevel/brand/{name}: {problem}"));
                    }
                }
            }
        }
    }

    fn api_entries(&mut self) {
        let mut seen = HashSet::new();
        for r in &self.src.requests {
            let file = r.file.as_str();
            self.class_name(&mut seen, "request", file, &r.name, format!("{}/{}", r.api, r.name));
            self.domain(file, &r.name, &r.domain);
            self.api_exists(file, &r.name, &r.api);
            if r.operation != "create" && r.operation != "update" {
                self.err_help("api", file, format!("{}: operation", r.name), format!("a request cannot check `{}`", r.operation), "operations with input: create, update");
            }
            let Some(model) = self.model_of(file, &r.name, &r.entity) else { continue };
            for name in &r.fields {
                let at = format!("{}: fields", r.name);
                match model.field(name) {
                    None => {
                        let options: Vec<&str> = model.fields.iter().map(|f| f.name.as_str()).collect();
                        self.unknown("api", file, at, &format!("field of {}", model.name), name, options);
                    }
                    Some(f) if f.kind == "has_many" => {
                        self.err("api", file, at, format!("`{name}` is a to-many relation and cannot be written through a request"))
                    }
                    Some(_) => {}
                }
            }
        }

        let mut seen = HashSet::new();
        for r in &self.src.resources {
            let file = r.file.as_str();
            self.class_name(&mut seen, "resource", file, &r.name, format!("{}/{}", r.api, r.name));
            self.domain(file, &r.name, &r.domain);
            self.api_exists(file, &r.name, &r.api);
            let Some(model) = self.model_of(file, &r.name, &r.entity) else { continue };
            let at = format!("{}: fields", r.name);
            if r.fields.is_empty() {
                self.err_help(
                    "api",
                    file,
                    at.clone(),
                    format!("resource `{}` lists no fields", r.name),
                    "add `fields`; a response only contains the fields it names",
                );
            }
            for path in &r.fields {
                let parts: Vec<&str> = path.split('.').collect();
                let head = parts[0];
                let plain = |m: &ModelDecl, name: &str| {
                    RESERVED_FIELDS.contains(&name) || m.field(name).is_some_and(|f| !f.is_relation())
                };
                match (parts.len(), model.field(head)) {
                    (1, _) if plain(model, head) => {}
                    (1, Some(f)) if f.is_relation() => self.err_help(
                        "api",
                        file,
                        at.clone(),
                        format!("`{head}` is a relation; name the field to expose"),
                        format!("for example `{head}.id`"),
                    ),
                    (2, Some(f)) if f.kind == "belongs_to" => {
                        let target = f.model.as_deref().unwrap_or_default();
                        let known = match self.src.model(target) {
                            Some(other) => plain(other, parts[1]),
                            // The built-in User: its own columns are not declared here.
                            None => target == "User",
                        };
                        if !known {
                            self.err("api", file, at.clone(), format!("`{target}` has no plain field `{}`", parts[1]));
                        }
                    }
                    (2, Some(_)) => self.err_help(
                        "api",
                        file,
                        at.clone(),
                        format!("`{head}` is not a to-one relation"),
                        "dotted paths go through a `belongs_to` field",
                    ),
                    (1 | 2, _) => {
                        let options: Vec<&str> = model.fields.iter().map(|f| f.name.as_str()).collect();
                        self.unknown("api", file, at.clone(), &format!("field of {}", model.name), head, options);
                    }
                    _ => self.err("api", file, at.clone(), format!("`{path}` reaches too far; a path goes one relation deep")),
                }
            }
        }

        let mut seen = HashSet::new();
        let mut served = HashSet::new();
        for c in &self.src.controllers {
            let file = c.file.as_str();
            self.class_name(&mut seen, "controller", file, &c.name, format!("{}/{}", c.api, c.name));
            self.domain(file, &c.name, &c.domain);
            self.api_exists(file, &c.name, &c.api);
            let signs_in = self.src.app.as_ref().is_some_and(|a| a.apis.iter().any(|v| v.version == c.api && v.auth == "token"));
            if c.name == crate::app::AUTH_CONTROLLER && signs_in {
                self.err_help(
                    "name",
                    file,
                    c.name.clone(),
                    format!("`{}` is the controller that signs callers in to {}", c.name, c.api),
                    "give this controller another name",
                );
            }
            let Some(model) = self.model_of(file, &c.name, &c.entity) else { continue };
            if !served.insert((c.api.as_str(), c.entity.as_str())) {
                self.err("api", file, c.name.clone(), format!("`{}` already has a controller in {}; their routes would collide", c.entity, c.api));
            }
            if c.operations.is_empty() {
                self.err_help("api", file, format!("{}: operations", c.name), "the controller exposes no operations", "operations: list, show, create, update, delete");
            }
            let mut ops = HashSet::new();
            for op in &c.operations {
                let at = format!("{}: operations", c.name);
                if !OPERATIONS.contains(&op.as_str()) {
                    self.err_help("api", file, at, format!("unknown operation `{op}`"), "operations: list, show, create, update, delete");
                    continue;
                }
                if !ops.insert(op.as_str()) {
                    self.err("api", file, at.clone(), format!("operation `{op}` is listed twice"));
                }
                // The safety rule the whole design leans on: nothing is served unguarded.
                let policy = self.src.policy_of(&c.entity);
                if !policy.is_some_and(|p| p.rules.get(op).is_some_and(|who| !who.is_empty())) {
                    let help = match policy {
                        Some(_) => format!("say who may: `highlevel add policy {} {op}=role:admin`, or leave `{op}` out of the controller's `operations`", c.entity),
                        None => format!("add a policy: `highlevel add policy {} {op}=authenticated`", c.entity),
                    };
                    self.err_help(
                        "policy",
                        file,
                        at,
                        format!("`{}` exposes `{op}`, but `{}` has no policy rule for it", c.name, c.entity),
                        help,
                    );
                }
            }
            match self.src.resources.iter().find(|r| r.api == c.api && r.name == c.resource) {
                None => {
                    let options: Vec<&str> = self.src.resources.iter().filter(|r| r.api == c.api).map(|r| r.name.as_str()).collect();
                    self.unknown("api", file, format!("{}: resource", c.name), &format!("resource in {}", c.api), &c.resource, options);
                }
                Some(r) if r.entity != c.entity => self.err(
                    "api",
                    file,
                    format!("{}: resource", c.name),
                    format!("`{}` shapes a `{}`, but this controller serves `{}`", r.name, r.entity, c.entity),
                ),
                Some(_) => {}
            }
            for op in ["create", "update"] {
                let at = format!("{}: requests.{op}", c.name);
                match (ops.contains(op), c.requests.get(op)) {
                    (true, None) => self.err_help(
                        "api",
                        file,
                        at,
                        format!("`{op}` takes input, but the controller names no request to check it"),
                        format!("add `\"{op}\": \"<request name>\"` to `requests`"),
                    ),
                    (true, Some(name)) => match self.src.requests.iter().find(|r| r.api == c.api && &r.name == name) {
                        None => {
                            let options: Vec<&str> = self.src.requests.iter().filter(|r| r.api == c.api).map(|r| r.name.as_str()).collect();
                            self.unknown("api", file, at, &format!("request in {}", c.api), name, options);
                        }
                        Some(r) if r.entity != c.entity || r.operation != op => self.err(
                            "api",
                            file,
                            at,
                            format!("`{}` checks `{}` of a `{}`, not `{op}` of a `{}`", r.name, r.operation, r.entity, c.entity),
                        ),
                        Some(_) => {}
                    },
                    (false, Some(_)) => self.err("api", file, at, format!("a request is named for `{op}`, but the controller does not expose it")),
                    (false, None) => {}
                }
            }
            for key in c.requests.keys().filter(|k| *k != "create" && *k != "update") {
                self.err_help("api", file, format!("{}: requests.{key}", c.name), format!("`{key}` takes no input"), "requests: create, update");
            }
            self.endpoints(c, model);
            // A list is filtered by a value, and by a tag; not by a text of any length, pairs or a file.
            let filterable = |f: &crate::source::FieldDecl| f.kind != "has_many" && !matches!(f.kind.as_str(), "richtext" | "keyvalue" | "file" | "image");
            for name in &c.filters {
                // A search engine keeps its own copy of a record, and cannot look inside a list.
                if model.field(name).is_some_and(|f| f.kind == "tags") && !model.searchable.is_empty() {
                    self.err_help(
                        "api",
                        file,
                        format!("{}: filters", c.name),
                        format!("`{name}` is tags, and `{}` is searched: a search cannot filter by a tag", c.entity),
                        "leave the tags out of `filters`, or the model's `searchable` out",
                    );
                }
                // Nor can it ask for the records of a day: a search engine filters by a value it holds, as it is.
                if model.field(name).is_some_and(|f| matches!(f.kind.as_str(), "date" | "datetime")) && !model.searchable.is_empty() {
                    self.err_help(
                        "api",
                        file,
                        format!("{}: filters", c.name),
                        format!("`{name}` is a date, and `{}` is searched: a search cannot filter by a day", c.entity),
                        "leave the date out of `filters`, or the model's `searchable` out",
                    );
                }
                if !model.field(name).is_some_and(filterable) {
                    let options: Vec<&str> = model.fields.iter().filter(|f| filterable(f)).map(|f| f.name.as_str()).collect();
                    self.unknown("api", file, format!("{}: filters", c.name), "filterable field", name, options);
                }
            }
            for name in &c.sorts {
                let orderable = |f: &crate::source::FieldDecl| !f.is_relation() && !FIELD_TYPES.contains(&f.kind.as_str());
                let sortable = RESERVED_FIELDS.contains(&name.as_str()) || model.field(name).is_some_and(orderable);
                if !sortable {
                    let mut options: Vec<&str> = model.fields.iter().filter(|f| orderable(f)).map(|f| f.name.as_str()).collect();
                    options.extend(RESERVED_FIELDS);
                    self.unknown("api", file, format!("{}: sorts", c.name), "sortable field", name, options);
                }
            }
        }
    }

    /// The endpoints a controller adds to the usual five.
    fn endpoints(&mut self, c: &'a Entry<crate::app::ControllerInfo>, model: &'a Entry<ModelDecl>) {
        let file = c.file.as_str();
        let mut names = HashSet::new();
        for e in &c.endpoints {
            let at = format!("{}: endpoints.{}", c.name, e.name);
            if !is_lower_name(&e.name) {
                self.err_help("name", file, at.clone(), "endpoint names are lowercase with underscores", "for example `pay` or `mark_shipped`");
            }
            if OPERATIONS.contains(&e.name.as_str()) {
                self.err_help("api", file, at.clone(), format!("`{}` is one of the usual operations", e.name), "give the endpoint another name, or list it under `operations`");
            }
            if !names.insert(e.name.as_str()) {
                self.err("api", file, at.clone(), format!("endpoint `{}` is declared twice", e.name));
            }
            if !["get", "post", "put", "patch", "delete"].contains(&e.method.as_str()) {
                self.err_help("api", file, at.clone(), format!("unknown method `{}`", e.method), "methods: get, post, put, patch, delete");
            }
            if e.on != "record" && e.on != "collection" {
                self.err_help("api", file, at.clone(), format!("an endpoint is on a `record` or on the `collection`, not on `{}`", e.on), "`record` serves `/orders/{id}/pay`; `collection` serves `/orders/pay`");
            }
            // Nothing is served unguarded.
            let policy = self.src.policy_of(&c.entity);
            if !policy.is_some_and(|p| p.rules.get(&e.name).is_some_and(|who| !who.is_empty())) {
                let help = match policy {
                    Some(_) => format!("say who may call it: `highlevel add policy {} {}=role:admin`", c.entity, e.name),
                    None => format!("add a policy: `highlevel add policy {} {}=role:admin`", c.entity, e.name),
                };
                self.err_help("policy", file, at.clone(), format!("`{}` exposes `{}`, but `{}` has no policy rule for it", c.name, e.name, c.entity), help);
            }
            let Some(action) = self.src.action(&e.action) else {
                let options: Vec<&str> = self.src.actions.iter().map(|a| a.name.as_str()).collect();
                self.unknown("api", file, at, "action", &e.action, options);
                continue;
            };
            let on_record = e.on == "record";
            if on_record && !action.params.first().is_some_and(|p| p.kind == model.name && !p.optional && !p.list) {
                self.err_help(
                    "api",
                    file,
                    at.clone(),
                    format!("`{}` cannot serve an endpoint on a `{}` record", action.name, model.name),
                    format!("the action is given the record first: its first parameter must be a `{}`", model.name),
                );
            }
            for input in action.params.iter().skip(usize::from(on_record)) {
                if input.list {
                    self.err_help(
                        "api",
                        file,
                        at.clone(),
                        format!("`{}` takes a list for `{}`, which an endpoint cannot be sent yet", action.name, input.name),
                        "take single values, or records by their id",
                    );
                }
            }
            if let Some(returns) = &action.returns {
                let scalar = SCALARS.contains(&returns.kind.as_str());
                let shaped = self.src.resources.iter().any(|r| r.api == c.api && r.entity == returns.kind);
                if !scalar && !shaped {
                    self.err_help(
                        "api",
                        file,
                        at,
                        format!("`{}` returns a `{}`, which has no resource in {} to shape it", action.name, returns.kind, c.api),
                        format!("add one with `highlevel add resource {}`, or return a single value", returns.kind),
                    );
                }
            }
        }
    }

    // ---------------------------------------------------------- schedules

    fn schedules(&mut self) {
        if let Some(first) = self.src.schedules.first() {
            if !self.src.primitive("scheduler") {
                self.err_help(
                    "schedule",
                    &first.file,
                    "",
                    "the app has schedules but no `scheduler` primitive",
                    "add `\"scheduler\": \"cron\"` to the app's primitives, so a deploy knows to run one",
                );
            }
        }
        for s in &self.src.schedules {
            let file = s.file.as_str();
            let at = format!("{} -> {}", s.when, s.job);
            if let Err(message) = cadence::cron(&s.when) {
                self.err_help("schedule", file, at.clone(), message, cadence::HELP);
            }
            self.run_mode(file, at.clone(), &s.run);
            for (value, allowed, what) in [(&s.overlap, ["skip", "allow"], "overlap"), (&s.servers, ["one", "all"], "servers")] {
                if let Some(value) = value {
                    if !allowed.contains(&value.as_str()) {
                        self.err_help("schedule", file, at.clone(), format!("unknown `{what}` setting `{value}`"), format!("{what}: {}", allowed.join(", ")));
                    }
                }
            }
            match self.src.job(&s.job) {
                None => {
                    let options: Vec<&str> = self.src.jobs.iter().map(|j| j.name.as_str()).collect();
                    self.unknown("job", file, at, "job", &s.job, options);
                }
                Some(job) => {
                    if !job.params.is_empty() {
                        self.err_help(
                            "schedule",
                            file,
                            at.clone(),
                            format!("job `{}` takes parameters, so a schedule cannot start it", job.name),
                            "schedule a job with no parameters",
                        );
                    }
                    self.trigger_mode(file, at, &s.run, job);
                }
            }
        }
    }

    // ----------------------------------------------------------- glossary

    /// Every term must name something that exists, so the glossary cannot go stale.
    fn glossary(&mut self) {
        let src = self.src;
        let mut known: Vec<String> = Vec::new();
        for m in &src.models {
            known.push(m.name.clone());
            known.extend(m.fields.iter().map(|f| format!("{}.{}", m.name, f.name)));
        }
        // A step is named by where it is: `SendReceipt.2`, `SendReceipt.2.then.1`.
        for (name, steps) in src.jobs.iter().map(|j| (&j.name, &j.steps)).chain(src.actions.iter().map(|a| (&a.name, &a.steps))) {
            known.push(name.clone());
            let steps = crate::logic::parse(steps).0;
            known.extend(crate::logic::all(&steps).iter().map(|step| format!("{name}.{}", step.at)));
        }
        known.extend(src.notifications.iter().map(|e| e.name.clone()));
        known.extend(src.policies.iter().map(|e| e.name.clone()));
        known.extend(src.events.iter().map(|e| e.name.clone()));
        known.extend(src.listeners.iter().map(|e| e.name.clone()));
        known.extend(src.commands.iter().map(|e| e.name.clone()));
        known.extend(src.services.iter().map(|e| e.name.clone()));
        known.extend(src.requests.iter().map(|e| e.name.clone()));
        known.extend(src.resources.iter().map(|e| e.name.clone()));
        known.extend(src.controllers.iter().map(|e| e.name.clone()));
        let mut seen = HashSet::new();
        for g in &src.glossary {
            for (term, text) in &g.terms {
                if !known.iter().any(|k| k == term) {
                    let diag = Diagnostic::new("glossary", &Span::new(&g.file, term.clone()), format!("`{term}` names nothing in the app"));
                    self.d.push(match suggest(term, known.iter().map(String::as_str)) {
                        Some(hint) => diag.help(hint),
                        None => diag.help("a term is an entry's name, `Model.field`, or `Job.1` for a job's first step"),
                    });
                }
                if !seen.insert(term.as_str()) {
                    self.err("glossary", &g.file, term.clone(), format!("`{term}` is explained twice"));
                }
                if text.trim().is_empty() || text.contains("*/") {
                    self.err("glossary", &g.file, term.clone(), "an explanation cannot be empty or contain `*/`");
                }
            }
        }
    }
}

/// Whether a written value can be stored in, or passed as, a type.
fn literal_fits(value: &Value, ty: &str) -> bool {
    match (ty, value) {
        ("any", _) => true,
        ("integer", Value::Number(n)) => n.is_i64() || n.is_u64(),
        ("decimal" | "money", Value::Number(_)) => true,
        ("text" | "longtext" | "richtext" | "email" | "date" | "datetime" | "file" | "image", Value::String(_)) => true,
        ("keyvalue", Value::Object(map)) => map.values().all(|v| v.is_string() || v.is_null()),
        ("boolean", Value::Bool(_)) => true,
        _ => false,
    }
}

impl Ck<'_> {
    /// The modules added from the catalogue: one of each, named as the
    /// catalogue names them, with the settings they read named as `.env` names them.
    fn modules(&mut self) {
        let mut seen = HashSet::new();
        for m in &self.src.modules {
            let file = m.file.as_str();
            if !is_lower_name(&m.name) {
                self.err_help("module", file, m.name.clone(), format!("`{}` is not a module's name", m.name), "a module is named in lower case, as `highlevel modules` lists it: `stripe`");
            }
            if !seen.insert(m.name.clone()) {
                self.err("module", file, m.name.clone(), format!("the module `{}` is added twice", m.name));
            }
            let mut names = HashSet::new();
            for setting in &m.settings {
                let at = format!("{}: settings.{}", m.name, setting.name);
                if setting.name.is_empty() || !setting.name.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') {
                    self.err_help("module", file, at.clone(), format!("`{}` is not a setting's name", setting.name), "a setting is named as `.env` names it, in capitals: `STRIPE_SECRET`");
                }
                if !names.insert(setting.name.clone()) {
                    self.err("module", file, at, format!("`{}` is listed twice", setting.name));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::{load, Files};

    const APP: &str = r#"{"kind": "app", "name": "shop", "primitives": {"queue": "database"}, "apis": [{"version": "v1", "auth": "token"}]}"#;

    fn messages(entries: &str) -> Vec<String> {
        messages_in(APP, entries)
    }

    fn messages_in(app: &str, entries: &str) -> Vec<String> {
        let mut files = Files::new();
        files.insert("highlevel/app.json".into(), app.into());
        files.insert("highlevel/test.json".into(), entries.into());
        let (source, diags) = load(&files);
        assert!(diags.is_empty(), "json: {diags:?}");
        check(&source).into_iter().map(|d| format!("{} | {}", d.message, d.help.unwrap_or_default())).collect()
    }

    const NOTE: &str = r#"{"kind": "model", "name": "Note", "fields": [{"name": "body", "type": "text"}, {"name": "owner", "type": "belongs_to", "model": "User"}]}"#;

    #[test]
    fn a_file_field_takes_only_kinds_a_file_is_told_to_be() {
        let app = r#"{"kind": "app", "name": "shop", "primitives": {"storage": "local"}}"#;
        let doc = |accept: &str| format!(r#"{{"kind": "model", "name": "Doc", "fields": [{{"name": "scan", "type": "file", "optional": true, "accept": {accept}}}]}}"#);
        // jpeg is jpg, and a text of any kind is txt, as PHP tells them.
        for fine in [r#"["jpeg"]"#, r#"["jpg", "jpeg", "pdf", "csv", "json", "svg", "txt", "docx", "tif"]"#] {
            assert!(messages_in(app, &doc(fine)).is_empty(), "{fine}: {:?}", messages_in(app, &doc(fine)));
        }
        let msgs = messages_in(app, &doc(r#"["md", "tiff", "py", "php", "htm", "html"]"#));
        let want = [
            "no file is ever taken as `md`: a file is told by what it holds, and a `.md` file is told as `txt` | accept \"txt\" instead",
            "no file is ever taken as `tiff`: a file is told by what it holds, and a `.tiff` file is told as `tif` | accept \"tif\" instead",
            "no file is ever taken as `py`: a file is told by what it holds, and a script is no kind of file | a file field does not take scripts",
            "no file is ever taken as `php`",
            "`htm` is never what a file is told to be; `html` takes it | take \"htm\" out",
        ];
        for w in want {
            assert!(msgs.iter().any(|m| m.contains(w)), "missing {w}: {msgs:?}");
        }
        assert_eq!(msgs.len(), 5, "{msgs:?}");
        // Where the field takes what a `.yml` file is told as, only that is said of it.
        assert_eq!(messages_in(app, &doc(r#"["yml", "txt"]"#)), ["`yml` is never what a file is told to be; `txt` takes it | take \"yml\" out"]);
    }

    #[test]
    fn rich_fields_take_what_fits_them() {
        let good = r#"{"kind": "model", "name": "Doc", "fields": [
            {"name": "body", "type": "richtext", "default": "<p>Hi</p>"},
            {"name": "labels", "type": "tags", "values": ["urgent", "later"], "max": 2, "default": ["later"]},
            {"name": "meta", "type": "keyvalue", "optional": true, "default": {"color": "red"}},
            {"name": "scan", "type": "file", "optional": true, "accept": ["pdf", "DOCX"], "max": 2048},
            {"name": "photo", "type": "image", "optional": true}], "searchable": ["body"]}"#;
        let app = r#"{"kind": "app", "name": "shop", "primitives": {"storage": "local", "search": "database"}}"#;
        assert!(messages_in(app, good).is_empty(), "{:?}", messages_in(app, good));
        let bad = r#"{"kind": "model", "name": "Doc", "fields": [
            {"name": "body", "type": "richtext", "unique": true, "max": 10},
            {"name": "labels", "type": "tags", "values": ["urgent"], "min": 3, "max": 1, "default": ["soon"]},
            {"name": "meta", "type": "keyvalue", "default": {"n": 1}},
            {"name": "scan", "type": "file", "accept": [".pdf"], "min": 1, "default": "x.pdf"},
            {"name": "photo", "type": "image", "accept": ["svg"], "values": ["a"]}]}"#;
        let msgs = messages(bad);
        let want = [
            "a `richtext` field cannot be unique",
            "`min` and `max` do not apply to `richtext`",
            "`min` (3) is more than `max` (1)",
            "this default does not fit the type `tags`",
            "this default does not fit the type `keyvalue`",
            "`.pdf` is not a file extension",
            "`min` does not apply to a file",
            "a file has no default; it is uploaded",
            "`svg` is not a picture a browser shows",
            "`values` does not apply to `image`",
            "`scan` holds a file, but the app does not declare `storage`",
        ];
        for w in want {
            assert!(msgs.iter().any(|m| m.contains(w)), "missing {w}: {msgs:?}");
        }
        // Steps ask whether tags hold one, and may not sort by them.
        let steps = r#"[{"kind": "model", "name": "Doc", "fields": [{"name": "labels", "type": "tags", "values": ["urgent", "later"]}]},
            {"kind": "action", "name": "Tidy", "steps": [
                {"query": "Doc", "where": {"labels": {"contains": "urgent"}}, "as": "hot"},
                {"query": "Doc", "where": {"labels": null}, "as": "bare"},
                {"query": "Doc", "where": {"labels": "urgent"}, "sort": "labels", "as": "bad"},
                {"query": "Doc", "where": {"labels": {"contains": "soon"}}, "as": "odd"},
                {"create": "Doc", "set": {"labels": ["later", "never"]}}]}]"#;
        let msgs = messages(steps);
        assert_eq!(msgs.len(), 4, "{msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("a step can ask whether they `contains` a tag")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("`Doc.labels` is `text[]` and cannot be sorted by")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("`soon` is not a value of `Doc.labels`")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("`never` is not a value of `Doc.labels`")), "{msgs:?}");
    }

    #[test]
    fn a_searched_list_is_filtered_only_by_what_an_engine_can_filter_by() {
        let entries = |searchable: &str| {
            format!(
                r#"[{{"kind": "model", "name": "Doc", "fields": [{{"name": "title", "type": "text"}}, {{"name": "labels", "type": "tags", "values": ["a"]}}, {{"name": "due", "type": "date"}}, {{"name": "done", "type": "boolean"}}], "searchable": {searchable}}},
                {{"kind": "policy", "name": "DocPolicy", "model": "Doc", "rules": {{"list": ["public"]}}}},
                {{"kind": "resource", "name": "DocResource", "api": "v1", "model": "Doc", "fields": ["id", "title"]}},
                {{"kind": "controller", "name": "DocController", "api": "v1", "model": "Doc", "operations": ["list"], "resource": "DocResource", "filters": ["labels", "due", "done"]}}]"#
            )
        };
        let app = r#"{"kind": "app", "name": "shop", "primitives": {"search": "database"}, "apis": [{"version": "v1", "auth": "token"}]}"#;
        assert!(messages_in(app, &entries("[]")).is_empty(), "{:?}", messages_in(app, &entries("[]")));
        let msgs = messages_in(app, &entries(r#"["title"]"#));
        assert_eq!(msgs.len(), 2, "{msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("`labels` is tags, and `Doc` is searched: a search cannot filter by a tag")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("`due` is a date, and `Doc` is searched: a search cannot filter by a day")), "{msgs:?}");
    }

    #[test]
    fn an_unguarded_operation_is_rejected() {
        let msgs = messages(&format!(
            r#"[{NOTE},
            {{"kind": "policy", "name": "NotePolicy", "model": "Note", "rules": {{"list": ["public"]}}}},
            {{"kind": "resource", "name": "NoteResource", "api": "v1", "model": "Note", "fields": ["id", "body", "owner.name"]}},
            {{"kind": "controller", "name": "NoteController", "api": "v1", "model": "Note", "operations": ["list", "delete"], "resource": "NoteResource"}}]"#
        ));
        assert_eq!(msgs.len(), 1, "{msgs:?}");
        assert!(msgs[0].contains("exposes `delete`, but `Note` has no policy rule for it"), "{msgs:?}");
    }

    #[test]
    fn references_between_entries_must_resolve() {
        let msgs = messages(&format!(
            r#"[{NOTE},
            {{"kind": "policy", "name": "NotePolicy", "model": "Note", "rules": {{"create": ["owner:owner"], "show": ["admin"]}}}},
            {{"kind": "controller", "name": "NoteController", "api": "v2", "model": "Note", "operations": ["create"], "resource": "NoteResorce"}},
            {{"kind": "event", "name": "NoteCreated", "model": "Nite", "on": "created"}},
            {{"kind": "listener", "name": "TellOnNoteCreated", "event": "NoteCreatd", "job": "Tell"}}]"#
        ));
        let all = msgs.join("\n");
        for expected in [
            "`owner:…` cannot guard `create`",
            "`admin` does not say who is allowed",
            "unknown API version `v2` | did you mean `v1`?",
            "unknown resource in v2 `NoteResorce`",
            "`create` takes input, but the controller names no request",
            "unknown model `Nite` | did you mean `Note`?",
            "unknown event `NoteCreatd`",
            "unknown job `Tell`",
        ] {
            assert!(all.contains(expected), "missing: {expected}\n{all}");
        }
    }

    #[test]
    fn steps_are_checked_against_the_functions_they_call() {
        let msgs = messages(&format!(
            r#"[{NOTE},
            {{"kind": "service", "name": "archive", "params": [{{"name": "note", "type": "Note"}}], "returns": {{"type": "integer"}}}},
            {{"kind": "job", "name": "Tidy", "params": [{{"name": "note", "type": "Note"}}], "steps": [
                {{"call": "archive", "args": ["$note"], "as": "count"}},
                {{"call": "str.uper", "args": ["$note.body"]}},
                {{"call": "str.limit", "args": ["$note.body", "ten"]}},
                {{"call": "num.add", "args": ["$note.body", 1]}},
                {{"call": "mail.send", "args": ["$note.owner.email", "Tidied", "$nope"]}},
                {{"call": "log.info", "args": ["$count"], "when": "$count"}},
                {{"call": "archive", "args": []}}
            ]}}]"#
        ));
        let all = msgs.join("\n");
        for expected in [
            "unknown standard function `str.uper` | did you mean `str.upper`?",
            "this value does not fit `integer`, the type of `length`",
            "`$note.body` is `text`, but `num.add` expects `decimal` for `a`",
            "`mail.send` uses `mail`, but the app does not declare it",
            "unknown reference `$nope` | did you mean `note`?",
            "`$count` is `integer`, but `log.info` expects `text` for `message`",
            "`when` needs a boolean, but `$count` is `integer`",
            "`archive` takes 1 argument(s), but 0 were given",
        ] {
            assert!(all.contains(expected), "missing: {expected}\n{all}");
        }
        assert_eq!(msgs.len(), 8, "{all}");
    }

    const MAILING: &str = r#"{"kind": "app", "name": "shop", "primitives": {"queue": "database", "mail": "log"}, "apis": [{"version": "v1", "auth": "token"}]}"#;

    /// A note with stars, and what its endpoints need around them.
    const STARS: &str = r#"
        {"kind": "model", "name": "Note", "fields": [{"name": "body", "type": "text"}, {"name": "stars", "type": "integer", "default": 0}, {"name": "owner", "type": "belongs_to", "model": "User"}]},
        {"kind": "policy", "name": "NotePolicy", "model": "Note", "rules": {"list": ["authenticated"], "star": ["owner:owner"], "tidy": ["role:admin"]}},
        {"kind": "resource", "name": "NoteResource", "api": "v1", "model": "Note", "fields": ["id", "body"]},
        {"kind": "notification", "name": "Starred", "params": [{"name": "note", "type": "Note"}], "subject": "Note {note.id} has {note.stars} stars", "lines": ["Well done, {recipient.name}."]},
        {"kind": "job", "name": "Tell", "params": [{"name": "note", "type": "Note"}], "steps": [{"call": "log.info", "args": ["$note.body"]}]}"#;

    #[test]
    fn every_kind_of_step_passes_when_it_fits() {
        let msgs = messages_in(
            MAILING,
            &format!(
                r#"[{STARS},
            {{"kind": "controller", "name": "NoteController", "api": "v1", "model": "Note", "operations": ["list"], "resource": "NoteResource",
              "endpoints": [{{"name": "star", "action": "Star"}}, {{"name": "tidy", "on": "collection", "method": "delete", "action": "Tidy"}}]}},
            {{"kind": "action", "name": "Star", "params": [{{"name": "note", "type": "Note"}}, {{"name": "by", "type": "integer", "optional": true}}], "returns": {{"type": "Note"}}, "steps": [
                {{"if": {{"call": "is.greater", "args": ["$note.stars", 99]}}, "then": [{{"fail": {{"text": "Note {{note.id}} has enough."}}, "status": 409}}], "else": [{{"call": "log.info", "args": ["$note.body"]}}]}},
                {{"update": "$note", "set": {{"stars": {{"call": "num.add", "args": ["$note.stars", 1]}}}}}},
                {{"notify": "$note.owner", "with": "Starred", "args": ["$note"]}},
                {{"dispatch": "Tell", "args": ["$note"], "delay": 60}},
                {{"return": "$note"}}
            ]}},
            {{"kind": "action", "name": "Tidy", "returns": {{"type": "integer"}}, "steps": [
                {{"call": "auth.user", "as": "me"}},
                {{"return": 0, "when": {{"call": "is.empty", "args": ["$me"]}}}},
                {{"first": "Note", "where": {{"owner": "$me"}}, "sort": "-stars", "as": "best"}},
                {{"find": "Note", "id": 1, "as": "one"}},
                {{"query": "Note", "where": {{"stars": {{"lt": 1}}, "body": {{"contains": "draft"}}}}, "sort": ["stars", "-id"], "limit": 50, "as": "notes"}},
                {{"each": "$notes", "as": "note", "do": [{{"delete": "$note"}}]}},
                {{"count": "Note", "as": "left"}},
                {{"sum": "Note.stars", "where": {{"stars": {{"gte": 1}}}}, "as": "stars"}},
                {{"create": "Note", "set": {{"body": {{"text": "{{left}} notes are left"}}, "owner": "$one.owner"}}, "as": "made"}},
                {{"call": "Star", "args": ["$made"]}},
                {{"return": "$left"}}
            ]}}]"#
            ),
        );
        assert!(msgs.is_empty(), "{msgs:#?}");
    }

    #[test]
    fn steps_that_do_not_fit_say_why() {
        let msgs = messages_in(
            MAILING,
            &format!(
                r#"[{STARS},
            {{"kind": "controller", "name": "NoteController", "api": "v1", "model": "Note", "operations": ["list"], "resource": "NoteResource",
              "endpoints": [{{"name": "tidy", "on": "collection", "action": "Tidy"}}, {{"name": "count", "action": "Tally"}}]}},
            {{"kind": "action", "name": "Tidy", "returns": {{"type": "integer"}}, "steps": [
                {{"query": "Note", "where": {{"bodi": "x"}}, "sort": "-starz", "as": "notes"}},
                {{"each": "$notes", "as": "note", "do": [{{"count": "Note", "as": "left"}}, {{"stop": true}}]}},
                {{"each": "$left", "as": "n", "do": []}},
                {{"update": "$notes", "set": {{"stars": 0}}}},
                {{"create": "Note", "set": {{"body": "x"}}, "as": "made"}},
                {{"find": "Nite", "id": 1, "as": "gone"}},
                {{"sum": "Note.body", "as": "total"}},
                {{"notify": "$made", "with": "Starred", "args": ["$made"]}},
                {{"dispatch": "Tel", "args": []}},
                {{"fail": "No.", "status": 200}},
                {{"return": 1}}
            ]}},
            {{"kind": "action", "name": "Tally", "steps": [{{"call": "Tally"}}, {{"return": 1}}]}}]"#
            ),
        );
        let all = msgs.join("\n");
        for expected in [
            "unknown field of Note `bodi` | did you mean `body`?",
            "unknown field of Note `starz` | did you mean `stars`?",
            "unknown reference `$left`",
            "`do` is empty, so this `each` does nothing",
            "unknown operation `star`",
            "`stop` gives nothing back, but `Tidy` returns `integer`",
            "`update` takes a record, but `$notes` is `Note[]` | go through the list with `each`",
            "`create` leaves out `owner`, which a `Note` needs",
            "unknown model `Nite` | did you mean `Note`?",
            "`sum` works on numbers, and `Note.body` is `text`",
            "`Starred` is sent to a `User`, but `$made` is `Note`",
            "unknown job `Tel` | did you mean `Tell`?",
            "`status` is an HTTP error status, from 400 to 599",
            "this step is never reached; the steps end before it",
            "action `Tally` returns nothing",
            "action `Tally` calls itself",
            "`NoteController` exposes `count`, but `Note` has no policy rule for it",
            "`Tally` cannot serve an endpoint on a `Note` record",
        ] {
            assert!(all.contains(expected), "missing: {expected}\n{all}");
        }
        assert_eq!(msgs.len(), 18, "{all}");
    }

    #[test]
    fn an_action_does_not_take_a_model_name() {
        let msgs = messages(&format!(r#"[{NOTE}, {{"kind": "action", "name": "Note", "steps": []}}, {{"kind": "action", "name": "User", "steps": []}}]"#));
        let all = msgs.join("\n");
        assert!(all.contains("action `Note` has the name of a model | name it for what it does to the model, such as `AddNote` or `FindNote`"), "{all}");
        assert_eq!(msgs.iter().filter(|m| m.contains("has the name of a model")).count(), 2, "{all}");
    }

    #[test]
    fn jobs_need_a_way_to_run() {
        let msgs = messages(
            r#"[{"kind": "service", "name": "work"},
            {"kind": "job", "name": "Slow", "run": "sync", "steps": [{"call": "work"}]},
            {"kind": "job", "name": "Idle"},
            {"kind": "schedule", "when": "daily at 02:00", "job": "Slow"}]"#,
        );
        let all = msgs.join("\n");
        assert!(all.contains("sync job `Slow` declares no time limit"), "{all}");
        assert!(all.contains("job `Idle` does nothing"), "{all}");
        assert!(all.contains("the app has schedules but no `scheduler` primitive"), "{all}");
    }

    #[test]
    fn a_to_many_relation_needs_the_way_back() {
        let msgs = messages(
            r#"[{"kind": "model", "name": "Order", "fields": [{"name": "items", "type": "has_many", "model": "Item"}, {"name": "state", "type": "enum", "values": ["a", "b"], "default": "c"}, {"name": "buyer", "type": "Customer"}]},
            {"kind": "model", "name": "Item", "fields": [{"name": "name", "type": "text", "default": 5}]},
            {"kind": "model", "name": "Customer"}]"#,
        );
        let all = msgs.join("\n");
        for expected in [
            "`Item` has no relation back to `Order`",
            "the default is not one of the enum's values",
            "`Customer` is a model, not a field type",
            "this default does not fit the type `text`",
        ] {
            assert!(all.contains(expected), "missing: {expected}\n{all}");
        }
    }

    /// A ticket with its pages: what a `form` entry may lay out.
    const TICKET: &str = r#"{"kind": "model", "name": "Ticket", "fields": [
            {"name": "title", "type": "text"}, {"name": "status", "type": "enum", "values": ["open", "closed"], "default": "open"},
            {"name": "urgent", "type": "boolean", "default": false}, {"name": "reason", "type": "longtext", "optional": true},
            {"name": "body", "type": "longtext"}, {"name": "secret", "type": "text", "optional": true}]},
        {"kind": "policy", "name": "TicketPolicy", "model": "Ticket", "rules": {"list": ["authenticated"], "show": ["authenticated"], "create": ["authenticated"], "update": ["authenticated"]}},
        {"kind": "request", "name": "StoreTicketRequest", "api": "v1", "model": "Ticket", "operation": "create", "fields": ["title", "status", "urgent", "reason", "body"]},
        {"kind": "request", "name": "UpdateTicketRequest", "api": "v1", "model": "Ticket", "operation": "update", "fields": ["title", "status", "urgent", "reason", "body"]},
        {"kind": "resource", "name": "TicketResource", "api": "v1", "model": "Ticket", "fields": ["id", "title"]},
        {"kind": "controller", "name": "TicketController", "api": "v1", "model": "Ticket", "operations": ["list", "show", "create", "update"], "resource": "TicketResource",
            "requests": {"create": "StoreTicketRequest", "update": "UpdateTicketRequest"}},
        {"kind": "ui"}"#;

    #[test]
    fn an_import_needs_a_model_that_is_made() {
        let page = r#"{"kind": "page", "name": "Desk", "path": "desk", "blocks": [{"type": "table", "model": "Ticket", "import": true}]}"#;
        let good = messages(&format!("[{TICKET}, {page}]"));
        assert!(good.is_empty(), "{good:?}");
        let made_elsewhere = TICKET.replace(r#""operations": ["list", "show", "create", "update"]"#, r#""operations": ["list", "show", "update"]"#);
        let all = messages(&format!("[{made_elsewhere}, {page}]")).join("\n");
        assert!(all.contains("an import makes Ticket records, and Ticket's controller does not create them"), "{all}");
    }

    #[test]
    fn a_page_open_to_anyone_only_shows() {
        let page = |allow: &str, blocks: &str| format!(r#"[{TICKET}, {{"kind": "page", "name": "Desk", "path": "desk", "allow": {allow}, "blocks": [{blocks}]}}]"#);
        let good = messages(&page(
            r#"["public"]"#,
            r#"{"type": "header", "buttons": [{"label": "Sign in", "to": "/login"}]},
               {"type": "stat", "model": "Ticket", "label": "All"},
               {"type": "table", "model": "Ticket", "actions": false, "filters": ["status"]},
               {"type": "kanban", "model": "Ticket", "group": "status"}"#,
        ));
        assert!(good.is_empty(), "{good:?}");

        let all = messages(&page(
            r#"["public", "role:admin"]"#,
            r#"{"type": "header", "buttons": ["create:Ticket"]},
               {"type": "form", "model": "Ticket"},
               {"type": "table", "model": "Ticket", "actions": ["delete"], "bulk": ["delete"], "import": true, "columns": ["title", {"field": "urgent", "editable": true}]},
               {"type": "kanban", "model": "Ticket", "group": "status", "movable": true},
               {"type": "grid", "blocks": [{"type": "list", "model": "Ticket", "where": {"title": "auth.user().name"}}]}"#,
        ))
        .join("\n");
        for expected in [
            "`public` lets everyone in, so the rules beside it let in nobody new",
            "a page open to anyone only shows: `create:Ticket` is for someone signed in | a link goes anywhere",
            "a page open to anyone only shows: a `form` is for someone signed in | put it on a page for signed-in users",
            "a page open to anyone only shows: its rows are not acted on | leave `actions` out",
            "a page open to anyone only shows: its rows are not acted on | leave `bulk` out",
            "a page open to anyone only shows: records are not made from a file here",
            "a page open to anyone only shows: a cell is not changed here",
            "a page open to anyone only shows: its cards are not moved",
            "`auth.user()` is the user signed in, and a page open to anyone has visitors who are not",
        ] {
            assert!(all.contains(expected), "missing: {expected}\n{all}");
        }
        // The grid is not blamed for what a block inside it reads.
        assert_eq!(all.matches("`auth.user()` is the user signed in").count(), 1, "{all}");
        // A page for signed-in users keeps all of it.
        let signed_in = messages(&page(r#"["authenticated"]"#, r#"{"type": "form", "model": "Ticket"}, {"type": "table", "model": "Ticket", "import": true}"#));
        assert!(signed_in.is_empty(), "{signed_in:?}");

        // A filter by a relation chooses from records a visitor must be let to list.
        let shelf = |topics: &str| {
            format!(
                r#"[{{"kind": "model", "name": "Topic", "fields": [{{"name": "name", "type": "text"}}]}},
                {{"kind": "policy", "name": "TopicPolicy", "model": "Topic", "rules": {{"list": ["{topics}"]}}}},
                {{"kind": "model", "name": "Guide", "fields": [{{"name": "title", "type": "text"}}, {{"name": "topic", "type": "belongs_to", "model": "Topic"}}]}},
                {{"kind": "policy", "name": "GuidePolicy", "model": "Guide", "rules": {{"list": ["public"]}}}},
                {{"kind": "ui"}},
                {{"kind": "page", "name": "Guides", "path": "guides", "allow": ["public"], "blocks": [{{"type": "table", "model": "Guide", "filters": ["topic"]}}]}}]"#
            )
        };
        let closed = messages(&shelf("authenticated")).join("\n");
        assert!(closed.contains("`topic` chooses from the Topic records, and a visitor may not list them | let anyone list them (`\"list\": [\"public\"]` in Topic's policy), or leave the filter out"), "{closed}");
        let open = messages(&shelf("public"));
        assert!(open.is_empty(), "{open:?}");
    }

    #[test]
    fn blocks_and_pages_offer_the_ranges_they_name() {
        let today = messages(&format!(r#"[{TICKET}, {{"kind": "page", "name": "Desk", "path": "desk", "range": "today", "blocks": [{{"type": "stat", "model": "Ticket", "label": "A", "range": "page"}}]}}]"#)).join("\n");
        assert!(today.contains("the page starts at `today`, which its control does not offer | offer it"), "{today}");
        let page = |more: &str, blocks: &str| format!(r#"[{TICKET}, {{"kind": "page", "name": "Desk", "path": "desk"{more}, "blocks": [{blocks}]}}]"#);
        let good = messages(&page(
            r#", "ranges": ["today", "mtd", "qtd", "ytd"]"#,
            r#"{"type": "stat", "model": "Ticket", "label": "All", "range": "page", "compare": true},
               {"type": "stat", "model": "Ticket", "label": "Mine", "ranges": ["7d", "30d", "all"], "compare": true, "poll": "1m"},
               {"type": "chart", "model": "Ticket", "title": "Today", "x": "created_at", "range": "today", "ranges": ["today", "7d"], "poll": "5m"},
               {"type": "list", "model": "Ticket", "poll": "30s"}"#,
        ));
        assert!(good.is_empty(), "{good:?}");

        let all = messages(&page(
            r#", "range": "7d", "ranges": ["today", "mtd", "mtd", "lastweek"]"#,
            r#"{"type": "stat", "model": "Ticket", "label": "A", "range": "page", "ranges": ["7d"]},
               {"type": "stat", "model": "Ticket", "label": "B", "range": "90d", "ranges": ["7d", "30d"]},
               {"type": "stat", "model": "Ticket", "label": "C", "ranges": ["all", "7d"], "compare": true},
               {"type": "chart", "model": "Ticket", "title": "D", "x": "created_at", "ranges": [], "poll": "2s"},
               {"type": "progress", "model": "Ticket", "label": "E", "ranges": ["page"]}"#,
        ))
        .join("\n");
        for expected in [
            "`mtd` is offered twice",
            "unknown range `lastweek`",
            "the page starts at `7d`, which its control does not offer",
            "this block follows the page's range, so it has no menu of its own",
            "it starts at `90d`, which its menu does not offer | start at one of 7d, 30d",
            "a change or a trend is over a range, and this stat covers all dates",
            "a menu of ranges offers at least one",
            "unknown poll `2s`",
            "unknown range `page`",
        ] {
            assert!(all.contains(expected), "missing: {expected}\n{all}");
        }
    }

    #[test]
    fn a_notice_is_shown_of_what_is_kept() {
        let kept = |more: &str| {
            format!(
                r#"[{NOTE}, {{"kind": "notification", "name": "Noted", "params": [{{"name": "note", "type": "Note"}}], "via": ["database"]{more}}}]"#
            )
        };
        // Kept with nothing more said: the bell calls it after its name.
        let good = messages_in(MAILING, &kept(""));
        assert!(good.is_empty(), "{good:?}");
        let good = messages_in(MAILING, &kept(r#", "notice": {"title": "Note {note.id}", "body": "{note.body}", "url": "/notes/{note.id}", "tone": "success"}"#));
        assert!(good.is_empty(), "{good:?}");

        let all = messages_in(
            MAILING,
            &kept(r#", "data": {"notice": "$note.id"}, "notice": {"title": "Note {note.colour}", "tone": "loud"}"#),
        )
        .join("\n");
        for expected in [
            "`notice` is where the bell's title, body and link are kept",
            "unknown tone `loud` | tones: info, success, warning, danger",
            "colour",
        ] {
            assert!(all.contains(expected), "missing: {expected}\n{all}");
        }
        let mailed = messages_in(
            MAILING,
            &format!(
                r#"[{NOTE}, {{"kind": "notification", "name": "Noted", "subject": "Noted", "lines": ["Noted."], "notice": {{"tone": "info"}}}}]"#
            ),
        )
        .join("\n");
        assert!(mailed.contains("has a notice for the bell, but is not kept in the app | add `\"database\"` to `via`"), "{mailed}");
        let clash = messages_in(MAILING, &kept("").replace(r#""name": "Note","#, r#""name": "Notification","#).replace(r#""type": "Note""#, r#""type": "Notification""#))
            .join("\n");
        assert!(clash.contains("Laravel's `notifications` table, which a model of the app already has"), "{clash}");
    }

    #[test]
    fn a_form_lays_out_what_its_requests_take() {
        let good = messages(&format!(
            r#"[{TICKET}, {{"kind": "form", "model": "Ticket", "columns": 1, "sections": [
                {{"title": "Ticket", "fields": [{{"field": "title", "placeholder": "What is wrong", "help": "One line."}}, "status", "body"]}},
                {{"title": "More", "collapsed": true, "columns": 2, "fields": ["urgent", {{"field": "reason", "when": {{"status": "closed", "urgent": [true]}}}}]}}
            ]}}]"#
        ));
        assert!(good.is_empty(), "{good:?}");

        let msgs = messages(&format!(
            r#"[{TICKET},
            {{"kind": "form", "model": "Ticket", "columns": 4, "another": "yes", "fields": ["title"], "sections": [
                {{"collapsed": true, "fields": ["titel", "title", "secret", {{"field": "status", "widget": "textarea"}}]}},
                {{"title": "Rest", "colour": "red", "fields": [{{"field": "urgent", "prefix": "!", "placeholder": "Yes?"}},
                    {{"field": "reason", "span": "half", "when": {{"urgent": "yes", "status": ["pending"], "title": "x", "reason": "closed"}}}},
                    {{"field": "body", "when": {{"status": "open"}}}}, {{"help": "No field"}}]}},
                {{"title": "Empty", "fields": []}}
            ]}},
            {{"kind": "form", "model": "Ticket"}},
            {{"kind": "form", "model": "Tiket"}}]"#
        ));
        let all = msgs.join("\n");
        for expected in [
            "`columns` is 1, 2 or 3",
            "`another` is true or false",
            "a form has `fields` or `sections`, not both",
            "a collapsed section needs a `title` to open it by",
            "`Ticket` is never given `titel` from a form | did you mean `title`?",
            "`title` is in the form twice",
            "`Ticket` is never given `secret` from a form | add it to the fields of TicketController's requests",
            "`status` is enum, which a textarea cannot ask for",
            "a section has no `colour`",
            "`urgent` is not typed into a box, so it has no prefix",
            "`urgent` is not typed into or chosen from a box, so it has no placeholder",
            "`span` is `full`",
            "`urgent` is never \"yes\"",
            "`status` is never \"pending\"",
            "`title` is text, which a field cannot be shown on",
            "`reason` cannot be shown on its own value",
            "a new ticket must be given `body`, so it cannot be hidden",
            "a field written as an object needs a `field`",
            "a section needs its `fields`",
            "`Ticket` has a form already",
            "unknown model `Tiket` | did you mean `Ticket`?",
        ] {
            assert!(all.contains(expected), "missing: {expected}\n{all}");
        }
    }

    #[test]
    fn a_glossary_term_must_name_something() {
        let msgs = messages(&format!(
            r#"[{NOTE}, {{"kind": "glossary", "terms": {{"Note": "A short text.", "Note.body": "What it says.", "Note.bady": "?", "Nothing": "?"}}}}]"#
        ));
        assert_eq!(msgs.len(), 2, "{msgs:?}");
        assert!(msgs[0].contains("`Note.bady` names nothing in the app | did you mean `Note.body`?"), "{msgs:?}");
    }

    #[test]
    fn unreadable_json_and_unknown_keys_are_reported() {
        let mut files = Files::new();
        files.insert("a.json".into(), "{\"kind\": \"model\",".into());
        files.insert("b.json".into(), r#"{"kind": "model", "name": "Note", "feilds": []}"#.into());
        files.insert("c.json".into(), r#"{"name": "Note"}"#.into());
        files.insert("d.json".into(), r#"{"kind": "modle", "name": "Note"}"#.into());
        let (source, diags) = load(&files);
        assert_eq!(diags.len(), 4, "{diags:?}");
        assert!(diags[0].span.line > 0);
        assert_eq!(diags[0].message, "this is not valid JSON: the file ends before everything in it is closed");
        // An unknown key is said where it is, with the key meant, and the entry is read without it.
        assert_eq!(diags[1].message, "unknown key `feilds`");
        assert_eq!((diags[1].span.at.as_str(), diags[1].span.line, diags[1].span.col), ("Note: feilds", 1, 35));
        assert_eq!(diags[1].help.as_deref(), Some("did you mean `fields`?"));
        assert_eq!(source.models.len(), 1);
    }

    #[test]
    fn every_unknown_key_is_reported_with_the_rest() {
        let mut files = Files::new();
        files.insert(
            "highlevel/models/Order.json".into(),
            "{\n  \"kind\": \"model\",\n  \"name\": \"Order\",\n  \"tablename\": \"orders\",\n  \"fields\": [\n    {\"name\": \"total\", \"type\": \"money\", \"minimum\": 1},\n    {\"name\": \"note\", \"type\": \"txt\"},\n    {\"name\": \"shipper\", \"type\": \"belongs_to\", \"model\": \"Shipper\"}\n  ]\n}\n".into(),
        );
        files.insert("highlevel/many.json".into(), "[\n  {\"kind\": \"glossary\", \"terms\": {}},\n  {\"kind\": \"policy\", \"name\": \"OrderPolicy\", \"model\": \"Order\", \"rule\": {}}\n]\n".into());
        let (source, mut diags) = load(&files);
        assert!(crate::source::all_read(&diags), "{diags:?}");
        diags.extend(check(&source));
        let said: Vec<String> =
            diags.iter().map(|d| format!("{}:{} {} | {}", d.span.line, d.span.col, d.span.at, d.message)).collect();
        assert_eq!(
            said[..3],
            [
                "3:63 OrderPolicy: rule | unknown key `rule`",
                "4:3 Order: tablename | unknown key `tablename`",
                "6:40 Order: fields.total.minimum | unknown key `minimum`",
            ],
            "{said:#?}"
        );
        assert_eq!(diags[0].help.as_deref(), Some("did you mean `rules`?"));
        assert_eq!(diags[2].help.as_deref(), Some("did you mean `min`?"));
        // The checks still ran: a near type, and a model that is not there yet.
        let rest: Vec<String> = diags.iter().skip(3).map(|d| format!("{} | {}", d.message, d.help.clone().unwrap_or_default())).collect();
        assert!(rest.iter().any(|r| r.starts_with("unknown type `txt` | did you mean `text`?")), "{rest:#?}");
        assert!(rest.iter().any(|r| r.starts_with("unknown model `Shipper` | there is no model `Shipper` yet: `highlevel add model Shipper")), "{rest:#?}");
    }

    #[test]
    fn json_that_cannot_be_read_says_what_was_found() {
        let said = |text: &str| {
            let mut files = Files::new();
            files.insert("a.json".into(), text.into());
            let d = load(&files).1.remove(0);
            format!("{}:{} {} | {}", d.span.line, d.span.col, d.message, d.help.unwrap_or_default())
        };
        assert_eq!(
            said("{\n  \"kind\": \"model\",,\n  \"name\": \"A\"\n}"),
            "2:19 this is not valid JSON: a second comma, where a key was expected | remove one of the two commas"
        );
        assert_eq!(
            said("[\n  {\"kind\": \"glossary\"},,\n  {\"kind\": \"glossary\"}\n]"),
            "2:24 this is not valid JSON: a comma where a value was expected | a comma is doubled, or a value is missing before it"
        );
        assert_eq!(
            said("{\n  \"kind\": \"model\",\n}"),
            "3:1 this is not valid JSON: a comma before `}`, where nothing follows it | JSON allows no comma after the last item; remove it"
        );
        assert_eq!(
            said("{\n  \"kind\": \"model\"\n  \"name\": \"A\"\n}"),
            "3:3 this is not valid JSON: expected `,` or `}`, but found `\"` | a comma is probably missing at the end of the item before it"
        );
        assert_eq!(
            said("{\n  kind: \"model\"\n}"),
            "2:3 this is not valid JSON: the key `kind` is not in double quotes | write every key in double quotes: `\"name\": …`"
        );
        assert_eq!(said("{\"kind\": 'model'}"), "1:10 this is not valid JSON: a text in single quotes | JSON writes texts in double quotes: `\"paid\"`");
        assert!(said("").contains("the file is empty"));
    }
}
