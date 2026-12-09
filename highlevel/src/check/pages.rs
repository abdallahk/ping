//! Pages: every block is a component of the catalog, every prop is one it
//! takes and holds what it should, and every field, model, endpoint and
//! condition it names is there.

use super::steps::Body;
use super::{is_lower_name, is_upper_name, suggest, Ck};
use crate::app::ParamInfo;
use crate::diag::{Diagnostic, Span};
use crate::pages::{component, Component, CATALOG, CHARTS, COLUMN_KEYS, FORMATS, PAGE_RANGES, RANGES, SHOWN_AS, SUMMARIES, TONES, VIEWS, WIDGETS};
use crate::source::{Entry, PageDecl};
use serde_json::{json, Value};
use std::collections::HashSet;

/// Paths the kit and Laravel serve themselves.
pub(super) const TAKEN: [&str; 16] = [
    "dashboard", "settings", "login", "logout", "register", "forgot-password", "reset-password", "email", "user",
    "two-factor-challenge", "confirm-password", "verify-email", "up", "storage", "api", "build",
];

const NUMBERS: [&str; 3] = ["integer", "decimal", "money"];

/// Where a page's blocks are: what they may read and name.
struct Place<'p> {
    file: &'p str,
    page: String,
    view: &'p str,
    /// The model of a model's page.
    model: Option<String>,
    /// Anyone may open it, signed in or not.
    public: bool,
    ids: HashSet<String>,
}

impl Place<'_> {
    fn at(&self, path: &str) -> String {
        format!("{}: {path}", self.page)
    }
}

fn what_is(v: &Value) -> &'static str {
    match v {
        Value::String(_) => "a text",
        Value::Number(_) => "a number",
        Value::Bool(_) => "yes or no",
        Value::Array(_) => "a list",
        Value::Object(_) => "an object",
        Value::Null => "null",
    }
}

/// The names `{field}` reads in a template.
fn placeholders(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) => {
                out.push(after[..close].to_string());
                rest = &after[close + 1..];
            }
            None => break,
        }
    }
    out
}

