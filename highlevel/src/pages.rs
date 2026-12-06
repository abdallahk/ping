//! The app's pages, built from a library of components.
//!
//! A page is a list of blocks. A block is one component of the catalog and
//! its props, written as JSON: `{"type": "stat", "model": "Order", "measure":
//! "sum:total"}`. Layout components hold blocks of their own, so a page is a
//! tree. Server components read records: each is a method of the page's
//! controller, a JSON endpoint of its own for the page to refresh it, and an
//! Inertia deferred prop for its first paint. Nobody writes those: they follow
//! from the block.
//!
//! The pages of a model's resource (its table, its form for a new record and
//! a record's page) are pages too, made of the same blocks. Each has a
//! default composition; a page entry with `"resource"` and `"view"` replaces
//! it. Custom pages are page entries with a name and a path.

use crate::app::{Allow, AppManifest, ControllerInfo, EntityInfo, FieldInfo};
use crate::gen::screens::{endpoint_fields, form_field, label_column, shown_kind, words};
use crate::names::{snake, table_name, url_segment};
use crate::source::{PageDecl, Source};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

// ------------------------------------------------------------- catalog

/// A prop of a component: what it is called, the kind of value it takes and
/// what it means. The console draws its editor from these.
#[derive(Debug, Clone, Copy)]
pub struct Prop {
    pub name: &'static str,
    /// text, template, number, boolean, choice, model, field, fields, where,
    /// sort, measure, blocks, tabs, buttons, endpoint, page.
    pub ty: &'static str,
    pub about: &'static str,
    pub required: bool,
    pub values: &'static [&'static str],
    /// For a field: the kinds of field it takes. Empty: any stored field.
    pub kinds: &'static [&'static str],
    pub default: &'static str,
}

const fn p(name: &'static str, ty: &'static str, about: &'static str) -> Prop {
    Prop { name, ty, about, required: false, values: &[], kinds: &[], default: "" }
}

impl Prop {
    const fn req(self) -> Prop {
        Prop { required: true, ..self }
    }
    const fn of(self, values: &'static [&'static str]) -> Prop {
        Prop { values, ..self }
    }
    const fn kinds(self, kinds: &'static [&'static str]) -> Prop {
        Prop { kinds, ..self }
    }
    const fn or(self, default: &'static str) -> Prop {
        Prop { default, ..self }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Component {
    pub name: &'static str,
    /// layout, data or record.
    pub group: &'static str,
    /// It reads records, through an endpoint of its own.
    pub server: bool,
    pub about: &'static str,
    /// The views it can be on. Empty: any page.
    pub views: &'static [&'static str],
    pub props: &'static [Prop],
}

pub const RANGES: [&str; 5] = ["7d", "30d", "90d", "12m", "all"];
pub const FORMATS: [&str; 3] = ["number", "money", "percent"];
pub const TONES: [&str; 4] = ["info", "success", "warning", "danger"];
pub const CHARTS: [&str; 4] = ["bar", "line", "area", "share"];
pub const VIEWS: [&str; 3] = ["list", "create", "record"];
const DATES: &[&str] = &["date", "datetime"];

/// How a field can be asked for, and the kinds of field each can ask for.
pub const WIDGETS: [(&str, &[&str]); 7] = [
    ("combobox", &["enum", "belongs_to"]),
    ("select", &["enum", "belongs_to"]),
    ("radio", &["enum", "boolean"]),
    ("toggle", &["enum", "boolean"]),
    ("switch", &["boolean"]),
    ("checkbox", &["boolean"]),
    ("textarea", &["text", "longtext"]),
];

/// The widget a field is asked for with when the block does not say: a
/// switch for yes or no, a segmented toggle for a few values, radio buttons
/// for some more, and a combobox that searches for many, or for records.
pub fn widget_for(kind: &str, values: usize) -> &'static str {
    match kind {
        "boolean" => "switch",
        "enum" if values <= 3 => "toggle",
        "enum" if values <= 6 => "radio",
        "enum" | "belongs_to" => "combobox",
        "longtext" => "textarea",
        "date" => "date",
        "datetime" => "datetime",
        "integer" | "decimal" | "money" => "number",
        "email" => "email",
        _ => "input",
    }
}

/// Form fields with the widget each is drawn with.
fn with_widgets(fields: Vec<Value>, given: Option<&Value>) -> Vec<Value> {
    fields
        .into_iter()
        .map(|mut f| {
            let name = f["name"].as_str().unwrap_or_default().to_string();
            let kind = f["kind"].as_str().unwrap_or_default().to_string();
            let values = f["values"].as_array().map(Vec::len).unwrap_or(0);
            let chosen = given.and_then(|g| g.get(&name).or_else(|| g.get(name.trim_end_matches("_id")))).and_then(Value::as_str);
            f["widget"] = json!(chosen.unwrap_or_else(|| widget_for(&kind, values)));
            f
        })
        .collect()
}
const ENUMS: &[&str] = &["enum"];

const WHERE: Prop = p("where", "where", "Only the records that meet these conditions, written as a step's `where`. `$record` is the record of a record's page.");
const MODEL: Prop = p("model", "model", "The model whose records it reads. On a model's own pages, that model.");
const MEASURE: Prop = p("measure", "measure", "count, or sum, avg, min or max of a number field: `sum:total`.").or("count");
const RANGE: Prop = p("range", "choice", "The dates it covers, by the date field. `page`: the range the page's control is set to.").of(&["page", "7d", "30d", "90d", "12m", "all"]);
const DATE: Prop = p("date", "field", "The date field the range is over.").kinds(DATES).or("created_at");
const FORMAT: Prop = p("format", "choice", "How the number is written. Money when the measure is of a money field.").of(&FORMATS);
const SORT: Prop = p("sort", "sort", "The order, by field; a minus sign sorts downwards: `-created_at`.").or("-created_at");
const LINK: Prop = p("link", "boolean", "Each record links to its page, when it has one and the user may see it.").or("true");
const WIDGET_PROP: Prop = p("widgets", "widgets", "How a field is asked for, by name: `{\"status\": \"radio\"}`. combobox, select, radio, toggle, switch, checkbox, textarea. A switch for yes or no, a toggle for up to three values, radio buttons for up to six, and a combobox otherwise, by default.");
const TITLE: Prop = p("title", "text", "A heading above it.");