impl<'a> Ck<'a> {
    fn ui_api(&self) -> Option<&'a str> {
        let ui = self.src.ui.as_ref()?;
        ui.api.as_deref().or_else(|| self.src.app.as_ref().and_then(|a| a.apis.first().map(|api| api.version.as_str())))
    }

    fn page_controller(&self, model: &str) -> Option<&'a crate::app::ControllerInfo> {
        let api = self.ui_api()?;
        self.src.controllers.iter().map(|c| &c.decl).find(|c| c.api == api && c.entity == model)
    }

    /// The kind of a field, built-in fields too; a path reaches through relations.
    fn kind_of(&self, model: &str, path: &str) -> Option<(String, Vec<String>)> {
        let (head, rest) = match path.split_once('.') {
            Some((h, r)) => (h, Some(r)),
            None => (path, None),
        };
        let builtin = |name: &str| -> Option<(String, Vec<String>)> {
            let users = [("name", "text"), ("email", "email")];
            crate::pages::BUILT_IN
                .iter()
                .chain(if model == "User" { users.iter() } else { [].iter() })
                .find(|(n, _)| *n == name)
                .map(|(_, k)| (k.to_string(), Vec::new()))
        };
        let (kind, values, target) = match self.src.model(model).and_then(|m| m.field(head)) {
            Some(f) => (f.kind.clone(), f.values.clone(), f.model.clone()),
            None => {
                let (k, v) = builtin(head)?;
                (k, v, None)
            }
        };
        match rest {
            None => Some((kind, values)),
            Some(rest) if kind == "belongs_to" => self.kind_of(target.as_deref()?, rest),
            Some(_) => None,
        }
    }

    fn field_names(&self, model: &str) -> Vec<&'a str> {
        let mut names: Vec<&str> = self.src.model(model).map(|m| m.fields.iter().map(|f| f.name.as_str()).collect()).unwrap_or_default();
        names.extend(crate::pages::BUILT_IN.iter().map(|(n, _)| *n));
        names
    }

    pub(super) fn pages(&mut self) {
        let mut names = HashSet::new();
        let mut paths: Vec<(String, String)> = Vec::new();
        let mut overrides = HashSet::new();
        let prefix = self.src.ui.as_ref().and_then(|u| u.prefix.as_deref()).map(|p| p.trim_matches('/')).unwrap_or_default().to_string();
        // The paths of the models' own pages.
        let resource_paths: Vec<String> = match self.ui_api() {
            Some(api) => self.src.controllers.iter().filter(|c| c.api == api).map(|c| crate::names::url_segment(&c.entity)).collect(),
            None => Vec::new(),
        };
        for page in &self.src.pages {
            self.page(page, &mut names, &mut overrides, &mut paths, &prefix, &resource_paths);
        }
    }

    fn page(
        &mut self,
        page: &'a Entry<PageDecl>,
        names: &mut HashSet<String>,
        overrides: &mut HashSet<String>,
        paths: &mut Vec<(String, String)>,
        prefix: &str,
        resource_paths: &[String],
    ) {
        let file = page.file.as_str();
        let d = &page.decl;
        let label = d.name.clone().or_else(|| d.resource.as_ref().map(|r| format!("{r}.{}", d.view.as_deref().unwrap_or("?")))).unwrap_or_else(|| "page".into());
        if self.src.ui.is_none() {
            self.err_help("page", file, label.clone(), "pages are drawn on the starter kit, and the app has no pages yet", "turn them on with `highlevel add ui`");
        }
        let mut view = "custom";
        let mut model: Option<String> = None;
        let mut public = false;
        match (&d.name, &d.resource) {
            (Some(_), Some(_)) => {
                self.err_help("page", file, label.clone(), "a page has a name or a resource, not both", "a custom page has a name and a path; a model's page has `resource` and `view`");
                return;
            }
            (None, None) => {
                self.err_help("page", file, "", "a page needs a name, or a resource and a view", "`\"name\": \"Overview\"`, or `\"resource\": \"Order\", \"view\": \"list\"`");
                return;
            }
            (Some(name), None) => {
                if !is_upper_name(name) {
                    self.err("name", file, name.as_str(), "page names start with a capital letter and hold only letters and digits");
                }
                if !names.insert(name.clone()) {
                    self.err("name", file, name.as_str(), format!("page `{name}` is declared twice"));
                }
                if d.view.is_some() {
                    self.err_help("page", file, format!("{name}: view"), "only a model's page has a view", "add `\"resource\"` for a view of a model's pages");
                }
                self.domain(file, name, &d.domain);
                let path = d.path.clone().map(|p| p.trim_matches('/').to_string()).unwrap_or_else(|| crate::names::url_segment(name));
                let segment_ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
                if !path.split('/').all(segment_ok) {
                    self.err_help("page", file, format!("{name}: path"), format!("`{path}` cannot be a page's path"), "lowercase words with dashes, separated by `/`: `overview`");
                }
                let first = path.split('/').next().unwrap_or_default().to_string();
                if prefix.is_empty() && TAKEN.contains(&first.as_str()) {
                    let help = if d.path.is_none() { "give it a path of its own: `\"path\": \"overview\"`" } else { "choose another path, or serve the pages under a prefix" };
                    self.err_help("page", file, format!("{name}: path"), format!("`/{first}` is a path the starter kit serves already"), help);
                }
                if resource_paths.contains(&first) {
                    self.err_help("page", file, format!("{name}: path"), format!("`/{first}` is where a model's pages are"), "choose another path");
                }
                if let Some((other, _)) = paths.iter().find(|(_, p)| *p == path) {
                    self.err("page", file, format!("{name}: path"), format!("page `{other}` is at `/{path}` already"));
                }
                paths.push((name.clone(), path));
                for (i, who) in d.allow.iter().enumerate() {
                    match crate::check::parse_who(who) {
                        Err(e) => self.err_help("page", file, format!("{name}: allow.{i}"), e, "public, authenticated, role:<name>"),
                        Ok(crate::app::Allow::Public) => {
                            public = true;
                            if d.allow.len() > 1 {
                                self.err_help("page", file, format!("{name}: allow.{i}"), "`public` lets everyone in, so the rules beside it let in nobody new", "`\"allow\": [\"public\"]`, or leave `public` out");
                            }
                        }
                        Ok(crate::app::Allow::Owner { .. }) => {
                            self.err_help("page", file, format!("{name}: allow.{i}"), "a custom page has no record to be the owner of", "name a role: `role:admin`")
                        }
                        Ok(_) => {}
                    }
                }
            }
            (None, Some(resource)) => {
                let Some(v) = d.view.as_deref() else {
                    self.err_help("page", file, label.clone(), format!("which of {resource}'s pages is this?"), "add `\"view\"`: list, create or record");
                    return;
                };
                if !VIEWS.contains(&v) {
                    self.unknown("page", file, format!("{label}: view"), "view", v, VIEWS.to_vec());
                    return;
                }
                if self.src.model(resource).is_none() {
                    self.unknown("page", file, format!("{label}: resource"), "model", resource, self.model_names());
                    return;
                }
                let Some(c) = self.page_controller(resource) else {
                    self.err_help("page", file, format!("{label}: resource"), format!("{resource} has no pages: the pages' API has no controller for it"), "add one with `highlevel add controller`");
                    return;
                };
                let ops: Vec<&str> = c.operations.iter().map(String::as_str).collect();
                let has_view = match v {
                    "list" => ops.contains(&"list"),
                    "create" => ops.contains(&"create"),
                    _ => ops.contains(&"show") || ops.contains(&"update"),
                };
                if !has_view {
                    self.err_help("page", file, format!("{label}: view"), format!("{resource} has no {v} page: its controller does not {}", match v { "list" => "list", "create" => "create", _ => "show or update" }), "add the operation to its controller");
                }
                if !overrides.insert(label.clone()) {
                    self.err("page", file, label.clone(), format!("`{label}` is written out twice"));
                }
                for (key, set) in [("path", d.path.is_some()), ("allow", !d.allow.is_empty()), ("domain", d.domain.is_some())] {
                    if set {
                        let why = match key {
                            "path" => "a model's pages are where its controller puts them",
                            "allow" => "a model's pages follow its policy",
                            _ => "a model's pages are in its domain",
                        };
                        self.err_help("page", file, format!("{label}: {key}"), why, format!("leave `{key}` out"));
                    }
                }
                if d.icon.is_some() && v != "list" {
                    self.err("page", file, format!("{label}: icon"), "only a model's table has a place in the sidebar, and an icon");
                }
                view = v;
                model = Some(resource.clone());
            }
        }
        if let Some(icon) = &d.icon {
            if let Some((what, help)) = crate::icons::Names::of(self.src).problem(icon) {
                self.err_help("page", file, format!("{label}: icon"), what, help);
            }
        }
        if let Some(ranges) = &d.ranges {
            if ranges.is_empty() {
                self.err_help("page", file, format!("{label}: ranges"), "a date control offers at least one range", "`[\"today\", \"mtd\", \"ytd\"]`, or leave `ranges` out for the usual five");
            }
            for (i, r) in ranges.iter().enumerate() {
                if !RANGES.contains(&r.as_str()) {
                    self.unknown("page", file, format!("{label}: ranges.{i}"), "range", r, RANGES.to_vec());
                } else if ranges[..i].contains(r) {
                    self.err("page", file, format!("{label}: ranges.{i}"), format!("`{r}` is offered twice"));
                }
            }
        }
        if let Some(range) = &d.range {
            if !RANGES.contains(&range.as_str()) {
                self.unknown("page", file, format!("{label}: range"), "range", range, RANGES.to_vec());
            } else if let Some(ranges) = d.ranges.as_ref().filter(|r| !r.is_empty() && !r.contains(range)) {
                self.err_help("page", file, format!("{label}: range"), format!("the page starts at `{range}`, which its control does not offer"), format!("start at one of {}", ranges.join(", ")));
            } else if d.ranges.is_none() && !PAGE_RANGES.contains(&range.as_str()) {
                self.err_help("page", file, format!("{label}: range"), format!("the page starts at `{range}`, which its control does not offer"), format!("offer it: `\"ranges\": [\"{range}\", …]`, or start at one of {}", PAGE_RANGES.join(", ")));
            }
        }
        if d.blocks.is_empty() && d.resource.is_some() && d.title.is_none() {
            self.err_help("page", file, label.clone(), "this page entry changes nothing", "write its blocks, or a title");
        }
        if d.blocks.is_empty() && d.name.is_some() {
            self.err_help("page", file, label.clone(), format!("page `{label}` is empty"), "add a block: `{\"type\": \"header\"}`");
        }
        let mut place = Place { file, page: label, view, model, public, ids: HashSet::new() };
        for (i, b) in d.blocks.iter().enumerate() {
            self.block(&mut place, b, &format!("blocks.{i}"));
        }
    }

    fn block(&mut self, place: &mut Place, b: &Value, path: &str) {
        let file = place.file;
        let Some(map) = b.as_object() else {
            self.err_help("page", file, place.at(path), format!("a block is an object, not {}", what_is(b)), "`{\"type\": \"text\", \"body\": \"…\"}`");
            return;
        };
        let Some(kind) = map.get("type").and_then(Value::as_str) else {
            let names: Vec<&str> = CATALOG.iter().map(|c| c.name).collect();
            self.err_help("page", file, place.at(path), "a block says which component it is with `type`", format!("components: {}", names.join(", ")));
            return;
        };
        let Some(c) = component(kind) else {
            self.unknown("page", file, place.at(&format!("{path}.type")), "component", kind, CATALOG.iter().map(|c| c.name).collect());
            return;
        };
        // Name the block by its id from here on, which stays put when blocks move.
        let id = map.get("id").and_then(Value::as_str).map(str::to_string);
        let at = match &id {
            Some(id) => format!("blocks.{id}"),
            None => path.to_string(),
        };
        if let Some(id) = &id {
            if !is_lower_name(id) {
                self.err_help("page", file, place.at(&at), format!("`{id}` cannot be a block's id"), "lowercase words with underscores: `revenue`");
            } else if !place.ids.insert(id.clone()) {
                self.err("page", file, place.at(&at), format!("two blocks of the page have the id `{id}`"));
            }
        } else if c.server {
            // The block's endpoint is named by its id, so one that is given stays the same when blocks move.
            let made = kind.to_string();
            place.ids.insert(made);
        }
        if !c.views.is_empty() && !c.views.contains(&place.view) {
            self.err_help("page", file, place.at(&at), format!("`{kind}` shows the record of a record's page, and this page has none"), "put it on a model's record page: `\"resource\": \"Order\", \"view\": \"record\"`");
        }
        if place.public {
            self.shows_only(place, kind, map, &at);
        }
        for (key, value) in map {
            if key == "type" || key == "id" {
                continue;
            }
            if key == "span" {
                if !value.as_i64().is_some_and(|n| (1..=4).contains(&n)) {
                    self.err_help("page", file, place.at(&format!("{at}.span")), "`span` is how many of a grid's columns the block takes: 1 to 4", "`\"span\": 2`");
                }
                continue;
            }
            match c.props.iter().find(|p| p.name == key) {
                None => {
                    let diag = Diagnostic::new("page", &Span::new(file, place.at(&format!("{at}.{key}"))), format!("a {} has no prop `{key}`", noun(kind)));
                    let names: Vec<&str> = c.props.iter().map(|p| p.name).collect();
                    self.d.push(match suggest(key, names.iter().copied()) {
                        Some(hint) => diag.help(hint),
                        None if names.is_empty() => diag.help(format!("a {kind} takes no props")),
                        None => diag.help(format!("{kind} props: {}", names.join(", "))),
                    });
                }
                Some(prop) => self.prop(place, c, map, &at, prop, value),
            }
        }
        for prop in c.props.iter().filter(|p| p.required) {
            if !map.contains_key(prop.name) {
                self.err_help("page", file, place.at(&at), format!("a {} needs `{}`", noun(kind), prop.name), format!("`{}`: {}", prop.name, prop.about));
            }
        }
        // A block that reads records needs a model.
        if c.props.iter().any(|p| p.name == "model") && !map.contains_key("model") && place.model.is_none() {
            self.err_help("page", file, place.at(&at), format!("a {kind} needs `model`: this page is not a model's"), "`\"model\": \"Order\"`");
        }
        self.semantics(place, kind, map, &at);
    }

    /// A page open to anyone only shows: nothing on it changes a record, and
    /// nothing on it reads who is signed in, since nobody need be.
    fn shows_only(&mut self, place: &Place, kind: &str, map: &serde_json::Map<String, Value>, at: &str) {
        let file = place.file;
        let signed_in = "put it on a page for signed-in users";
        let refuse = |ck: &mut Self, at: String, what: String, help: &str| {
            ck.err_help("page", file, place.at(&at), format!("a page open to anyone only shows: {what}"), help.to_string());
        };
        match kind {
            "form" | "action" => refuse(self, at.to_string(), format!("{} `{kind}` is for someone signed in", if kind == "action" { "an" } else { "a" }), signed_in),
            "header" => {
                for (i, item) in map.get("buttons").and_then(Value::as_array).into_iter().flatten().enumerate() {
                    if let Some(text) = item.as_str() {
                        refuse(self, format!("{at}.buttons.{i}"), format!("`{text}` is for someone signed in"), "a link goes anywhere: `{\"label\": \"Sign in\", \"to\": \"/login\"}`");
                    }
                }
            }
            "table" => {
                for key in ["actions", "bulk"] {
                    if map.get(key).is_some_and(|v| v != &json!(false) && v != &json!([])) {
                        refuse(self, format!("{at}.{key}"), "its rows are not acted on".into(), &format!("leave `{key}` out"));
                    }
                }
                if map.get("import") == Some(&json!(true)) {
                    refuse(self, format!("{at}.import"), "records are not made from a file here".into(), "leave `import` out");
                }
                for (i, col) in map.get("columns").and_then(Value::as_array).into_iter().flatten().enumerate() {
                    if col.get("editable") == Some(&json!(true)) {
                        refuse(self, format!("{at}.columns.{i}.editable"), "a cell is not changed here".into(), "leave `editable` out");
                    }
                }
                self.filters_a_visitor_can_use(place, map, at);
            }
            "kanban" if map.get("movable") == Some(&json!(true)) => refuse(self, format!("{at}.movable"), "its cards are not moved".into(), "leave `movable` out"),
            _ => {}
        }
        // The blocks inside it are looked at on their own.
        let own: serde_json::Map<String, Value> = map.iter().filter(|(k, _)| *k != "blocks" && *k != "tabs").map(|(k, v)| (k.clone(), v.clone())).collect();
        if Value::Object(own).to_string().contains("auth.user(") {
            self.err_help(
                "page",
                file,
                place.at(at),
                "`auth.user()` is the user signed in, and a page open to anyone has visitors who are not",
                "leave the condition out, or let only signed-in users open the page",
            );
        }
    }

    /// A filter by a relation chooses from the related records. Where a
    /// visitor sees the table, they must be let to list those too, or the
    /// filter is one that only works for someone signed in.
    fn filters_a_visitor_can_use(&mut self, place: &Place, map: &serde_json::Map<String, Value>, at: &str) {
        let anyone_lists = |ck: &Self, model: &str| {
            ck.src.policies.iter().find(|p| p.model == model).and_then(|p| p.rules.get("list")).is_some_and(|who| who.iter().any(|w| w == "public"))
        };
        let Some(model) = Self::block_model(place, map) else { return };
        if !anyone_lists(self, &model) {
            return;
        }
        for (i, name) in map.get("filters").and_then(Value::as_array).into_iter().flatten().enumerate() {
            let Some(name) = name.as_str() else { continue };
            let target = self.src.model(&model).and_then(|m| m.field(name)).filter(|f| f.kind == "belongs_to").and_then(|f| f.model.clone());
            let Some(target) = target.filter(|t| !anyone_lists(self, t)) else { continue };
            self.err_help(
                "page",
                place.file,
                place.at(&format!("{at}.filters.{i}")),
                format!("`{name}` chooses from the {target} records, and a visitor may not list them"),
                format!("let anyone list them (`\"list\": [\"public\"]` in {target}'s policy), or leave the filter out"),
            );
        }
    }

    /// The model a block reads.
    fn block_model(place: &Place, map: &serde_json::Map<String, Value>) -> Option<String> {
        map.get("model").and_then(Value::as_str).map(str::to_string).or_else(|| place.model.clone())
    }

    fn prop(&mut self, place: &mut Place, c: &Component, map: &serde_json::Map<String, Value>, at: &str, prop: &crate::pages::Prop, value: &Value) {
        let file = place.file;
        let here = place.at(&format!("{at}.{}", prop.name));
        let model = Self::block_model(place, map);
        let wrong = |want: &str| format!("`{}` takes {want}, not {}", prop.name, what_is(value));
        match prop.ty {
            "text" => {
                if !value.is_string() {
                    self.err("page", file, here, wrong("a text"));
                }
            }
            "template" => match value.as_str() {
                None => self.err("page", file, here, wrong("a text")),
                Some(text) => {
                    for name in placeholders(text) {
                        match place.view {
                            "record" => {
                                let m = place.model.clone().unwrap_or_default();
                                if self.kind_of(&m, &name).is_none() {
                                    self.unknown("page", file, here.clone(), &format!("field of {m}"), &name, self.field_names(&m));
                                }
                            }
                            _ => self.err_help("page", file, here.clone(), format!("`{{{name}}}` reads a record, and only a record's page has one"), "write the text out, or put the block on a record's page"),
                        }
                    }
                }
            },
            "number" => {
                if !value.is_number() {
                    self.err("page", file, here, wrong("a number"));
                } else if let (Some(n), true) = (value.as_i64(), prop.name != "target") {
                    let (lo, hi) = match prop.name {
                        "columns" => (1, 4),
                        "per_page" => (5, 100),
                        "limit" if c.name == "kanban" => (1, 100),
                        _ => (1, 50),
                    };
                    if n < lo || n > hi {
                        self.err("page", file, here, format!("`{}` is {lo} to {hi}", prop.name));
                    }
                }
            }
            "boolean" => {
                if !value.is_boolean() {
                    self.err("page", file, here, wrong("true or false"));
                }
            }
            "icon" => match value.as_str() {
                None => self.err("page", file, here, wrong("an icon's name")),
                Some(name) => {
                    if let Some((what, help)) = crate::icons::Names::of(self.src).problem(name) {
                        self.err_help("page", file, here, what, help);
                    }
                }
            },
            "choice" => match value.as_str() {
                Some(v) if prop.values.contains(&v) => {}
                Some(v) => self.unknown("page", file, here, prop.name, v, prop.values.to_vec()),
                None => self.err("page", file, here, wrong(&format!("one of {}", prop.values.join(", ")))),
            },
            "model" => match value.as_str() {
                None => self.err("page", file, here, wrong("a model's name")),
                Some(m) if self.src.model(m).is_none() => {
                    let names: Vec<&str> = self.src.models.iter().map(|m| m.name.as_str()).collect();
                    self.unknown("page", file, here, "model", m, names);
                }
                Some(m) => {
                    if c.server {
                        let listed = self.src.policy_of(m).is_some_and(|p| p.rules.contains_key("list"));
                        if !listed {
                            self.err_help("page", file, here, format!("no one may list {m}'s records, so the {} would be empty for everyone", c.name), format!("give {m}'s policy a `list` rule"));
                        }
                    }
                }
            },
            "field" => {
                let Some(m) = model else { return };
                match value.as_str() {
                    None => self.err("page", file, here, wrong("a field's name")),
                    Some(f) => self.field_ref(file, &here, &m, f, prop.kinds),
                }
            }
            "fields" => {
                let Some(m) = model.or_else(|| place.model.clone()) else { return };
                match value.as_array() {
                    None => self.err("page", file, here, wrong("a list of field names")),
                    Some(items) => {
                        for (i, item) in items.iter().enumerate() {
                            match item.as_str() {
                                None => self.err("page", file, format!("{here}.{i}"), "a field's name is a text"),
                                Some(f) => self.field_ref(file, &format!("{here}.{i}"), &m, f, prop.kinds),
                            }
                        }
                    }
                }
            }
            "sort" => {
                let Some(m) = model else { return };
                let items: Vec<&Value> = match value {
                    Value::Array(items) => items.iter().collect(),
                    one => vec![one],
                };
                for item in items {
                    match item.as_str() {
                        Some(s) if !s.trim_start_matches('-').is_empty() => {
                            let f = s.trim_start_matches('-');
                            if self.kind_of(&m, f).is_none() || f.contains('.') {
                                self.unknown("page", file, here.clone(), &format!("field of {m}"), f, self.field_names(&m));
                            }
                        }
                        _ => self.err_help("page", file, here.clone(), "`sort` takes field names", "`\"-created_at\"`: a minus sign sorts downwards"),
                    }
                }
            }
            "measure" => {
                let Some(m) = model else { return };
                match value.as_str() {
                    Some("count") => {}
                    Some(text) => match text.split_once(':') {
                        Some((op, f)) if ["sum", "avg", "min", "max"].contains(&op) => match self.kind_of(&m, f) {
                            Some((k, _)) if NUMBERS.contains(&k.as_str()) => {}
                            Some((k, _)) => self.err("page", file, here, format!("`{f}` is {k}; only a number field is summed or averaged")),
                            None => self.unknown("page", file, here, &format!("field of {m}"), f, self.field_names(&m)),
                        },
                        _ => self.err_help("page", file, here, format!("`{text}` is not a measure"), "count, or sum, avg, min or max of a number field: `sum:total`"),
                    },
                    None => self.err("page", file, here, wrong("a text")),
                }
            }
            "component" => match value.as_str() {
                Some(name) if is_component_name(name) && taken_name(name) => self.err_help(
                    "page",
                    file,
                    here,
                    format!("`{name}` is a name the page's own imports go by"),
                    "pages end in Page and controllers in Controller; call it what it draws: `RevenueMap`",
                ),
                Some(name) if is_component_name(name) => {}
                Some(name) => self.err_help("page", file, here, format!("`{name}` cannot name a component"), "a name in PascalCase, which is also its file's: `RevenueMap`"),
                None => self.err("page", file, here, wrong("a component's name")),
            },
            "props" => {
                if !value.is_object() {
                    self.err_help("page", file, here, wrong("an object"), "`{\"region\": \"emea\"}`");
                } else if let Some(key) = value.as_object().and_then(|m| m.keys().find(|k| *k == "key" || *k == "ref")) {
                    self.err_help("page", file, format!("{here}.{key}"), format!("React keeps `{key}` for itself, so a component is never given it"), "call it something else");
                }
            }
            "where" => {
                let Some(m) = model else { return };
                self.block_where(place, &here, &m, map, value);
            }
            "columns" => {
                let Some(m) = model else { return };
                match value.as_array() {
                    None => self.err_help("page", file, here, wrong("a list of columns"), "`[\"number\", {\"field\": \"total\", \"summary\": \"sum\"}]`"),
                    Some(items) => {
                        for (i, item) in items.iter().enumerate() {
                            let at = format!("{here}.{i}");
                            match item {
                                Value::String(f) => self.field_ref(file, &at, &m, f, &[]),
                                Value::Object(col) => self.column_object(place, &at, &m, col),
                                other => self.err_help("page", file, at, format!("a column is a field's name or an object, not {}", what_is(other)), "`\"total\"`, or `{\"field\": \"total\", \"as\": \"money\"}`"),
                            }
                        }
                    }
                }
            }
            "views" => {
                let Some(m) = model else { return };
                match value.as_array() {
                    None => self.err_help("page", file, here, wrong("a list of tabs"), "`[{\"label\": \"Paid\", \"where\": {\"status\": \"paid\"}}]`"),
                    Some(items) => {
                        let mut labels = HashSet::new();
                        for (i, item) in items.iter().enumerate() {
                            let at = format!("{here}.{i}");
                            let Some(view) = item.as_object() else {
                                self.err_help("page", file, at, "a view is an object", "`{\"label\": \"Paid\", \"where\": {\"status\": \"paid\"}}`");
                                continue;
                            };
                            for key in view.keys().filter(|k| *k != "label" && *k != "where") {
                                self.err("page", file, format!("{at}.{key}"), format!("a view has a label and a `where`, not `{key}`"));
                            }
                            match view.get("label").and_then(Value::as_str) {
                                None => self.err("page", file, at.clone(), "a view needs a `label`"),
                                Some(label) if label.eq_ignore_ascii_case("all") => self.err_help("page", file, format!("{at}.label"), "the table has a tab for all of its rows already", "name it for what it shows: `Paid`"),
                                Some(label) if !labels.insert(label.to_lowercase()) => self.err("page", file, format!("{at}.label"), format!("two views are called `{label}`")),
                                Some(_) => {}
                            }
                            match view.get("where") {
                                None => self.err_help("page", file, at, "a view needs a `where`: the rows it shows", "`{\"status\": \"paid\"}`"),
                                Some(w) => self.block_where(place, &format!("{at}.where"), &m, map, w),
                            }
                        }
                    }
                }
            }
            "search" => {
                let Some(m) = model else { return };
                match value {
                    Value::Bool(_) => {}
                    Value::Array(items) => {
                        for (i, item) in items.iter().enumerate() {
                            let at = format!("{here}.{i}");
                            match item.as_str() {
                                None => self.err("page", file, at, "a field's name is a text"),
                                Some(f) if f.matches('.').count() > 1 => self.err_help("page", file, at, format!("`{f}` reaches through more than one relation"), "a search reaches one relation deep: `customer.name`"),
                                Some(f) => self.field_ref(file, &at, &m, f, &["text", "longtext", "richtext", "email", "enum"]),
                            }
                        }
                    }
                    other => self.err_help("page", file, here, format!("`search` takes true, false or a list of fields, not {}", what_is(other)), "`[\"number\", \"customer.name\"]`"),
                }
            }
            "actions" => {
                let Some(m) = model else { return };
                match value {
                    Value::Bool(false) => {}
                    Value::Array(items) => {
                        let c = self.page_controller(&m);
                        let mut known: Vec<String> = c.map(|c| c.endpoints.iter().filter(|e| e.on == "record").map(|e| e.name.clone()).collect()).unwrap_or_default();
                        let deletes = c.is_some_and(|c| c.operations.iter().any(|o| o == "delete"));
                        if deletes {
                            known.push("delete".into());
                        }
                        for (i, item) in items.iter().enumerate() {
                            let at = format!("{here}.{i}");
                            match item.as_str() {
                                None => self.err("page", file, at, "an action is named by a text"),
                                Some("delete") if !deletes => self.err("page", file, at, format!("{m}'s controller does not delete")),
                                Some(name) if !known.iter().any(|k| k == name) => {
                                    let collection = c.is_some_and(|c| c.endpoints.iter().any(|e| e.name == name));
                                    if collection {
                                        self.err_help("page", file, at, format!("`{name}` is run on all of {m}, not on a row"), "put it in a header's buttons");
                                    } else {
                                        self.unknown("page", file, at, &format!("action of {m}'s rows"), name, known.iter().map(String::as_str).collect());
                                    }
                                }
                                Some(_) => {}
                            }
                        }
                    }
                    other => self.err_help("page", file, here, format!("`{}` takes a list of actions or false, not {}", prop.name, what_is(other)), "`[\"pay\", \"delete\"]`"),
                }
            }
            "ranges" => match value.as_array() {
                Some(items) if !items.is_empty() => {
                    for (i, item) in items.iter().enumerate() {
                        match item.as_str() {
                            Some(r) if RANGES.contains(&r) => {
                                if items[..i].contains(item) {
                                    self.err("page", file, format!("{here}.{i}"), format!("`{r}` is offered twice"));
                                }
                            }
                            Some(r) => self.unknown("page", file, format!("{here}.{i}"), "range", r, RANGES.to_vec()),
                            None => self.err("page", file, format!("{here}.{i}"), wrong(&format!("one of {}", RANGES.join(", ")))),
                        }
                    }
                }
                Some(_) => self.err_help("page", file, here, "a menu of ranges offers at least one", "`[\"7d\", \"30d\", \"90d\"]`, or leave `ranges` out"),
                None => self.err_help("page", file, here, wrong("a list of ranges"), "`[\"7d\", \"30d\", \"90d\"]`"),
            },
            "numbers" => match value.as_array() {
                Some(items) if !items.is_empty() => {
                    for (i, item) in items.iter().enumerate() {
                        if !item.as_i64().is_some_and(|n| (5..=100).contains(&n)) {
                            self.err("page", file, format!("{here}.{i}"), "a page size is a whole number from 5 to 100");
                        }
                    }
                }
                _ => self.err_help("page", file, here, wrong("a list of numbers"), "`[10, 25, 50]`"),
            },
            "blocks" => match value.as_array() {
                None => self.err("page", file, here, wrong("a list of blocks")),
                Some(items) => {
                    for (i, inner) in items.iter().enumerate() {
                        self.block(place, inner, &format!("{at}.blocks.{i}"));
                    }
                }
            },
            "tabs" => match value.as_array() {
                Some(tabs) if !tabs.is_empty() => {
                    for (t, tab) in tabs.iter().enumerate() {
                        let Some(tab_map) = tab.as_object() else {
                            self.err_help("page", file, format!("{here}.{t}"), "a tab is an object", "`{\"label\": \"Open\", \"blocks\": […]}`");
                            continue;
                        };
                        if !tab_map.get("label").is_some_and(Value::is_string) {
                            self.err("page", file, format!("{here}.{t}"), "a tab needs a `label`");
                        }
                        for key in tab_map.keys().filter(|k| *k != "label" && *k != "blocks") {
                            self.err("page", file, format!("{here}.{t}.{key}"), format!("a tab has a label and blocks, not `{key}`"));
                        }
                        for (i, inner) in tab_map.get("blocks").and_then(Value::as_array).into_iter().flatten().enumerate() {
                            self.block(place, inner, &format!("{at}.tabs.{t}.blocks.{i}"));
                        }
                    }
                }
                _ => self.err_help("page", file, here, "`tabs` is a list of tabs", "`[{\"label\": \"Open\", \"blocks\": […]}]`"),
            },
            "buttons" => match value.as_array() {
                None => self.err("page", file, here, wrong("a list")),
                Some(items) => {
                    for (i, item) in items.iter().enumerate() {
                        self.button_ref(place, &format!("{here}.{i}"), item);
                    }
                }
            },
            "endpoint" => match value.as_str() {
                None => self.err("page", file, here, wrong("an endpoint's name")),
                Some(text) => self.endpoint_ref(place, &here, text),
            },
            "widgets" => match value.as_object() {
                None => self.err_help("page", file, here, wrong("an object of field and widget"), "`{\"status\": \"radio\"}`"),
                Some(widgets) => {
                    let Some(m) = model else { return };
                    for (field, widget) in widgets {
                        let at = format!("{here}.{field}");
                        let Some(w) = widget.as_str() else {
                            self.err("page", file, at, "a widget is named by a text");
                            continue;
                        };
                        let Some((_, kinds)) = WIDGETS.iter().find(|(name, _)| *name == w) else {
                            self.unknown("page", file, at, "widget", w, WIDGETS.iter().map(|(n, _)| *n).collect());
                            continue;
                        };
                        let kind = if c.name == "action" { self.param_kind(place, map, field) } else { self.kind_of(&m, field).map(|(k, _)| k) };
                        match kind {
                            None => self.err("page", file, at, format!("there is no field `{field}` to draw")),
                            Some(k) if !kinds.contains(&k.as_str()) => self.err_help("page", file, at, format!("`{field}` is {k}, which a {w} cannot ask for"), format!("a {w} asks for {}", kinds.join(", "))),
                            Some(_) => {}
                        }
                    }
                }
            },
            _ => {}
        }
    }

    /// A table's column, written as an object: a field and how it is shown.
    fn column_object(&mut self, place: &Place, here: &str, model: &str, col: &serde_json::Map<String, Value>) {
        let file = place.file;
        for key in col.keys().filter(|k| !COLUMN_KEYS.contains(&k.as_str())) {
            let diag = Diagnostic::new("page", &Span::new(file, format!("{here}.{key}")), format!("a column has no `{key}`"));
            self.d.push(match suggest(key, COLUMN_KEYS.iter().copied()) {
                Some(hint) => diag.help(hint),
                None => diag.help(format!("a column has {}", COLUMN_KEYS.join(", "))),
            });
        }
        let Some(field) = col.get("field").and_then(Value::as_str) else {
            self.err_help("page", file, here.to_string(), "a column needs a `field`", "`{\"field\": \"total\"}`");
            return;
        };
        self.field_ref(file, &format!("{here}.field"), model, field, &[]);
        let Some((kind, _)) = self.kind_of(model, field) else { return };
        // A relation is shown by its record's label, which is text.
        let shown = if kind == "belongs_to" { "text".to_string() } else { kind.clone() };
        let own = !field.contains('.') && kind != "belongs_to";
        for key in ["label"] {
            if col.get(key).is_some_and(|v| !v.is_string()) {
                self.err("page", file, format!("{here}.{key}"), format!("`{key}` is a text"));
            }
        }
        for key in ["wrap", "copyable", "hidden", "toggleable", "sortable", "editable"] {
            if col.get(key).is_some_and(|v| !v.is_boolean()) {
                self.err("page", file, format!("{here}.{key}"), format!("`{key}` is true or false"));
            }
        }
        if let Some(v) = col.get("as") {
            match v.as_str() {
                None => self.err("page", file, format!("{here}.as"), "`as` is a text"),
                Some(how) => match SHOWN_AS.iter().find(|(n, _)| *n == how) {
                    None => self.unknown("page", file, format!("{here}.as"), "way to show a value", how, SHOWN_AS.iter().map(|(n, _)| *n).collect()),
                    Some((_, kinds)) if !kinds.is_empty() && !kinds.contains(&shown.as_str()) => {
                        self.err_help("page", file, format!("{here}.as"), format!("`{field}` is {shown}, which a column cannot show as {how}"), format!("{how} shows {}", kinds.join(" or ")))
                    }
                    Some(_) => {}
                },
            }
        }
        if let Some(d) = col.get("description") {
            match d.as_str() {
                None => self.err("page", file, format!("{here}.description"), "`description` is a field's name"),
                Some(d) => self.field_ref(file, &format!("{here}.description"), model, d, &[]),
            }
        }
        if let Some(n) = col.get("limit") {
            if !n.as_i64().is_some_and(|n| (1..=500).contains(&n)) {
                self.err_help("page", file, format!("{here}.limit"), "`limit` is how many characters it shows: 1 to 500", "`\"limit\": 40`");
            }
        }
        if let Some(a) = col.get("align") {
            if !matches!(a.as_str(), Some("left" | "center" | "right")) {
                self.err("page", file, format!("{here}.align"), "`align` is left, center or right");
            }
        }
        if let Some(v) = col.get("summary") {
            match v.as_str() {
                Some(how) if !SUMMARIES.contains(&how) => self.unknown("page", file, format!("{here}.summary"), "summary", how, SUMMARIES.to_vec()),
                Some(_) if !own => self.err_help("page", file, format!("{here}.summary"), format!("`{field}` is not the table's own field, so it is not summed up"), "sum up a field of the model itself"),
                Some(how) if how != "count" && !NUMBERS.contains(&kind.as_str()) => {
                    self.err_help("page", file, format!("{here}.summary"), format!("`{field}` is {kind}, and only a number is summed or averaged"), "`count` counts the records that have one")
                }
                Some(_) => {}
                None => self.err("page", file, format!("{here}.summary"), format!("`summary` is one of {}", SUMMARIES.join(", "))),
            }
        }
        if col.get("sortable") == Some(&json!(true)) && crate::source::FIELD_TYPES.contains(&kind.as_str()) {
            self.err_help("page", file, format!("{here}.sortable"), format!("`{field}` is {kind}, which has no order to sort by"), "sort by a text, a number or a date");
        }
        if col.get("editable") == Some(&json!(true)) {
            if !own || !matches!(kind.as_str(), "enum" | "boolean") {
                self.err_help("page", file, format!("{here}.editable"), format!("`{field}` is {kind}; only a yes/no or an enum of the model's own is changed in its cell"), "change the rest on the record's page");
            } else {
                let takes = self.page_controller(model).and_then(|c| c.requests.get("update")).and_then(|r| self.src.requests.iter().find(|q| &q.name == r)).is_some_and(|r| r.fields.iter().any(|f| f == field));
                if !takes {
                    self.err_help("page", file, format!("{here}.editable"), format!("changing it sets `{field}`, and {model}'s update request does not take it"), format!("add `{field}` to the request, or leave `editable` out"));
                }
            }
        }
    }

    /// The kind of an input of an action block's endpoint.
    fn param_kind(&self, place: &Place, map: &serde_json::Map<String, Value>, name: &str) -> Option<String> {
        let text = map.get("endpoint")?.as_str()?;
        let (model, endpoint) = match text.split_once('.') {
            Some((m, e)) => (m.to_string(), e.to_string()),
            None => (place.model.clone()?, text.to_string()),
        };
        let e = self.page_controller(&model)?.endpoints.iter().find(|e| e.name == endpoint)?;
        let action = self.src.action(&e.action)?;
        let p = action.params.iter().find(|p| p.name == name)?;
        Some(if self.src.model(&p.kind).is_some() || p.kind == "User" { "belongs_to".into() } else { p.kind.clone() })
    }

    fn field_ref(&mut self, file: &str, here: &str, model: &str, field: &str, kinds: &[&str]) {
        match self.kind_of(model, field) {
            None => self.unknown("page", file, here.to_string(), &format!("field of {model}"), field, self.field_names(model)),
            Some((kind, _)) if kind == "has_many" => self.err("page", file, here.to_string(), format!("`{field}` is a to-many relation; show its records with a table on the record's page")),
            Some((kind, _)) if !kinds.is_empty() && !kinds.contains(&kind.as_str()) => {
                let prop = here.rsplit('.').find(|p| p.parse::<usize>().is_err()).unwrap_or("it");
                self.err_help("page", file, here.to_string(), format!("`{field}` is {kind}, and `{prop}` takes {}", kinds.join(" or ")), "choose another field")
            }
            Some(_) => {}
        }
    }

    fn endpoint_ref(&mut self, place: &Place, here: &str, text: &str) {
        let file = place.file;
        let (model, name) = match text.split_once('.') {
            Some((m, n)) => (m.to_string(), n.to_string()),
            None => match &place.model {
                Some(m) => (m.clone(), text.to_string()),
                None => {
                    self.err_help("page", file, here.to_string(), format!("whose endpoint is `{text}`?"), format!("name the model: `Order.{text}`"));
                    return;
                }
            },
        };
        let Some(c) = self.page_controller(&model) else {
            self.err("page", file, here.to_string(), format!("{model} has no controller in the pages' API"));
            return;
        };
        let Some(e) = c.endpoints.iter().find(|e| e.name == name) else {
            self.unknown("page", file, here.to_string(), &format!("endpoint of {model}"), &name, c.endpoints.iter().map(|e| e.name.as_str()).collect());
            return;
        };
        let own_record = place.view == "record" && place.model.as_deref() == Some(model.as_str());
        if e.on == "record" && !own_record {
            self.err_help("page", file, here.to_string(), format!("`{name}` is run on one {model}, and this page has no {model} to run it on"), "use it on the record's page of the model");
        }
    }

    fn button_ref(&mut self, place: &Place, here: &str, item: &Value) {
        let file = place.file;
        match item {
            Value::Object(link) => {
                for key in link.keys().filter(|k| *k != "label" && *k != "to") {
                    self.err("page", file, format!("{here}.{key}"), format!("a link has a label and where it goes (`to`), not `{key}`"));
                }
                if !link.get("label").is_some_and(Value::is_string) {
                    self.err("page", file, here.to_string(), "a link needs a `label`");
                }
                match link.get("to").and_then(Value::as_str) {
                    None => self.err_help("page", file, here.to_string(), "a link needs `to`", "a path, `/help`, or a page by name, `Overview`"),
                    Some(to) if to.starts_with('/') => {}
                    Some(to) => {
                        if !self.src.pages.iter().any(|p| p.name.as_deref() == Some(to)) {
                            let names: Vec<&str> = self.src.pages.iter().filter_map(|p| p.name.as_deref()).collect();
                            self.unknown("page", file, here.to_string(), "page", to, names);
                        }
                    }
                }
            }
            Value::String(text) if text == "delete" => {
                let ok = place.view == "record" && place.model.as_ref().and_then(|m| self.page_controller(m)).is_some_and(|c| c.operations.iter().any(|o| o == "delete"));
                if !ok {
                    self.err_help("page", file, here.to_string(), "`delete` deletes the record of a record's page", "only on the record's page of a model whose controller deletes");
                }
            }
            Value::String(text) if text == "create" || text.starts_with("create:") => {
                let model = match text.strip_prefix("create:") {
                    Some(m) => Some(m.to_string()),
                    None => place.model.clone(),
                };
                let Some(model) = model else {
                    self.err_help("page", file, here.to_string(), "a new what? this page is not a model's", "`create:Order`");
                    return;
                };
                let ok = self.page_controller(&model).is_some_and(|c| c.operations.iter().any(|o| o == "create"));
                if !ok {
                    self.err("page", file, here.to_string(), format!("{model} has no page for a new one: its controller does not create"));
                }
            }
            Value::String(text) => self.endpoint_ref(place, here, text),
            other => self.err("page", file, here.to_string(), format!("a button is `create`, `delete`, an endpoint's name or a link, not {}", what_is(other))),
        }
    }

    /// A block's `where`, checked as the `where` of a query step.
    fn block_where(&mut self, place: &Place, here: &str, model: &str, map: &serde_json::Map<String, Value>, value: &Value) {
        let mut step = json!({ "query": model, "where": value, "as": "rows" });
        if let Some(sort) = map.get("sort") {
            step["sort"] = sort.clone();
        }
        let params: Vec<ParamInfo> = match (place.view, &place.model) {
            ("record", Some(m)) => vec![ParamInfo { name: "record".into(), kind: m.clone(), optional: false, list: false }],
            _ => Vec::new(),
        };
        let name = format!("{} where", place.page);
        let before = self.d.len();
        self.body(&Body { file: place.file, name: &name, what: "page", returns: None }, &[step], &params);
        for diag in &mut self.d[before..] {
            // `Page where: steps.1` is the block's `where`.
            if diag.span.at.starts_with(&name) {
                diag.span.at = here.to_string();
            }
            if diag.message.contains("unknown reference `$") && place.view != "record" {
                diag.help = Some("a block's `where` reads `$record` on a record's page, and calls such as `auth.user()`".into());
            }
        }
    }

    fn semantics(&mut self, place: &Place, kind: &str, map: &serde_json::Map<String, Value>, at: &str) {
        let file = place.file;
        let here = place.at(at);
        let model = Self::block_model(place, map);
        let s = |key: &str| map.get(key).and_then(Value::as_str);
        match kind {
            "chart" => {
                let Some(m) = model.clone() else { return };
                let x_kind = s("x").and_then(|x| self.kind_of(&m, x)).map(|(k, _)| k);
                let by_date = x_kind.as_deref().is_some_and(|k| k == "date" || k == "datetime");
                if let Some(k) = &x_kind {
                    if !by_date && !["enum", "boolean", "belongs_to"].contains(&k.as_str()) {
                        self.err_help("page", file, format!("{here}.x"), format!("a chart is broken down by a date or a field of a few values, and `{}` is {k}", s("x").unwrap_or_default()), "a date, an enum, a yes/no or a relation");
                    }
                }
                if map.contains_key("series") && !by_date {
                    self.err("page", file, format!("{here}.series"), "a chart is split into series only when it is by date");
                }
                if s("kind") == Some("share") && by_date {
                    self.err_help("page", file, format!("{here}.kind"), "a share is one whole split into its parts, and dates are not parts", "break it down by an enum, a yes/no or a relation");
                }
                if s("range") == Some("page") || s("range").is_none() {
                    // Fine: by date it follows the page, and by a field it covers everything.
                }
                let _ = CHARTS;
            }
            "stat" => {
                let compare = map.get("compare").and_then(Value::as_bool).unwrap_or(false) || map.get("trend").and_then(Value::as_bool).unwrap_or(false);
                let start = s("range").or_else(|| map.get("ranges").and_then(|r| r.get(0)).and_then(Value::as_str));
                if compare && matches!(start, None | Some("all")) {
                    self.err_help("page", file, here.clone(), "a change or a trend is over a range, and this stat covers all dates", "give it a range: `\"range\": \"30d\"`, or `\"page\"`");
                }
            }
            _ => {}
        }
        // A block's own menu of ranges, which it starts on.
        if let Some(own) = map.get("ranges").and_then(Value::as_array) {
            match s("range") {
                Some("page") => self.err_help("page", file, format!("{here}.ranges"), "this block follows the page's range, so it has no menu of its own", "take out `ranges`, or give it a `range` of its own"),
                Some(r) if !own.iter().any(|o| o.as_str() == Some(r)) && RANGES.contains(&r) => {
                    let list: Vec<&str> = own.iter().filter_map(Value::as_str).collect();
                    self.err_help("page", file, format!("{here}.range"), format!("it starts at `{r}`, which its menu does not offer"), format!("start at one of {}", list.join(", ")));
                }
                _ => {}
            }
        }
        match kind {
            "form" => {
                let Some(m) = model else { return };
                let mode = s("mode").unwrap_or(if place.view == "record" && place.model.as_deref() == Some(m.as_str()) { "update" } else { "create" });
                if mode == "update" && !(place.view == "record" && place.model.as_deref() == Some(m.as_str())) {
                    self.err_help("page", file, here.clone(), format!("an update form changes the record of the page, and this page has no {m}"), format!("put it on {m}'s record page, or make it a `create` form"));
                    return;
                }
                let Some(c) = self.page_controller(&m) else {
                    self.err("page", file, here, format!("{m} has no controller in the pages' API, so a form has nowhere to go"));
                    return;
                };
                if !c.operations.iter().any(|o| o == mode) {
                    self.err("page", file, here, format!("{m}'s controller does not {mode}"));
                    return;
                }
                let takes: Vec<String> = c.requests.get(mode).and_then(|r| self.src.requests.iter().find(|q| q.api == c.api && &q.name == r)).map(|r| r.fields.clone()).unwrap_or_default();
                for (i, f) in map.get("fields").and_then(Value::as_array).into_iter().flatten().enumerate() {
                    if let Some(f) = f.as_str() {
                        if !takes.iter().any(|t| t == f) && self.kind_of(&m, f).is_some() {
                            self.err_help("page", file, format!("{here}.fields.{i}"), format!("{m}'s {mode} request does not take `{f}`"), format!("it takes {}", takes.join(", ")));
                        }
                    }
                }
            }
            "table" => {
                let Some(m) = model else { return };
                if map.get("import").and_then(Value::as_bool) == Some(true) && !self.page_controller(&m).is_some_and(|c| c.operations.iter().any(|o| o == "create")) {
                    self.err_help("page", file, format!("{here}.import"), format!("an import makes {m} records, and {m}'s controller does not create them"), format!("add `create` to {m}'s controller, or leave `import` out"));
                }
                // A file, or pairs, cannot be read from a cell: a model that needs one cannot be imported.
                let needs: Option<String> = self.src.model(&m).and_then(|model| {
                    model.fields.iter().find(|f| crate::pages::unreadable(&f.kind) && !f.optional && f.default.is_none()).map(|f| f.name.clone())
                });
                if let (Some(true), Some(field)) = (map.get("import").and_then(Value::as_bool), needs) {
                    self.err_help("page", file, format!("{here}.import"), format!("every {m} needs `{field}`, which a cell of a CSV file cannot hold"), format!("make `{field}` optional, or leave `import` out"));
                }
            }
            "kanban" => {
                let Some(m) = model else { return };
                if map.get("movable").and_then(Value::as_bool) == Some(true) {
                    let group = s("group").unwrap_or_default();
                    let takes = self.page_controller(&m).and_then(|c| c.requests.get("update")).and_then(|r| self.src.requests.iter().find(|q| &q.name == r)).is_some_and(|r| r.fields.iter().any(|f| f == group));
                    if !takes {
                        self.err_help("page", file, format!("{here}.movable"), format!("moving a card sets `{group}`, and {m}'s update request does not take it"), format!("add `{group}` to the request, or leave `movable` out"));
                    }
                }
            }
            _ => {}
        }
        let _ = (FORMATS, TONES);
    }
}