pub const CATALOG: &[Component] = &[
    // Layout.
    Component {
        name: "header",
        group: "layout",
        server: false,
        about: "The page's title, what it is for, and its buttons. `{field}` in the title reads the record on a record's page.",
        views: &[],
        props: &[
            p("title", "template", "The title. The page's title when it is left out."),
            p("description", "template", "A line under the title."),
            p("buttons", "buttons", "`create`, `delete`, an endpoint by name (`pay`, or `Order.pay` for another model's), or a link: `{\"label\": \"Help\", \"to\": \"/help\"}`. A button the user may not use is not shown."),
        ],
    },
    Component {
        name: "text",
        group: "layout",
        server: false,
        about: "Paragraphs of text. A blank line starts a new one; `{field}` reads the record on a record's page.",
        views: &[],
        props: &[p("body", "template", "The text.").req()],
    },
    Component {
        name: "callout",
        group: "layout",
        server: false,
        about: "A note set apart from the page, with an icon for its tone.",
        views: &[],
        props: &[p("tone", "choice", "What kind of note it is.").of(&TONES).or("info"), p("title", "text", "What it says, in a line.").req(), p("body", "template", "More, under it.")],
    },
    Component {
        name: "grid",
        group: "layout",
        server: false,
        about: "Blocks side by side, in columns that stack on a narrow screen.",
        views: &[],
        props: &[p("columns", "number", "How many columns: 1 to 4.").or("2"), p("blocks", "blocks", "What is in it.").req()],
    },
    Component {
        name: "section",
        group: "layout",
        server: false,
        about: "Blocks under a heading of their own, set apart by space.",
        views: &[],
        props: &[p("title", "text", "The heading.").req(), p("description", "text", "A line under the heading."), p("blocks", "blocks", "What is in it.").req()],
    },
    Component {
        name: "tabs",
        group: "layout",
        server: false,
        about: "Blocks on tabs, one tab shown at a time.",
        views: &[],
        props: &[p("tabs", "tabs", "The tabs: `[{\"label\": \"Open\", \"blocks\": […]}]`.").req()],
    },
    Component { name: "divider", group: "layout", server: false, about: "A hairline between what is above and below.", views: &[], props: &[] },
    // Your own.
    Component {
        name: "custom",
        group: "custom",
        server: false,
        about: "A React component of your own, in resources/js/components/custom/. Highlevel writes it once as a stub, and the page draws it with `props`; it reads the page's record and range with `usePageState()`.",
        views: &[],
        props: &[
            p("component", "component", "Its name, which is its file's: `RevenueMap` is resources/js/components/custom/RevenueMap.tsx.").req(),
            p("props", "props", "What it is given, as JSON: `{\"region\": \"emea\"}`."),
        ],
    },
    // Data: these read records.
    Component {
        name: "stat",
        group: "data",
        server: true,
        about: "One number: how many records there are, or a sum or an average of a field. With `compare`, the change from the range before; with `trend`, a sparkline of it.",
        views: &[],
        props: &[
            p("label", "text", "What the number is, in a few words.").req(),
            MODEL,
            MEASURE,
            WHERE,
            RANGE.or("all"),
            DATE,
            FORMAT,
            p("compare", "boolean", "Show the change from the range before this one. Needs a range.").or("false"),
            p("trend", "boolean", "Draw how it went over the range, as a sparkline.").or("false"),
            p("up", "choice", "Whether a rise is good news, for the colour of the change.").of(&["good", "bad"]).or("good"),
        ],
    },
    Component {
        name: "chart",
        group: "data",
        server: true,
        about: "Records counted or summed by date or by a field: bars, a line, an area, or one bar split into its shares.",
        views: &[],
        props: &[
            TITLE.req(),
            MODEL,
            p("kind", "choice", "How it is drawn. `share`: one bar split into parts, for a whole of six parts or fewer.").of(&CHARTS).or("bar"),
            p("x", "field", "What it is broken down by: a date field, by day, week or month; or an enum, a yes/no or a relation.").req(),
            MEASURE,
            p("series", "field", "Split each bar or point by an enum or a yes/no field, one colour each. Only with a date `x`.").kinds(&["enum", "boolean"]),
            WHERE,
            RANGE,
            FORMAT,
        ],
    },
    Component {
        name: "table",
        group: "data",
        server: true,
        about: "Records in rows: searched, filtered, sorted and paged by the endpoint it is given.",
        views: &[],
        props: &[
            TITLE,
            MODEL,
            p("columns", "fields", "The fields it shows; `customer.email` reaches into a relation. What the API shows when left out."),
            WHERE,
            SORT,
            p("sortable", "fields", "The columns a user may sort by. Every shown field of its own when left out."),
            p("search", "boolean", "A search box, over the model's searchable fields.").or("true"),
            p("filters", "fields", "Fields to filter by: enums, yes/no, relations, dates.").kinds(&["enum", "boolean", "belongs_to", "date", "datetime", "text", "email", "integer"]),
            p("per_page", "number", "Rows on a page: 5 to 100.").or("25"),
            LINK,
        ],
    },
    Component {
        name: "list",
        group: "data",
        server: true,
        about: "A few records, newest first: a line for each, with what else matters about it in quieter text.",
        views: &[],
        props: &[
            TITLE,
            MODEL,
            p("show", "field", "The field each line is named by. The model's first text field when left out."),
            p("description", "field", "A second line."),
            p("meta", "field", "A value at the end of the line, such as a total or a date."),
            p("badge", "field", "An enum or a yes/no shown as a badge.").kinds(&["enum", "boolean"]),
            WHERE,
            SORT,
            p("limit", "number", "How many: 1 to 50.").or("5"),
            LINK,
        ],
    },
    Component {
        name: "kanban",
        group: "data",
        server: true,
        about: "Records in a column for each value of an enum. A user who may update a record moves it to another column, and the field is saved.",
        views: &[],
        props: &[
            TITLE,
            MODEL,
            p("group", "field", "The enum the columns are.").kinds(ENUMS).req(),
            p("card", "fields", "What each card shows. The model's first text field when left out."),
            WHERE,
            SORT,
            p("limit", "number", "Cards in a column at most: 1 to 100.").or("20"),
            p("movable", "boolean", "Cards can be moved, when the model's update form takes the field.").or("true"),
            LINK,
        ],
    },
    Component {
        name: "timeline",
        group: "data",
        server: true,
        about: "Records along their dates, newest first: what happened and when.",
        views: &[],
        props: &[
            TITLE,
            MODEL,
            DATE,
            p("show", "field", "The field each entry is named by. The model's first text field when left out."),
            p("description", "field", "A line under it."),
            WHERE,
            p("limit", "number", "How many: 1 to 50.").or("10"),
            LINK,
        ],
    },
    Component {
        name: "progress",
        group: "data",
        server: true,
        about: "A number against a target, as a meter.",
        views: &[],
        props: &[
            p("label", "text", "What is measured.").req(),
            MODEL,
            MEASURE,
            p("target", "number", "The number it is measured against.").req(),
            WHERE,
            RANGE.or("all"),
            DATE,
            FORMAT,
        ],
    },
    // A record and input.
    Component {
        name: "details",
        group: "record",
        server: false,
        about: "The record of a record's page, as labels and values.",
        views: &["record"],
        props: &[TITLE, p("columns", "fields", "The fields it shows. What the API shows when left out.")],
    },
    Component {
        name: "form",
        group: "record",
        server: false,
        about: "A form for a new record of a model, or, on a record's page, to change the record. It is sent to the model's controller, with its request's rules and its policy.",
        views: &[],
        props: &[
            TITLE,
            MODEL,
            p("mode", "choice", "`create` a record, or `update` the record of the page.").of(&["create", "update"]),
            p("fields", "fields", "The fields it asks for, from the request. All of them when left out."),
            WIDGET_PROP,
            p("submit", "text", "What its button says."),
        ],
    },
    Component {
        name: "action",
        group: "record",
        server: false,
        about: "An endpoint's form, open on the page instead of behind a button: what its action takes, and a button to run it.",
        views: &[],
        props: &[
            p("endpoint", "endpoint", "The endpoint, by name: `pay`, or `Order.pay` for another model's.").req(),
            TITLE,
            p("description", "text", "A line under the title."),
            WIDGET_PROP,
            p("submit", "text", "What its button says."),
        ],
    },
];

pub fn component(name: &str) -> Option<&'static Component> {
    CATALOG.iter().find(|c| c.name == name)
}

/// The catalog as data, for `highlevel components` and the console.
pub fn catalog_json() -> Value {
    let list: Vec<Value> = CATALOG
        .iter()
        .map(|c| {
            json!({
                "name": c.name,
                "group": c.group,
                "server": c.server,
                "about": c.about,
                "views": c.views,
                "props": c.props.iter().map(|p| {
                    let mut prop = json!({ "name": p.name, "type": p.ty, "about": p.about });
                    if p.required { prop["required"] = json!(true); }
                    if !p.values.is_empty() { prop["values"] = json!(p.values); }
                    if !p.kinds.is_empty() { prop["kinds"] = json!(p.kinds); }
                    if !p.default.is_empty() { prop["default"] = json!(p.default); }
                    prop
                }).collect::<Vec<_>>(),
            })
        })
        .collect();
    Value::Array(list)
}

// ------------------------------------------------------------ manifest

/// A page as the manifest has it: every default filled in.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PageInfo {
    /// `Dashboard`, or `Order.list` for a view of a model's resource.
    pub name: String,
    pub title: String,
    /// `custom`, or the view of a model: `list`, `create`, `record`.
    pub view: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    /// Under the pages' prefix: `overview`, `orders/{record}`.
    pub path: String,
    /// Who may open a custom page. A model's pages follow its policy.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allow: Vec<Allow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// It has a place in the sidebar.
    #[serde(default)]
    pub nav: bool,
    /// Its blocks are written in a page entry, not the default ones.
    #[serde(default)]
    pub written: bool,
    /// The range the page's date control starts at; absent, it has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<String>,
    pub blocks: Vec<Value>,
}

impl PageInfo {
    pub fn is_custom(&self) -> bool {
        self.view == "custom"
    }

    /// The model whose record a record's page shows.
    pub fn record(&self) -> Option<&str> {
        (self.view == "record").then_some(self.model.as_deref()).flatten()
    }

    /// Every block, the ones inside others too, in the order they are drawn.
    pub fn all_blocks(&self) -> Vec<&Value> {
        let mut out = Vec::new();
        walk(&self.blocks, &mut out);
        out
    }

    /// The blocks that read records.
    pub fn server_blocks(&self) -> Vec<&Value> {
        self.all_blocks().into_iter().filter(|b| component(ty(b)).is_some_and(|c| c.server)).collect()
    }

    /// The components of the developer's own the page draws, each once.
    pub fn custom_components(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for b in self.all_blocks().into_iter().filter(|b| ty(b) == "custom") {
            if let Some(name) = b.get("component").and_then(Value::as_str) {
                if !out.iter().any(|n| n == name) {
                    out.push(name.to_string());
                }
            }
        }
        out
    }

    pub fn block(&self, id: &str) -> Option<&Value> {
        self.all_blocks().into_iter().find(|b| b["id"] == json!(id))
    }
}

fn walk<'v>(blocks: &'v [Value], out: &mut Vec<&'v Value>) {
    for b in blocks {
        out.push(b);
        for inner in children(b) {
            walk(inner, out);
        }
    }
}

/// The lists of blocks inside a block: a grid's or a section's, every tab's.
pub fn children(b: &Value) -> Vec<&Vec<Value>> {
    let mut out = Vec::new();
    if let Some(list) = b.get("blocks").and_then(Value::as_array) {
        out.push(list);
    }
    for tab in b.get("tabs").and_then(Value::as_array).into_iter().flatten() {
        if let Some(list) = tab.get("blocks").and_then(Value::as_array) {
            out.push(list);
        }
    }
    out
}

pub fn ty(b: &Value) -> &str {
    b.get("type").and_then(Value::as_str).unwrap_or_default()
}

/// The controller the pages of a model are drawn from: the pages' API's.
pub fn controller_of<'a>(app: &'a AppManifest, model: &str) -> Option<&'a ControllerInfo> {
    let ui = app.ui.as_ref()?;
    app.controllers.iter().find(|c| c.api == ui.api && c.entity == model)
}

fn has(c: &ControllerInfo, op: &str) -> bool {
    c.operations.iter().any(|o| o == op)
}

/// The views a model's resource has, from what its controller does.
pub fn views_of(c: &ControllerInfo) -> Vec<&'static str> {
    let mut out = Vec::new();
    if has(c, "list") {
        out.push("list");
    }
    if has(c, "create") {
        out.push("create");
    }
    if has(c, "show") || has(c, "update") {
        out.push("record");
    }
    out
}