/// A component's name: PascalCase, as React and its file both want it.
pub fn is_component_name(name: &str) -> bool {
    name.chars().next().is_some_and(|c| c.is_ascii_uppercase()) && name.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Names a generated page imports or is, which a component of the
/// developer's own would clash with.
fn taken_name(name: &str) -> bool {
    matches!(name, "Block" | "BlockPage" | "PageProps") || name.ends_with("Page") || name.ends_with("Controller")
}

/// A block named by its component, in a sentence: `a stat`, `a custom block`.
fn noun(kind: &str) -> String {
    if kind == "custom" { "custom block".to_string() } else { kind.to_string() }
}

/// What a field of a `form` entry may say about itself.
pub const FORM_FIELD_KEYS: [&str; 9] = ["field", "label", "help", "placeholder", "prefix", "suffix", "widget", "span", "when"];
/// What a section of a `form` entry holds.
pub const SECTION_KEYS: [&str; 5] = ["title", "description", "columns", "collapsed", "fields"];
/// The kinds a field is typed into, where a prefix, a suffix and a placeholder go.
const TYPED: [&str; 6] = ["text", "longtext", "email", "integer", "decimal", "money"];

impl<'a> Ck<'a> {
    /// Each model's `form`: one at most, of a model with pages, naming
    /// only fields its requests take, each once, and shown on conditions
    /// a user can meet.
    pub(super) fn forms(&mut self) {
        let mut seen: HashSet<&str> = HashSet::new();
        for form in &self.src.forms {
            let file = form.file.as_str();
            let model = form.model.as_str();
            if self.src.model(model).is_none() {
                self.unknown("form", file, "model", "model", model, self.model_names());
                continue;
            }
            if !seen.insert(model) {
                self.err("form", file, "model", format!("`{model}` has a form already"));
                continue;
            }
            // Without pages there is nothing to draw it in yet: it waits for them.
            let Some(controller) = self.page_controller(model) else { continue };
            // The fields some request of the pages' controller takes, and those a new record must be given.
            let mut asked: Vec<&str> = Vec::new();
            let mut required: Vec<&str> = Vec::new();
            for (op, request) in &controller.requests {
                let Some(r) = self.src.requests.iter().find(|r| &r.name == request) else { continue };
                for name in &r.fields {
                    if !asked.contains(&name.as_str()) {
                        asked.push(name);
                    }
                    let needed = self.src.model(model).and_then(|m| m.field(name)).is_some_and(|f| !f.optional && f.default.is_none());
                    if op == "create" && needed {
                        required.push(name);
                    }
                }
            }
            for (key, value) in [("columns", &form.columns), ("another", &form.another)] {
                match (key, value) {
                    (_, None) => {}
                    ("columns", Some(v)) if !v.as_u64().is_some_and(|n| (1..=3).contains(&n)) => self.err("form", file, "columns", "`columns` is 1, 2 or 3"),
                    ("another", Some(v)) if !v.is_boolean() => self.err("form", file, "another", "`another` is true or false"),
                    _ => {}
                }
            }
            if !form.fields.is_empty() && !form.sections.is_empty() {
                self.err_help("form", file, "fields", "a form has `fields` or `sections`, not both", "put the fields in the sections");
            }
            // Every field the form names, where it is named.
            let mut items: Vec<(String, &serde_json::Map<String, Value>, String)> = Vec::new();
            let mut list = |ck: &mut Self, fields: &'a [Value], at: &str| {
                for (i, item) in fields.iter().enumerate() {
                    let here = format!("{at}[{i}]");
                    match item {
                        Value::String(name) => items.push((name.clone(), EMPTY.get_or_init(serde_json::Map::new), here)),
                        Value::Object(map) => match map.get("field").and_then(Value::as_str) {
                            Some(name) => items.push((name.to_string(), map, here)),
                            None => ck.err_help("form", file, here, "a field written as an object needs a `field`", "`{\"field\": \"note\", \"help\": \"Printed on the slip.\"}`"),
                        },
                        other => ck.err("form", file, here, format!("a field is its name or an object, not {}", what_is(other))),
                    }
                }
            };
            list(self, &form.fields, "fields");
            for (s, section) in form.sections.iter().enumerate() {
                let at = format!("sections[{s}]");
                let Some(map) = section.as_object() else {
                    self.err_help("form", file, at, "a section is an object", "`{\"title\": \"Customer\", \"fields\": [\"customer\"]}`");
                    continue;
                };
                for key in map.keys().filter(|k| !SECTION_KEYS.contains(&k.as_str())) {
                    let diag = Diagnostic::new("form", &Span::new(file, format!("{at}.{key}")), format!("a section has no `{key}`"));
                    self.d.push(diag.help(suggest(key, SECTION_KEYS.iter().copied()).unwrap_or_else(|| format!("a section has {}", SECTION_KEYS.join(", ")))));
                }
                for key in ["title", "description"] {
                    if map.get(key).is_some_and(|v| !v.is_string()) {
                        self.err("form", file, format!("{at}.{key}"), format!("`{key}` is a text"));
                    }
                }
                if map.get("columns").is_some_and(|v| !v.as_u64().is_some_and(|n| (1..=3).contains(&n))) {
                    self.err("form", file, format!("{at}.columns"), "`columns` is 1, 2 or 3");
                }
                if map.get("collapsed").is_some_and(|v| !v.is_boolean()) {
                    self.err("form", file, format!("{at}.collapsed"), "`collapsed` is true or false");
                }
                if map.get("collapsed") == Some(&Value::Bool(true)) && !map.contains_key("title") {
                    self.err_help("form", file, format!("{at}.collapsed"), "a collapsed section needs a `title` to open it by", "`\"title\": \"More\"`");
                }
                match map.get("fields").and_then(Value::as_array) {
                    Some(fields) if !fields.is_empty() => list(self, fields, &format!("{at}.fields")),
                    _ => self.err_help("form", file, format!("{at}.fields"), "a section needs its `fields`", "`\"fields\": [\"customer\", \"owner\"]`"),
                }
            }
            let named: Vec<String> = items.iter().map(|(n, _, _)| n.clone()).collect();
            let mut once: HashSet<&str> = HashSet::new();
            for (name, map, here) in &items {
                if !once.insert(name) {
                    self.err("form", file, here.clone(), format!("`{name}` is in the form twice"));
                    continue;
                }
                if !asked.contains(&name.as_str()) {
                    let diag = Diagnostic::new("form", &Span::new(file, here.clone()), format!("`{model}` is never given `{name}` from a form"));
                    self.d.push(match self.src.model(model).and_then(|m| m.field(name)) {
                        Some(_) => diag.help(format!("add it to the fields of {}'s requests", controller.name)),
                        None => match suggest(name, asked.iter().copied()) {
                            Some(hint) => diag.help(hint),
                            None => diag.help(format!("its requests take {}", asked.join(", "))),
                        },
                    });
                    continue;
                }
                let Some(field) = self.src.model(model).and_then(|m| m.field(name)) else { continue };
                let kind = field.kind.as_str();
                for key in map.keys().filter(|k| !FORM_FIELD_KEYS.contains(&k.as_str())) {
                    let diag = Diagnostic::new("form", &Span::new(file, format!("{here}.{key}")), format!("a field of a form has no `{key}`"));
                    self.d.push(diag.help(suggest(key, FORM_FIELD_KEYS.iter().copied()).unwrap_or_else(|| format!("it has {}", FORM_FIELD_KEYS.join(", ")))));
                }
                for key in ["label", "help", "placeholder", "prefix", "suffix"] {
                    if map.get(key).is_some_and(|v| !v.as_str().is_some_and(|t| !t.trim().is_empty())) {
                        self.err("form", file, format!("{here}.{key}"), format!("`{key}` is a text"));
                    }
                }
                let widget = map.get("widget").and_then(Value::as_str);
                if let Some(w) = map.get("widget") {
                    match w.as_str().and_then(|w| WIDGETS.iter().find(|(n, _)| *n == w)) {
                        None => self.unknown("form", file, format!("{here}.widget"), "widget", &w.to_string(), WIDGETS.iter().map(|(n, _)| *n).collect()),
                        Some((w, kinds)) if !kinds.contains(&kind) => self.err_help("form", file, format!("{here}.widget"), format!("`{name}` is {kind}, which a {w} cannot ask for"), format!("a {w} asks for {}", kinds.join(", "))),
                        Some(_) => {}
                    }
                }
                let typed = TYPED.contains(&kind) && !matches!(widget, Some("textarea")) && kind != "longtext";
                for key in ["prefix", "suffix"] {
                    if map.contains_key(key) && !typed {
                        self.err_help("form", file, format!("{here}.{key}"), format!("`{name}` is not typed into a box, so it has no {key}"), "a prefix or a suffix goes on a text, an email or a number");
                    }
                }
                let chosen = matches!(widget, Some("radio" | "toggle" | "switch" | "checkbox"));
                if map.contains_key("placeholder") && (chosen || !(TYPED.contains(&kind) || matches!(kind, "enum" | "belongs_to" | "tags" | "richtext"))) {
                    self.err("form", file, format!("{here}.placeholder"), format!("`{name}` is not typed into or chosen from a box, so it has no placeholder"));
                }
                if map.get("span").is_some_and(|v| v != "full") {
                    self.err_help("form", file, format!("{here}.span"), "`span` is `full`, for a field that takes a whole row", "`\"span\": \"full\"`");
                }
                let Some(when) = map.get("when") else { continue };
                let Some(when) = when.as_object().filter(|w| !w.is_empty()) else {
                    self.err_help("form", file, format!("{here}.when"), "`when` is an object of a field and its values", "`{\"status\": [\"paid\", \"shipped\"]}`");
                    continue;
                };
                if required.contains(&name.as_str()) {
                    self.err_help("form", file, format!("{here}.when"), format!("a new {} must be given `{name}`, so it cannot be hidden", crate::gen::screens::words(model).to_lowercase()), format!("make `{name}` optional, give it a default, or drop `when`"));
                }
                for (other, wanted) in when {
                    let at = format!("{here}.when.{other}");
                    if other == name {
                        self.err("form", file, at, format!("`{name}` cannot be shown on its own value"));
                        continue;
                    }
                    if !named.contains(other) && !asked.contains(&other.as_str()) {
                        self.unknown("form", file, at, "field of the form", other, asked.clone());
                        continue;
                    }
                    let Some(f) = self.src.model(model).and_then(|m| m.field(other)) else { continue };
                    let values: Vec<&Value> = match wanted {
                        Value::Array(list) if !list.is_empty() => list.iter().collect(),
                        Value::Array(_) => {
                            self.err("form", file, at, "`when` needs at least one value");
                            continue;
                        }
                        one => vec![one],
                    };
                    for v in values {
                        let fits = match f.kind.as_str() {
                            "enum" => v.as_str().is_some_and(|t| f.values.iter().any(|x| x == t)),
                            "boolean" => v.is_boolean(),
                            _ => {
                                self.err_help("form", file, at.clone(), format!("`{other}` is {}, which a field cannot be shown on", f.kind), "a field is shown on an enum's values, or on a yes or no");
                                break;
                            }
                        };
                        if !fits {
                            let help = if f.kind == "enum" { format!("`{other}` is one of {}", f.values.join(", ")) } else { "`true` or `false`".to_string() };
                            self.err_help("form", file, at.clone(), format!("`{other}` is never {v}"), help);
                        }
                    }
                }
            }
        }
    }
}

static EMPTY: std::sync::OnceLock<serde_json::Map<String, Value>> = std::sync::OnceLock::new();