/// A model has a page for each record.
pub fn has_record_page(app: &AppManifest, model: &str) -> bool {
    controller_of(app, model).is_some_and(|c| views_of(c).contains(&"record"))
}

/// What the API shows of a model's records, or its own stored fields.
pub fn shown_of(app: &AppManifest, model: &str) -> Vec<String> {
    if let Some(c) = controller_of(app, model) {
        if let Some(r) = app.resources.iter().find(|r| r.api == c.api && r.name == c.resource) {
            return r.fields.iter().filter(|f| f.as_str() != "id").cloned().collect();
        }
    }
    app.entity(model)
        .map(|e| e.fields.iter().filter(|f| f.column.is_some()).map(|f| f.name.clone()).collect())
        .unwrap_or_default()
}

/// The fields a model's request for `op` takes.
pub fn request_fields<'a>(app: &'a AppManifest, model: &str, op: &str) -> Vec<&'a FieldInfo> {
    let Some(c) = controller_of(app, model) else { return Vec::new() };
    let Some(name) = c.requests.get(op) else { return Vec::new() };
    let Some(entity) = app.entity(model) else { return Vec::new() };
    let Some(request) = app.requests.iter().find(|r| r.api == c.api && &r.name == name) else { return Vec::new() };
    request.fields.iter().filter_map(|f| entity.field(f)).filter(|f| f.column.is_some()).collect()
}

pub const BUILT_IN: [(&str, &str); 3] = [("id", "integer"), ("created_at", "datetime"), ("updated_at", "datetime")];

/// The kind of a field of a model, built-in fields included. A path reaches
/// through relations: `customer.email`.
pub fn field_kind(app: &AppManifest, model: &str, path: &str) -> Option<String> {
    let (head, rest) = match path.split_once('.') {
        Some((head, rest)) => (head, Some(rest)),
        None => (path, None),
    };
    let users = [("name", "text"), ("email", "email")];
    let own = if model == "User" { users.iter().find(|(n, _)| *n == head).map(|(_, k)| k.to_string()) } else { None };
    let found = app
        .entity(model)
        .and_then(|e| e.field(head))
        .map(|f| (f.kind.clone(), f.target.clone()))
        .or_else(|| own.map(|k| (k, None)))
        .or_else(|| BUILT_IN.iter().find(|(n, _)| *n == head).map(|(_, k)| (k.to_string(), None)))?;
    match (rest, found) {
        (None, (kind, _)) => Some(kind),
        (Some(rest), (kind, Some(target))) if kind == "belongs_to" => field_kind(app, &target, rest),
        _ => None,
    }
}

/// The column a field is stored in: `customer` -> `customer_id`.
pub fn column_of(app: &AppManifest, model: &str, field: &str) -> String {
    app.entity(model)
        .and_then(|e| e.field(field))
        .and_then(|f| f.column.clone())
        .unwrap_or_else(|| field.to_string())
}

/// What a column of a table shows: a relation is shown by its target's label.
fn column(app: &AppManifest, model: &str, path: &str) -> Value {
    let entity = app.entity(model);
    let field = entity.and_then(|e| e.field(path));
    let key = match field {
        Some(f) if f.kind == "belongs_to" => {
            let target = f.target.clone().unwrap_or_default();
            format!("{path}.{}", label_column(app, &target).unwrap_or_else(|| "id".into()))
        }
        _ => path.to_string(),
    };
    let label = match path.split_once('.') {
        Some((relation, last)) if last == "name" || last == "title" => words(relation),
        Some((relation, last)) => format!("{} {}", words(relation), words(last).to_lowercase()),
        None => words(path),
    };
    let kind = match entity {
        Some(e) => shown_kind(app, e, &key),
        None => field_kind(app, model, &key).unwrap_or_else(|| "text".into()),
    };
    let mut col = json!({ "key": key, "label": label, "kind": kind });
    if let Some(f) = field {
        if !f.values.is_empty() {
            col["values"] = json!(f.values);
        }
    }
    col
}

fn strings(v: Option<&Value>) -> Option<Vec<String>> {
    v.and_then(Value::as_array).map(|items| items.iter().filter_map(|i| i.as_str().map(str::to_string)).collect())
}

/// Where a page is, the blocks are, and what they are about.
struct Ctx<'a> {
    app: &'a AppManifest,
    view: &'a str,
    /// The model of a model's page.
    model: Option<&'a str>,
    title: String,
    ids: Vec<String>,
}

impl Ctx<'_> {
    fn id(&mut self, b: &Map<String, Value>, kind: &str) -> String {
        let base = match b.get("id").and_then(Value::as_str) {
            Some(id) if !id.is_empty() => snake(id),
            _ => kind.to_string(),
        };
        let mut id = base.clone();
        let mut n = 2;
        while self.ids.contains(&id) {
            id = format!("{base}_{n}");
            n += 1;
        }
        self.ids.push(id.clone());
        id
    }

    fn model_of(&self, b: &Map<String, Value>) -> Option<String> {
        b.get("model").and_then(Value::as_str).map(str::to_string).or_else(|| self.model.map(str::to_string))
    }

    fn label_field(&self, model: &str) -> String {
        label_column(self.app, model).map(|c| field_of_column(self.app, model, &c)).unwrap_or_else(|| "id".into())
    }
}

fn field_of_column(app: &AppManifest, model: &str, column: &str) -> String {
    app.entity(model)
        .and_then(|e| e.fields.iter().find(|f| f.column.as_deref() == Some(column)))
        .map(|f| f.name.clone())
        .unwrap_or_else(|| column.to_string())
}

/// `sum:total` -> what is measured, for a label: `Total`.
fn measured(measure: &str) -> Option<&str> {
    measure.split_once(':').map(|(_, f)| f)
}

fn format_of(app: &AppManifest, model: &str, measure: &str, given: Option<&Value>) -> String {
    if let Some(f) = given.and_then(Value::as_str) {
        return f.to_string();
    }
    match measured(measure).and_then(|f| field_kind(app, model, f)) {
        Some(kind) if kind == "money" => "money".into(),
        _ => "number".into(),
    }
}

fn button(ctx: &Ctx, item: &Value, n: usize) -> Option<Value> {
    if let Some(link) = item.as_object() {
        let label = link.get("label").and_then(Value::as_str)?;
        let to = link.get("to").and_then(Value::as_str)?;
        let path = if to.starts_with('/') { to.to_string() } else { format!("page:{to}") };
        return Some(json!({ "key": format!("link_{n}"), "kind": "link", "label": label, "to": path }));
    }
    let text = item.as_str()?;
    if text == "delete" {
        let model = ctx.model?;
        return Some(json!({ "key": "delete", "kind": "delete", "label": "Delete", "model": model, "what": words(model).to_lowercase() }));
    }
    if let Some(rest) = text.strip_prefix("create") {
        let model = match rest.strip_prefix(':') {
            Some(m) => m.to_string(),
            None if rest.is_empty() => ctx.model?.to_string(),
            None => return endpoint_button(ctx, text),
        };
        let key = if rest.is_empty() { "create".to_string() } else { format!("create_{}", snake(&model)) };
        return Some(json!({ "key": key, "kind": "create", "label": format!("New {}", words(&model).to_lowercase()), "model": model }));
    }
    endpoint_button(ctx, text)
}

/// An endpoint, by name: `pay` of the page's model or `Order.pay`.
pub fn resolve_endpoint(app: &AppManifest, view: &str, page_model: Option<&str>, text: &str) -> Option<(String, crate::app::EndpointInfo)> {
    let (model, name) = match text.split_once('.') {
        Some((m, n)) => (m.to_string(), n.to_string()),
        None => (page_model?.to_string(), text.to_string()),
    };
    let c = controller_of(app, &model)?;
    let e = c.endpoints.iter().find(|e| e.name == name)?;
    // A record's endpoint needs the record: only on that model's record page.
    if e.on == "record" && !(view == "record" && page_model == Some(model.as_str())) {
        return None;
    }
    Some((model, e.clone()))
}

fn endpoint_button(ctx: &Ctx, text: &str) -> Option<Value> {
    let (model, e) = resolve_endpoint(ctx.app, ctx.view, ctx.model, text)?;
    Some(json!({
        "key": e.name,
        "kind": "endpoint",
        "label": words(&e.name),
        "model": model,
        "endpoint": e.name,
        "on": e.on,
        "fields": with_widgets(endpoint_fields(ctx.app, &e), None),
    }))
}

fn number(b: &Map<String, Value>, key: &str, default: i64, min: i64, max: i64) -> i64 {
    b.get(key).and_then(Value::as_i64).unwrap_or(default).clamp(min, max)
}

fn put(out: &mut Map<String, Value>, key: &str, value: Value) {
    out.insert(key.to_string(), value);
}

fn copy(out: &mut Map<String, Value>, b: &Map<String, Value>, keys: &[&str]) {
    for key in keys {
        if let Some(v) = b.get(*key) {
            out.insert(key.to_string(), v.clone());
        }
    }
}

fn link_of(ctx: &Ctx, b: &Map<String, Value>, model: &str) -> Value {
    let wanted = b.get("link").and_then(Value::as_bool).unwrap_or(true);
    if wanted && has_record_page(ctx.app, model) {
        json!(model)
    } else {
        Value::Null
    }
}

fn columns_of(ctx: &Ctx, model: &str, given: Option<&Value>, limit: usize) -> Vec<Value> {
    let paths = strings(given).unwrap_or_else(|| shown_of(ctx.app, model).into_iter().take(limit).collect());
    paths.iter().map(|p| column(ctx.app, model, p)).collect()
}

fn one_field(ctx: &Ctx, model: &str, b: &Map<String, Value>, key: &str) -> Value {
    match b.get(key).and_then(Value::as_str) {
        Some(path) => column(ctx.app, model, path),
        None => Value::Null,
    }
}

/// A block with every default filled in, and its blocks inside it too.
fn normalize(ctx: &mut Ctx, given: &Value) -> Option<Value> {
    let b = given.as_object()?;
    let kind = b.get("type").and_then(Value::as_str)?.to_string();
    component(&kind)?;
    let app = ctx.app;
    let mut out = Map::new();
    put(&mut out, "type", json!(kind));
    put(&mut out, "id", json!(ctx.id(b, &kind)));
    if let Some(span) = b.get("span").and_then(Value::as_i64) {
        put(&mut out, "span", json!(span.clamp(1, 4)));
    }
    let model = ctx.model_of(b);
    match kind.as_str() {
        "header" => {
            put(&mut out, "title", b.get("title").cloned().unwrap_or_else(|| json!(ctx.title)));
            copy(&mut out, b, &["description"]);
            let buttons: Vec<Value> = b
                .get("buttons")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .enumerate()
                .filter_map(|(n, item)| button(ctx, item, n + 1))
                .collect();
            put(&mut out, "buttons", Value::Array(buttons));
        }
        "text" => copy(&mut out, b, &["body"]),
        "callout" => {
            put(&mut out, "tone", b.get("tone").cloned().unwrap_or_else(|| json!("info")));
            copy(&mut out, b, &["title", "body"]);
        }
        "divider" => {}
        "custom" => {
            put(&mut out, "component", b.get("component").cloned()?);
            put(&mut out, "props", b.get("props").filter(|v| v.is_object()).cloned().unwrap_or_else(|| json!({})));
        }
        "grid" | "section" => {
            if kind == "grid" {
                put(&mut out, "columns", json!(number(b, "columns", 2, 1, 4)));
            } else {
                copy(&mut out, b, &["title", "description"]);
            }
            let inner = b.get("blocks").and_then(Value::as_array).cloned().unwrap_or_default();
            put(&mut out, "blocks", Value::Array(inner.iter().filter_map(|x| normalize(ctx, x)).collect()));
        }
        "tabs" => {
            let mut tabs = Vec::new();
            for tab in b.get("tabs").and_then(Value::as_array).into_iter().flatten() {
                let label = tab.get("label").and_then(Value::as_str).unwrap_or("Tab").to_string();
                let inner = tab.get("blocks").and_then(Value::as_array).cloned().unwrap_or_default();
                let blocks: Vec<Value> = inner.iter().filter_map(|x| normalize(ctx, x)).collect();
                tabs.push(json!({ "label": label, "blocks": blocks }));
            }
            put(&mut out, "tabs", Value::Array(tabs));
        }
        "stat" | "progress" => {
            let model = model?;
            let measure = b.get("measure").and_then(Value::as_str).unwrap_or("count").to_string();
            put(&mut out, "label", b.get("label").cloned().unwrap_or_else(|| json!(words(&table_name(&model)))));
            put(&mut out, "model", json!(model));
            put(&mut out, "format", json!(format_of(app, &model, &measure, b.get("format"))));
            put(&mut out, "measure", json!(measure));
            put(&mut out, "range", b.get("range").cloned().unwrap_or_else(|| json!("all")));
            put(&mut out, "date", b.get("date").cloned().unwrap_or_else(|| json!("created_at")));
            copy(&mut out, b, &["where"]);
            if kind == "stat" {
                for flag in ["compare", "trend"] {
                    put(&mut out, flag, json!(b.get(flag).and_then(Value::as_bool).unwrap_or(false)));
                }
                put(&mut out, "up", b.get("up").cloned().unwrap_or_else(|| json!("good")));
            } else {
                put(&mut out, "target", b.get("target").cloned().unwrap_or(json!(100)));
            }
        }
        "chart" => {
            let model = model?;
            let measure = b.get("measure").and_then(Value::as_str).unwrap_or("count").to_string();
            let x = b.get("x").and_then(Value::as_str).unwrap_or("created_at").to_string();
            let x_kind = field_kind(app, &model, &x).unwrap_or_else(|| "text".into());
            let by_date = DATES.contains(&x_kind.as_str());
            put(&mut out, "title", b.get("title").cloned().unwrap_or_else(|| json!(words(&table_name(&model)))));
            put(&mut out, "model", json!(model));
            put(&mut out, "kind", b.get("kind").cloned().unwrap_or_else(|| json!("bar")));
            put(&mut out, "x", json!(x));
            put(&mut out, "by", json!(if by_date { "date" } else { "group" }));
            put(&mut out, "x_kind", json!(x_kind));
            put(&mut out, "x_column", json!(column_of(app, &model, &x)));
            let field = app.entity(&model).and_then(|e| e.field(&x));
            if let Some(f) = field {
                if !f.values.is_empty() {
                    put(&mut out, "x_values", json!(f.values));
                }
                if let Some(t) = &f.target {
                    put(&mut out, "x_target", json!(t));
                    put(&mut out, "x_label", json!(label_column(app, t).unwrap_or_else(|| "id".into())));
                }
            }
            put(&mut out, "measure", json!(measure));
            put(&mut out, "format", json!(format_of(app, &model, &measure, b.get("format"))));
            let range = b.get("range").cloned().unwrap_or_else(|| json!(if by_date { "30d" } else { "all" }));
            put(&mut out, "range", range);
            // A chart by a field is over the records' own dates.
            put(&mut out, "date", json!(if by_date { x.clone() } else { "created_at".to_string() }));
            if let Some(series) = b.get("series").and_then(Value::as_str) {
                let f = app.entity(&model).and_then(|e| e.field(series));
                let values: Vec<String> = match f {
                    Some(f) if f.kind == "boolean" => vec!["yes".into(), "no".into()],
                    Some(f) => f.values.clone(),
                    None => Vec::new(),
                };
                put(&mut out, "series", json!(series));
                put(&mut out, "series_column", json!(column_of(app, &model, series)));
                put(&mut out, "series_values", json!(values));
            }
            copy(&mut out, b, &["where"]);
        }
        "table" => {
            let model = model?;
            let entity = app.entity(&model);
            let cols = columns_of(ctx, &model, b.get("columns"), 6);
            if let Some(t) = b.get("title") {
                put(&mut out, "title", t.clone());
            }
            put(&mut out, "model", json!(model));
            // A column is sorted by its own field; one that reaches into a relation is not.
            let sortable: Vec<String> = match strings(b.get("sortable")) {
                Some(list) => list,
                None => cols.iter().filter_map(|c| c["key"].as_str()).filter(|k| !k.contains('.')).map(str::to_string).collect(),
            };
            let cols: Vec<Value> = cols
                .into_iter()
                .map(|mut c| {
                    let key = c["key"].as_str().unwrap_or_default().to_string();
                    if sortable.contains(&key) {
                        c["sort"] = json!(column_of(app, &model, &key));
                    }
                    c
                })
                .collect();
            put(&mut out, "columns", Value::Array(cols));
            let searchable: Vec<String> = entity.map(|e| e.searchable.clone()).unwrap_or_default();
            let search = b.get("search").and_then(Value::as_bool).unwrap_or(true);
            let search_columns: Vec<String> = if search { searchable.iter().map(|f| column_of(app, &model, f)).collect() } else { Vec::new() };
            put(&mut out, "search", json!(search_columns));
            let filters: Vec<Value> = strings(b.get("filters"))
                .unwrap_or_default()
                .iter()
                .filter_map(|name| {
                    let kind = field_kind(app, &model, name)?;
                    let mut f = json!({ "name": name, "column": column_of(app, &model, name), "label": words(name), "kind": kind });
                    if let Some(field) = entity.and_then(|e| e.field(name)) {
                        if !field.values.is_empty() {
                            f["values"] = json!(field.values);
                        }
                        if let Some(t) = &field.target {
                            f["options"] = json!(t);
                        }
                    }
                    Some(f)
                })
                .collect();
            put(&mut out, "filters", Value::Array(filters));
            put(&mut out, "sort", b.get("sort").cloned().unwrap_or_else(|| json!("-created_at")));
            put(&mut out, "per_page", json!(number(b, "per_page", 25, 5, 100)));
            put(&mut out, "link", link_of(ctx, b, &model));
            copy(&mut out, b, &["where"]);
        }
        "list" | "timeline" => {
            let model = model?;
            if let Some(t) = b.get("title") {
                put(&mut out, "title", t.clone());
            }
            put(&mut out, "model", json!(model));
            let show = b.get("show").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| ctx.label_field(&model));
            put(&mut out, "show", column(app, &model, &show));
            put(&mut out, "description", one_field(ctx, &model, b, "description"));
            if kind == "list" {
                put(&mut out, "meta", one_field(ctx, &model, b, "meta"));
                put(&mut out, "badge", one_field(ctx, &model, b, "badge"));
                put(&mut out, "sort", b.get("sort").cloned().unwrap_or_else(|| json!("-created_at")));
                put(&mut out, "limit", json!(number(b, "limit", 5, 1, 50)));
            } else {
                let date = b.get("date").and_then(Value::as_str).unwrap_or("created_at").to_string();
                put(&mut out, "date", column(app, &model, &date));
                put(&mut out, "sort", json!(format!("-{}", column_of(app, &model, &date))));
                put(&mut out, "limit", json!(number(b, "limit", 10, 1, 50)));
            }
            put(&mut out, "link", link_of(ctx, b, &model));
            copy(&mut out, b, &["where"]);
        }
        "kanban" => {
            let model = model?;
            let group = b.get("group").and_then(Value::as_str)?.to_string();
            let values = app.entity(&model).and_then(|e| e.field(&group)).map(|f| f.values.clone()).unwrap_or_default();
            if let Some(t) = b.get("title") {
                put(&mut out, "title", t.clone());
            }
            put(&mut out, "model", json!(model));
            put(&mut out, "group", json!(group));
            put(&mut out, "column", json!(column_of(app, &model, &group)));
            put(&mut out, "values", json!(values));
            let card = match strings(b.get("card")) {
                Some(list) => list,
                None => vec![ctx.label_field(&model)],
            };
            put(&mut out, "card", Value::Array(card.iter().map(|p| column(app, &model, p)).collect()));
            put(&mut out, "sort", b.get("sort").cloned().unwrap_or_else(|| json!("-updated_at")));
            put(&mut out, "limit", json!(number(b, "limit", 20, 1, 100)));
            let takes = request_fields(app, &model, "update").iter().any(|f| f.name == group);
            put(&mut out, "movable", json!(b.get("movable").and_then(Value::as_bool).unwrap_or(true) && takes));
            put(&mut out, "link", link_of(ctx, b, &model));
            copy(&mut out, b, &["where"]);
        }
        "details" => {
            let model = ctx.model?.to_string();
            copy(&mut out, b, &["title"]);
            put(&mut out, "columns", Value::Array(columns_of(ctx, &model, b.get("columns"), 50)));
        }
        "form" => {
            let model = model?;
            let mode = b
                .get("mode")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| if ctx.view == "record" && ctx.model == Some(model.as_str()) { "update".into() } else { "create".into() });
            let all = request_fields(app, &model, &mode);
            let fields: Vec<&FieldInfo> = match strings(b.get("fields")) {
                Some(names) => names.iter().filter_map(|n| all.iter().find(|f| &f.name == n).copied()).collect(),
                None => all,
            };
            copy(&mut out, b, &["title"]);
            put(&mut out, "model", json!(model));
            put(&mut out, "mode", json!(mode));
            put(&mut out, "fields", Value::Array(with_widgets(fields.iter().filter_map(|f| form_field(f)).collect(), b.get("widgets"))));
            let submit = if mode == "update" { "Save".to_string() } else { format!("Create {}", words(&model).to_lowercase()) };
            put(&mut out, "submit", b.get("submit").cloned().unwrap_or_else(|| json!(submit)));
        }
        "action" => {
            let text = b.get("endpoint").and_then(Value::as_str)?;
            let (model, e) = resolve_endpoint(app, ctx.view, ctx.model, text)?;
            put(&mut out, "title", b.get("title").cloned().unwrap_or_else(|| json!(words(&e.name))));
            copy(&mut out, b, &["description"]);
            put(&mut out, "model", json!(model));
            put(&mut out, "endpoint", json!(e.name));
            put(&mut out, "on", json!(e.on));
            put(&mut out, "fields", Value::Array(with_widgets(endpoint_fields(app, &e), b.get("widgets"))));
            put(&mut out, "submit", b.get("submit").cloned().unwrap_or_else(|| json!(words(&e.name))));
        }
        _ => return None,
    }
    Some(Value::Object(out))
}

// ------------------------------------------------------ default pages

/// A record of the model is named by its first shown text field.
fn named_by(app: &AppManifest, model: &str) -> Option<String> {
    let entity = app.entity(model)?;
    shown_of(app, model)
        .into_iter()
        .find(|p| !p.contains('.') && entity.field(p).is_some_and(|f| matches!(f.kind.as_str(), "text" | "email")))
}

/// The record's page's title: `{name}` when the record has a name of its
/// own, else `Order {number}`, or `Order #{id}`. The breadcrumb above it
/// already says what kind of record it is.
pub fn record_title(app: &AppManifest, model: &str) -> String {
    match named_by(app, model) {
        Some(field) if field == "name" || field == "title" || field.ends_with("_name") => format!("{{{field}}}"),
        Some(field) => format!("{} {{{field}}}", words(model)),
        None => format!("{} #{{id}}", words(model)),
    }
}

/// The has-many relations of a model whose records point back to it, with the field they point back by.
fn related(app: &AppManifest, e: &EntityInfo) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for f in e.fields.iter().filter(|f| f.kind == "has_many") {
        let Some(target) = &f.target else { continue };
        let Some(t) = app.entity(target) else { continue };
        if let Some(back) = t.fields.iter().find(|b| b.kind == "belongs_to" && b.target.as_deref() == Some(&e.name)) {
            out.push((f.name.clone(), target.clone(), back.name.clone()));
        }
    }
    out
}

/// The blocks a view of a model's resource has when no page entry says otherwise.
pub fn default_blocks(app: &AppManifest, c: &ControllerInfo, view: &str) -> Vec<Value> {
    let model = c.entity.as_str();
    let about = app.glossary.get(model).cloned();
    match view {
        "list" => {
            let mut buttons: Vec<Value> = c.endpoints.iter().filter(|e| e.on == "collection").map(|e| json!(e.name)).collect();
            if has(c, "create") {
                buttons.push(json!("create"));
            }
            let mut header = json!({ "type": "header", "buttons": buttons });
            if let Some(about) = about {
                header["description"] = json!(about);
            }
            let sortable: Vec<String> = c.sorts.clone();
            let mut table = json!({ "type": "table", "id": "records", "filters": c.filters, "sortable": sortable });
            if let Some(first) = c.sorts.first() {
                table["sort"] = json!(first);
            }
            vec![header, table]
        }
        "create" => vec![json!({ "type": "header" }), json!({ "type": "form", "id": "form", "mode": "create" })],
        _ => {
            let mut buttons: Vec<Value> = c.endpoints.iter().filter(|e| e.on == "record").map(|e| json!(e.name)).collect();
            if has(c, "delete") {
                buttons.push(json!("delete"));
            }
            let mut blocks = vec![json!({ "type": "header", "buttons": buttons })];
            if has(c, "update") {
                // The form shows what can be changed; beside it, only what it
                // does not: when the record was made, what is worked out.
                let asked = request_fields(app, model, "update");
                let in_form = |path: &str| {
                    let head = path.split('.').next().unwrap_or(path);
                    asked.iter().any(|f| f.name == head || f.column.as_deref() == Some(head))
                };
                let rest: Vec<String> = shown_of(app, model).into_iter().filter(|p| !in_form(p)).collect();
                let mut main = vec![json!({ "type": "form", "id": "edit", "mode": "update", "span": 2 })];
                if !rest.is_empty() {
                    main.push(json!({ "type": "details", "id": "details", "title": "Details", "columns": rest }));
                }
                blocks.push(json!({ "type": "grid", "id": "main", "columns": 3, "blocks": main }));
            } else {
                blocks.push(json!({ "type": "details", "id": "details" }));
            }
            if let Some(e) = app.entity(model) {
                for (relation, target, back) in related(app, e) {
                    if controller_of(app, &target).is_some_and(|tc| has(tc, "list")) {
                        // On the record's own page, the column that points back to it says nothing.
                        let columns: Vec<String> = shown_of(app, &target)
                            .into_iter()
                            .filter(|p| p.split('.').next() != Some(back.as_str()))
                            .take(6)
                            .collect();
                        blocks.push(json!({ "type": "table", "id": relation, "title": words(&relation), "model": target, "columns": columns, "where": { back: "$record" }, "search": false, "per_page": 10 }));
                    }
                }
            }
            blocks
        }
    }
}

fn view_title(c: &ControllerInfo, app: &AppManifest, view: &str) -> String {
    match view {
        "list" => words(&table_name(&c.entity)),
        "create" => format!("New {}", words(&c.entity).to_lowercase()),
        _ => record_title(app, &c.entity),
    }
}

fn view_path(c: &ControllerInfo, view: &str) -> String {
    let segment = url_segment(&c.entity);
    match view {
        "list" => segment,
        "create" => format!("{segment}/create"),
        _ => format!("{segment}/{{record}}"),
    }
}

fn build_page(app: &AppManifest, title: String, view: &str, model: Option<&str>, written: &[Value]) -> Vec<Value> {
    let mut ctx = Ctx { app, view, model, title, ids: Vec::new() };
    written.iter().filter_map(|b| normalize(&mut ctx, b)).collect()
}

/// Every page: each view of each model the pages' API serves, and the custom ones.
pub fn build(source: &Source, app: &AppManifest) -> Vec<PageInfo> {
    let Some(ui) = &app.ui else { return Vec::new() };
    let mut pages = Vec::new();
    for c in app.controllers.iter().filter(|c| c.api == ui.api && app.entity(&c.entity).is_some()) {
        for view in views_of(c) {
            let decl: Option<&PageDecl> = source
                .pages
                .iter()
                .map(|e| &e.decl)
                .find(|d| d.resource.as_deref() == Some(c.entity.as_str()) && d.view.as_deref() == Some(view));
            let title = decl.and_then(|d| d.title.clone()).unwrap_or_else(|| view_title(c, app, view));
            let written = decl.is_some_and(|d| !d.blocks.is_empty());
            let blocks = if written { decl.map(|d| d.blocks.clone()).unwrap_or_default() } else { default_blocks(app, c, view) };
            let name = format!("{}.{view}", c.entity);
            pages.push(PageInfo {
                blocks: build_page(app, title.clone(), view, Some(&c.entity), &blocks),
                name,
                title,
                view: view.to_string(),
                model: Some(c.entity.clone()),
                domain: c.domain.clone(),
                path: view_path(c, view),
                allow: Vec::new(),
                icon: if view == "list" { Some(ui.icons.get(&c.entity).cloned().unwrap_or_else(|| "Table2".into())) } else { None },
                nav: view == "list" && decl.and_then(|d| d.nav).unwrap_or(true),
                written,
                range: decl.and_then(|d| d.range.clone()),
            });
        }
    }
    for d in source.pages.iter().map(|e| &e.decl) {
        let Some(name) = &d.name else { continue };
        if d.resource.is_some() {
            continue;
        }
        let title = d.title.clone().unwrap_or_else(|| words(name));
        let allow: Vec<Allow> = if d.allow.is_empty() {
            vec![Allow::Authenticated]
        } else {
            d.allow.iter().filter_map(|w| crate::check::parse_who(w).ok()).collect()
        };
        let path = d.path.clone().map(|p| p.trim_matches('/').to_string()).unwrap_or_else(|| crate::names::snake(name).replace('_', "-"));
        pages.push(PageInfo {
            blocks: build_page(app, title.clone(), "custom", None, &d.blocks),
            name: name.clone(),
            title,
            view: "custom".into(),
            model: None,
            domain: d.domain.clone(),
            path,
            allow,
            icon: Some(d.icon.clone().unwrap_or_else(|| "LayoutGrid".into())),
            nav: d.nav.unwrap_or(true),
            written: true,
            range: d.range.clone(),
        });
    }
    // A block that follows the page's range gives the page a range control.
    for page in &mut pages {
        if page.range.is_none() && page.all_blocks().iter().any(|b| b["range"] == json!("page")) {
            page.range = Some("30d".into());
        }
    }
    pages
}

/// A page's URL, with the pages' prefix.
pub fn url(app: &AppManifest, page: &PageInfo) -> String {
    let prefix = app.ui.as_ref().and_then(|u| u.prefix.clone()).map(|p| format!("/{p}")).unwrap_or_default();
    format!("{prefix}/{}", page.path)
}

/// The pages, in short, for `page list` and the console.
pub fn describe(app: &AppManifest) -> Value {
    let list: Vec<Value> = app
        .pages
        .iter()
        .map(|p| {
            json!({
                "name": p.name,
                "title": p.title,
                "view": p.view,
                "model": p.model,
                "domain": p.domain,
                "url": url(app, p),
                "allow": p.allow.iter().map(Allow::text).collect::<Vec<_>>(),
                "nav": p.nav,
                "written": p.written,
                "range": p.range,
                "blocks": p.all_blocks().len(),
                "server": p.server_blocks().iter().filter_map(|b| b["id"].as_str()).collect::<Vec<_>>(),
            })
        })
        .collect();
    Value::Array(list)
}
